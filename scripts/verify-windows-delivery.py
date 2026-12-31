"""Offline checks for Stitch Design's x64 ZIP and unsigned solid-LZMA NSIS build.

Read only. This checks contents, not signatures, installer execution or Windows APIs.
Run after package-windows.ps1. Use --self-test for in-memory negative controls.
"""
import argparse
import lzma
from pathlib import Path
import struct
import sys
import zipfile
import zlib

ROOT = Path(__file__).resolve().parents[1]
VERSION = (ROOT / "src/windows-version.txt").read_text().strip()
APP = "stitch-design.exe"
PREFIX = "Stitch-Design-Windows-x64"
LIMIT = 256 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def gui_x64(data):
    require(data[:2] == b"MZ" and len(data) >= 64, "Missing DOS header")
    pos = struct.unpack_from("<I", data, 60)[0]
    require(data[pos:pos+4] == b"PE\0\0" and pos + 94 <= len(data), "Missing PE header")
    require(struct.unpack_from("<H", data, pos+4)[0] == 0x8664, "Not AMD64")
    require(struct.unpack_from("<H", data, pos+24)[0] == 0x20B, "Not PE32+")
    require(struct.unpack_from("<H", data, pos+92)[0] == 2, "Not a Windows GUI")
    return pos


def direct_imports(app, pos):
    """Read the PE32+ import names only. Delay-loaded libraries are out of scope."""
    optional = pos + 24
    count = struct.unpack_from("<H", app, pos+6)[0]
    start = optional + struct.unpack_from("<H", app, pos+20)[0]

    def offset(rva):
        for index in range(count):
            address, size, raw = struct.unpack_from("<III", app, start + index*40 + 12)
            if address <= rva < address + size:
                return raw + rva - address
        raise ValueError("Invalid import RVA")

    table = offset(struct.unpack_from("<I", app, optional+120)[0])
    for i in range(4096):
        rva = struct.unpack_from("<I", app, table+i*20+12)[0]
        if not rva:
            return
        name = offset(rva)
        yield app[name:app.index(b"\0", name, name+512)].decode("ascii").upper()
    raise ValueError("Import list exceeds limit")


def payload(data):
    # The app is x64. The NSIS bootstrapper itself may be x86.
    i = data.find(b"\xef\xbe\xad\xdeNullsoftInst") - 4
    require(data[:2] == b"MZ" and i >= 512 and i + 37 < len(data), "NSIS header missing")
    require(struct.unpack_from("<I", data, i+24)[0] == len(data)-i, "NSIS length mismatch")
    require(zlib.crc32(data[512:-4]) == struct.unpack_from("<I", data, len(data)-4)[0],
            "NSIS CRC mismatch")
    size = struct.unpack_from("<I", data, i+29)[0]
    require(data[i+28] == 0x5D and 4096 <= size <= 64*1024*1024, "Unsupported NSIS compression")
    dec = lzma.LZMADecompressor(format=lzma.FORMAT_RAW,
                              filters=[dict(id=lzma.FILTER_LZMA1, dict_size=size)])
    raw = dec.decompress(data[i+33:-4], max_length=LIMIT)
    require(dec.eof and not dec.unused_data, "Incomplete or oversized installer payload")
    return raw


def contains(raw, name, content):
    # NSIS solid blocks carry a little-endian length before each file.
    require(content and struct.pack("<I", len(content)) + content in raw, "Installer mismatch: " + name)


def controls(app, pos, installer, raw):
    def rejects(fn, reason):
        try:
            fn()
        except ValueError as exc:
            require(str(exc) == reason, "Unexpected rejection: " + str(exc))
            print("REJECT", reason)
        else:
            raise ValueError("Missed negative control: " + reason)

    for offset, value, why in [(4, 0xAA64, "Not AMD64"), (92, 3, "Not a Windows GUI")]:
        sample = bytearray(app)
        struct.pack_into("<H", sample, pos+offset, value)
        rejects(lambda: gui_x64(sample), why)
    damaged = bytearray(installer)
    damaged[-50] ^= 1
    rejects(lambda: payload(damaged), "NSIS CRC mismatch")
    rejects(lambda: payload(installer[:-10]), "NSIS length mismatch")
    rejects(lambda: contains(raw, APP, app[:-1]+bytes([app[-1]^1])), "Installer mismatch: " + APP)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--folder", type=Path, default=ROOT / "dist" / VERSION)
    parser.add_argument("--installer", type=Path, help="Compare a separate installer to this stage")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    folder = args.folder
    stage = folder / "windows"
    app = (stage / APP).read_bytes()
    pos = gui_x64(app)
    print("PASS AMD64 PE32+ Windows GUI")
    runtime = [dll for dll in direct_imports(app, pos)
               if dll.startswith(("VCRUNTIME", "MSVCP", "CONCRT", "VCOMP"))]
    require(not runtime, "Unexpected external MSVC dependency: " + ", ".join(runtime))
    print("PASS no direct MSVC runtime imports")
    installer = (args.installer or folder / (PREFIX+"-Setup.exe")).read_bytes()
    raw = payload(installer)
    names = [APP, "README.md", "LICENSE", "licenses/LICENSE", "licenses/NOTICE",
             "licenses/OFL.txt", "licenses/THIRD-PARTY-NOTICES.md", "licenses/DESKTOP-DEPENDENCIES.md"]
    with zipfile.ZipFile(folder / (PREFIX+".zip")) as archive:
        for name in names:
            data = (stage / name).read_bytes()
            if name != APP:
                # Only source checkout text may differ through Git autocrlf.
                source = (ROOT / name).read_bytes()
                if name == "README.md":
                    source = f"**{VERSION} Windows x64**\n\n".encode() + source
                require(data.replace(b"\r\n", b"\n") == source.replace(b"\r\n", b"\n"),
                        "Stale file: " + name)
            require(archive.namelist().count(name) == 1 and archive.getinfo(name).file_size == len(data)
                    and archive.read(name) == data, "ZIP mismatch: " + name)
            contains(raw, name, data)
            print("PASS stage / ZIP / NSIS", name)
    if args.self_test:
        controls(app, pos, installer, raw)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, zipfile.BadZipFile, lzma.LZMAError, struct.error) as e:
        sys.exit("FAIL " + str(e))

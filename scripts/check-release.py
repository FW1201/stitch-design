"""Check the staged executable and versioned ZIP before publishing desktop artifacts."""
from pathlib import Path
import hashlib
import plistlib
import re
import sys
import zipfile

root = Path(__file__).resolve().parents[1]
version = re.search(r'^version = "([0-9.]+)"', (root / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
windows = sys.argv[1:] == ["Windows"]
if windows:
    version = (root / "src/windows-version.txt").read_text().strip()
out = root / "dist" / version
readme = (root / "README.md").read_bytes()
if windows:
    readme = f"**{version} Windows x64**\n\n".encode() + readme
elif f"**{version} 試繡版**".encode() not in readme:
    sys.exit("README version mismatch")


def verify(platform, prefix, binary, docs):
    archive = out / f"Stitch-Design-{platform}.zip"
    with zipfile.ZipFile(archive) as package:
        if package.testzip() is not None:
            sys.exit("ZIP CRC mismatch")
        if package.read(docs) != readme:
            sys.exit("Outdated release notes")
        if package.read(binary) != (out / prefix / binary).read_bytes():
            sys.exit("Staged executable differs from ZIP")
        if platform == "macOS":
            info = plistlib.loads(package.read("Stitch Design.app/Contents/Info.plist"))
            icon = info["CFBundleIconFile"]
            if package.read(f"Stitch Design.app/Contents/Resources/{icon}") != (root / "assets/brand/StitchDesign.icns").read_bytes():
                sys.exit("Mac icon mismatch")
            if info["CFBundleShortVersionString"] != version:
                sys.exit("Info.plist version mismatch")
            if not package.getinfo(binary).external_attr >> 16 & 0o111:
                sys.exit("Mac executable permission missing")
        else:
            # Compare a full image payload, not a file name or the PE resource header.
            ico = (root / "assets/brand/StitchDesign.ico").read_bytes()
            last_entry = 6 + 16 * (int.from_bytes(ico[4:6], "little") - 1)
            start = int.from_bytes(ico[last_entry + 12:last_entry + 16], "little")
            if not start or not ico[start:] or ico[start:] not in package.read(binary):
                sys.exit("Windows executable icon mismatch")
    print(version, platform, hashlib.sha256(archive.read_bytes()).hexdigest())


if __name__ == "__main__":
    if sys.argv[1:] == ["macOS"]:
        verify("macOS", "", "Stitch Design.app/Contents/MacOS/StitchDesign",
               "Stitch Design.app/Contents/Resources/README.md")
    elif sys.argv[1:] == ["Windows"]:
        verify("Windows-x64", "windows", "stitch-design.exe", "README.md")
    else:
        sys.exit("Expected macOS or Windows")

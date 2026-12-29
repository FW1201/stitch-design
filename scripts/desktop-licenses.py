"""Build or verify the desktop Cargo inventory from the locked, offline cache."""
import argparse
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
REPORT = ROOT / "licenses" / "DESKTOP-DEPENDENCIES.md"
TARGETS = {
    "Mac arm64": "aarch64-apple-darwin",
    "Mac Intel": "x86_64-apple-darwin",
    "Win MSVC": "x86_64-pc-windows-msvc",
    "Win GNULLVM": "x86_64-pc-windows-gnullvm",
}


def cargo(command, *args):
    return subprocess.check_output(
        ["cargo", command, "--locked", "--offline", "--color", "never", *args],
        cwd=ROOT, encoding="utf-8",
    )


def tree(target, edges):
    lines = cargo("tree", "--target", target, "--prefix", "none", "--edges", edges)
    # Ignore path/checkout annotations and repeated-subtree markers.
    return {tuple(line.split(maxsplit=2)[:2]) for line in lines.splitlines()}


def inventory():
    rows, declarations, counts = {}, {}, []
    for platform, target in TARGETS.items():
        data = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))
        packages = {}
        for p in data["packages"]:
            key = p["name"], "v" + p["version"]
            if key in packages:
                raise SystemExit(f"Ambiguous sources for {key} on {target}")
            packages[key] = p
            if p["id"] == data["resolve"]["root"]:
                app = key
        normal = tree(target, "normal") - {app}
        runtime = tree(target, "normal,no-proc-macro") - {app}
        if not runtime <= normal <= packages.keys():
            raise SystemExit(f"Cargo metadata and tree disagree on {target}")
        counts.append(f"| {platform} | `{target}` | {len(runtime)} | {len(normal - runtime)} |")
        for key in normal:
            p = packages[key]
            if not Path(p["manifest_path"]).is_file():
                raise SystemExit(f"Missing cached manifest for {key}")
            license_id = p["license"] or ("另附授權檔，待核對" if p["license_file"] else "未宣告，待核對")
            source = p["source"] or ""
            if source.startswith("git+"):
                source = "Git " + source.rsplit("#", 1)[-1]
                if len(source) != 44 or not source[4:].isalnum():
                    raise SystemExit(f"Missing Git revision for {key}")
            elif source == "registry+https://github.com/rust-lang/crates.io-index":
                source = "crates.io"
            else:
                raise SystemExit(f"Check source before publishing {key}")
            declaration = license_id, source
            if declarations.setdefault(key, declaration) != declaration:
                raise SystemExit(f"Different manifests for {key}")
            rows.setdefault(key, {})[platform] = "一般" if key in runtime else "巨集"
    lines = [
        f"# Stitch Design {app[1]} 桌面版第三方依賴盤點",
        "",
        "**這份清單僅核對套件與授權宣告，尚未經法務確認。** 發行前仍須核對適用條款、"
        "著作權聲明、授權全文、原始碼提供方式，以及安裝包實際內容。",
        "",
        "本表保留各版本 Cargo 資訊中的授權原文與選項。上游 ZigZag 的 [授權](LICENSE)、"
        "[聲明](NOTICE)、[第三方聲明](THIRD-PARTY-NOTICES.md) 及 [字型授權](OFL.txt) 另附。",
        "",
        "## 盤點範圍",
        "",
        "依 Cargo.lock 和預設功能逐一查詢各目標。一般欄計入正常依賴鏈，巨集欄僅計入由程序巨集引入的套件。"
        "同一目標若有兩種途徑，歸入一般。排除主程式、測試與建置專用依賴。"
        "未逐一分析連結器保留的程式碼、作業系統框架、額外素材及安裝工具。",
        "",
        "| 平台 | Rust 目標 | 一般 | 僅巨集 |",
        "| --- | --- | ---: | ---: |",
        *counts,
        "",
        "在專案根目錄執行 `python3 scripts/desktop-licenses.py` 重建，加入 `--check` 可比對現有清單。"
        "需備妥 Cargo 快取。腳本使用 `cargo tree` 與 `cargo metadata`，兩者均指定 `--locked --offline`。",
        "",
        f"## 套件明細（共 {len(rows)} 組名稱與版本）",
        "",
        "| 套件 | 版本 | 授權宣告 | " + " | ".join(TARGETS) + " | 來源 |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for key, platforms in sorted(rows.items()):
        license_id, source = declarations[key]
        fields = [f"`{key[0]}`", key[1][1:], f"`{license_id}`"]
        fields.extend(platforms.get(t, "—") for t in TARGETS)
        lines.append("| " + " | ".join([*fields, source]) + " |")
    return ("\n".join(lines) + "\n").encode("utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Fail if the report is stale")
    args = parser.parse_args()
    result = inventory()
    if args.check:
        if not REPORT.exists() or REPORT.read_bytes() != result:
            raise SystemExit("Regenerate licenses/DESKTOP-DEPENDENCIES.md")
    else:
        REPORT.write_bytes(result)
    print(REPORT.name, "OK")

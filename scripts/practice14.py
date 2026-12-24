"""Render the offline operator guide and build a clean synthetic practice kit."""
from html import escape
from pathlib import Path
import re
import subprocess
from tempfile import mkdtemp
from zipfile import ZIP_DEFLATED, ZipFile

root = Path(__file__).resolve().parents[1]
docs = root / "docs"
dist = root / "dist/0.14.0"
dist.mkdir(parents=True,exist_ok=True)
output = dist / "Stitch-Design-Practice-zh-TW.zip"
projects = ["01 方向標籤", "06 貼布工單"]
exercises = [s + ".stitch" for s in projects]
samples = ["示範檔頭.PXP", "斜拍字卡.png", "FINE13.DST", "QUAD13.DST"]
guide = docs / "14-guide.html"
manual = (docs / "0.14.md").read_text(encoding="utf-8")
sections = manual.split("\n## ")[1:6]
links = []
text = []
images = []
for section, short, use in zip(sections, ["接續細找", "間距疊圖", "微調四角", "多批配線", "逐件停機表"],
                              ["01 方向標籤", "跨物件筆畫", "圖形核對", "逐件配線 ＋ Needles.csv", "逐件配線 ＋ Orders.zip"], strict=True):
    title, steps, image, *notes = section.strip().split("\n\n")
    ident, heading = title.split("　", 1)
    number = ident.split("·")[0]
    links.append(f'<a href="#f{ident}">{ident}　{short}</a>')
    alt, name = re.fullmatch(r"!\[(.*?)\]\((.*?)\)", image).groups()
    images.append(name)
    items = "".join(f"<li>{escape(t)}。</li>" for t in steps.split("。") if t)
    limits = "".join(f"<p>{escape(s)}</p>" for s in notes)
    text.append(f"""<section id="f{ident}">
    <small>功能 {number}　／　{use}</small><h2>{escape(heading)}</h2>
    <div class="two"><ol>{items}</ol><a href="{name}" aria-label="放大{alt}"><img alt="{alt}" src="{name}" width="1240" height="800"></a></div>
    <details><summary>使用條件與核對方式</summary>{limits}</details>
    <a class="back" href="#top">回到目錄 ↑</a></section>""")
html = """<!doctype html><html lang="zh-Hant-TW"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>角度、包針、透視與多批工單練習 · Stitch Design 0.14</title>
<style>
*{box-sizing:border-box}body{font:17px/1.7 system-ui,"PingFang TC","Microsoft JhengHei",sans-serif;background:#f1f6f6;color:#143137;margin:0;overflow-wrap:anywhere}
main{max-width:1160px;padding:28px 4%;margin:auto}header,nav{display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap}
h1,h2{line-height:1.35;margin:.4em 0}h1{font-size:clamp(26px,4vw,38px)}h2{font-size:clamp(22px,3vw,28px)}
a,small,header{color:#006454;font-weight:650}nav a{padding:9px 13px;background:#086454;color:white;border-radius:7px;text-decoration:none;flex:auto;text-align:center}
nav a:hover{background:#123b35}a:focus-visible,summary:focus-visible{outline:3px solid #d47817;outline-offset:3px}
section{margin:24px 0;padding:22px 3%;background:white;border:1px solid #c9dcd8;border-radius:14px;scroll-margin:10px}
.two{display:grid;grid-template-columns:4fr 6fr;gap:22px;align-items:center;margin:1em 0}
ol{margin:0;padding-left:1.55em}li{margin:.3em 0}li::marker{font-weight:700;color:#007060}
img{display:block;width:100%;height:auto;border-radius:7px}details{background:#eef6f5;border-radius:8px;padding:9px 16px}summary{cursor:pointer;font-weight:600}
.back{display:inline-block;margin-top:10px;font-size:.9em}footer{border-left:4px solid #ce7a23;padding-left:1em}
@media(max-width:840px){.two{display:block}img{margin:1em 0}nav a{font-size:15px;flex:1 1 42%;padding:8px 3px}body{font-size:16px}}
@media print{body{font-size:11pt;background:white}section{break-before:page;border:0;padding:0}.two{display:block}img{margin:auto;width:80%}nav,.back{display:none}}
</style><main id="top"><header><b>Stitch Design　／　0.14.0</b><a href="功能清單.html#changes">查詢本版五項功能</a></header>
<h1>角度、包針、透視與多批工單練習</h1>
<p>先完整解壓縮，在程式開啟對應的 .stitch 範例。按 ⌘K 或 Ctrl K 查功能編號，點圖可放大。</p>
<nav>""" + "".join(links) + "</nav>" + "".join(text) + """
<footer>本包為合成練習，請將 DST 留在電腦比對。上機前請核對繡框、方向、起點、剪線和針序，另行試繡。</footer></main></html>"""
guide.write_text(html, encoding="utf-8")
def build_kit():
    tmp = Path(mkdtemp(prefix="practice14-",dir=root/"target"))
    for name in ("studio13","studio14"):
        subprocess.run(["cargo","build","--locked","--release","--example",name],cwd=root,check=True)
        app=root/"target/release/examples"/name
        subprocess.run([app if app.is_file() else app.with_suffix(".exe")],cwd=tmp,check=True)
    src=tmp/"work/Studio13"
    latest=tmp/"work/Studio14"
    files = {name: src / name for name in exercises}
    files.update({name: latest/name for name in ["跨物件筆畫.stitch","逐件配線.stitch","Needles.csv","Colors.csv","Orders.zip","BAND14.DST","JOB1.DST"]})
    files.update({"圖形核對/" + name: src / name for name in samples})
    files.update({name: docs / name for name in images + ["功能清單.html"]})
    files.update({"00 先看操作說明.html": guide, "LICENSE": root / "LICENSE", "OFL.txt": root / "licenses/OFL.txt"})
    with ZipFile(output, "w", ZIP_DEFLATED) as z:
        for name, path in files.items():
            z.write(path, name)
    with ZipFile(output) as z:
        assert len(files) == len(z.namelist()) == 22 and z.testzip() is None
        assert all(z.read(n) == path.read_bytes() for n, path in files.items())
        for link in re.findall(r'(?:href|src)="([^"]+)"', html):
            path, _, target = link.partition("#")
            assert not path or path in files
            page = z.read(path).decode() if path.endswith(".html") else html
            assert not target or f'id="{target}"' in page
    print(output)

build_kit()

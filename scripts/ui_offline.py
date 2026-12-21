"""Package the design review as a single offline file inside the local work directory."""
import base64
import json
from pathlib import Path

root = Path(__file__).resolve().parents[1]
source = root / "docs/ui-next"
folder = root / "work/StudioUI"
folder.mkdir(parents=True, exist_ok=True)
page = (source / "index.html").read_text(encoding="utf-8")
shots = {k: "data:image/png;base64," + base64.b64encode((source / f"{k}.png").read_bytes()).decode("ascii") for k in "ABCDE"}
style = (source / "ui.css").read_text(encoding="utf-8")
page = page.replace('<link rel="stylesheet" href="ui.css" />', f'<style>{style}</style>')
for src in ("catalog", "art", "app"):
    script = (source / f"{src}.js").read_text(encoding="utf-8")
    if src == "app":
        script = "window.embedded=" + json.dumps(shots) + ";\n" + script
    assert "</script" not in script.lower()
    page = page.replace(f'<script src="{src}.js"></script>', f'<script>{script}</script>')
assert 'src="catalog.js"' not in page and page.count("data:image/png;base64,") == 5
(folder / "五版介面與功能索引.html").write_text(page, encoding="utf-8")

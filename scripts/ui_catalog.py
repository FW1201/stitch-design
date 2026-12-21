"""Build the offline review and cross-reference every function against the desktop finder."""
import json
from pathlib import Path

root = Path(__file__).resolve().parents[1]
dest = root / "docs/ui-next"
groups = json.loads((dest / "groups.json").read_text(encoding="utf-8"))
guide = (root / "docs/功能清單.md").read_text(encoding="utf-8")
features = []
index = {}
for key, area, title, spec, kind, modules, *_ in groups:
    for module in modules.split():
        assert (root / f"src/{module}.rs").is_file()
    for span in spec.split():
        ends = span.split("-")
        for i in range(int(ends[0]), int(ends[-1])+1):
            assert i not in index, i
            index[i] = key
for row in guide.splitlines():
    fields = [s.strip() for s in row.split("|")]
    if len(fields) == 7 and fields[1].isdigit():
        if fields[1] == "113":
            fields[4] = fields[4].replace("檢查同線重疊", "在開發版可多選原走線，合併檢查線內與跨線重疊")
        features.append([index[int(fields[1])], *fields[1:-1]])
assert sorted(int(r[1]) for r in features) == sorted(index) == list(range(1, 117))
assert all(any(f[0] == g[0] for f in features) for g in groups)
data = "const groups = " + json.dumps(groups, ensure_ascii=False, indent=1)
data += "\nconst features = " + json.dumps(features, ensure_ascii=False, indent=1)
(dest / "catalog.js").write_text(data + "\n", encoding="utf-8")

doc = (dest / "logic.md").read_text(encoding="utf-8")
for key, area, title, spec, kind, modules, start, work, exception in groups:
    doc += f"\n### {key}　{area} / {title}\n\n"
    doc += f"- **起點**　{start}\n- **處理**　{work}\n- **例外**　{exception}\n- **程式**　"
    doc += "、".join(f"[{m}.rs](../../src/{m}.rs)" for m in modules.split())
    doc += "\n\n| 編號 | 功能 | 目前入口 | 用法及限制 | 狀態 |\n|---|---|---|---|---|\n"
    for group, *cells in features:
        if group == key:
            doc += "| " + " | ".join(cells) + " |\n"
(dest / "README.md").write_text(doc, encoding="utf-8")

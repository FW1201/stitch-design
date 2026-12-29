"""Build the offline review and cross-reference every function against the desktop finder."""
import html
import json
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1]
dest = root / "docs/ui-next"
groups = json.loads((dest / "groups.json").read_text(encoding="utf-8"))
guide = (root / "docs/功能清單.md").read_text(encoding="utf-8")
features = []
areas = {}
index = {}
for key, area, title, spec, kind, modules, *_ in groups:
    for module in modules.split():
        assert (root / f"src/{module}.rs").is_file()
    for span in spec.split():
        ends = span.split("-")
        for i in range(int(ends[0]), int(ends[-1])+1):
            assert i not in index, i
            index[i] = key
section = ""
for row in guide.splitlines():
    if row.startswith("## "):
        section = row[3:].strip()
    fields = [s.strip() for s in row.split("|")]
    if len(fields) == 7 and fields[1].isdigit():
        features.append([index[int(fields[1])], *fields[1:-1]])
        areas[fields[1]] = section
assert sorted(int(r[1]) for r in features) == sorted(index) == list(range(1, 129))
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

# The searchable manual shares its rows and totals with the Markdown guide.
version = re.search(r'^version = "([0-9.]+)"', (root / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
NEW = range(117, 129)
states = ["可用", "限用", "待驗", "未提供"]
count = [sum(f[5] == s for f in features) for s in states]
assert sum(count) == len(features)
totals = f"共 {len(features)} 項，含" + "、".join(f"{s} {n} 項" for s, n in zip(states, count))
assert guide.startswith(f"# Stitch Design {version} ") and totals in guide
rows = []
for f in sorted(features, key=lambda f: int(f[1])):
    cells = [f[1], areas[f[1]], *f[2:5]]
    body = "".join(f"<td>{html.escape(c, quote=False)}</td>" for c in cells)
    fresh = "yes" if int(f[1]) in NEW else "no"
    rows.append(f'<tr class="s{states.index(f[5])}" data-change="{fresh}">{body}<td><span>{f[5]}</span></td></tr>')
path = root / "docs/功能清單.html"
page = path.read_text(encoding="utf-8")
for pattern, text in [
    (r"(?<=完整功能清單 · Stitch Design )[0-9.]+(?=</title>)", version),
    (r"(?<=STITCH DESIGN　/　)[0-9.]+(?=　試繡版)", version),
    (r"可用 \d+ 項　·　限用 \d+ 項　·　待驗 \d+ 項　·　未提供 \d+ 項",
     "　·　".join(f"{s} {n} 項" for s, n in zip(states, count))),
    (r"(?<=操作與待辦共 )\d+(?= 項)", str(len(features))),
    (r"(?<=顯示全部 )\d+(?= 項)", str(len(features))),
    (r"(?s)(?<=<tbody>\n).*?(?=\s*</tbody>)", "\n".join(rows)),
]:
    page, n = re.subn(pattern, lambda _: text, page)
    assert n == 1, pattern
path.write_text(page, encoding="utf-8")

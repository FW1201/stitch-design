"""Synthetic workbook for cargo run --example tryout. Requires openpyxl."""
from pathlib import Path
from openpyxl import Workbook

folder = Path("work")
folder.mkdir(exist_ok=True)
path = folder / "30筆試用名單.xlsx"
if path.exists():
    raise FileExistsError(path)
book = Workbook()
sheet = book.active
sheet.title = "批次練習"
sheet.append(["姓名", "學號", "代碼"])
for index in range(1, 31):
    name = "" if index == 29 else ["青山", "秋月", "飛鳥", "海風", "冬雪"][index % 5]
    number = 30 if index == 30 else f"{index:04}"
    sheet.append([name, number, f"B{index:07}"])
sheet.freeze_panes = "A2"
for key in "ABC":
    sheet.column_dimensions[key].width = 16
book.save(path)

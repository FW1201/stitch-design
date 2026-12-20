use crate::{dst::*, model::*, transfer::Transport};
use anyhow::{Context, Result, ensure};
use calamine::{Data, Reader, open_workbook_auto};
use std::{collections::HashSet, path::Path};
pub fn import(path: &Path) -> Result<Vec<Row>> {
    ensure!(std::fs::metadata(path)?.len() < 20_000_000, "表格過大");
    let mut numeric = HashSet::new();
    let data: Vec<Vec<String>> = if path
        .extension()
        .unwrap_or_default()
        .eq_ignore_ascii_case("csv")
    {
        let mut csv = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_path(path)?;
        csv.records()
            .map(|r| r.map(|r| r.iter().map(str::to_owned).collect()))
            .collect::<Result<_, _>>()?
    } else {
        let mut x = open_workbook_auto(path)?;
        let sheet = x.worksheet_range_at(0).context("沒有工作表")??;
        sheet
            .rows()
            .enumerate()
            .map(|(i, row)| {
                row.iter()
                    .enumerate()
                    .map(|(j, v)| {
                        if !matches!(v, Data::String(_) | Data::Empty) {
                            numeric.insert((i, j));
                        }
                        v.to_string()
                    })
                    .collect()
            })
            .collect()
    };
    let keys = data.first().context("空名單")?;
    let col = |names: &[&str]| keys.iter().position(|x| names.contains(&x.trim()));
    let name = col(&["姓名", "名字", "name"]).context("第一列需有「姓名」欄")?;
    let id = col(&["編號", "學號", "id"]);
    let code = col(&["代碼", "code"]);
    ensure!(data.len() <= 10001, "一次最多一萬列");
    Ok(data
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, v)| {
            let get = |j: usize| v.get(j).cloned().unwrap_or_default().trim().to_owned();
            let mut row = Row {
                code: code.map(get).unwrap_or_else(|| format!("A{i:07}")),
                name: get(name),
                id: id.map(get).unwrap_or_default(),
                selected: true,
                ..Default::default()
            };
            if id.is_some_and(|j| numeric.contains(&(i, j)))
                || numeric.contains(&(i, name))
                || code.is_some_and(|j| numeric.contains(&(i, j)))
            {
                row.issue = "儲存格非文字，請確認前導零".into();
                row.hold = true
            }
            row
        })
        .collect())
}
impl Project {
    pub fn compose(&self, row: &Row, font: &[u8]) -> Result<(Vec<u8>, String)> {
        ensure!(!row.hold, "請確認原始資料與前導零");
        ensure!(valid_code(&row.code), "代碼須為 1–8 碼大寫英數");
        ensure!(!row.name.trim().is_empty(), "姓名空白");
        let text = if self.print_id {
            ensure!(!row.id.is_empty(), "編號空白");
            format!("{} {}", row.name, row.id)
        } else {
            row.name.clone()
        };
        let mut extra = lettering(&text, &self.style, font)?;
        extra.color = !self.layers.is_empty();
        let note = extra.note.clone();
        let mut layers = self.layers.clone();
        layers.push(extra);
        let pts = combine(&layers)?;
        let bytes = encode(&pts, &row.code, self.trim)?;
        let s = stats(&read(&bytes)?.points);
        ensure!(s.fits(self.hoop[0], self.hoop[1]), "移框超出範圍");
        let (w, h) = s.size();
        Ok((
            bytes,
            format!("{w:.1} × {h:.1} mm · {} 針 {note}", s.stitches),
        ))
    }
    pub fn batch(
        &mut self,
        font: &[u8],
        strict: bool,
        mut sink: Option<&mut dyn Transport>,
    ) -> Result<(usize, usize)> {
        let mut seen = HashSet::new();
        let mut dup = HashSet::new();
        for r in &self.rows {
            if !seen.insert(r.code.clone()) {
                dup.insert(r.code.clone());
            }
        }
        let mut pending = vec![];
        let mut free = if let Some(d) = sink.as_ref() {
            d.remaining()?
        } else {
            usize::MAX
        };
        let mut errors = 0;
        let mut total = 0;
        for i in 0..self.rows.len() {
            let r = &self.rows[i];
            if r.done || !r.selected {
                continue;
            }
            let result = if dup.contains(&r.code) {
                Err(anyhow::anyhow!("代碼重複"))
            } else {
                self.compose(r, font).and_then(|(b, n)| {
                    if let Some(d) = sink.as_ref()
                        && d.check(&r.code, &b)?
                    {
                        ensure!(free > 0, "資料夾超出試驗版 255 項上限，請分批");
                        free -= 1;
                    }
                    Ok((b, n))
                })
            };
            match result {
                Ok((data, note)) => {
                    total += data.len();
                    ensure!(total < 128_000_000, "請分批輸出");
                    pending.push((i, data));
                    self.rows[i].issue = note
                }
                Err(e) => {
                    errors += 1;
                    self.rows[i].issue = format!("異常 · {e}")
                }
            }
        }
        if strict && errors > 0 && sink.is_some() {
            return Ok((0, errors));
        }
        let mut count = 0;
        for (i, data) in pending {
            let row = &mut self.rows[i];
            if let Some(dest) = sink.as_mut() {
                match dest.deliver(&row.code, &data) {
                    Ok(_) => row.done = true,
                    Err(e) => {
                        row.issue = format!("未送出 · {e}");
                        errors += 1;
                        continue;
                    }
                }
            }
            count += 1;
        }
        Ok((count, errors))
    }
}

pub fn report(rows: &[Row], path: &Path) -> Result<()> {
    let mut w = csv::Writer::from_writer(vec![0xef, 0xbb, 0xbf]);
    w.write_record(["列", "代碼", "姓名", "編號", "狀態", "預檢"])?;
    let safe = |s: &str| {
        if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\n', '\r']) {
            format!("'{s}")
        } else {
            s.to_string()
        }
    };
    for (i, r) in rows.iter().enumerate() {
        w.write_record([
            (i + 2).to_string(),
            safe(&r.code),
            safe(&r.name),
            safe(&r.id),
            if r.done { "已送出" } else { "未送出" }.into(),
            safe(&r.issue),
        ])?;
    }
    crate::transfer::save_new(path, &w.into_inner()?)
}

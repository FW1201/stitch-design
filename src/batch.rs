use crate::{dst::*, model::*, transfer::Transport};
use anyhow::{Context, Result, ensure};
use calamine::{Data, Reader, open_workbook_auto};
use std::{collections::HashSet, path::Path};
pub fn import(path: &Path) -> Result<Vec<Row>> {
    import_sheet(path, 0)
}
pub fn sheets(path: &Path) -> Result<Vec<String>> {
    ensure!(std::fs::metadata(path)?.len() < 20_000_000, "表格過大");
    if path
        .extension()
        .unwrap_or_default()
        .eq_ignore_ascii_case("csv")
    {
        return Ok(vec!["CSV".into()]);
    }
    Ok(open_workbook_auto(path)?.sheet_names())
}
pub fn import_sheet(path: &Path, page: usize) -> Result<Vec<Row>> {
    let mut origin = 0usize;
    let mut formulas = HashSet::new();
    ensure!(std::fs::metadata(path)?.len() < 20_000_000, "表格過大");
    let mut numeric = HashSet::new();
    let data: Vec<Vec<String>> = if path
        .extension()
        .unwrap_or_default()
        .eq_ignore_ascii_case("csv")
    {
        let bytes = std::fs::read(path)?;
        let decoded = match std::str::from_utf8(&bytes) {
            Ok(s) => s.into(),
            Err(_) => encoding_rs::BIG5
                .decode_without_bom_handling_and_without_replacement(&bytes)
                .context("無法解讀 CSV，請改用 UTF-8 或 Big5")?,
        };
        let mut csv = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(decoded.as_bytes());
        csv.records()
            .map(|r| r.map(|r| r.iter().map(str::to_owned).collect()))
            .collect::<Result<_, _>>()?
    } else {
        let mut x = open_workbook_auto(path)?;
        let sheet = x.worksheet_range_at(page).context("沒有工作表")??;
        let (y0, x0) = sheet.start().context("空工作表")?;
        origin = y0 as usize;
        let name = x.sheet_names()[page].clone();
        let formula = x.worksheet_formula(&name)?;
        let (fy, fx) = formula.start().unwrap_or_default();
        for (r, c, t) in formula.used_cells() {
            if !t.is_empty() {
                formulas.insert((
                    (r + fy as usize).saturating_sub(y0 as usize),
                    (c + fx as usize).saturating_sub(x0 as usize),
                ));
            }
        }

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
                line: origin + i + 1,
                code: code.map(get).unwrap_or_else(|| format!("A{i:07}")),
                name: get(name),
                id: id.map(get).unwrap_or_default(),
                selected: true,
                ..Default::default()
            };
            if formulas.contains(&(i, name))
                || id.is_some_and(|j| formulas.contains(&(i, j)))
                || code.is_some_and(|j| formulas.contains(&(i, j)))
            {
                row.issue = "公式欄位，請核對結果或手動填值".into();
                row.hold = true;
            } else if id.is_some_and(|j| numeric.contains(&(i, j)))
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
        let (layers, note) = self.row_layers(row, font)?;
        self.bake_row(row, &layers, note)
    }
    fn row_layers(&self, row: &Row, font: &[u8]) -> Result<(Vec<Layer>, String)> {
        ensure!(!row.hold, "請確認原始資料與前導零");
        ensure!(valid_code(&row.code), "代碼須為 1–8 碼大寫英數");
        ensure!(!row.name.trim().is_empty(), "姓名空白");
        let text = if self.print_id {
            ensure!(!row.id.is_empty(), "編號空白");
            format!("{} {}", row.name, row.id)
        } else {
            row.name.clone()
        };
        let mut extra = lettering(&text, row.layout.as_ref().unwrap_or(&self.style), font)?;
        extra.color = !self.layers.is_empty() && self.profile.batch_change;
        if (extra.color || self.layers.is_empty())
            && let Some(s) = self.batch_spool.clone()
        {
            // Outline lettering already has a generated colour. Replace its
            // first slot so the operator's name thread reaches the work order.
            if let Some(first) = extra.inks.first_mut() {
                *first = s;
            } else {
                extra.inks.push(s);
            }
        }
        let note = extra.note.clone();
        let mut layers = self.layers.clone();
        layers.push(extra);
        Ok((layers, note))
    }
    fn bake_row(&self, row: &Row, layers: &[Layer], note: String) -> Result<(Vec<u8>, String)> {
        self.check_schedule(layers)?;
        let pts = self.planned(layers)?;
        let bytes = encode(&pts, &row.code, self.trim)?;
        let decoded = read(&bytes)?;
        let s = stats(&decoded.points);
        self.profile.check_path(&decoded.points, self.hoop)?;
        let (w, h) = s.size();
        let advisory = crate::edit::warnings(&decoded.points, self.trim, 12);
        let warning = advisory
            .first()
            .map(|a| {
                format!(
                    " · 提示 {} 處，首筆 #{} {}（{:.1}, {:.1} mm）",
                    advisory.len(),
                    a.record,
                    a.reason,
                    a.pos.0 as f32 / 10.,
                    a.pos.1 as f32 / 10.
                )
            })
            .unwrap_or_default();
        Ok((
            bytes,
            format!("{w:.1} × {h:.1} mm · {} 針 {note}{warning}", s.stitches),
        ))
    }
    pub fn batch(
        &mut self,
        font: &[u8],
        strict: bool,
        sink: Option<&mut dyn Transport>,
    ) -> Result<(usize, usize)> {
        self.batch_with(font, strict, sink, |_, _, _| Ok(()))
    }
    pub fn batch_with(
        &mut self,
        font: &[u8],
        strict: bool,
        mut sink: Option<&mut dyn Transport>,
        mut event: impl FnMut(&Project, usize, bool) -> Result<()>,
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
            event(self, i, false)?;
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
            event(self, i, false)?;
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
            if sink.is_some() {
                event(self, i, true)?;
            }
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
            (if r.line > 0 { r.line } else { i + 2 }).to_string(),
            safe(&r.code),
            safe(&r.name),
            safe(&r.id),
            if r.done { "已送出" } else { "未送出" }.into(),
            safe(&r.issue),
        ])?;
    }
    crate::transfer::save_new(path, &w.into_inner()?)
}

impl Project {
    /// Build a private set of proofs without consuming or marking any work order.
    pub fn proofs(
        &self,
        font: &[u8],
        strict: bool,
        tick: impl FnMut(usize) -> Result<()>,
    ) -> Result<(Vec<u8>, usize, usize)> {
        let pack = self.work_order(font, strict, &OrderOptions::default(), tick)?;
        Ok((pack.zip, pack.count, pack.skipped))
    }
    /// A shared rack is calculated only from rows that pass the same checks
    /// as the final proofs. Re-render each row to bound peak memory.
    pub fn work_order(
        &self,
        font: &[u8],
        strict: bool,
        options_in: &OrderOptions,
        mut tick: impl FnMut(usize) -> Result<()>,
    ) -> Result<OrderPack> {
        use crate::matching::{rack_csv, rethread};
        use std::io::{Cursor, Write};
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut index = csv::Writer::from_writer(vec![239, 187, 191]);
        index.write_record(["列", "代碼", "狀態", "針數", "單件分鐘", "備線 m"])?;
        let mut seen = HashSet::new();
        let mut dup = HashSet::new();
        for r in &self.rows {
            if !seen.insert(&r.code) {
                dup.insert(&r.code);
            }
        }
        // The optional proposal fills unassigned needles on the proof only.
        // Production exports continue to enforce the original project rules.
        let mut draft = self.clone();
        if options_in.stock.is_some() {
            draft.profile.require_needles = false;
        }
        let check = |r: &Row| -> Result<_> {
            ensure!(!dup.contains(&r.code), "代碼重複");
            ensure!(!r.code.eq_ignore_ascii_case("INDEX"), "代碼與工單索引同名");
            let (layers, note) = self.row_layers(r, font)?;
            let (bytes, _) = draft.bake_row(r, &layers, note)?;
            let slots = self.schedule(&layers);
            if !options_in.stops.is_empty() {
                ensure!(
                    options_in.stops.windows(2).all(|w| w[0].0 < w[1].0)
                        && options_in
                            .stops
                            .iter()
                            .all(|&(i, k)| (1..slots.len()).contains(&i)
                                && k < crate::sheet::TASKS.len()),
                    "請核對停機位置與動作"
                );
            }
            Ok((bytes, slots))
        };
        let mut wanted = vec![];
        let mut plan = None;
        if let Some(stock) = &options_in.stock {
            for (i, row) in self.rows.iter().enumerate().filter(|(_, r)| r.selected) {
                tick(i + 1)?;
                match check(row) {
                    Ok((_, slots)) => {
                        for s in slots {
                            if !wanted.contains(&s) {
                                wanted.push(s);
                            }
                        }
                    }
                    Err(e) if strict => anyhow::bail!(
                        "第 {} 列 · {e}，未產生工單",
                        if row.line > 0 { row.line } else { i + 2 }
                    ),
                    Err(_) => {}
                }
            }
            ensure!(!wanted.is_empty(), "沒有合格的勾選列");
            let proposed = rethread(&wanted, stock, options_in.rules, options_in.limit)?;
            z.start_file("Setup/Needles.csv", options)?;
            z.write_all(&rack_csv(&proposed.stock)?)?;
            let mut swaps = csv::Writer::from_writer(vec![239, 187, 191]);
            swaps.write_record(["針位", "原線 RGB", "建議 RGB", "動作"])?;
            for s in &proposed.swaps {
                swaps.write_record([
                    s.needle.to_string(),
                    s.old.as_ref().map(|v| v.hex()).unwrap_or_default(),
                    s.new.hex(),
                    if s.old.is_some() {
                        "替換".into()
                    } else {
                        "裝線".into()
                    },
                ])?;
            }
            z.start_file("Setup/Changes.csv", options)?;
            z.write_all(&swaps.into_inner()?)?;
            plan = Some(proposed);
        }
        let (mut n, mut bad, mut size) = (0, 0, 0usize);
        for (i, r) in self.rows.iter().enumerate().filter(|(_, r)| r.selected) {
            tick(i + 1)?;
            let result = (|| -> Result<_> {
                let (bytes, mut slots) = check(r)?;
                let v = read(&bytes)?.points;
                if let Some(rack) = &plan {
                    for s in &mut slots {
                        let k = wanted
                            .iter()
                            .position(|v| v == s)
                            .context("配線資料已變更")?;
                        *s = rack.threads[k].clone();
                    }
                }
                let mut profile = self.profile.clone();
                profile.title = format!("{} · {} {}", profile.title, r.name, r.id);
                let html = crate::sheet::card(&v, &slots, &r.code, &profile, self.trim, self.hoop)?;
                let info = crate::sheet::inspect(&v, self.trim, &profile);
                Ok((
                    html,
                    crate::sheet::thread_csv(&slots, &info)?,
                    stats(&v).stitches,
                    if options_in.stops.is_empty() {
                        None
                    } else {
                        Some(crate::sheet::steps(
                            &v,
                            &slots,
                            &r.code,
                            self.trim,
                            &profile,
                            &options_in.stops,
                        )?)
                    },
                    info,
                ))
            })();
            let line = if r.line > 0 { r.line } else { i + 2 };
            match result {
                Ok((html, csv, st, steps, info)) => {
                    if let Some(sheet) = steps {
                        size += sheet.len();
                        ensure!(size <= 192_000_000, "步驟表過多，請分批");
                        z.start_file(format!("{}-steps.html", r.code), options)?;
                        z.write_all(&sheet)?;
                    }
                    size += html.len() + csv.len();
                    ensure!(size <= 192_000_000, "樣張過多，請分批");
                    for (suffix, content) in [("html", html), ("csv", csv)] {
                        z.start_file(format!("{}.{}", r.code, suffix), options)?;
                        z.write_all(&content)?;
                    }
                    index.write_record([
                        line.to_string(),
                        r.code.clone(),
                        "通過".into(),
                        st.to_string(),
                        format!("{:.2}", info.seconds / 60.),
                        format!("{:.3}", info.supply / 1000.),
                    ])?;
                    n += 1;
                }
                Err(e) => {
                    bad += 1;
                    if strict {
                        anyhow::bail!("第 {line} 列 · {e}，未產生樣張包")
                    }
                    index.write_record([
                        line.to_string(),
                        String::new(),
                        format!("略過 · {e}"),
                        String::new(),
                        String::new(),
                        String::new(),
                    ])?;
                }
            }
        }
        ensure!(n > 0, "沒有勾選可產生樣張的合格列");
        z.start_file("Index.csv", options)?;
        z.write_all(&index.into_inner()?)?;
        Ok(OrderPack {
            zip: z.finish()?.into_inner(),
            count: n,
            skipped: bad,
            plan,
        })
    }
}

#[derive(Clone, Default)]
pub struct OrderOptions {
    pub stock: Option<Vec<crate::production::Spool>>,
    pub rules: crate::matching::RackRules,
    pub limit: f64,
    pub stops: Vec<(usize, usize)>,
}
pub struct OrderPack {
    pub zip: Vec<u8>,
    pub count: usize,
    pub skipped: usize,
    pub plan: Option<crate::matching::Rethread>,
}

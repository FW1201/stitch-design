use crate::{
    dst::*,
    matching::{Rethread, rack_requirements, rethread},
    model::*,
    production::Spool,
    transfer::Transport,
};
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
    let rgb = col(&["姓名線色", "name_rgb"]);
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
                name_rgb: rgb.map(get).unwrap_or_default(),
                id: id.map(get).unwrap_or_default(),
                selected: true,
                ..Default::default()
            };
            if formulas.contains(&(i, name))
                || rgb.is_some_and(|j| formulas.contains(&(i, j)))
                || id.is_some_and(|j| formulas.contains(&(i, j)))
                || code.is_some_and(|j| formulas.contains(&(i, j)))
            {
                row.issue = "公式欄位，請核對結果或手動填值".into();
                row.hold = true;
            } else if rgb.is_some_and(|j| numeric.contains(&(i, j)))
                || id.is_some_and(|j| numeric.contains(&(i, j)))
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
    pub fn name_thread(&self, row: &Row) -> Result<Option<Spool>> {
        let raw = row.name_rgb.trim();
        if raw.is_empty() {
            return Ok(self.batch_spool.clone());
        }
        ensure!(
            self.layers.is_empty() || self.profile.batch_change,
            "指定姓名線色時，請先開啟「姓名前換色」"
        );
        let hex = raw.strip_prefix('#').unwrap_or(raw);
        ensure!(
            hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "姓名線色請填六碼 RGB，例如 #106659"
        );
        let [_, r, g, b] = u32::from_str_radix(hex, 16)?.to_be_bytes();
        let mut spool = self.batch_spool.clone().unwrap_or_else(|| Spool::new(0));
        spool.rgb = [r, g, b];
        spool.name = "姓名自訂色".into();
        spool.brand.clear();
        spool.code = hex.to_ascii_uppercase();
        Ok(Some(spool))
    }
    pub fn compose(&self, row: &Row, font: &[u8]) -> Result<(Vec<u8>, String)> {
        let (layers, note) = self.row_layers(row, font)?;
        self.bake_row(row, &layers, note)
    }
    /// Materialize the *editable* layers used by a single work order. Do not
    /// copy the rest of the roster or its progress into the individual file.
    pub fn individual_design(&self, row: &Row, font: &[u8]) -> Result<Project> {
        let (layers, _) = self.row_layers(row, font)?;
        let mut design = Project {
            profile: self.profile.clone(),
            style: row.layout.as_ref().unwrap_or(&self.style).clone(),
            threads: self.threads.clone(),
            layers,
            external_font: self.external_font,
            custom: self.custom,
            hoop: self.hoop,
            trim: self.trim,
            ..Default::default()
        };
        design.sync_colors();
        Ok(design)
    }
    /// The thread of every section when this row is sewn.
    pub fn row_threads(&self, row: &Row, font: &[u8]) -> Result<Vec<Spool>> {
        Ok(self.schedule(&self.row_layers(row, font)?.0))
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
        let name_thread = self.name_thread(row)?;
        if (extra.color || self.layers.is_empty())
            && let Some(s) = name_thread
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
    crate::transfer::save_new(path, &report_data(rows)?)
}
pub fn report_data(rows: &[Row]) -> Result<Vec<u8>> {
    let mut w = csv::Writer::from_writer(vec![0xef, 0xbb, 0xbf]);
    let has_colors = rows.iter().any(|r| !r.name_rgb.is_empty());
    let mut headers = vec!["列", "代碼", "姓名", "編號", "狀態", "檢查"];
    if has_colors {
        headers.push("姓名線色");
    }
    w.write_record(headers)?;
    let safe = |s: &str| {
        if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\n', '\r']) {
            format!("'{s}")
        } else {
            s.to_string()
        }
    };
    for (i, r) in rows.iter().enumerate() {
        let mut record = vec![
            (if r.line > 0 { r.line } else { i + 2 }).to_string(),
            safe(&r.code),
            safe(&r.name),
            safe(&r.id),
            if r.done { "已送出" } else { "未送出" }.into(),
            safe(&r.issue),
        ];
        if has_colors {
            record.push(safe(&r.name_rgb));
        }
        w.write_record(record)?;
    }
    Ok(w.into_inner()?)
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
        use crate::matching::rack_csv;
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
        let mut rounds = Vec::new();
        let mut original_cost = None;
        let mut arrangement = "名單順序";
        let mut assigned = vec![None; self.rows.len()];
        let mut rejected = std::collections::HashMap::new();
        let mut sequence = Vec::new();
        if let Some(stock) = &options_in.stock {
            let mut jobs = Vec::new();
            for (i, row) in self.rows.iter().enumerate().filter(|(_, r)| r.selected) {
                tick(i + 1)?;
                let result = check(row).and_then(|(_, slots)| {
                    let mut unique = Vec::new();
                    for t in slots {
                        if !unique.contains(&t) {
                            unique.push(t);
                        }
                    }
                    rack_requirements(&unique, options_in.rules)?;
                    Ok(unique)
                });
                match result {
                    Ok(slots) => jobs.push((i, slots)),
                    Err(e) if strict => anyhow::bail!(
                        "第 {} 列 · {e}，未產生工單",
                        if row.line > 0 { row.line } else { i + 2 }
                    ),
                    Err(e) => {
                        rejected.insert(i, e.to_string());
                    }
                }
            }
            if jobs.is_empty()
                && let Some((&i, e)) = rejected.iter().min_by_key(|(i, _)| *i)
            {
                let line = self.rows[i].line;
                anyhow::bail!(
                    "沒有合格的勾選列 · 第 {} 列 · {e}",
                    if line > 0 { line } else { i + 2 }
                );
            }
            ensure!(!jobs.is_empty(), "沒有合格的勾選列");
            let original = plan_rounds(&jobs, stock, options_in, &mut tick)?;
            let cost = |v: &[Round]| (v.iter().map(|r| r.rack.swaps.len()).sum::<usize>(), v.len());
            let baseline = cost(&original);
            rounds = original;
            if rounds.len() > 1 {
                original_cost = Some(baseline);
                if !options_in.keep_order {
                    // Stable ties preserve the input order within each colour.
                    jobs.sort_by_key(|(_, v)| v.last().map(|s| (s.rgb, s.needle)));
                    let grouped = plan_rounds(&jobs, stock, options_in, &mut tick)?;
                    if cost(&grouped) < baseline {
                        rounds = grouped;
                        arrangement = "同色集中";
                    }
                    // Rank using exact matches only. Recompute the actual cost with
                    // the full colour tolerance and pin constraints before choosing.
                    let missing = |(_, slots): &(usize, Vec<Spool>)| {
                        slots
                            .iter()
                            .filter(|s| {
                                !stock
                                    .iter()
                                    .any(|t| s.rgb == t.rgb && options_in.rules.compatible(s, t))
                            })
                            .count()
                    };
                    if !jobs.is_sorted_by_key(missing) {
                        jobs.sort_by_cached_key(missing);
                        let loaded = plan_rounds(&jobs, stock, options_in, &mut tick)?;
                        if cost(&loaded) < cost(&rounds) {
                            rounds = loaded;
                            arrangement = "已裝線優先";
                        }
                    }
                }
            }
            let mut schedule = csv::Writer::from_writer(vec![239, 187, 191]);
            schedule.write_record(["批次", "列", "代碼", "本批裝換支數", "針位表"])?;
            for (k, round) in rounds.iter().enumerate() {
                let proposed = &round.rack;
                let folder = if rounds.len() == 1 {
                    "Setup".to_owned()
                } else {
                    format!("Setup/{:03}", k + 1)
                };
                for &i in &round.rows {
                    let row = &self.rows[i];
                    let line = if row.line > 0 { row.line } else { i + 2 };
                    assigned[i] = Some(k);
                    sequence.push(i);
                    schedule.write_record([
                        (k + 1).to_string(),
                        line.to_string(),
                        row.code.clone(),
                        proposed.swaps.len().to_string(),
                        format!("{folder}/Needles.csv"),
                    ])?;
                }
                z.start_file(format!("{folder}/Needles.csv"), options)?;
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
                z.start_file(format!("{folder}/Changes.csv"), options)?;
                z.write_all(&swaps.into_inner()?)?;
            }
            if rounds.len() > 1 {
                z.start_file("Setup/Batches.csv", options)?;
                z.write_all(&schedule.into_inner()?)?;
            }
        }
        let mut previews = vec![];
        let mut skipped_rows = vec![];
        for (i, r) in self.rows.iter().enumerate() {
            if r.selected && assigned[i].is_none() {
                sequence.push(i);
            }
        }
        let (mut n, mut bad, mut size) = (0, 0, 0usize);
        for i in sequence {
            let r = &self.rows[i];
            tick(i + 1)?;
            let result = (|| -> Result<_> {
                if let Some(reason) = rejected.get(&i) {
                    anyhow::bail!("{reason}");
                }
                let (bytes, mut slots) = check(r)?;
                let v = read(&bytes)?.points;
                if let Some(k) = assigned[i] {
                    let Round { wanted, rack, .. } = &rounds[k];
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
                ensure!(
                    info.sections.len() == slots.len(),
                    "配線與色段數不符，請重新檢查"
                );
                let mut cumulative = 0;
                let mut first = 0;
                let mut stops = vec![];
                for &(after, task) in &options_in.stops {
                    cumulative += info.sections[first..after]
                        .iter()
                        .map(|q| q.stitches)
                        .sum::<usize>();
                    stops.push(StopPreview {
                        after,
                        task,
                        cumulative,
                        needle: slots[after].needle,
                        rgb: slots[after].hex(),
                    });
                    first = after;
                }
                Ok((
                    stops,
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
                Ok((stops, html, csv, st, steps, info)) => {
                    previews.push(OrderPreview {
                        code: r.code.clone(),
                        line,
                        round: assigned[i].map(|k| k + 1),
                        stitches: st,
                        stops,
                    });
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
                    skipped_rows.push(format!("第 {line} 列 · {e}"));
                    if strict || assigned[i].is_some() {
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
        if n == 0
            && let Some(msg) = skipped_rows.first()
        {
            anyhow::bail!("沒有合格的勾選列 · {msg}");
        }
        ensure!(n > 0, "沒有勾選可產生樣張的合格列");
        if !options_in.stops.is_empty() {
            let mut sheet = csv::Writer::from_writer(vec![239, 187, 191]);
            sheet.write_record([
                "批次",
                "列",
                "代碼",
                "第幾色段後",
                "面板動作",
                "單件累計針數",
                "下一針位",
                "下一線色 RGB",
            ])?;
            for job in &previews {
                for stop in &job.stops {
                    sheet.write_record([
                        job.round.map(|r| r.to_string()).unwrap_or_default(),
                        job.line.to_string(),
                        job.code.clone(),
                        stop.after.to_string(),
                        crate::sheet::TASKS[stop.task].0.to_owned(),
                        stop.cumulative.to_string(),
                        if stop.needle == 0 {
                            "未指定".to_owned()
                        } else {
                            stop.needle.to_string()
                        },
                        stop.rgb.clone(),
                    ])?;
                }
            }
            let bytes = sheet.into_inner()?;
            ensure!(size + bytes.len() <= 192_000_000, "停機表過大，請分批");
            z.start_file("StopSchedule.csv", options)?;
            z.write_all(&bytes)?;
        }
        z.start_file("Index.csv", options)?;
        z.write_all(&index.into_inner()?)?;
        Ok(OrderPack {
            zip: z.finish()?.into_inner(),
            count: n,
            skipped: bad,
            plan: if rounds.len() == 1 {
                Some(rounds.remove(0).rack)
            } else {
                None
            },
            rounds,
            original_cost,
            arrangement,
            previews,
            skipped_rows,
        })
    }
}

#[derive(Clone, Default)]
pub struct OrderOptions {
    pub keep_order: bool,
    pub split: bool,
    pub stock: Option<Vec<crate::production::Spool>>,
    pub rules: crate::matching::RackRules,
    pub limit: f64,
    pub stops: Vec<(usize, usize)>,
}
pub struct OrderPack {
    pub arrangement: &'static str,
    pub rounds: Vec<Round>,
    pub original_cost: Option<(usize, usize)>,
    pub previews: Vec<OrderPreview>,
    pub skipped_rows: Vec<String>,
    pub zip: Vec<u8>,
    pub count: usize,
    pub skipped: usize,
    pub plan: Option<crate::matching::Rethread>,
}

pub struct StopPreview {
    pub after: usize,
    pub task: usize,
    pub cumulative: usize,
    pub needle: u8,
    pub rgb: String,
}
pub struct OrderPreview {
    pub line: usize,
    pub code: String,
    pub round: Option<usize>,
    pub stitches: usize,
    pub stops: Vec<StopPreview>,
}
pub struct Round {
    pub rows: Vec<usize>,
    pub rack: Rethread,
    wanted: Vec<Spool>,
}

/// Pack contiguous jobs until the next job would violate capacity or a pin.
/// Each subsequent round starts with all threads left on the previous rack.
fn plan_rounds(
    jobs: &[(usize, Vec<Spool>)],
    stock: &[Spool],
    opts: &OrderOptions,
    tick: &mut impl FnMut(usize) -> Result<()>,
) -> Result<Vec<Round>> {
    let mut rounds: Vec<Round> = Vec::new();
    let mut start = 0;
    while start < jobs.len() {
        tick(jobs[start].0 + 1)?;
        let mut wanted = Vec::new();
        let mut rows = vec![];
        for (i, slots) in &jobs[start..] {
            let keep = wanted.len();
            for s in slots {
                if !wanted.contains(s) {
                    wanted.push(s.clone());
                }
            }
            if let Err(e) = rack_requirements(&wanted, opts.rules) {
                if rows.is_empty() || !opts.split {
                    return Err(e.context("共用針位不足或衝突，請開啟自動分批或調整配線"));
                }
                wanted.truncate(keep);
                break;
            }
            rows.push(*i);
        }
        let loaded = rounds.last().map_or(stock, |r| r.rack.stock.as_slice());
        let rack = rethread(&wanted, loaded, opts.rules, opts.limit)?;
        start += rows.len();
        rounds.push(Round { rows, rack, wanted });
    }
    Ok(rounds)
}

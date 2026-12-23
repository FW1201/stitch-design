use super::*;
use stitch_design::{artwork, zones};
impl Studio {
    pub(super) fn exclusion_ui(&mut self, ui: &mut Ui) {
        let all = &mut self.p.profile.zones;
        let head = format!("夾具禁區 · {} 區", all.len());
        fold(ui, "exclude", &head, "", !all.is_empty(), |ui| {
            note(ui, "座標以機台原點為準，X 向右、Y 向上。");
            let mut remove = None;
            for (i, z) in all.iter().enumerate() {
                row(ui, &format!("區 {}　{} 點", i + 1, z.len()), |ui| {
                    if ui.button("移除").clicked() {
                        remove = Some(i)
                    }
                    if ui.button("複用").clicked() {
                        self.bench.polygon = z
                            .iter()
                            .map(|v| format!("{:.1},{:.1}", v[0] as f64 / 10., v[1] as f64 / 10.))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                });
            }
            if let Some(i) = remove {
                all.remove(i);
            }
            pad(ui, |ui| {
                small(ui, "每行填 X,Y（mm）。至少三點，請預留夾具間隙。");
                let tip = "30,10\n45,10\n45,20\n30,20";
                area(ui, &mut self.bench.polygon, tip, 4, 15., 2048);
                ui.horizontal(|ui| {
                    if ui.button("加入禁區").clicked() {
                        match zones::parse_polygon(&self.bench.polygon) {
                            Ok(z) if all.len() < 16 && !all.contains(&z) => {
                                all.push(z);
                                self.bench.polygon.clear();
                                self.status = Status::done("已加入禁區，請核對輸出方向與移框")
                            }
                            Ok(_) => self.status = Status::hint("禁區重複或超過 16 區"),
                            Err(e) => self.status = Status::fail(e.to_string()),
                        }
                    }
                    if ui.button("清空輸入").clicked() {
                        self.bench.polygon.clear()
                    }
                });
            });
            if !self.bench.polygon.trim().is_empty() {
                alert(ui, "草稿尚未加入，請先加入或清空。");
            }
        });
    }
    pub(super) fn recovery_ui(&mut self, ui: &mut Ui) {
        fold(ui, "recovery", "舊檔與字庫轉入", "", false, |ui| {
            acts(ui, |ui| {
                if tool(ui, "find", "舊檔與 DST 圖形核對")
                    .on_hover_text(
                        "先選舊檔，再選 1–60 份 DST。可用舊檔縮圖或另選 PNG／JPEG 比對。",
                    )
                    .clicked()
                    && let Some(old) = FileDialog::new()
                        .set_title("選取一份 PFD 或 PXP")
                        .add_filter("舊檔", &["pfd", "pxp"])
                        .pick_file()
                    && let Some(files) = FileDialog::new()
                        .set_title("選取待比對的 DST")
                        .add_filter("DST", &["dst"])
                        .pick_files()
                {
                    self.bench.comparison = Some(picker::Picker::start(old, files));
                }
            });
            fold(ui, "thumb", "PFD 縮圖與備用描圖", "", false, |ui| {
                note(
                    ui,
                    "AS98 灰階縮圖僅 48 × 48。請核對上下方向，描圖會重新產生針跡。",
                );
                switch(ui, &mut self.bench.flip_thumbnail, "上下翻轉縮圖");
                if acts(ui, |ui| ui.button("查看縮圖與描圖預覽").clicked())
                    && let Some(path) = FileDialog::new().add_filter("PFD", &["pfd"]).pick_file()
                {
                    let load = (|| -> Result<Layer> {
                        anyhow::ensure!(
                            std::fs::metadata(&path)?.len() <= 25_000_000,
                            "檔案超過 25 MB"
                        );
                        let mut l = Layer::new("PFD 低解析縮圖重描", vec![]);
                        l.raster = Some(stitch_design::migration::thumbnail(
                            &std::fs::read(&path)?,
                            self.bench.flip_thumbnail,
                        )?);
                        Ok(l)
                    })();
                    match load {
                        Ok(l) => self.show_source(path, l),
                        Err(e) => self.status = Status::fail(e.to_string()),
                    }
                }
            });
            self.pair_files(ui);
            self.make_fonts(ui);
        });
    }
    fn pair_files(&mut self, ui: &mut Ui) {
        note(ui, "另選已匯出的 DST。配對後請核對作品。");
        acts(ui, |ui| {
            if ui.button("配對舊檔與 DST").clicked()
                && let Some(old) = FileDialog::new()
                    .add_filter("原始設計", &["pxp", "pfd"])
                    .pick_file()
                && let Some(dst) = FileDialog::new()
                    .set_title("請核對同一作品的 DST")
                    .add_filter("匯出的針跡", &["dst"])
                    .pick_file()
            {
                self.add(artwork::handoff(&old, &dst));
            }
            if ui.button("多檔配對與核對表 ZIP").clicked()
                && let Some(files) = FileDialog::new()
                    .set_title("同時選取舊檔和已另存的同名 DST")
                    .add_filter("舊檔與針跡", &["pxp", "pfd", "dst"])
                    .pick_files()
            {
                self.local_file("Review.zip", stitch_design::migration::archive(&files));
            }
        });
        fold(ui, "pairs", "不同檔名批次配對", "", false, |ui| {
            note(
                ui,
                "以 UTF-8 CSV 指定檔名，再一併選取原檔與 DST。未列入的檔案不會自動配對。",
            );
            acts(ui, |ui| {
                if ui.button("另存配對表範例").clicked() {
                    let sample = "\u{feff}原始檔,DST\r\n作品.PFD,A01.DST\r\n花樣.PXP,B02.DST\r\n";
                    self.local_file("Pairs.csv", Ok(sample.as_bytes().to_vec()));
                }
                if ui.button("依配對表建立專案 ZIP").clicked()
                    && let Some(table) =
                        FileDialog::new().add_filter("配對表", &["csv"]).pick_file()
                    && let Some(files) = FileDialog::new()
                        .set_title("同時選取原檔與 DST")
                        .add_filter("舊檔與針跡", &["pxp", "pfd", "dst"])
                        .pick_files()
                {
                    let data = stitch_design::migration::paired(&files, Some(&table));
                    self.local_file("Paired.zip", data);
                }
            });
        });
        note(ui, "解壓後先看 Review.csv，逐件核對圖案。");
    }
    fn make_fonts(&mut self, ui: &mut Ui) {
        acts(ui, |ui| {
            if let Some(l) = self.p.layers.get(self.chosen)
                && tool(ui, "text", "整張字樣轉字庫")
                    .on_hover_text("將目前物件按換色或剪線分字")
                    .clicked()
            {
                self.bench.review = Some(assist::Review::sampler(l));
            }
            if tool(ui, "layers", "合併兩份開放字庫")
                .on_hover_text("先選主字庫，再選補充字庫。重複字可逐字預覽，另存新檔。")
                .clicked()
                && let Some(first) = FileDialog::new()
                    .set_title("選擇主字庫")
                    .add_filter("開放字庫", &["stitchfont"])
                    .pick_file()
                && let Some(second) = FileDialog::new()
                    .set_title("選擇補充字庫")
                    .add_filter("開放字庫", &["stitchfont"])
                    .pick_file()
            {
                match stitch_design::glyph::FontMerge::open(&first, &second) {
                    Ok(m) => self.bench.merge = Some((m, 0)),
                    Err(e) => self.status = Status::fail(format!("字庫無法合併 · {e:#}")),
                }
            }
        });
        note(
            ui,
            "多選已授權的單字單色 DST。\n如「山.DST」或「U+5C71.DST」。\n轉入後從文字頁載入。",
        );
        acts(ui, |ui| {
            if ui.button("多個 DST 轉字庫").clicked()
                && let Some(files) = FileDialog::new().add_filter("單字", &["dst"]).pick_files()
            {
                self.local_file("Alphabet.stitchfont", artwork::alphabet(&files))
            }
        });
        note(ui, "其他檔名可用配字表設定基線與字寬。");
        acts(ui, |ui| {
            if ui.button("另存配字表範例").clicked() {
                let sample = "\u{feff}檔名,字元,基線mm,字寬%\r\nA01.DST,山,0,100\r\nA02.DST,U+6D77,0.5,90\r\n";
                self.local_file("Glyphs.csv", Ok(sample.as_bytes().to_vec()));
            }
            if ui.button("配字表與 DST 轉字庫").clicked()
                && let Some(csv) = FileDialog::new()
                    .set_title("選取 UTF-8 配字表")
                    .add_filter("配字表", &["csv"])
                    .pick_file()
                && let Some(files) = FileDialog::new()
                    .set_title("選取表內全部 DST")
                    .add_filter("單字", &["dst"])
                    .pick_files()
            {
                let data = stitch_design::migration::from_table(&csv, &files);
                self.local_file("Mapped.stitchfont", data)
            }
        });
    }
    pub(super) fn photo_tools(&mut self, ui: &mut Ui) {
        let e = &mut self.bench.image_mode;
        ui.horizontal_wrapped(|ui| {
            for (j, title) in ["色塊", "邊線", "鉛筆", "墨線", "相片明暗繡"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut e.mode, j, *title);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("寬度");
            val(ui, &mut self.width, 5., 400., 1., " mm");
            if e.mode == 0 {
                ui.checkbox(&mut self.bench.auto, "自動分色");
                if !self.bench.auto {
                    val(ui, &mut self.colors, 2, 10, 1., " 色");
                }
                ui.checkbox(&mut self.white, "去白");
                ui.checkbox(&mut self.bench.detect, "細線走針");
                ui.checkbox(&mut self.bench.stack, "保留色塊重疊");
                if self.bench.detect {
                    val(ui, &mut self.bench.thin, 0.1, 8., 0.1, " mm");
                }
                if !self.desk.chart.is_empty() {
                    ui.checkbox(&mut self.bench.match_chart, "對應常用線庫");
                }
            }
            if e.mode == 4 {
                ui.label("行距");
                val(ui, &mut e.spacing, 0.8, 4., 0.1, " mm");
                ui.label("方向");
                val(ui, &mut e.angle, 0., 180., 1., "°");
                ui.label("對比");
                val(ui, &mut e.contrast, -100., 100., 1., " %");
                ui.checkbox(&mut e.dark, "深色布");
                ui.checkbox(&mut self.white, "去背");
            } else {
                ui.label("細節");
                val(ui, &mut self.bench.detail, 0., 100., 1., " %");
                ui.label("去雜點");
                val(ui, &mut self.ctl.speckle, 0., 5., 0.1, " mm");
                if e.mode != 0 {
                    ui.label("閾值");
                    val(ui, &mut e.threshold, 1, 254, 1., "");
                }
            }
        });
        ui.collapsing("裁切與調色", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, v) in ["左", "上", "右", "下"].iter().zip(e.trim.iter_mut()) {
                    ui.label(*label);
                    val(ui, v, 0, 95, 1., " %");
                }
                ui.label("亮度");
                val(ui, &mut e.bright, -100., 100., 1., " %");
                ui.label("飽和");
                val(ui, &mut e.saturation, -100., 100., 1., " %");
                if ui.button("重設裁切與調色").clicked() {
                    e.trim = [0; 4];
                    e.bright = 0.;
                    e.saturation = 0.;
                }
            });
        });
    }
    pub(super) fn image_options(&self) -> zigzag_core::trace::TraceOptions {
        zigzag_core::trace::TraceOptions {
            width_mm: self.width,
            colors: if self.bench.auto { 0 } else { self.colors },
            remove_background: self.white,
            speckle_mm: self.ctl.speckle,
            detail: self.bench.detail,
            lines: self.bench.detect,
            line_width_mm: self.bench.thin,
            stacked: self.bench.stack,
            threads: if self.bench.match_chart && self.bench.image_mode.mode == 0 {
                self.desk.chart.iter().map(|s| s.rgb).collect()
            } else {
                vec![]
            },
            ..Default::default()
        }
    }
    pub(super) fn show_source(&mut self, path: PathBuf, l: Layer) {
        self.bench.image_mode = Default::default();
        self.bench.preview_error.clear();
        self.bench.preview_options = None;
        self.bench.thumbnail = None;
        self.bench.tracing = None;
        self.ctl.trace = Some((path, l));
    }
}
impl Studio {
    pub(super) fn repair_panel(&mut self, ui: &mut Ui) {
        use stitch_design::repair::*;
        let id = self.chosen;
        card(ui, |ui| self.repair_all(ui));
        let runs = self.p.layers[id].runs_for_edit();
        if runs.is_empty() {
            card(ui, |ui| note(ui, "找不到相連的兩針。請改用逐針剪輯。"));
            return;
        }
        self.bench.run = self.bench.run.clamp(1, runs.len());
        let edit = group(ui, "重建落針段", |ui| self.choose_run(ui, &runs));
        let l = &self.p.layers[id];
        let [a, b] = self.bench.bounds;
        let range = a - 1..b;
        let pts = &l.points[range.clone()];
        if let Some(replace) = edit {
            let mut line = Line {
                knots: pts.iter().map(|p| [p.x + l.x, p.y + l.y]).collect(),
                ..Default::default()
            };
            line.knots.dedup();
            if line.build().is_err() {
                self.status = Status::hint("走線過短或超過畫布範圍");
                return;
            }
            self.desk.line = line;
            self.desk.pick = 0;
            self.desk.edit_line = None;
            self.desk.patch = replace.then(|| (id, range, l.clone()));
            self.desk.drawing = true;
            self.tab = 4;
            self.nav.connections = false;
            self.status = if replace {
                "套用時只替換原段，請保留兩端針點"
            } else {
                "副本與原物件都會繡出，請留意疊繡"
            }
            .into();
            return;
        }
        if pts.len() > 10000 {
            return;
        }
        let Ok(step) = rails(pts) else {
            card(ui, |ui| {
                note(
                    ui,
                    "只對規則交替包針開放密度與輪廓工具。可縮短範圍排除鎖針。",
                )
            });
            return;
        };
        let next = respace(pts, self.bench.spacing);
        let head = format!("包針同側平均 {step:.2} mm");
        let save = group(ui, &head, |ui| {
            num(ui, "目標", &mut self.bench.spacing, 0.2, 5., 0.05, " mm");
            match &next {
                Ok(next) => pad(ui, |ui| {
                    small(ui, format!("預覽 {} 針 · 兩端固定", next.len()));
                    sketch(ui, next, CYAN);
                }),
                Err(e) => alert(ui, e.to_string()),
            }
            acts(ui, |ui| {
                ui.button("另存推估輪廓 SVG")
                    .on_hover_text("可重新匯入編輯節點，請核對邊界")
                    .clicked()
            })
        });
        let apply = dock(ui, |ui| {
            let why = next.as_ref().err().map(|e| e.to_string());
            ui.add_enabled_ui(why.is_none(), |ui| {
                primary_or(ui, "替換此段包針", why.as_deref().unwrap_or_default())
            })
            .inner
        });
        if save {
            let svg = outline(pts);
            self.local_file("Outline.svg", svg);
        } else if apply && let Ok(next) = next {
            match l
                .patch(range, &next)
                .and_then(|v| self.p.checked_patch(id, v))
            {
                Ok(project) => {
                    self.checkpoint();
                    self.p = project;
                    self.bench.range_key = None;
                    self.status = Status::done("已替換包針，請逐針確認")
                }
                Err(e) => self.status = Status::fail(e.to_string()),
            }
        }
    }
    /// Repairs that look through the whole object.
    fn repair_all(&mut self, ui: &mut Ui) {
        let id = self.chosen;
        let l = &self.p.layers[id];
        acts(ui, |ui| {
            if l.modified && l.original.is_some() && ui.button("預覽還原原始 DST").clicked() {
                self.bench.review = Some(assist::Review::change(
                    "還原原始針跡",
                    l.restore_dst().and_then(|v| self.p.checked_patch(id, v)),
                ));
            }
            if tool(ui, "layers", "多段包針一起重排").clicked() {
                self.bench.review = Some(assist::Review::columns(l));
            }
            if tool(ui, "layers", "多段填繡一起重排")
                .on_hover_text("自動找出混合走線內的規則往返區段，逐段核對後套用")
                .clicked()
            {
                self.bench.review = Some(assist::Review::fills(l));
            }
        });
    }
    /// Chooses a range of stitches. Returns true to edit it, false to copy it as a line.
    fn choose_run(&mut self, ui: &mut Ui, runs: &[std::ops::Range<usize>]) -> Option<bool> {
        use stitch_design::repair::*;
        let id = self.chosen;
        let l = &self.p.layers[id];
        row(ui, "連續段", |ui| {
            small(ui, format!("／ {} 段", runs.len()));
            entry(ui, &mut self.bench.run, 1, runs.len(), 0.2, "");
        });
        acts(ui, |ui| {
            let prev = ui.button("上一段包針").clicked();
            let next = ui
                .button("找下一段包針")
                .on_hover_text("搜尋整個物件，僅選取候選範圍。")
                .clicked();
            if prev || next {
                let items = candidates(&l.points);
                let location = if prev {
                    items
                        .iter()
                        .rposition(|v| v.start + 1 < self.bench.bounds[0])
                        .unwrap_or(items.len().saturating_sub(1))
                } else {
                    let from = if items
                        .iter()
                        .any(|v| [v.start + 1, v.end] == self.bench.bounds)
                    {
                        self.bench.bounds[0]
                    } else {
                        0
                    };
                    items.iter().position(|v| v.start + 1 > from).unwrap_or(0)
                };
                if let Some(v) = items.get(location) {
                    let n = runs.partition_point(|a| a.end <= v.start);
                    let r = &runs[n];
                    self.bench.run = n + 1;
                    self.bench.range_key = Some((id, r.start, r.end));
                    self.bench.bounds = [v.start + 1, v.end];
                    self.status = format!(
                        "候選包針 {} / {} · 選取 {} 針，尚未替換。請確認兩側邊線。",
                        location + 1,
                        items.len(),
                        v.len()
                    )
                    .into();
                    self.progress = 1.;
                    self.play = false;
                } else {
                    self.status =
                        Status::hint("找不到連續 8 針的規則包針，可指定範圍後使用原段編輯。");
                }
            }
        });
        let r = &runs[self.bench.run - 1];
        let key = (id, r.start, r.end);
        if self.bench.range_key != Some(key) {
            self.bench.range_key = Some(key);
            self.bench.bounds = [r.start + 1, r.end];
        }
        let [a, b] = &mut self.bench.bounds;
        pad(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.;
                ui.label("指令");
                let v = DragValue::new(&mut *a).range(r.start + 1..=r.end - 1);
                field(ui, v.speed(0.2), 60.);
                ui.label("至");
                *b = (*b).max(*a + 1);
                let v = DragValue::new(&mut *b).range(*a + 1..=r.end);
                field(ui, v.speed(0.2), 60.);
                if ui.button("整段").clicked() {
                    *a = r.start + 1;
                    *b = r.end
                }
            });
        });
        let pts = &l.points[*a - 1..*b];
        let mut edit = None;
        pad(ui, |ui| {
            small(ui, format!("原段 {} 針　藍色起針，橘色收針", pts.len()));
            if pts.len() > 10000 {
                caution(ui, "請縮短至一萬針內");
                return;
            }
            sketch(ui, pts, tone(true).sub);
            ui.horizontal_wrapped(|ui| {
                if ui.button("原段編輯").clicked() {
                    edit = Some(true)
                }
                if ui.button("建立走線副本").clicked() {
                    edit = Some(false)
                }
            });
        });
        fold(ui, "refill", "重建往返填繡", "", false, |ui| {
            self.refill(ui)
        });
        edit
    }
    fn refill(&mut self, ui: &mut Ui) {
        let id = self.chosen;
        let l = &self.p.layers[id];
        let [a, b] = self.bench.bounds;
        let range = a - 1..b;
        let rows = match stitch_design::fabric::Rows::detect(&l.points[range.clone()]) {
            Ok(rows) => rows,
            Err(e) => {
                note(ui, format!("{e}。調整起訖指令，避開剪線及鎖針。"));
                return;
            }
        };
        fact(
            ui,
            &format!("{} 列", rows.count()),
            format!("原列距 {:.2} mm", rows.pitch),
        );
        let bench = &mut self.bench;
        num(ui, "列距", &mut bench.fill_pitch, 0.2, 2., 0.05, " mm");
        num(ui, "針長上限", &mut bench.fill_step, 0.6, 10., 0.1, " mm");
        switch(ui, &mut bench.stagger, "隔列錯開半針");
        if acts(ui, |ui| tool(ui, "find", "預覽填繡重排").clicked()) {
            let change = rows
                .rebuild(
                    self.bench.fill_pitch,
                    self.bench.fill_step,
                    self.bench.stagger,
                )
                .and_then(|v| {
                    let n = stitch_design::fabric::Rows::detect(&v)?;
                    let next = self.p.checked_patch(id, l.patch(range.clone(), &v)?)?;
                    Ok((
                        next,
                        format!(
                            "{} → {} 列 · 實際 {:.2} mm · 起訖固定",
                            rows.count(),
                            n.count(),
                            n.pitch
                        ),
                    ))
                });
            self.bench.review = Some(assist::Review::fill(change));
        }
    }
}
/// A small drawing of a stretch of stitches, blue at the start and orange at the end.
fn sketch(ui: &mut Ui, points: &[Point], color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 8., BG);
    let low = points
        .iter()
        .fold([i32::MAX; 2], |[x, y], s| [x.min(s.x), y.min(s.y)]);
    let high = points
        .iter()
        .fold([i32::MIN; 2], |[x, y], s| [x.max(s.x), y.max(s.y)]);
    let z = ((rect.width() - 16.) / (high[0] - low[0]).max(1) as f32)
        .min(54. / (high[1] - low[1]).max(1) as f32);
    let pos = |s: &Point| {
        rect.center()
            + vec2(
                (2 * s.x - low[0] - high[0]) as f32,
                (low[1] + high[1] - 2 * s.y) as f32,
            ) * (z / 2.)
    };
    p.add(Shape::line(
        points.iter().map(pos).collect(),
        Stroke::new(1_f32, color),
    ));
    p.circle_filled(pos(&points[0]), 3., CYAN);
    p.circle_filled(pos(points.last().unwrap()), 3., ORANGE);
}

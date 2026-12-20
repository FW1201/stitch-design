use super::*;
use stitch_design::{artwork, zones};
impl Studio {
    pub(super) fn exclusion_ui(&mut self, ui: &mut Ui) {
        let all = &mut self.p.profile.zones;
        CollapsingHeader::new(format!("夾具禁區 · {} 區", all.len()))
            .id_salt("exclude")
            .default_open(!all.is_empty())
            .show(ui, |ui| {
                ui.small("座標以機台原點為準，X 向右、Y 向上。");
                ui.small("每行填 X,Y（mm）。至少三點，請預留夾具間隙。");
                let mut remove = None;
                for (i, z) in all.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.colored_label(ORANGE, format!("區 {}　{} 點", i + 1, z.len()));
                        if ui.button("複用").clicked() {
                            self.bench.polygon = z
                                .iter()
                                .map(|v| {
                                    format!("{:.1},{:.1}", v[0] as f64 / 10., v[1] as f64 / 10.)
                                })
                                .collect::<Vec<_>>()
                                .join("\n")
                        }
                        if ui.button("移除").clicked() {
                            remove = Some(i)
                        }
                    });
                }
                if let Some(i) = remove {
                    all.remove(i);
                }
                ui.add(
                    TextEdit::multiline(&mut self.bench.polygon)
                        .hint_text("30,10\n45,10\n45,20\n30,20")
                        .desired_width(191.)
                        .desired_rows(4)
                        .char_limit(2048),
                );
                ui.horizontal(|ui| {
                    if ui.button("加入禁區").clicked() {
                        match zones::parse_polygon(&self.bench.polygon) {
                            Ok(z) if all.len() < 16 && !all.contains(&z) => {
                                all.push(z);
                                self.bench.polygon.clear();
                                self.status = "已加入禁區，請核對輸出方向與移框".into()
                            }
                            Ok(_) => self.status = "禁區重複或超過 16 區".into(),
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                    if ui.button("清空輸入").clicked() {
                        self.bench.polygon.clear()
                    }
                });
                if !self.bench.polygon.trim().is_empty() {
                    ui.colored_label(ORANGE, "草稿尚未加入，請先加入或清空。");
                }
            });
    }
    pub(super) fn recovery_ui(&mut self, ui: &mut Ui) {
        ui.collapsing("舊檔與字庫轉入", |ui| {
            ui.small("請另選由原軟體匯出的對應 DST。");
            ui.small("僅人工配對，請核對作品。");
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
            ui.separator();
            ui.small("多選已授權的單字單色 DST。");
            ui.small("如「山.DST」或「U+5C71.DST」。");
            ui.small("轉入後從文字頁載入。");
            if ui.button("多個 DST 轉字庫").clicked()
                && let Some(files) = FileDialog::new().add_filter("單字", &["dst"]).pick_files()
            {
                self.local_file("Alphabet.stitchfont", artwork::alphabet(&files))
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

use super::*;
use stitch_design::{
    atelier::{Digitize, MODES, catalog},
    edit::Edit,
};
use zigzag_core::formats::thread_library;
pub(super) struct Bench {
    pub merge: Option<(stitch_design::glyph::FontMerge, usize)>,
    pub comparison: Option<picker::Picker>,
    pub pivot: usize,
    pub fill_pitch: f32,
    pub fill_step: f32,
    pub stagger: bool,
    pub nested: bool,
    pub applique: stitch_design::fabric::Applique,
    pub review: Option<assist::Review>,
    pub flip_thumbnail: bool,
    pub stops: Vec<bool>,
    pub ops: Digitize,
    pub image_mode: stitch_design::artwork::ImageMode,
    pub preview_options: Option<(
        stitch_design::artwork::ImageMode,
        zigzag_core::trace::TraceOptions,
    )>,
    pub thumbnail: Option<TextureHandle>,
    pub tracing: Option<std::sync::mpsc::Receiver<Result<Layer, String>>>,
    pub preview_error: String,
    pub polygon: String,
    pub flatten: bool,
    pub run: usize,
    pub coverage: Option<String>,
    pub range_key: Option<(usize, usize, usize)>,
    pub bounds: [usize; 2],
    pub spacing: f32,
    pub density: bool,
    pub diameter: f32,
    pub nodes: bool,
    pub drag: Option<(usize, usize, usize, usize, u8, Pos2)>,
    pub regenerate: bool,
    pub border: f64,
    pub tolerance: f64,
    pub cut: [[f64; 2]; 2],
    pub catalog: usize,
    pub auto: bool,
    pub detail: f64,
    pub detect: bool,
    pub thin: f64,
    pub match_chart: bool,
    pub stack: bool,
    pub link: Option<usize>,
    pub pitch: f32,
    pub proof: bool,
}
impl Default for Bench {
    fn default() -> Self {
        Self {
            merge: None,
            comparison: None,
            pivot: 4,
            fill_pitch: 0.4,
            fill_step: 3.,
            stagger: true,
            nested: false,
            applique: Default::default(),
            review: None,
            flip_thumbnail: false,
            stops: vec![],
            ops: Digitize::default(),
            image_mode: Default::default(),
            preview_options: None,
            thumbnail: None,
            tracing: None,
            preview_error: String::new(),
            polygon: String::new(),
            flatten: false,
            run: 1,
            coverage: None,
            range_key: None,
            bounds: [0; 2],
            spacing: 0.6,
            density: false,
            diameter: 3.,
            nodes: false,
            drag: None,
            regenerate: true,
            border: 1.,
            tolerance: 0.15,
            cut: [[-50., 0.], [50., 0.]],
            catalog: 0,
            auto: false,
            detail: 65.,
            detect: false,
            thin: 1.5,
            match_chart: false,
            stack: false,
            link: None,
            pitch: 4.,
            proof: false,
        }
    }
}
impl Studio {
    pub(super) fn copy_set(&mut self, cut: bool) {
        let ids = self.selected();
        if ids.is_empty() {
            return;
        }
        if cut && ids.iter().any(|&i| self.p.layers[i].locked) {
            self.status = Status::hint("選取範圍含鎖定物件，未剪下");
            return;
        }
        self.p.sync_colors();
        self.clipboard = ids.iter().map(|&i| self.p.layers[i].clone()).collect();
        if cut {
            self.checkpoint();
            for &i in ids.iter().rev() {
                self.p.layers.remove(i);
            }
            self.desk.multi.clear();
            self.chosen = 0;
            self.bench.nodes = false;
        }
        self.status = Status::done(format!(
            "{} {} 件，可跨作品貼上",
            if cut { "已剪下" } else { "已複製" },
            ids.len()
        ))
    }
    pub(super) fn paste_set(&mut self) {
        if self.clipboard.is_empty() {
            return;
        }
        let mut groups = std::collections::BTreeMap::new();
        let mut id = self.p.layers.iter().map(|l| l.group).max().unwrap_or(0);
        let mut items = self.clipboard.clone();
        for l in &mut items {
            if l.group != 0 {
                if let Some(&g) = groups.get(&l.group) {
                    l.group = g
                } else {
                    let Some(n) = id.checked_add(1) else {
                        self.status = Status::hint("群組編號超限");
                        return;
                    };
                    id = n;
                    groups.insert(l.group, n);
                    l.group = n;
                }
            }
            l.x += 10;
            l.y -= 10;
            l.locked = false;
            l.hidden = false;
            l.reusable = false;
        }
        let a = self.p.layers.len();
        if let Some(l) = items.first_mut() {
            l.color = a > 0
        }
        let mut all = self.p.layers.clone();
        all.extend(items);
        if let Err(e) = route(&all, &self.p.profile) {
            self.status = Status::fail(e.to_string());
            return;
        }
        self.checkpoint();
        self.p.layers = all;
        self.desk.multi = (a..self.p.layers.len()).collect();
        self.chosen = a;
        self.desk.design = 1;
        self.point = 0;
        self.bench.nodes = false;
        self.p.sync_colors();
        self.status = Status::done(format!(
            "貼上 {} 件 · 右移、下移各 1 mm",
            self.clipboard.len()
        ));
    }
    pub(super) fn layer_controls(&mut self, ui: &mut Ui) {
        let Some(l) = self.p.layers.get_mut(self.chosen) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.checkbox(&mut l.locked, "鎖定形狀");
            ui.checkbox(&mut l.hidden, "畫布隱藏");
        });
        if self.p.layers.iter().any(|l| l.hidden) {
            ui.colored_label(look::warn(ui), "隱藏僅影響打版畫布，仍會輸出。");
            if ui.button("全部顯示").clicked() {
                for l in &mut self.p.layers {
                    l.hidden = false;
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("選同色").clicked() {
                let current = self.p.layers[self.chosen].inks.first();
                self.desk.multi = self
                    .p
                    .layers
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.inks.first() == current)
                    .map(|(i, _)| i)
                    .collect();
                self.desk.design = 1;
            }
            if ui.button("反選").clicked() {
                let old = self.selected();
                self.desk.multi = (0..self.p.layers.len())
                    .filter(|i| old.binary_search(i).is_err())
                    .collect();
                if let Some(&i) = self.desk.multi.first() {
                    self.chosen = i;
                    self.desk.design = 1
                } else {
                    self.status = Status::hint("沒有未選取的物件")
                }
            }
            if ui.button("全選").clicked() {
                self.desk.multi = (0..self.p.layers.len()).collect();
                self.desk.design = 1;
            }
        });
    }
    pub(super) fn workshop(&mut self, ui: &mut Ui) {
        let Some(l) = self.p.layers.get(self.chosen) else {
            ui.small("請先加入文字或匯入圖案，再選擇物件。");
            return;
        };
        if l.locked {
            ui.label("已鎖定形狀，仍可配線。");
            return;
        }
        if l.parts() > 1
            && ui
                .button("按色段拆成獨立物件")
                .on_hover_text("替換目前物件，請另存原檔以保留來源與原始 DST")
                .clicked()
        {
            match l.split_runs() {
                Ok(items) => {
                    self.checkpoint();
                    self.p.layers.splice(self.chosen..=self.chosen, items);
                    self.desk.multi.clear();
                    self.bench.nodes = false;
                    self.status = Status::done("已按色段分拆，請重新檢查接線與切線")
                }
                Err(e) => self.status = Status::fail(e.to_string()),
            }
            return;
        }
        if l.source.is_none() {
            if self.desk.design == 2 {
                ui.label("請選擇向量圖形或輪廓文字。手畫線請到「走線設計」，DST 使用逐針剪輯。");
            }
            if self.desk.design == 3 && (l.original.is_some() || l.modified) {
                self.repair_panel(ui);
                return;
            }
            if l.line.is_some() && !l.modified {
                if l.line.as_ref().is_some_and(|s| s.closed) {
                    ui.collapsing("閉合線製作貼布", |ui| {
                        let ids = self.selected();
                        if ids.len() > 1 {
                            ui.strong(format!("外框 1 件 · 內輪廓 {} 件", ids.len() - 1));
                            if ids.len() >= 3 {
                                ui.checkbox(&mut self.bench.nested, "允許巢狀裁片")
                                    .on_hover_text(
                                        "由外往內交替判定裁片、孔、內片。裁片需分別放置。",
                                    );
                            }
                            ui.small("首件為外框。連選同色閉合線，輪廓不可相碰。");
                        } else {
                            ui.small("單一外框，或連選外框和內孔。分段產生定位、固定與包邊。");
                        }
                        let a = &mut self.bench.applique;
                        for (label, v, min, max) in [
                            ("包邊寬", &mut a.width, 1., 8.),
                            ("包邊步距", &mut a.step, 0.3, 1.5),
                            ("固定內縮", &mut a.inset, 0.1, 4.),
                            ("裁片外放", &mut a.allowance, 0., 4.),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(label);
                                val(ui, v, min, max, 0.05, " mm");
                            });
                        }
                        ui.checkbox(&mut a.triple, "三針固定");
                        if tool(ui, "layers", "預覽貼布與裁片").clicked() {
                            self.bench.review = Some(assist::Review::applique(a.make_contours(
                                &self.p,
                                &ids,
                                self.bench.nested,
                            )));
                        }
                    });
                } else if tool(ui, "layers", "試算選取走線的泡棉封口")
                    .on_hover_text("多選開放走線，依各線端部空間試算斜包針與封口")
                    .clicked()
                {
                    self.bench.review = Some(assist::Review::change(
                        "泡棉封口",
                        self.p.foam_lines(&self.selected()),
                    ));
                }
                ui.collapsing("亮片定位輔助", |ui| {
                    let ids = self.selected();
                    ui.label(format!("合併 {} 件 · 同時檢查線內與跨線重疊", ids.len()));
                    ui.small("按住 Shift 多選原走線。原線仍會繡出，不控制附件。");
                    ui.horizontal(|ui| {
                        ui.label("間距");
                        val(ui, &mut self.bench.pitch, 1., 30., 0.1, " mm");
                    });
                    ui.horizontal(|ui| {
                        ui.label("直徑");
                        val(ui, &mut self.bench.diameter, 1., 15., 0.1, " mm");
                    });
                    if ui
                        .button("試找無重疊間距")
                        .on_hover_text(
                            "從目前間距與直徑的較大值起，向上試算最多 4 mm。僅更新紙樣參數。",
                        )
                        .clicked()
                    {
                        self.status =
                            match self
                                .p
                                .clear_pitch(&ids, self.bench.pitch, self.bench.diameter)
                            {
                                Ok((pitch, n)) => {
                                    self.bench.pitch = pitch;
                                    Status::done(format!(
                                        "試算 {n} 片 · 間距 {pitch:.1} mm，請核對紙樣"
                                    ))
                                }
                                Err(e) => Status::fail(format!("{e:#}")),
                            };
                    }
                    if ui.button("輸出座標與重疊檢查 CSV").clicked() {
                        let data = self
                            .p
                            .mounted_set(&ids, self.bench.pitch, self.bench.diameter);
                        self.local_file("Mounted.csv", data)
                    }
                    if ui
                        .button("1:1 亮片紙樣 SVG")
                        .on_hover_text("重疊或碰觸禁區會攔截。依輸出座標列印，十字為原點。")
                        .clicked()
                    {
                        let data =
                            self.p
                                .placement_set(&ids, self.bench.pitch, self.bench.diameter);
                        self.local_file("Placement.svg", data)
                    }
                    if ui.button("目前單線設計座標 CSV").clicked() {
                        let data = stitch_design::atelier::placements(
                            &self.p.layers[self.chosen],
                            self.bench.pitch,
                        );
                        self.local_file("Positions.csv", data)
                    }
                });
            }
            return;
        }
        let count = l.doc().map_or(0, |d| d.shapes.len());
        if count == 0 {
            return;
        }
        self.ctl.shape = self.ctl.shape.min(count - 1);
        ui.horizontal(|ui| {
            ui.label("圖形");
            let mut current = self.ctl.shape + 1;
            if val(ui, &mut current, 1, count, 0.12, "") {
                self.ctl.shape = current - 1;
                self.ctl.subpath = 0;
                self.ctl.node = 0
            }
            ui.small(format!("／ {count} 個"));
        });
        let warn = l.modified || l.recipe.is_some();
        if warn {
            ui.checkbox(&mut self.ctl.overwrite, "同意轉輪廓，取代文字或手改針跡");
        }
        let mut action = 0;
        if self.desk.design == 2 {
            if primary(ui, "套用針法並重算") {
                action = 1
            }
            let opts = &mut self.bench.ops;
            Grid::new("modes")
                .num_columns(2)
                .spacing([7., 5.])
                .show(ui, |ui| {
                    for (i, n) in MODES.iter().enumerate() {
                        ui.selectable_value(&mut opts.mode, i, *n);
                        if i % 2 == 1 {
                            ui.end_row()
                        }
                    }
                });
            ui.separator();
            let fabrics = [
                "標準",
                "輕薄梭織",
                "薄帽",
                "硬挺帽",
                "針織",
                "彈性針織",
                "絨布",
                "皮革",
            ];
            ui.horizontal(|ui| {
                ui.label("布料");
                ComboBox::from_id_salt("fabric")
                    .selected_text(fabrics[opts.fabric])
                    .show_ui(ui, |ui| {
                        for (i, t) in fabrics.iter().enumerate() {
                            ui.selectable_value(&mut opts.fabric, i, *t);
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("主色");
                ui.color_edit_button_srgb(&mut self.ctl.swatch);
                if opts.mode == 9 {
                    ui.label("漸層");
                    ui.color_edit_button_srgb(&mut opts.second);
                }
            });
            if opts.mode == 9 {
                opts.every = false;
                ui.small("兩色反向漸淡，保留疊繡。");
            } else {
                ui.checkbox(&mut opts.every, "整件套用、保留各圖形線色");
            }
            if opts.mode == 8 {
                ui.small("花樣 X,Y · 空格分點，斜線分段");
                ui.text_edit_singleline(&mut opts.motif);
                ui.horizontal(|ui| {
                    ui.label("重複間距");
                    val(ui, &mut opts.tile, 0.5, 50., 0.1, " mm");
                });
            }
            if opts.mode == 10 {
                ui.colored_label(
                    look::warn(ui),
                    "定位 → 固定 → 包邊。請確認換色時的停機方式。",
                );
            }
            if opts.mode == 11 {
                ui.colored_label(look::warn(ui), "試樣會加密並關閉底針，端部需另行封口。");
            }
            let s = &mut self.p.style;
            ui.horizontal(|ui| {
                ui.label("間距");
                val(ui, &mut s.spacing, 0.2, 2., 0.01, " mm");
                ui.label("角度");
                val(ui, &mut s.angle, -180, 180, 1., "°");
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.underlay, "底針");
                ui.checkbox(&mut opts.short, "轉角短針");
            });
            ui.checkbox(&mut opts.overlap, "移除圖形內被覆蓋的針跡");
            ui.horizontal(|ui| {
                ui.label("緞面分割");
                val(ui, &mut opts.split, 0., 12., 0.1, " mm");
            });
            ui.horizontal(|ui| {
                ui.label("最短針距");
                val(ui, &mut opts.minimum, 0., 2., 0.05, " mm");
            });
            ui.horizontal(|ui| {
                ui.label("拉力補償");
                val(ui, &mut s.pull, 0., 2., 0.01, " mm");
            });
        } else {
            title(ui, "輪廓工具");
            ui.toggle_value(&mut self.bench.nodes, "在畫布編輯節點與控制柄");
            if self.bench.nodes {
                ui.small("拖曳節點，選取後可調橙色控制柄。按住 Shift 拉出柄、Alt 拉入柄。");
            }
            ui.horizontal(|ui| {
                ui.label("等距偏移");
                val(ui, &mut self.bench.border, -50., 50., 0.1, " mm");
            });
            if ui.button("沿輪廓加走線 · 含內孔").clicked() {
                action = 2
            }
            ui.horizontal(|ui| {
                val(ui, &mut self.bench.tolerance, 0.01, 2., 0.01, " mm");
                if ui.button("簡化節點").clicked() {
                    action = 3
                }
            });
            ui.collapsing("切割圖形", |ui| {
                ui.small("物件座標 mm · Y 向上。切割線需跨越輪廓。");
                for (i, pt) in self.bench.cut.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(if i == 0 { "起" } else { "終" });
                        val(ui, &mut pt[0], -999., 999., 0.1, " X");
                        val(ui, &mut pt[1], -999., 999., 0.1, " Y");
                    });
                }
                if ui.button("切成可獨立編輯的圖形").clicked() {
                    action = 4
                }
            });
        }
        if action == 0 {
            return;
        }
        if action != 2 && warn && !self.ctl.overwrite {
            self.status = Status::hint("請先勾選同意轉輪廓，或另存副本。");
            return;
        }
        let result = match action {
            1 => l.digitize(
                self.ctl.shape,
                &self.bench.ops,
                &self.p.style,
                self.ctl.swatch,
            ),
            2 => l.offset_outline(self.ctl.shape, self.bench.border, 2.),
            3 => l.simplify(self.bench.tolerance),
            _ => l.slice(self.ctl.shape, self.bench.cut),
        };
        match result {
            Ok(mut layer) => {
                if action == 2 {
                    self.add(Ok(layer));
                } else {
                    if action == 1 && self.chosen > 0 {
                        layer.color = true
                    }
                    self.checkpoint();
                    self.status = Status::done(format!(
                        "已重算 · {} 色段 · {} 落針　{}",
                        layer.parts(),
                        stats(&layer.points).stitches,
                        layer.note
                    ));
                    self.p.layers[self.chosen] = layer;
                }
                self.ctl.subpath = 0;
                self.ctl.node = 0;
                self.ctl.overwrite = false;
                self.bench.nodes = false;
                self.p.sync_colors();
            }
            Err(e) => self.status = Status::fail(format!("未變更 · {e:#}")),
        }
    }
    pub(super) fn path_canvas(&mut self, r: &Response, paint: &Painter, mid: Pos2, k: f32) {
        let Some(l) = self.p.layers.get(self.chosen) else {
            return;
        };
        if l.locked || l.hidden || self.desk.design != 1 || k < 0.01 {
            return;
        }
        let Ok(doc) = l.doc() else { return };
        let Ok(paths) = doc.edit_path(self.ctl.shape) else {
            return;
        };
        let screen = |p: zigzag_core::geom::P| {
            mid + vec2(p.x as f32 + l.x as f32, p.y as f32 - l.y as f32) * k / 10.
        };
        let pointer = r
            .ctx
            .input(|i| i.pointer.press_origin())
            .or_else(|| r.interact_pointer_pos());
        let mut best = None;
        let mut distance = 10.;
        for (j, path) in paths.iter().enumerate() {
            for (i, a) in path.anchors.iter().enumerate() {
                let center = screen(a.p);
                let selected = j == self.ctl.subpath && i == self.ctl.node;
                paint.circle_filled(
                    center,
                    if selected { 5. } else { 3. },
                    if selected { FG } else { CYAN },
                );
                for (which, p) in [a.p, a.h_in, a.h_out].iter().enumerate() {
                    let q = screen(*p);
                    if which != 0 {
                        if !selected || q.distance(center) < 1. {
                            continue;
                        }
                        paint.line_segment([center, q], Stroke::new(1_f32, ORANGE));
                        paint.circle_filled(q, 4., ORANGE);
                    }
                    if let Some(cursor) = pointer
                        && cursor.distance(q) < distance
                    {
                        distance = cursor.distance(q);
                        best = Some((j, i, which as u8, center));
                    }
                }
            }
        }
        if (r.drag_started() || r.clicked())
            && let Some((sub, i, mut part, center)) = best
        {
            self.ctl.node = i;
            self.ctl.subpath = sub;
            if r.drag_started() {
                if r.ctx.input(|i| i.modifiers.alt) {
                    part = 1
                } else if r.ctx.input(|i| i.modifiers.shift) {
                    part = 2
                }
                self.bench.drag = Some((self.chosen, self.ctl.shape, sub, i, part, center));
            }
        }
        if let Some((id, shape, sub, i, part, start)) = self.bench.drag
            && let Some(q) = r.interact_pointer_pos()
        {
            paint.line_segment([start, q], Stroke::new(2_f32, CYAN));
            paint.circle_stroke(q, 6., Stroke::new(2_f32, FG));
            if r.drag_stopped() {
                self.bench.drag = None;
                if id != self.chosen || shape != self.ctl.shape {
                    return;
                }
                if (l.modified || l.recipe.is_some()) && !self.ctl.overwrite {
                    self.status = Status::hint("請先確認轉輪廓");
                    return;
                }
                let m = (q - start) / k;
                let (x, y) = (m.x as f64, -m.y as f64);
                let e = match part {
                    1 => Edit::Incoming(x, y),
                    2 => Edit::Outgoing(x, y),
                    _ => Edit::Shift(x, y),
                };
                match l.edited(shape, sub, i, e) {
                    Ok(next) => {
                        self.checkpoint();
                        self.p.layers[id] = next;
                        self.ctl.overwrite = false;
                        self.status = Status::done("已重算節點與針跡")
                    }
                    Err(e) => self.status = Status::fail(e.to_string()),
                }
            }
        }
        if r.drag_stopped() {
            self.bench.drag = None
        }
    }
    pub(super) fn catalog_ui(&mut self, ui: &mut Ui, idx: usize, part: usize, spool: &Spool) {
        let lines = thread_library::lines();
        if lines.is_empty() {
            return;
        }
        let mut current = self.bench.catalog;
        let id = &mut current;
        ui.collapsing("依機台現有針位配色", |ui| {
            ui.small("用 UTF-8 CSV 列出已裝線的針位，依色差推薦。只調整專案配線表。");
            if ui.button("另存 15 針機範例表").clicked() {
                self.local_file(
                    "Needles.csv",
                    Ok(stitch_design::matching::THREAD_SAMPLE.as_bytes().to_vec()),
                );
            }
            if tool(ui, "thread", "讀取針位表並預覽").clicked()
                && let Some(path) = FileDialog::new().add_filter("針位表", &["csv"]).pick_file()
            {
                let result = (|| -> Result<assist::Review> {
                    anyhow::ensure!(std::fs::metadata(&path)?.len() <= 64000, "針位表超過 64 KB");
                    let stock = stitch_design::matching::rack(&std::fs::read(path)?)?;
                    let matched = stitch_design::matching::rack_match(&self.p, &stock)?;
                    Ok(assist::Review::rack(matched, stock))
                })();
                match result {
                    Ok(v) => self.bench.review = Some(v),
                    Err(e) => self.status = Status::fail(format!("未換線 · {e:#}")),
                }
            }
        });
        ui.collapsing("品牌線卡 · 色差比對", |ui| {
            ComboBox::from_id_salt("brand")
                .width(174.)
                .selected_text(lines[*id].title)
                .show_ui(ui, |ui| {
                    for (i, t) in lines.iter().enumerate() {
                        ui.selectable_value(id, i, t.title);
                    }
                });
            let line = &lines[*id];
            if tool(ui, "thread", "整件比色與套用").clicked() {
                match self.p.match_brand(*id) {
                    Ok(data) => self.bench.review = Some(assist::Review::color(data)),
                    Err(e) => self.status = Status::fail(e.to_string()),
                }
            }
            let (nearest, de) = line.nearest(spool.rgb);
            ui.small(format!("{} 色　ΔE₀₀ {:.2}", line.threads.len(), de));
            let mut target = None;
            if ui
                .button(format!("套用近似色　{}", nearest.number))
                .on_hover_text(nearest.name)
                .clicked()
            {
                target = Some(nearest)
            }
            ui.add(
                TextEdit::singleline(&mut self.desk.search)
                    .hint_text("搜尋線號、色名")
                    .desired_width(175.),
            );
            let query = self.desk.search.to_lowercase();
            ScrollArea::vertical()
                .id_salt("brand-list")
                .max_height(146.)
                .show(ui, |ui| {
                    for t in line.threads.iter().filter(|t| {
                        query.is_empty()
                            || t.number.to_lowercase().contains(&query)
                            || t.name.to_lowercase().contains(&query)
                    }) {
                        let text = format!("{} {}", t.number, t.name);
                        if desk::swatch(
                            ui,
                            Color32::from_rgb(t.rgb[0], t.rgb[1], t.rgb[2]),
                            &text,
                            t.rgb == spool.rgb,
                        )
                        .on_hover_text(t.name)
                        .clicked()
                        {
                            target = Some(t)
                        }
                    }
                });
            if let Some(t) = target {
                let mut next = Spool {
                    rgb: t.rgb,
                    name: t.name.into(),
                    brand: line.maker.into(),
                    material: line.line.into(),
                    code: t.number.into(),
                    ..Spool::new(0)
                };
                next.needle = self.p.layers[idx].inks[part].needle;
                self.p.layers[idx].inks[part] = next;
                self.p.sync_colors();
            }
            if ui.button("另存品牌線卡 JSON").clicked() {
                let data = catalog(*id).and_then(|v| Ok(serde_json::to_vec_pretty(&v)?));
                self.local_file("Threads.json", data)
            }
            self.bench.catalog = *id;
            ui.small("螢幕近似色，請核對實體繡線。");
        });
    }
}

impl Studio {
    pub(super) fn proof_dialog(&mut self) {
        if self.ctl.job.is_some() {
            return;
        }
        if self.p.custom && self.font.is_none() {
            self.status = Status::hint("請先指定外加字型");
            return;
        }
        if let Some(p) = FileDialog::new()
            .set_title("樣張含姓名，請選私人資料夾")
            .set_file_name("Proofs.zip")
            .save_file()
        {
            self.bench.proof = true;
            self.ctl.progress = 0;
            self.ctl.job = Some(Job::proofs(
                self.p.clone(),
                if self.p.custom {
                    self.font.clone()
                } else {
                    None
                },
                self.strict,
                p.with_extension("zip"),
            ));
            self.status = "正在產生逐件樣張".into()
        }
    }
}

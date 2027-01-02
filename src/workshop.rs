use super::*;
use stitch_design::{
    atelier::{Digitize, MODES, catalog},
    edit::Edit,
};
use zigzag_core::formats::thread_library;
pub(super) struct Bench {
    pub order: Option<studio::OrderDialog>,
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
    /// What to do at each stop, as an index into `sheet::TASKS`.
    pub tasks: Vec<usize>,
    pub ops: Digitize,
    /// Spacing, direction and the rest of the chosen shape, as on the stitch page.
    pub style: stitch_design::model::Style,
    /// The shape and state that `ops` and `style` were read from.
    pub loaded: Option<u64>,
    /// Its rows follow a drawn curve.
    pub curved: bool,
    pub aid: aid::Aid,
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
            order: None,
            tasks: vec![],
            ops: Digitize::default(),
            style: Default::default(),
            loaded: None,
            curved: false,
            aid: Default::default(),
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
            density: true,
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
const PICTURES: [&str; 12] = [
    "tatami", "satin", "run", "spiral", "contour", "blanket", "cross", "maze", "flower", "fade",
    "patch", "foam",
];
/// The three everyday stitches first. The others open on demand, the one in use always shows.
fn stitch_tiles(ui: &mut Ui, mode: &mut usize) {
    let show = |ui: &mut Ui, mode: &mut usize, set: &[usize]| {
        let items: Vec<_> = set.iter().map(|&i| (PICTURES[i], MODES[i])).collect();
        let on = set.iter().position(|i| i == mode);
        if let Some(n) = tiles(ui, on, &items, 3) {
            *mode = set[n];
        }
    };
    show(ui, mode, &[0, 1, 2]);
    let id = ui.make_persistent_id("more-stitches");
    let open =
        eg::collapsing_header::CollapsingState::load(ui.ctx(), id).is_some_and(|s| s.is_open());
    if *mode > 2 && !open {
        let now = *mode;
        show(ui, mode, &[now]);
    }
    fold(ui, "more-stitches", "更多針法", "9 種", false, |ui| {
        show(ui, mode, &[3, 4, 5, 6, 7, 8, 9, 10, 11]);
    });
}
impl Studio {
    pub(super) fn copy_set(&mut self, cut: bool) -> bool {
        let ids = self.selected();
        if ids.is_empty() {
            return false;
        }
        if cut && ids.iter().any(|&i| self.p.layers[i].locked) {
            self.status = Status::hint("選取範圍含鎖定物件，未剪下");
            return false;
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
        ));
        true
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
    /// Hidden objects are still sewn, so this stays in view while there are any.
    pub(super) fn hidden_note(&mut self, ui: &mut Ui) {
        if !self.p.layers.iter().any(|l| l.hidden) {
            return;
        }
        alert(ui, "有物件在畫布隱藏，輸出時仍會繡。");
        if acts(ui, |ui| tool(ui, "eye", "全部顯示").clicked()) {
            for l in &mut self.p.layers {
                l.hidden = false;
            }
        }
    }
    /// Ways to select several objects at once.
    pub(super) fn choose(&mut self, ui: &mut Ui) {
        if self.p.layers.len() < 2 {
            return;
        }
        let mut how = 0;
        acts(ui, |ui| {
            let face = Button::image_and_text(svg(ui, "chosen", 18., ink(ui)), "選取…");
            eg::containers::menu::MenuButton::from_button(face.min_size(vec2(0., 34.))).ui(
                ui,
                |ui| {
                    ui.set_min_width(150.);
                    for (i, (name, key)) in [
                        ("全部", keys("A")),
                        ("同色的", String::new()),
                        ("反過來選", String::new()),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if ui.add(Button::new(name).shortcut_text(key)).clicked() {
                            how = i + 1;
                            ui.close();
                        }
                    }
                },
            );
            small(ui, "按住 Shift 可多選");
        });
        let n = self.p.layers.len();
        match how {
            1 => self.desk.multi = (0..n).collect(),
            2 => {
                let current = self.p.layers[self.chosen].inks.first();
                self.desk.multi = (0..n)
                    .filter(|&i| self.p.layers[i].inks.first() == current)
                    .collect();
            }
            3 => {
                let old = self.selected();
                self.desk.multi = (0..n).filter(|i| old.binary_search(i).is_err()).collect();
                let Some(&i) = self.desk.multi.first() else {
                    self.status = Status::hint("沒有未選取的物件");
                    return;
                };
                self.chosen = i;
            }
            _ => return,
        }
        self.desk.design = 1;
    }
    /// The stitch page, and the page that rebuilds imported stitches.
    pub(super) fn workshop(&mut self, ui: &mut Ui) {
        let shapes = self.shapes();
        let Some(l) = self.p.layers.get(self.chosen) else {
            card(ui, |ui| note(ui, "請先加入文字或匯入圖案，再選擇物件。"));
            return;
        };
        if l.locked {
            card(ui, |ui| note(ui, "已鎖定形狀，仍可配線。"));
        } else if self.desk.design == 3 && l.source.is_none() {
            self.repair_panel(ui);
        } else if shapes > 0 {
            self.stitch_panel(ui, shapes);
        } else {
            card(ui, |ui| {
                note(
                    ui,
                    "請選擇向量圖形或輪廓文字。手畫線請到「走線」修改，DST 可到「重建 DST」轉成圖形。",
                )
            });
            self.line_works(ui);
        }
    }
    /// What changes the form of the chosen object, below its size.
    pub(super) fn outline(&mut self, ui: &mut Ui) {
        let shapes = self.shapes();
        if shapes > 0 {
            group(ui, "形狀", |ui| {
                let l = &self.p.layers[self.chosen];
                let ask = l.modified || l.recipe.is_some();
                if shapes > 1 {
                    self.shape_row(ui, shapes);
                }
                if ask {
                    pad(ui, |ui| {
                        check(
                            ui,
                            &mut self.ctl.overwrite,
                            "同意轉輪廓，取代文字或手改針跡",
                        )
                    });
                }
                let edit = fold(ui, "contour", "輪廓與節點", "", false, |ui| {
                    self.contour_tools(ui)
                });
                let cut = fold(ui, "slice", "切割圖形", "", false, |ui| {
                    self.slice_tools(ui)
                });
                let action = edit.max(cut).unwrap_or(0);
                if action > 0 {
                    self.reshape_layer(action);
                }
                self.nodes(ui);
            });
        }
        self.line_works(ui);
        // Taking the object apart is rare, so it comes last.
        if self
            .p
            .layers
            .get(self.chosen)
            .is_some_and(|l| l.parts() > 1)
        {
            group(ui, "拆開", |ui| self.split_parts(ui));
        }
    }
    /// Editable vector shapes of the chosen object, none while it is locked.
    fn shapes(&self) -> usize {
        self.p
            .layers
            .get(self.chosen)
            .filter(|l| !l.locked && l.source.is_some())
            .and_then(|l| l.doc().ok())
            .map_or(0, |d| d.shapes.len())
    }
    fn split_parts(&mut self, ui: &mut Ui) {
        let l = &self.p.layers[self.chosen];
        let split = acts(ui, |ui| {
            ui.button("按色段拆成獨立物件")
                .on_hover_text("替換目前物件，請另存原檔以保留來源與原始 DST")
                .clicked()
        });
        if !split {
            return;
        }
        match l.split_runs() {
            Ok(items) => {
                self.checkpoint();
                self.p.layers.splice(self.chosen..=self.chosen, items);
                self.desk.multi.clear();
                self.bench.nodes = false;
                self.status = Status::done("已按色段分拆，請重新檢查接線與剪線")
            }
            Err(e) => self.status = Status::fail(e.to_string()),
        }
    }
    /// Patches, foam and sequins, which start from drawn lines.
    fn line_works(&mut self, ui: &mut Ui) {
        let Some(l) = self.p.layers.get(self.chosen) else {
            return;
        };
        if l.modified {
            return;
        }
        let Some(closed) = l.line.as_ref().map(|s| s.closed) else {
            return;
        };
        group(ui, "特殊工法", |ui| {
            if closed {
                fold(ui, "applique", "閉合線製作貼布", "", false, |ui| {
                    self.applique_tools(ui)
                });
            } else {
                acts(ui, |ui| {
                    if tool(ui, "calc", "試算選取走線的泡棉封口")
                        .on_hover_text("多選開放走線，依各線端部空間試算斜包針與封口")
                        .clicked()
                    {
                        self.bench.review = Some(assist::Review::change(
                            "泡棉封口",
                            self.p.foam_lines(&self.selected()),
                        ));
                    }
                });
            }
            fold(ui, "sequins", "亮片定位輔助", "", false, |ui| {
                self.sequin_tools(ui)
            });
        });
    }
    fn applique_tools(&mut self, ui: &mut Ui) {
        let ids = self.selected();
        if ids.len() > 1 {
            head(ui, &format!("外框 1 件 · 內輪廓 {} 件", ids.len() - 1));
            if ids.len() >= 3 {
                switch(ui, &mut self.bench.nested, "允許巢狀裁片")
                    .on_hover_text("由外往內交替判定裁片、孔、內片。裁片需分別放置。");
            }
            note(ui, "首件為外框。連選同色閉合線，輪廓不可相碰。");
        } else {
            note(ui, "單一外框，或連選外框和內孔。分段產生定位、固定與包邊。");
        }
        let a = &mut self.bench.applique;
        for (label, v, min, max) in [
            ("包邊寬", &mut a.width, 1., 8.),
            ("包邊步距", &mut a.step, 0.3, 1.5),
            ("固定內縮", &mut a.inset, 0.1, 4.),
            ("裁片外放", &mut a.allowance, 0., 4.),
        ] {
            num(ui, label, v, min, max, 0.05, " mm");
        }
        switch(ui, &mut a.triple, "三針固定");
        acts(ui, |ui| {
            if tool(ui, "eye", "預覽貼布與裁片").clicked() {
                self.bench.review = Some(assist::Review::applique(
                    self.bench
                        .applique
                        .make_contours(&self.p, &ids, self.bench.nested),
                ));
            }
        });
    }
    fn sequin_tools(&mut self, ui: &mut Ui) {
        let ids = self.selected();
        head(
            ui,
            &format!("合併 {} 件 · 同時檢查線內與跨線重疊", ids.len()),
        );
        note(ui, "按住 Shift 多選原走線。原線仍會繡出，不控制附件。");
        let b = &mut self.bench;
        num(ui, "間距", &mut b.pitch, 1., 30., 0.1, " mm");
        num(ui, "直徑", &mut b.diameter, 1., 15., 0.1, " mm");
        let (pitch, wide) = (b.pitch, b.diameter);
        acts(ui, |ui| {
            if ui
                .button("試找無重疊間距")
                .on_hover_text("從目前間距與直徑的較大值起，向上試算最多 4 mm。僅更新紙樣參數。")
                .clicked()
            {
                self.status = match self.p.clear_pitch(&ids, pitch, wide) {
                    Ok((pitch, n)) => {
                        self.bench.pitch = pitch;
                        Status::done(format!("試算 {n} 片 · 間距 {pitch:.1} mm，請核對紙樣"))
                    }
                    Err(e) => Status::fail(format!("{e:#}")),
                };
            }
            if ui.button("輸出座標與重疊檢查 CSV").clicked() {
                self.local_file("Mounted.csv", self.p.mounted_set(&ids, pitch, wide))
            }
            if ui
                .button("1:1 亮片紙樣 SVG")
                .on_hover_text("重疊或碰觸禁區會攔截。依輸出座標列印，十字為原點。")
                .clicked()
            {
                self.local_file("Placement.svg", self.p.placement_set(&ids, pitch, wide))
            }
            if ui.button("目前單線設計座標 CSV").clicked() {
                let data = stitch_design::atelier::placements(&self.p.layers[self.chosen], pitch);
                self.local_file("Positions.csv", data)
            }
        });
    }
    fn shape_row(&mut self, ui: &mut Ui, count: usize) {
        self.ctl.shape = self.ctl.shape.min(count - 1);
        let mut current = self.ctl.shape + 1;
        let changed = row(ui, "圖形", |ui| {
            small(ui, format!("／ {count} 個"));
            entry(ui, &mut current, 1, count, 0.12, "")
        });
        if changed {
            self.ctl.shape = current - 1;
            self.ctl.subpath = 0;
            self.ctl.node = 0
        }
    }
    /// Shows how the chosen shape is sewn now. Values that are being edited stay until the
    /// shape itself changes or another one is chosen.
    pub(super) fn load_method(&mut self) {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let Some(l) = self.p.layers.get(self.chosen) else {
            return;
        };
        let mut h = DefaultHasher::new();
        (self.chosen, self.ctl.shape, &l.source).hash(&mut h);
        l.inks.iter().for_each(|s| s.rgb.hash(&mut h));
        let key = h.finish();
        if self.bench.loaded == Some(key) {
            return;
        }
        if let Ok(m) = l.method(self.ctl.shape) {
            self.bench.loaded = Some(key);
            let old = std::mem::replace(&mut self.bench.ops, m.ops);
            self.bench.ops.every = old.every && self.bench.ops.mode != 9;
            if self.bench.ops.mode != 8 {
                self.bench.ops.motif = old.motif;
            }
            if self.bench.ops.mode != 9 {
                self.bench.ops.second = old.second;
            }
            self.bench.style = m.style;
            self.bench.curved = m.curved;
            self.ctl.swatch = m.ink;
        }
    }
    /// The stitch page: method, fabric and spacing of the chosen shape.
    fn stitch_panel(&mut self, ui: &mut Ui, shapes: usize) {
        self.load_method();
        let was = self.bench.ops.mode;
        let opts = &self.bench.ops;
        let method = MODES.get(opts.mode).copied().unwrap_or_default();
        group_with(ui, "針法", method, |ui| {
            if shapes > 1 {
                self.shape_row(ui, shapes);
            }
            let opts = &mut self.bench.ops;
            // Two colours that fade belong to one shape.
            if shapes > 1 && opts.mode != 9 {
                switch(ui, &mut opts.every, "整件套用、保留各圖形線色");
            } else {
                opts.every = false;
            }
            stitch_tiles(ui, &mut opts.mode);
            if opts.mode == 8 {
                text(ui, "花樣 X,Y · 空格分點，斜線分段", &mut opts.motif, "");
                num(ui, "重複間距", &mut opts.tile, 0.5, 50., 0.1, " mm");
            }
            if opts.mode == 10 {
                alert(ui, "定位 → 固定 → 包邊。請確認換色時的停機方式。");
            }
            if opts.mode == 11 {
                alert(ui, "試樣會加密並關閉底針，端部需另行封口。");
            }
        });
        let opts = &mut self.bench.ops;
        if opts.mode != was {
            // Methods with open lines need wider gaps than solid ones.
            let (old, new) = (
                Digitize::usual(was, opts.fabric),
                Digitize::usual(opts.mode, opts.fabric),
            );
            if old / new > 2. || new / old > 2. {
                self.bench.style.spacing = new;
            }
        }
        let open = self.bench.aid.tool;
        let (aiming, ending) = (open == aid::Tool::Aim, open == aid::Tool::Ends);
        let mut tool = None;
        group(ui, "間距與走向", |ui| {
            let s = &mut self.bench.style;
            if opts.mode != 2 {
                let low = if opts.mode == 6 { 1. } else { 0.2 };
                let high = if s.spacing > 2. || Digitize::usual(opts.mode, 0) > 2. {
                    10.
                } else {
                    2.
                };
                num(ui, "間距", &mut s.spacing, low, high, 0.01, " mm");
            }
            if Digitize::aims(opts.mode) {
                row(ui, "走向", |ui| {
                    if toggle(ui, "aim", aiming, "在畫布上拉線決定走向").clicked() {
                        tool = Some(aid::Tool::Aim);
                    }
                    let mut left = -s.angle;
                    if entry(ui, &mut left, -180, 180, 1., "°") {
                        s.angle = -left;
                    }
                    if self.bench.curved {
                        small(ui, "沿曲線");
                    }
                });
            }
            row(ui, "起針與收針", |ui| {
                if toggle(ui, "ends", ending, "在畫布上拖曳起針點與收針點").clicked() {
                    tool = Some(aid::Tool::Ends);
                }
                small(ui, "在畫布上設定");
            });
            fold(ui, "fine", "細部設定", "", false, |ui| {
                pace(ui, &mut s.length);
                num(ui, "包針分割", &mut opts.split, 0., 12., 0.1, " mm");
                num(ui, "最短針距", &mut opts.minimum, 0., 2., 0.05, " mm");
                num(ui, "拉力補償", &mut s.pull, 0., 2., 0.01, " mm");
                switch(ui, &mut s.underlay, "底針");
                switch(ui, &mut opts.short, "轉角短針");
                switch(ui, &mut opts.overlap, "移除圖形內被覆蓋的針跡");
            });
        });
        group(ui, "布料與顏色", |ui| {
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
            row(ui, "布料", |ui| {
                choices("fabric", 130.)
                    .selected_text(fabrics[opts.fabric])
                    .show_ui(ui, |ui| {
                        for (i, t) in fabrics.iter().enumerate() {
                            ui.selectable_value(&mut opts.fabric, i, *t);
                        }
                    });
            });
            row(ui, "主色", |ui| {
                hue(ui, &mut self.ctl.swatch);
            });
            if opts.mode == 9 {
                row(ui, "漸層", |ui| {
                    hue(ui, &mut opts.second);
                });
                note(ui, "兩色反向漸淡，保留疊繡。");
            }
        });
        if let Some(tool) = tool {
            self.take(tool);
        }
        let l = &self.p.layers[self.chosen];
        let warn = l.modified || l.recipe.is_some();
        let apply = dock(ui, |ui| {
            if warn {
                check(
                    ui,
                    &mut self.ctl.overwrite,
                    "同意轉輪廓，取代文字或手改針跡",
                );
            }
            primary(ui, "套用針法")
        });
        if apply {
            self.reshape_layer(1);
        }
    }
    /// Returns what was asked for, see `reshape_layer`.
    fn contour_tools(&mut self, ui: &mut Ui) -> u8 {
        let mut action = 0;
        let b = &mut self.bench;
        switch(ui, &mut b.nodes, "在畫布編輯節點與控制柄");
        if b.nodes {
            note(
                ui,
                "拖曳節點，選取後可調橙色控制柄。按住 Shift 拉出柄、Alt 拉入柄。",
            );
        }
        num(ui, "等距偏移", &mut b.border, -50., 50., 0.1, " mm");
        acts(ui, |ui| {
            if ui.button("沿輪廓加走線 · 含內孔").clicked() {
                action = 2
            }
        });
        row(ui, "", |ui| {
            entry(ui, &mut b.tolerance, 0.01, 2., 0.01, " mm");
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui.button("簡化節點").clicked() {
                    action = 3
                }
            });
        });
        action
    }
    fn slice_tools(&mut self, ui: &mut Ui) -> u8 {
        let mut action = 0;
        if acts(ui, |ui| tool(ui, "cut", "在畫布上拉線切開").clicked()) {
            self.take(aid::Tool::Cut);
        }
        note(ui, "也可以填座標 mm，Y 向上。線要穿過圖形。");
        for (pt, name) in self.bench.cut.iter_mut().zip(["起", "終"]) {
            row(ui, name, |ui| {
                val(ui, &mut pt[1], -999., 999., 0.1, " Y");
                val(ui, &mut pt[0], -999., 999., 0.1, " X");
            });
        }
        acts(ui, |ui| {
            if ui.button("切成可獨立編輯的圖形").clicked() {
                action = 4
            }
        });
        action
    }
    /// Recalculates the chosen object: 1 method, 2 offset line, 3 simplify, 4 cut.
    fn reshape_layer(&mut self, action: u8) {
        let l = &self.p.layers[self.chosen];
        let warn = l.modified || l.recipe.is_some();
        if action != 2 && warn && !self.ctl.overwrite {
            self.status = Status::hint("請先勾選同意轉輪廓，或另存副本。");
            return;
        }
        let result = match action {
            1 => l.digitize(
                self.ctl.shape,
                &self.bench.ops,
                &self.bench.style,
                self.ctl.swatch,
            ),
            2 => l.offset_outline(self.ctl.shape, self.bench.border, 2.),
            3 => l.simplify(self.bench.tolerance),
            _ => l.slice(self.ctl.shape, self.bench.cut),
        };
        match result {
            Ok(layer) => {
                if action == 2 {
                    self.add(Ok(layer));
                } else {
                    self.checkpoint();
                    self.status = Status::done(format!(
                        "已重算 · {} 色段 · {} 落針　{}",
                        layer.parts(),
                        stats(&layer.points).stitches,
                        layer.note
                    ));
                    self.p.replace(self.chosen, layer);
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
        fold(ui, "rack", "依機台現有針位配色", "", false, |ui| {
            note(
                ui,
                "用 UTF-8 CSV 列出已裝線的針位，依色差推薦。只調整專案配線表。",
            );
            let (sample, load) = acts(ui, |ui| {
                (
                    ui.button("另存 15 針機範例表").clicked(),
                    tool(ui, "eye", "讀取針位表並預覽").clicked(),
                )
            });
            if sample {
                self.local_file(
                    "Needles.csv",
                    Ok(stitch_design::matching::THREAD_SAMPLE.as_bytes().to_vec()),
                );
            }
            if load && let Some(path) = FileDialog::new().add_filter("針位表", &["csv"]).pick_file()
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
        fold(
            ui,
            "brands",
            "品牌線卡 · 色差比對",
            lines[*id].title,
            false,
            |ui| {
                pad(ui, |ui| {
                    choices("brand", ui.available_width())
                        .selected_text(lines[*id].title)
                        .show_ui(ui, |ui| {
                            for (i, t) in lines.iter().enumerate() {
                                ui.selectable_value(id, i, t.title);
                            }
                        });
                });
                let line = &lines[*id];
                let (nearest, de) = line.nearest(spool.rgb);
                let mut target = None;
                fact(
                    ui,
                    &format!("{} 色", line.threads.len()),
                    format!("ΔE₀₀ {de:.2}"),
                );
                acts(ui, |ui| {
                    if ui
                        .button(format!("套用近似色　{}", nearest.number))
                        .on_hover_text(nearest.name)
                        .clicked()
                    {
                        target = Some(nearest)
                    }
                    if tool(ui, "thread", "整件比色與套用").clicked() {
                        match self.p.match_brand(*id) {
                            Ok(data) => self.bench.review = Some(assist::Review::color(data)),
                            Err(e) => self.status = Status::fail(e.to_string()),
                        }
                    }
                });
                text(ui, "", &mut self.desk.search, "搜尋線號、色名");
                let query = self.desk.search.to_lowercase();
                let found: Vec<_> = line
                    .threads
                    .iter()
                    .filter(|t| {
                        query.is_empty()
                            || t.number.to_lowercase().contains(&query)
                            || t.name.to_lowercase().contains(&query)
                    })
                    .collect();
                ScrollArea::vertical()
                    .id_salt("brand-list")
                    .max_height(4.5 * LINE)
                    .show_rows(ui, LINE, found.len(), |ui, range| {
                        for t in &found[range] {
                            let text = format!("{} {}", t.number, t.name);
                            let col = Color32::from_rgb(t.rgb[0], t.rgb[1], t.rgb[2]);
                            if desk::swatch(ui, col, &text, t.rgb == spool.rgb).clicked() {
                                target = Some(*t)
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
                if acts(ui, |ui| ui.button("另存品牌線卡 JSON").clicked()) {
                    let data = catalog(*id).and_then(|v| Ok(serde_json::to_vec_pretty(&v)?));
                    self.local_file("Threads.json", data)
                }
                self.bench.catalog = *id;
                small(ui, "螢幕近似色，請核對實體繡線。");
            },
        );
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
                p,
            ));
            self.status = "正在產生逐件樣張".into()
        }
    }
}

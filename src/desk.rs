use super::*;
use anyhow::ensure;
use stitch_design::production::Link;
#[derive(Default)]
pub(super) struct Desk {
    pub recovery: Option<PathBuf>,
    pub minutes: u32,
    pub next: f64,
    pub stamp: Option<u32>,
    pub design: usize,
    pub slot: usize,
    pub isolate: bool,
    pub drawing: bool,
    pub line: Line,

    pub print: bool,
    pub snap: bool,
    pub only_events: bool,
    pub edit_line: Option<usize>,
    pub patch: Option<(usize, std::ops::Range<usize>, Layer)>,
    pub pick: usize,
    pub speed: u32,
    pub pause: bool,
    pub chart: Vec<Spool>,
    pub search: String,
    pub margin: i32,
    pub multi: Vec<usize>,
    pub moving: Vec<(usize, i32, i32)>,
    pub anchor: Option<Pos2>,
}
fn color(s: &Spool) -> Color32 {
    let [r, g, b] = s.rgb;
    Color32::from_rgb(r, g, b)
}
pub(super) fn swatch(ui: &mut Ui, c: Color32, text: &str, selected: bool) -> Response {
    item(ui, Some(c), text, "", selected)
}
fn input(ui: &mut Ui, k: &str, s: &mut String) {
    row(ui, k, |ui| limited(ui, s, "", 164., 48));
}
fn spool_fields(ui: &mut Ui, s: &mut Spool) {
    row(ui, "繡線色", |ui| {
        hue(ui, &mut s.rgb);
        small(ui, s.hex());
    });
    num(ui, "針位", &mut s.needle, 0, 15, 0.2, "");
    note(ui, "0 表示未指定針位");
    let tail = format!("{} {}", s.brand, s.code);
    fold(
        ui,
        "thread-name",
        "色名、品牌與線號",
        tail.trim(),
        false,
        |ui| {
            input(ui, "色名", &mut s.name);
            input(ui, "品牌", &mut s.brand);
            input(ui, "線號", &mut s.code);
        },
    );
    let tail = format!("{} {}", s.material, s.weight);
    fold(
        ui,
        "thread-kind",
        "材質與粗細",
        tail.trim(),
        false,
        |ui| {
            input(ui, "材質", &mut s.material);
            input(ui, "粗細", &mut s.weight);
        },
    );
}
/// The usual thread colours, as many in a line as fit.
fn palette_ui(ui: &mut Ui, s: &mut Spool) {
    acts(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(5., 5.);
        for (rgb, name) in SWATCHES {
            let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            if chip(ui, col, rgb == s.rgb, name, 28.)
                .on_hover_text(name)
                .clicked()
            {
                s.rgb = rgb;
                s.name = name.to_string();
                s.code.clear();
                s.brand.clear();
                s.material.clear();
                s.weight.clear();
            }
        }
    });
}
impl Studio {
    fn owner(&self) -> Vec<(usize, usize)> {
        let mut pairs = vec![];
        for (i, l) in self.p.layers.iter().enumerate() {
            if l.points.is_empty() {
                continue;
            }
            for j in 0..l.parts() {
                if j > 0 || l.color || pairs.is_empty() {
                    pairs.push((i, j))
                }
            }
        }
        pairs
    }
    pub(super) fn slot_of(&self, i: usize) -> usize {
        self.owner()
            .iter()
            .rposition(|(a, b)| *a < i || (*a == i && *b == 0))
            .unwrap_or(0)
    }
    pub(super) fn film(&mut self, ui: &mut Ui) {
        if self.p.layers.is_empty() {
            note(ui, "新增文字或匯入圖案後，按這裡的物件編輯。");
            return;
        }
        let mut slot = 0;
        for (i, l) in self.p.layers.iter().enumerate() {
            if l.points.is_empty() {
                continue;
            }
            if i != 0 && l.color {
                slot += 1
            }
            let label = format!("{:02}　{}", i + 1, l.name);
            let state = [(l.locked, "鎖"), (l.hidden, "隱"), (l.group != 0, "組")];
            let tail: Vec<_> = state.iter().filter(|s| s.0).map(|s| s.1).collect();
            let r = item(
                ui,
                Some(self.thread_color(slot)),
                &label,
                &tail.join(" "),
                self.chosen == i || self.desk.multi.contains(&i),
            );
            if r.clicked() {
                if ui.input(|input| input.modifiers.shift) {
                    if self.desk.multi.is_empty() {
                        self.desk.multi.push(self.chosen);
                    }
                    if !self.desk.multi.contains(&i) {
                        self.desk.multi.push(i);
                    }
                } else {
                    self.desk.multi.clear();
                }
                self.bench.nodes = false;
                self.bench.drag = None;
                self.chosen = i;
                self.bench.range_key = None;
                self.bench.run = 1;
                self.point = 0;
                self.ctl.overwrite = false;
                self.desk.slot = slot;
                if self.tab == 0 {
                    if let Some((text, s)) = &l.recipe {
                        self.text = text.clone();
                        self.p.style = s.clone();
                        self.desk.design = if self.desk.multi.is_empty() { 0 } else { 1 };
                    } else {
                        self.desk.design = 1;
                    }
                }
            }
            slot += l.parts() - 1;
        }
        acts(ui, |ui| {
            if ui
                .button("複製")
                .on_hover_text("複製所有選取物件並偏移 1 mm")
                .clicked()
            {
                self.copy_set(false);
                self.paste_set();
            }
            if ui.button("往前").clicked() && self.chosen > 0 {
                self.swap(self.chosen - 1)
            }
            if ui.button("往後").clicked() && self.chosen + 1 < self.p.layers.len() {
                self.swap(self.chosen + 1)
            }
        });
    }
    fn swap(&mut self, to: usize) {
        if self.p.layers.get(to).is_none_or(|l| l.locked)
            || self.p.layers.get(self.chosen).is_none_or(|l| l.locked)
        {
            self.status = Status::hint("請先解鎖物件");
            return;
        }
        let mut ids: Vec<_> = (0..self.p.layers.len()).collect();
        ids.swap(self.chosen, to);
        self.checkpoint();
        if self.p.move_order(&ids).is_ok() {
            self.chosen = to;
            self.desk.slot = self.slot_of(to);
            self.desk.multi.clear();
            self.desk.edit_line = None;
            self.ctl.overwrite = false;
        }
    }
    pub(super) fn rail(&mut self, ui: &mut Ui, points: &Result<Vec<Point>>) {
        ui.horizontal(|ui| {
            if tool(ui, "thread", "換色順序").clicked() {
                self.tab = 3;
            }
            ScrollArea::horizontal().max_height(36.).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, t) in self.p.schedule(&self.p.layers).iter().enumerate().take(999) {
                        let col = color(t);
                        let ink = on_thread(col);
                        let txt = format!(
                            "{:02}   {}",
                            i + 1,
                            if t.code.is_empty() { &t.name } else { &t.code }
                        );
                        if ui
                            .add(Button::new(RichText::new(txt).strong().color(ink)).fill(col))
                            .on_hover_text("編輯這一色段")
                            .clicked()
                        {
                            self.desk.slot = i;
                            if let Some(&(idx, _)) = self.owner().get(i) {
                                self.chosen = idx;
                                self.desk.multi.clear();
                                self.ctl.overwrite = false;
                            }
                            self.tab = 3
                        }
                    }
                    if self.p.layers.is_empty() {
                        small(ui, "加入物件後顯示線序");
                    }
                });
            });
        });
        if let Ok(v) = points {
            let a = stats(v);
            let (w, h) = a.size();
            ui.label(
                RichText::new(format!(
                    "{w:.1} × {h:.1} mm　　{} 落針　　{} 跳針　　{} 換色",
                    a.stitches, a.jumps, a.changes
                ))
                .color(muted(ui)),
            );
        }
    }
    pub(super) fn properties(&mut self, ui: &mut Ui) {
        let locked = self.selected().iter().any(|&i| self.p.layers[i].locked);
        if locked {
            card(ui, |ui| note(ui, "物件已鎖定，請到「物件」解除鎖定。"));
        } else {
            self.sizing(ui);
        }
        group(ui, "更多調整", |ui| {
            if !locked {
                self.rebuild_options(ui);
            }
            fold(
                ui,
                "contour",
                "輪廓、節點與特殊工法",
                "",
                false,
                |ui| self.workshop(ui),
            );
            if self.p.layers.get(self.chosen).is_some_and(|l| !l.locked) {
                self.nodes(ui);
            }
            if locked {
                return;
            }
            self.align_tools(ui);
            acts(ui, |ui| {
                if tool(ui, "thread", "編輯物件線色").clicked() {
                    self.tab = 3;
                    self.desk.slot = self.slot_of(self.chosen);
                }
            });
        });
    }
    pub(super) fn color_list(&mut self, ui: &mut Ui) {
        let t = self.p.schedule(&self.p.layers);
        let owners = self.owner();
        self.desk.slot = self.desk.slot.min(t.len().saturating_sub(1));
        let tail = if t.is_empty() {
            String::new()
        } else {
            format!("{} 段", t.len())
        };
        group_with(ui, "換色順序", &tail, |ui| {
            if t.is_empty() {
                note(ui, "請先在圖文打版加入作品");
                return;
            }
            ScrollArea::vertical()
                .id_salt("slots")
                .max_height(6.5 * LINE)
                .show_rows(ui, LINE, t.len(), |ui, range| {
                    for i in range {
                        let s = &t[i];
                        let n = if s.needle > 0 {
                            format!("針 {}", s.needle)
                        } else {
                            "待配".into()
                        };
                        let name = if s.name.is_empty() { &s.code } else { &s.name };
                        let label = format!("{:02}　{name}", i + 1);
                        if item(ui, Some(color(s)), &label, &n, i == self.desk.slot).clicked() {
                            self.desk.slot = i;
                            self.chosen = owners[i].0;
                            self.desk.multi.clear();
                            self.ctl.overwrite = false;
                            self.progress = 1.;
                        }
                    }
                });
            switch(ui, &mut self.desk.isolate, "只亮顯選取色段");
        });
        if t.is_empty() {
            return;
        }
        self.color_editor(ui);
        group(ui, "明細與工具", |ui| {
            fold(ui, "section", "色段明細與 CSV", "", false, |ui| {
                self.section_info(ui)
            });
            fold(ui, "breaks", "物件換色", "", false, |ui| {
                self.color_breaks(ui)
            });
            fold(ui, "chart", "品牌線卡與常用線庫", "", false, |ui| {
                self.thread_chart(ui)
            });
            fold(ui, "palette", "配線工具與檔案", "", false, |ui| {
                acts(ui, |ui| self.palette_files(ui, &t, &owners));
            });
        });
    }
    fn palette_files(&mut self, ui: &mut Ui, t: &[Spool], owners: &[(usize, usize)]) {
        if ui
            .button("自動分配針位")
            .on_hover_text("同一款線使用相同針位，重新分配所有針位")
            .clicked()
        {
            let mut unique = vec![];
            let mut nums = vec![];
            for mut s in t.iter().cloned() {
                s.needle = 0;
                let n = unique.iter().position(|a| a == &s).unwrap_or_else(|| {
                    unique.push(s);
                    unique.len() - 1
                });
                nums.push(n + 1)
            }
            if unique.len() > 15 {
                self.status = Status::hint("超過 15 款繡線，請手動規劃")
            } else {
                self.checkpoint();
                for ((i, j), n) in owners.iter().copied().zip(nums) {
                    self.p.layers[i].inks[j].needle = n as u8;
                }
                self.p.sync_colors();
                self.status = Status::done("已按不同繡線分配針位，請核對面板");
            }
        }
        if ui.button("儲存配線表").clicked() {
            self.local_file(
                "Palette.json",
                serde_json::to_vec_pretty(&t).map_err(Into::into),
            );
        }
        if ui.button("載入配線表").clicked()
            && let Some(path) = FileDialog::new()
                .add_filter("配線表", &["json"])
                .pick_file()
        {
            let data = (|| -> Result<Vec<Spool>> {
                ensure!(std::fs::metadata(&path)?.len() < 1_000_000, "配線表過大");
                let a: Vec<Spool> = serde_json::from_slice(&std::fs::read(path)?)?;
                ensure!(
                    a.len() == owners.len() && a.iter().all(Spool::valid),
                    "色段數或線號格式不符"
                );
                Ok(a)
            })();
            match data {
                Ok(a) => {
                    self.checkpoint();
                    for ((i, j), thread) in owners.iter().copied().zip(a) {
                        self.p.layers[i].inks[j] = thread
                    }
                    self.p.sync_colors();
                    self.status = Status::done("已按色段套用配線表")
                }
                Err(e) => self.status = Status::fail(e.to_string()),
            }
        }
    }
    fn color_editor(&mut self, ui: &mut Ui) {
        let owners = self.owner();
        let Some(&(i, j)) = owners.get(self.desk.slot) else {
            card(ui, |ui| note(ui, "尚無色段"));
            return;
        };
        let mut next = self.p.layers[i].inks[j].clone();
        let source = format!("來源　{}", self.p.layers[i].name);
        let head = format!("設定顏色　{:02}", self.desk.slot + 1);
        group_with(ui, &head, &source, |ui| spool_fields(ui, &mut next));
        group(ui, "常用繡線色", |ui| palette_ui(ui, &mut next));
        if next != self.p.layers[i].inks[j] {
            self.checkpoint();
            self.p.layers[i].inks[j] = next;
            self.p.sync_colors()
        }
    }
    fn section_info(&mut self, ui: &mut Ui) {
        note(ui, "線號和針位保存在專案與樣張。DST 只記錄換色。");
        if let Ok(v) = &*self.flow(false) {
            let info = sheet::inspect(v, self.p.trim, &self.p.profile);
            if let Some(s) = info.sections.get(self.desk.slot) {
                fact(ui, "落針", s.stitches.to_string());
                fact(ui, "線跡", format!("{:.1} mm", s.length));
                fact(ui, "指令", format!("{} 至 {}", s.start, s.end));
            }
            if acts(ui, |ui| ui.button("另存顏色明細 CSV").clicked()) {
                self.local_file(
                    "Threads.csv",
                    sheet::thread_csv(&self.p.schedule(&self.p.layers), &info),
                );
            }
        }
    }
    fn color_breaks(&mut self, ui: &mut Ui) {
        let mut toggle = None;
        for (k, l) in self.p.layers.iter().enumerate().skip(1) {
            let mut sep = l.color;
            if switch(ui, &mut sep, &format!("{} 前換色", l.name)).changed() {
                toggle = Some((k, sep))
            }
        }
        if let Some((k, b)) = toggle {
            self.checkpoint();
            let l = &mut self.p.layers[k];
            l.color = b;
            if b && !l.inks.is_empty() {
                l.inks[0] = Spool::new(self.desk.slot + 1)
            }
            self.p.sync_colors();
            self.desk.slot = self.slot_of(k);
        }
    }
    pub(super) fn batch_colors(&mut self, ui: &mut Ui) {
        fold(ui, "name-thread", "姓名繡線與針位", "", false, |ui| {
            if !self.p.layers.is_empty() {
                switch(ui, &mut self.p.profile.batch_change, "姓名前換色");
            }
            if self.p.layers.is_empty() || self.p.profile.batch_change {
                let i = self.p.threads.len();
                let spool = self.p.batch_spool.get_or_insert_with(|| Spool::new(i));
                spool_fields(ui, spool);
                head(ui, "常用繡線色");
                palette_ui(ui, spool);
            } else {
                note(ui, "沿用最後一色");
            }
        });
    }

    pub(super) fn route_list(&mut self, ui: &mut Ui) {
        group(ui, "車縫順序", |ui| self.film(ui));
        group(ui, "物件間走線", |ui| {
            if let Some(l) = self.p.layers.get_mut(self.chosen) {
                if self.chosen == 0 {
                    note(ui, "第一個物件從原點移框");
                } else if l.color || l.original.is_some() {
                    note(ui, "換色或匯入 DST 前保留切線");
                } else {
                    let ways = [
                        (Link::Trim, "切線後移框"),
                        (Link::Auto, "按距離自動切線"),
                        (Link::Jump, "跳針移框"),
                        (Link::Sew, "平針連接"),
                    ];
                    pick(ui, &mut l.link, &ways);
                    note(ui, "連接到下一物件的進入點。請檢查跨區走線。");
                }
            }
            let c = &mut self.p.profile;
            num(ui, "切線下限", &mut c.min_trim, 0.1, 100., 0.1, " mm");
            num(ui, "連接針距", &mut c.bridge, 0.5, 10., 0.1, " mm");
            acts(ui, |ui| {
                if ui.button("同色物件依距離切線").clicked() {
                    self.checkpoint();
                    for l in self.p.layers.iter_mut().skip(1) {
                        if !l.color && l.original.is_none() {
                            l.link = Link::Auto
                        }
                    }
                }
            });
            fold(ui, "arrange", "自動安排順序", "", false, |ui| {
                note(ui, "鎖定、群組、多色、手改與 DST 會留在原位，請重看疊繡。");
                acts(ui, |ui| {
                    if ui.button("同色內縮短移框").clicked() {
                        self.optimize(false)
                    }
                    if ui.button("按線色集中物件").clicked() {
                        self.optimize(true)
                    }
                });
            });
        });
    }
    fn optimize(&mut self, group: bool) {
        let mut p = self.p.clone();
        match p.arrange(group) {
            Ok((a, b)) => {
                self.checkpoint();
                self.p = p;
                self.chosen = 0;
                self.desk.multi.clear();
                self.desk.edit_line = None;
                self.status = format!("移框 {a:.1} → {b:.1} mm，請核對疊繡順序。").into();
            }
            Err(e) => self.status = Status::fail(e.to_string()),
        }
    }
    pub(super) fn line_editor(&mut self, ui: &mut Ui) {
        if self.desk.drawing {
            self.line_settings(ui);
            return;
        }
        group(ui, "線屬性", |ui| {
            note(ui, "在畫布點選轉折點，完成後產生落針。");
            if let Some(l) = self.p.layers.get(self.chosen)
                && let Some(line) = l.line.clone()
                && !l.locked
            {
                let name = if l.modified {
                    "由原走線重建副本"
                } else {
                    "編輯原走線"
                };
                if acts(ui, |ui| ui.button(name).clicked()) {
                    self.desk.line = line;
                    self.desk.edit_line = (!l.modified).then_some(self.chosen);
                    if l.modified {
                        for p in &mut self.desk.line.knots {
                            p[0] += l.x;
                            p[1] += l.y;
                        }
                    }
                    self.desk.drawing = true;
                }
            }
        });
        if let Some(layer) = self.p.layers.get(self.chosen) {
            group(ui, "由選取物件建立外框", |ui| {
                row(ui, "外擴", |ui| {
                    let value = DragValue::new(&mut self.desk.margin)
                        .range(0..=500)
                        .suffix(" × 0.1 mm");
                    field(ui, value, 124.);
                });
                acts(ui, |ui| {
                    for (name, oval) in [("矩形框", false), ("橢圓框", true)] {
                        if ui.button(name).clicked() {
                            match Line::border(layer, self.desk.margin, oval) {
                                Ok(l) => {
                                    self.desk.drawing = true;
                                    self.desk.edit_line = None;
                                    self.desk.line = l;
                                }
                                Err(e) => self.status = Status::fail(e.to_string()),
                            }
                        }
                    }
                });
            });
        }
        if let Ok(v) = &*self.flow(false) {
            self.summary(ui, v);
        }
        if dock(ui, |ui| primary(ui, "＋  手畫走線")) {
            self.desk.drawing = true;
            self.desk.line = Line::default();
            self.desk.edit_line = None;
            self.progress = 1.;
        }
    }
    fn line_settings(&mut self, ui: &mut Ui) {
        let patch = self.desk.patch.as_ref().map(|p| p.1.clone());
        group(ui, "線屬性", |ui| {
            if let Some(r) = &patch {
                good(ui, format!("原段編輯　{}–{} 針", r.start + 1, r.end));
                note(ui, "保留兩端針點。套用不增加物件，切換頁籤取消編輯。");
            }
            note(ui, "點畫布加節點，右鍵退一點。藍點為起針。");
            let line = &mut self.desk.line;
            let kinds = [(0, "平針"), (1, "三針"), (2, "往返"), (3, "斜包針")];
            pick(ui, &mut line.mode, &kinds);
            num(ui, "針距", &mut line.step, 0.3, 10., 0.1, " mm");
            if line.mode == 3 {
                num(ui, "包針寬", &mut line.width, 0.3, 10., 0.1, " mm");
                row(ui, "轉角", |ui| {
                    let labels = ["自動", "收尖", "分角", "斜接"];
                    let on = Some(line.corner as usize);
                    if let Some(n) = strip(ui, on, &labels, f32::INFINITY) {
                        line.corner = n as u8;
                    }
                });
                num(ui, "端部封口", &mut line.caps, 0, 6, 0.2, " 組");
                let foam = acts(ui, |ui| {
                    ui.button("泡棉試樣 · 自動封口")
                        .on_hover_text("依寬度與端部長度設定封口組數，針距改為 0.3 mm。")
                        .clicked()
                });
                if foam {
                    match line.foam() {
                        Ok(v) => {
                            *line = v;
                            self.status = Status::done(format!(
                                "已設 0.3 mm 針距，兩端各 {} 組。請先檢查材料。",
                                line.caps
                            ))
                        }
                        Err(e) => self.status = Status::fail(e.to_string()),
                    }
                }
                note(ui, "限開放走線。請確認針距與泡棉厚度。");
            }
            num(ui, "起訖鎖針", &mut line.lock, 0, 5, 0.2, " 回");
            if line.lock > 0 {
                num(ui, "鎖針距", &mut line.lock_len, 0.2, 3., 0.1, " mm");
            }
            switch(ui, &mut self.desk.snap, "吸附 1 mm");
            switch(ui, &mut line.smooth, "平滑曲線");
            switch(ui, &mut line.closed, "封閉路線");
            acts(ui, |ui| {
                if ui.button("交換起訖").clicked() {
                    self.desk.line.knots.reverse()
                }
                if ui.button("儲存針法").clicked() {
                    self.local_file("Run.json", self.desk.line.preset())
                }
                if ui.button("套用預設").clicked()
                    && let Some(path) = FileDialog::new().add_filter("針法", &["json"]).pick_file()
                {
                    let r = (|| -> Result<()> {
                        ensure!(std::fs::metadata(&path)?.len() < 4096, "針法檔過大");
                        self.desk.line.apply_preset(&std::fs::read(path)?)
                    })();
                    self.notify(r, "已套用針法並保留節點");
                }
            });
        });
        let count = self.desk.line.knots.len();
        let tail = format!("{count} 點");
        group_with(ui, "節點", &tail, |ui| {
            let line = &mut self.desk.line;
            if count > 0 {
                self.desk.pick = self.desk.pick.min(count - 1);
                let mut n = self.desk.pick + 1;
                row(ui, "節點", |ui| {
                    small(ui, format!("/ {count}"));
                    entry(ui, &mut n, 1, count, 0.2, "");
                });
                self.desk.pick = n - 1;
                let [x, y] = &mut line.knots[self.desk.pick];
                pair(ui, "位置 · 0.1 mm", x, y);
            }
            acts(ui, |ui| {
                if count > 0 && ui.button("刪除這一點").clicked() {
                    line.knots.remove(self.desk.pick);
                }
                if ui.button("退一點").clicked() {
                    line.knots.pop();
                }
            });
        });
        let built = self.desk.line.build();
        let (mut apply, mut cancel) = (false, false);
        dock(ui, |ui| {
            let why = match &built {
                Ok(l) => {
                    small(ui, format!("{} 次落針", stats(&l.points).stitches));
                    String::new()
                }
                Err(e) => {
                    caution(ui, e.to_string());
                    e.to_string()
                }
            };
            let name = if self.desk.patch.is_some() {
                "替換原針段"
            } else if self.desk.edit_line.is_some() {
                "套用原走線"
            } else {
                "完成走線"
            };
            ui.add_enabled_ui(built.is_ok(), |ui| apply = primary_or(ui, name, &why));
            cancel = ui.button("取消繪製").clicked();
        });
        if apply && let Ok(l) = built {
            self.finish_line(l);
        }
        if cancel {
            self.desk.patch = None;
            self.desk.edit_line = None;
            self.desk.drawing = false;
            self.desk.line = Line::default();
        }
    }
    fn finish_line(&mut self, mut l: Layer) {
        if let Some((id, range, source)) = &self.desk.patch {
            if self.p.layers.get(*id) != Some(source) {
                self.status = Status::hint("原物件已變更，請取消再選取");
                return;
            }
            match source
                .patch_line(range.clone(), &self.desk.line)
                .and_then(|v| self.p.checked_patch(*id, v))
            {
                Ok(project) => {
                    self.chosen = *id;
                    self.checkpoint();
                    self.p = project;
                    self.desk.patch = None;
                    self.bench.range_key = None;
                    self.tab = 0;
                    self.desk.design = 3;
                    self.status = Status::done("已替換原針段，換色與移框保留");
                }
                Err(e) => {
                    self.status = Status::fail(e.to_string());
                    return;
                }
            }
        } else if let Some(i) = self.desk.edit_line {
            if let Some(old) = self.p.layers.get(i)
                && old.line.is_some()
                && !old.modified
                && !old.locked
            {
                l.keep_properties(old);
                self.checkpoint();
                self.p.layers[i] = l;
            } else {
                self.status = Status::hint("來源物件已變更，請重新選取");
                return;
            }
        } else {
            self.checkpoint();
            self.chosen = self.p.layers.len();
            self.p.layers.push(l);
        }
        self.desk.edit_line = None;
        self.desk.drawing = false;
        self.desk.line = Line::default();
        self.progress = 1.;
    }
    pub(super) fn draw_line(
        &mut self,
        r: &Response,
        paint: &Painter,
        mid: Pos2,
        k: f32,
        v: &[Point],
    ) {
        if !self.desk.drawing || self.nav.connections {
            let mut start = mid;
            for p in v {
                let q = mid + vec2(p.x as f32, -p.y as f32) * k / 10.;
                if p.op == Kind::Jump && q.distance(start) > 15. && self.jumps {
                    let d = q - start;
                    paint.arrow(
                        start + d * 0.4,
                        d.normalized() * 12.,
                        Stroke::new(1.5_f32, ORANGE),
                    );
                }
                start = q;
            }
            return;
        }
        let shift = self
            .desk
            .edit_line
            .and_then(|i| self.p.layers.get(i))
            .map(|l| [l.x, l.y])
            .unwrap_or_default();
        let pos = |[x, y]: [i32; 2]| {
            mid + vec2((x + shift[0]) as f32, -((y + shift[1]) as f32)) * k / 10.
        };
        if r.clicked()
            && let Some(q) = r.interact_pointer_pos()
        {
            let step = if self.desk.snap { 10. } else { 1. };
            let coord = |v: f32| ((v * 10. / k / step).round() * step) as i32;
            let t = [coord(q.x - mid.x) - shift[0], coord(mid.y - q.y) - shift[1]];
            if self.desk.line.knots.last() != Some(&t) && self.desk.line.knots.len() < 10000 {
                self.desk.line.knots.push(t);
                self.desk.pick = self.desk.line.knots.len() - 1;
            }
        }
        if r.secondary_clicked() {
            self.desk.line.knots.pop();
        }
        let line = &self.desk.line;
        if let Ok(l) = line.build() {
            for pair in l.points.windows(2) {
                paint.line_segment(
                    [pos([pair[0].x, pair[0].y]), pos([pair[1].x, pair[1].y])],
                    Stroke::new(1.8_f32, FG),
                );
            }
        }
        if let Some(p) = line.knots.last()
            && let Some(q) = r.hover_pos()
        {
            paint.line_segment([pos(*p), q], Stroke::new(1_f32, MUTED));
        }
        for (i, &p) in line.knots.iter().enumerate() {
            paint.circle_filled(pos(p), 4., if i == 0 { CYAN } else { ORANGE });
            if i == self.desk.pick {
                paint.circle_stroke(pos(p), 7., Stroke::new(1_f32, FG));
            }
        }
    }
    pub(super) fn records(&mut self, ui: &mut Ui) {
        // The list fills the panel, so the panel itself does not have to scroll.
        let used = ui.cursor().top() - ui.max_rect().top();
        let mut room = ui.clip_rect().height() - used - 146.;
        let list_of = |v: &[Point], only: bool| -> Vec<(usize, Point)> {
            let all = v.iter().copied().enumerate();
            all.filter(|(_, p)| !only || p.op != Kind::Sew).collect()
        };
        group(ui, "下針點明細", |ui| {
            if let Some(i) = self.bench.link
                && i < self.p.layers.len()
            {
                room -= 46.;
                if acts(ui, |ui| {
                    ui.button(format!("編輯第 {} 件接線", i + 1)).clicked()
                }) {
                    self.chosen = i;
                    self.tab = 4;
                    self.nav.connections = true;
                    self.bench.link = None;
                }
            }
            switch(ui, &mut self.desk.only_events, "只看換色與跳針");
            let points = self.flow(false);
            let Ok(v) = &*points else { return };
            let list = list_of(v, self.desk.only_events);
            note(ui, "序號　動作　 X / Y（mm）");
            ScrollArea::vertical()
                .id_salt("records")
                .max_height(room.max(200.))
                .auto_shrink([false, true])
                .show_rows(ui, LINE, list.len(), |ui, range| {
                    for (n, p) in &list[range] {
                        let on = self.ctl.hotspot == Some(*n);
                        let label = format!("{}　{}", n + 1, sheet::action(p));
                        let at = format!("{:.1} / {:.1}", p.x as f32 / 10., p.y as f32 / 10.);
                        if item(ui, None, &label, &at, on).clicked() {
                            self.locate(*n, v.len());
                        }
                    }
                });
        });
    }

    pub(super) fn machine(&mut self, ui: &mut Ui) {
        let before = (self.p.hoop, self.p.trim, self.p.profile.clone());
        group_with(ui, "機器設定", "Tajima　TEMX-C1501", |ui| {
            pad(ui, |ui| {
                small(ui, "可繡區 · 寬 × 高（mm）");
                ui.horizontal(|ui| {
                    let wide = (ui.available_width() - 32.) / 2.;
                    let [w, h] = &mut self.p.hoop;
                    field(ui, DragValue::new(w).range(1.0..=1000.), wide);
                    ui.label("×");
                    field(ui, DragValue::new(h).range(1.0..=1000.), wide);
                });
            });
            let shapes = [(false, "矩形框"), (true, "橢圓框")];
            pick(ui, &mut self.p.profile.oval, &shapes);
            self.exclusion_ui(ui);
            let c = &mut self.p.profile;
            let tail = format!("{:.1} mm", c.inset);
            fold(ui, "inset", "安全內縮與框中心", &tail, false, |ui| {
                num(ui, "內縮", &mut c.inset, 0., 200., 0.1, " mm");
                let [x, y] = &mut c.frame_center;
                pair(ui, "框中心相對原點 · 0.1 mm", x, y);
            });
            num(ui, "切線連跳", &mut self.p.trim, 1, 9, 0.2, " 筆");
            note(ui, "僅展開新增的切線指令，結束回原點。");
        });
        let c = &mut self.p.profile;
        group(ui, "輸出方向與定位", |ui| {
            note(ui, "僅改變機台輸出，原稿保持原方向。");
            let turns = [(0, "原向"), (1, "左 90°"), (2, "180°"), (3, "右 90°")];
            pick(ui, &mut c.angle, &turns);
            switch(ui, &mut c.mirror_x, "左右鏡射");
            switch(ui, &mut c.mirror_y, "上下鏡射");
            switch(ui, &mut c.center, "落針範圍置中");
            let [x, y] = &mut c.offset;
            pair(ui, "偏移 · 0.1 mm，旋轉後套用", x, y);
            if acts(ui, |ui| tool(ui, "reset", "重設定位").clicked()) {
                c.angle = 0;
                c.mirror_x = false;
                c.mirror_y = false;
                c.center = false;
                c.offset = [0, 0];
            }
        });
        group(ui, "車縫選項", |ui| {
            num(ui, "色段上限", &mut c.max_colors, 1, 999, 1., " 段");
            switch(ui, &mut c.require_needles, "檢查漏配與針位衝突");
            num(ui, "連繡估算", &mut c.copies, 1, 9999, 1., " 件");
            fold(ui, "supply", "備線與工時校正", "", false, |ui| {
                for (label, value, min, max, unit) in [
                    ("布厚", &mut c.fabric_mm, 0., 20., " mm"),
                    ("耗損", &mut c.waste, 0., 200., " %"),
                    ("線尾", &mut c.tail_mm, 0., 500., " mm"),
                    ("準備", &mut c.setup_secs, 0., 3600., " 秒"),
                    ("換件", &mut c.exchange_secs, 0., 3600., " 秒"),
                    ("效率", &mut c.efficiency, 1., 100., " %"),
                ] {
                    num(ui, label, value, min, max, 0.1, unit);
                }
                note(ui, "按落針數、布厚、段數與切線估算，請依試繡耗用校正。");
            });
            fold(
                ui,
                "timing",
                "針距提示及時間估算",
                "",
                false,
                |ui| {
                    note(ui, "只用於統計，不改變原始針點或面板速度。");
                    for (name, v) in [
                        ("最短針距", &mut c.min_stitch),
                        ("最長針距", &mut c.max_stitch),
                        ("跳針距離", &mut c.jump),
                    ] {
                        num(ui, name, v, 0.1, 12.1, 0.1, " mm");
                    }
                    for (name, v) in [("高速", &mut c.speed), ("慢速", &mut c.slow)] {
                        num(ui, name, v, 1, 3000, 10., " 針/分");
                    }
                    for (name, v) in [
                        ("切線延時", &mut c.trim_secs),
                        ("換色延時", &mut c.change_secs),
                    ] {
                        num(ui, name, v, 0., 600., 0.5, " 秒");
                    }
                },
            );
            if self.tab != 1 {
                fold(ui, "card", "樣張資料", "", false, |ui| {
                    input(ui, "名稱", &mut c.title);
                    input(ui, "作者", &mut c.author);
                    input(ui, "備註", &mut c.notes);
                });
            }
        });
        if before.0 != self.p.hoop || before.1 != self.p.trim || before.2 != *c {
            self.confirmed = false;
            self.ctl.preview = None;
        }
    }
    pub(super) fn summary(&mut self, ui: &mut Ui, v: &[Point]) {
        if v.is_empty() {
            return;
        }
        let c = &self.p.profile;
        let info = sheet::inspect(v, self.p.trim, c);
        let threads = self.p.schedule(&self.p.layers);
        let sum = |f: fn(&sheet::Section) -> f64| info.sections.iter().map(f).sum::<f64>() / 1000.;
        let facts = [
            ("線跡".into(), format!("{:.2} m", sum(|s| s.length))),
            ("移框".into(), format!("{:.2} m", sum(|s| s.travel))),
            (
                format!("短針 < {:.1} mm", c.min_stitch),
                format!("{} 處", info.small),
            ),
            ("長針".into(), format!("{} 處", info.large)),
            ("長跳".into(), format!("{} 處", info.far)),
            (
                "備線".into(),
                format!("{:.2} m", info.supply * c.copies as f64 / 1000.),
            ),
            (
                format!("估計 {} 件", c.copies),
                format!("{:.1} 分鐘", info.total_seconds / 60.),
            ),
        ];
        group(ui, "車縫明細", |ui| {
            pad(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                for (name, value) in facts {
                    fact(ui, &name, value);
                }
            });
            if !self.ctl.review {
                return;
            }
            fold(ui, "threads", "換色順序與針位", "", false, |ui| {
                for (i, s) in threads.iter().enumerate() {
                    let name = format!("{}　{} {}", i + 1, s.name, s.code);
                    item(
                        ui,
                        Some(color(s)),
                        &name,
                        &format!("針位 {}", s.needle),
                        false,
                    );
                }
            });
            acts(ui, |ui| {
                if ui
                    .button("繡花樣張 · 可列印 HTML")
                    .on_hover_text("Ctrl / ⌘ P")
                    .clicked()
                {
                    self.desk.print = true;
                }
                if ui.button("顏色明細").clicked() {
                    self.local_file("Threads.csv", sheet::thread_csv(&threads, &info));
                }
                if ui.button("下針點明細").clicked() {
                    self.local_file("Stitches.csv", sheet::stitch_csv(v));
                }
            });
        });
    }
    pub(super) fn local_file(&mut self, name: &str, data: Result<Vec<u8>>) {
        match data {
            Ok(bytes) => {
                if let Some(path) = FileDialog::new().set_file_name(name).save_file() {
                    let ext = std::path::Path::new(name)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("dat");
                    self.notify(
                        save_picked(&path, ext, &bytes),
                        "已另存本機資料，請妥善保存",
                    )
                }
            }
            Err(e) => self.status = Status::fail(e.to_string()),
        }
    }
    pub(super) fn batch_review(&mut self, ui: &mut Ui) {
        let list: Vec<_> = (0..self.p.rows.len())
            .filter(|&i| self.p.rows[i].selected && !self.p.rows[i].done)
            .collect();
        let mut selected = None;
        group_with(
            ui,
            "輸出選取工單",
            &format!("{} 件", list.len()),
            |ui| {
                note(ui, "將重新預檢所有勾選的未完成列，含篩選隱藏列。");
                ScrollArea::vertical().max_height(5.5 * LINE).show_rows(
                    ui,
                    LINE,
                    list.len(),
                    |ui, range| {
                        for &i in &list[range] {
                            let r = &self.p.rows[i];
                            let name = format!("{}　{}", r.code, r.name);
                            if item(ui, None, &name, &r.issue, self.desk.pick == i).clicked() {
                                selected = Some(i);
                            }
                        }
                    },
                );
            },
        );
        if let Some(i) = selected {
            self.desk.pick = i;
            self.ctl.preview = None
        }
        if self.ctl.preview.is_none()
            && let Some((i, r)) = self
                .p
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.selected && !r.done)
                .min_by_key(|(i, _)| *i != self.desk.pick)
        {
            self.desk.pick = i;
            match self
                .font()
                .and_then(|f| self.p.compose(r, f))
                .and_then(|(b, _)| read(&b))
            {
                Ok(d) => self.ctl.preview = Some((i, d.points)),
                Err(e) => {
                    ui.colored_label(warn(ui), e.to_string());
                }
            }
        }
        if let Some((i, v)) = self.ctl.preview.take()
            && self.p.rows.get(i).is_some_and(|r| r.selected && !r.done)
        {
            self.canvas(ui, &v);
            self.ctl.preview = Some((i, v));
        }
    }
    pub(super) fn desk_dialogs(&mut self, _ctx: &eg::Context) {
        if std::mem::take(&mut self.desk.print) {
            if self.tab == 1 {
                self.proof_dialog();
                return;
            }
            let data = self
                .p
                .planned(&self.p.layers)
                .and_then(|p| expand(&p, self.p.trim))
                .and_then(|v| {
                    sheet::card(
                        &v,
                        &self.p.schedule(&self.p.layers),
                        &self.code,
                        &self.p.profile,
                        self.p.trim,
                        self.p.hoop,
                    )
                });
            self.local_file("Design.html", data);
        }
    }
}

fn bounds(l: &Layer) -> Option<[i32; 4]> {
    let mut b = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for p in l.points.iter().filter(|p| p.op == Kind::Sew) {
        b = [
            b[0].min(p.x + l.x),
            b[1].min(p.y + l.y),
            b[2].max(p.x + l.x),
            b[3].max(p.y + l.y),
        ]
    }
    (b[0] <= b[2]).then_some(b)
}
impl Studio {
    pub(super) fn selected(&self) -> Vec<usize> {
        let groups: Vec<_> = self
            .desk
            .multi
            .iter()
            .chain([&self.chosen])
            .filter_map(|i| self.p.layers.get(*i))
            .map(|l| l.group)
            .filter(|g| *g != 0)
            .collect();
        self.p
            .layers
            .iter()
            .enumerate()
            .filter(|(i, l)| {
                *i == self.chosen || self.desk.multi.contains(i) || groups.contains(&l.group)
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub(super) fn group(&mut self, clear: bool) {
        let ids = self.selected();
        if ids.iter().any(|&i| self.p.layers[i].locked) {
            self.status = Status::hint("請先解鎖群組物件");
            return;
        }
        if ids.len() < 2 {
            return;
        }
        let id = if clear {
            0
        } else {
            self.p
                .layers
                .iter()
                .map(|l| l.group)
                .max()
                .unwrap_or_default()
                .saturating_add(1)
        };
        self.checkpoint();
        for i in ids {
            self.p.layers[i].group = id
        }
        self.desk.multi.clear();
    }
    fn align_tools(&mut self, ui: &mut Ui) {
        let ids = self.selected();
        if ids.len() < 2 {
            head(ui, "Shift 點選多件，可一起移動及對齊。");
            return;
        }
        row(ui, &format!("選取 {} 件", ids.len()), |ui| {
            if ui.button("解散").clicked() {
                self.group(true)
            }
            if ui.button("群組").clicked() {
                self.group(false)
            }
        });
        acts(ui, |ui| {
            for (n, label) in ["靠左", "靠右", "靠上", "靠下", "水平居中", "垂直居中"]
                .iter()
                .enumerate()
            {
                if ui.button(*label).clicked()
                    && let Some(a) = bounds(&self.p.layers[self.chosen])
                {
                    self.checkpoint();
                    for &i in &ids {
                        let l = &mut self.p.layers[i];
                        if let Some(b) = bounds(l) {
                            match n {
                                0 => l.x += a[0] - b[0],
                                1 => l.x += a[2] - b[2],
                                2 => l.y += a[3] - b[3],
                                3 => l.y += a[1] - b[1],
                                4 => l.x += (a[0] + a[2] - b[0] - b[2]) / 2,
                                _ => l.y += (a[1] + a[3] - b[1] - b[3]) / 2,
                            }
                            l.x = l.x.clamp(-9999, 9999);
                            l.y = l.y.clamp(-9999, 9999);
                        }
                    }
                }
            }
        });
    }
    pub(super) fn select_canvas(&mut self, r: &Response, paint: &Painter, mid: Pos2, k: f32) {
        let box_for = |l: &Layer| {
            bounds(l).map(|[x, y, u, v]| {
                Rect::from_min_max(
                    mid + vec2(x as f32, -v as f32) * k / 10.,
                    mid + vec2(u as f32, -y as f32) * k / 10.,
                )
                .expand(5.)
            })
        };
        if r.clicked() || r.drag_started() {
            self.desk.moving.clear();
            let q = r
                .ctx
                .input(|i| i.pointer.press_origin())
                .or_else(|| r.interact_pointer_pos());
            if let Some(q) = q {
                let pick = self
                    .p
                    .layers
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, l)| !l.hidden && box_for(l).is_some_and(|b| b.contains(q)))
                    .map(|(i, _)| i);
                if let Some(i) = pick {
                    self.nav.files = false;
                    if r.ctx.input(|i| i.modifiers.shift) {
                        if self.desk.multi.is_empty() {
                            self.desk.multi.push(self.chosen)
                        }
                        if !self.desk.multi.contains(&i) {
                            self.desk.multi.push(i)
                        }
                    } else if !r.drag_started() || !self.selected().contains(&i) {
                        self.desk.multi.clear()
                    }
                    self.chosen = i;
                    self.point = 0;
                    self.ctl.overwrite = false;
                    self.desk.slot = self.slot_of(i);
                    if let Some((t, s)) = &self.p.layers[i].recipe {
                        self.text = t.clone();
                        self.p.style = s.clone();
                        self.desk.design = 0
                    } else {
                        self.desk.design = 1
                    }
                    if self.selected().len() > 1 {
                        self.desk.design = 1;
                    }
                    if r.drag_started()
                        && !self.selected().iter().any(|&id| self.p.layers[id].locked)
                    {
                        self.checkpoint();
                        self.desk.anchor = Some(q);
                        self.desk.moving = self
                            .selected()
                            .into_iter()
                            .map(|i| (i, self.p.layers[i].x, self.p.layers[i].y))
                            .collect();
                    }
                } else {
                    self.desk.multi.clear();
                }
            }
        }
        if r.dragged() {
            if self.desk.moving.is_empty() {
                self.pan += r.drag_delta()
            } else if let (Some(p), Some(start)) = (r.interact_pointer_pos(), self.desk.anchor) {
                let offset = (p - start) * 10. / k;
                for &(i, x, y) in &self.desk.moving {
                    if let Some(l) = self.p.layers.get_mut(i) {
                        l.x = (x + offset.x.round() as i32).clamp(-9999, 9999);
                        l.y = (y - offset.y.round() as i32).clamp(-9999, 9999);
                    }
                }
            }
        }
        if r.drag_stopped() {
            self.desk.moving.clear();
            self.desk.anchor = None;
        }
        let ids = self.selected();
        if ids.len() <= 1 {
            return;
        }
        for i in ids {
            if !self.p.layers[i].hidden
                && let Some(b) = box_for(&self.p.layers[i])
            {
                paint.rect_stroke(
                    b,
                    2.,
                    Stroke::new(1_f32, Color32::from_rgb(93, 152, 178)),
                    StrokeKind::Outside,
                );
                for q in [
                    b.left_top(),
                    b.right_top(),
                    b.left_bottom(),
                    b.right_bottom(),
                ] {
                    paint.rect_filled(Rect::from_center_size(q, vec2(5., 5.)), 0., CYAN);
                }
            }
        }
    }
}
impl Studio {
    fn thread_chart(&mut self, ui: &mut Ui) {
        head(ui, "常用線庫");
        let owners = self.owner();
        let Some(&(idx, part)) = owners.get(self.desk.slot) else {
            return;
        };
        let mut current = self.p.layers[idx].inks[part].clone();
        current.needle = 0;
        self.catalog_ui(ui, idx, part, &current);
        acts(ui, |ui| {
            if ui.button("收藏此線").clicked()
                && !self.desk.chart.contains(&current)
                && self.desk.chart.len() < 5000
            {
                self.desk.chart.push(current.clone());
            }
            if ui.button("載入線卡").clicked()
                && let Some(p) = FileDialog::new().add_filter("線卡", &["json"]).pick_file()
            {
                let result = (|| -> Result<Vec<Spool>> {
                    ensure!(std::fs::metadata(&p)?.len() < 2_000_000, "線卡過大");
                    palette(&std::fs::read(p)?)
                })();
                match result {
                    Ok(v) => {
                        self.desk.chart = v;
                        self.desk.search.clear()
                    }
                    Err(e) => self.status = Status::fail(e.to_string()),
                }
            }
        });
        if self.desk.chart.is_empty() {
            note(ui, "收藏後可跨色段套用，另存線卡可供其他花樣使用。");
            return;
        }
        acts(ui, |ui| {
            if ui.button("另存線卡").clicked() {
                self.local_file(
                    "Chart.json",
                    serde_json::to_vec_pretty(&self.desk.chart).map_err(Into::into),
                )
            }
            if ui
                .button("最近色")
                .on_hover_text("以 CIEDE2000 色差找色，實際繡線請對實體色卡")
                .clicked()
                && let Some(i) = nearest(current.rgb, &self.desk.chart)
            {
                self.use_chart(i, idx, part);
            }
        });
        text(ui, "", &mut self.desk.search, "搜尋線號、色名、品牌");
        let q = self.desk.search.to_lowercase();
        let mut op = None;
        ScrollArea::vertical()
            .id_salt("spools")
            .max_height(5.5 * LINE)
            .show(ui, |ui| {
                for (i, s) in self.desk.chart.iter().enumerate() {
                    let text = format!("{} {} {}", s.brand, s.code, s.name);
                    if text.to_lowercase().contains(&q) {
                        let r = swatch(ui, color(s), &text, s == &current);
                        if r.clicked() {
                            op = Some((i, 0))
                        }
                        r.context_menu(|ui| {
                            for (k, n) in [
                                (1, "往前"),
                                (2, "往後"),
                                (3, "刪除收藏"),
                                (4, "以目前線色更新"),
                            ] {
                                if ui.button(n).clicked() {
                                    op = Some((i, k));
                                    ui.close();
                                }
                            }
                        });
                    }
                }
            });
        if let Some((i, kind)) = op {
            match kind {
                0 => self.use_chart(i, idx, part),
                1 if i > 0 => self.desk.chart.swap(i, i - 1),
                2 if i + 1 < self.desk.chart.len() => self.desk.chart.swap(i, i + 1),
                3 => {
                    self.desk.chart.remove(i);
                }
                4 => self.desk.chart[i] = current,
                _ => {}
            }
        }
    }
    fn use_chart(&mut self, i: usize, idx: usize, part: usize) {
        let mut s = self.desk.chart[i].clone();
        s.needle = self.p.layers[idx].inks[part].needle;
        self.checkpoint();
        self.p.layers[idx].inks[part] = s;
        self.p.sync_colors();
    }
}

impl Studio {
    pub(super) fn recovery_controls(&mut self, ui: &mut Ui) {
        ui.menu_button(
            if self.desk.recovery.is_some() {
                "自存中"
            } else {
                "自動儲存"
            },
            |ui| {
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.set_max_width(245.);
                    ui.label("只選本機私人資料夾，備份含完整作品與名單。");
                    if self.desk.minutes == 0 {
                        self.desk.minutes = 10;
                    }
                    ui.horizontal(|ui| {
                        ui.label("每隔");
                        val(ui, &mut self.desk.minutes, 1, 120, 1., " 分鐘");
                    });
                    if ui.button("選擇備份資料夾並啟用").clicked()
                        && let Some(dir) = FileDialog::new().pick_folder()
                    {
                        self.desk.recovery = Some(dir);
                        self.desk.next = 0.;
                        self.desk.stamp = None;
                        ui.close();
                    }
                    if self.desk.recovery.is_some() && ui.button("停止自動儲存").clicked() {
                        self.desk.recovery = None;
                        ui.close();
                    }
                    small(ui, "新建或開啟其他花樣後自動停用。用「開啟」還原備份。");
                });
            },
        );
    }
    pub(super) fn autosave(&mut self, ctx: &eg::Context) {
        let Some(dir) = &self.desk.recovery else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now < self.desk.next {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.desk.next - now));
            return;
        }
        self.desk.next = now + 60. * self.desk.minutes.max(1) as f64;
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.desk.next - now));
        if self.p.layers.is_empty() && self.p.rows.is_empty() {
            return;
        }
        let save = (|| -> Result<()> {
            let bytes = self.p.package(false)?;
            let crc = crc32fast::hash(&bytes);
            if Some(crc) != self.desk.stamp {
                let t = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_millis();
                save_new(&dir.join(format!("Backup-{t}.stitch")), &bytes)?;
                self.desk.stamp = Some(crc);
                self.status = Status::done("已在本機另存復原副本");
            }
            Ok(())
        })();
        if let Err(e) = save {
            self.status = Status::fail(format!("自動備份失敗 · {e}"));
        }
    }
}

impl Studio {
    pub(super) fn shortcuts(&mut self, ui: &mut Ui) {
        if self.tab != 0 || self.p.layers.is_empty() {
            return;
        }
        let slot = self.slot_of(self.chosen);
        let Some(&(i, j)) = self.owner().get(slot) else {
            return;
        };
        let Some(spool) = self.p.layers[i].inks.get(j) else {
            return;
        };
        let mut rgb = spool.rgb;
        let size = self.p.sewn_box(&self.selected()).map(|[x, y, u, v]| {
            format!(
                "{:.1} × {:.1} mm",
                (u - x) as f64 / 10.,
                (v - y) as f64 / 10.
            )
        });
        group_with(ui, "選取範圍", &size.unwrap_or_default(), |ui| {
            acts(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                if hue(ui, &mut rgb).changed() {
                    let t = &mut self.p.layers[i].inks[j];
                    t.rgb = rgb;
                    t.brand.clear();
                    t.code.clear();
                    t.name = "自訂色".into();
                    t.material.clear();
                    t.weight.clear();
                    self.p.sync_colors();
                }
                if tool(ui, "thread", &format!("色段 {:02}　配線", slot + 1))
                    .on_hover_text("編輯共用這個色段的全部物件")
                    .clicked()
                {
                    self.switch_page(3, None);
                }
                if tool(ui, "size", "尺寸").clicked() {
                    self.desk.design = 1;
                }
            });
        });
    }
}

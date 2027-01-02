//! Review changes in a modal before applying a single undoable edit.
use super::*;
use std::ops::Range;
use stitch_design::{
    fabric::Fitted,
    glyph,
    matching::Swap,
    repair::{self, Recipe},
};
/// Bare stitches into shapes.
const RECAST: &str = "轉成可編輯圖形";
#[derive(Default)]
pub(super) struct Review {
    waiting: Option<std::sync::mpsc::Receiver<Result<(Project, String)>>>,
    search: Option<std::sync::mpsc::Receiver<Result<Vec<Fitted>>>>,
    turns: Vec<Fitted>,
    prior: Vec<(Vec<Fitted>, usize)>,
    /// The columns as they were found, to undo a split.
    whole: Vec<Range<usize>>,
    auto_split: Option<Vec<bool>>,
    near: Vec<(usize, usize, f64)>,
    neighbors: Vec<repair::Neighbor>,
    pair: Option<usize>,
    /// Which part of its original column each range covers.
    share: Vec<[f32; 2]>,
    by_width: bool,
    extra: f32,
    gap_limit: i32,
    /// What the last step did, shown until the settings change.
    tip: String,
    swaps: Vec<Swap>,
    /// The needle table as it was read, while a rethreading plan is shown.
    loaded: Vec<Spool>,
    rules: stitch_design::matching::RackRules,
    ramp: bool,
    last_pitch: f32,
    boundary: usize,
    step: f32,
    stagger: bool,
    stock: Vec<Spool>,
    limit: f32,
    cut: Option<Vec<u8>>,
    info: String,
    mode: &'static str,
    index: usize,
    ranges: Vec<Range<usize>>,
    selected: Vec<bool>,
    split: usize,
    chars: String,
    threads: Vec<Spool>,
    delta: Vec<f64>,
    pitch: f32,
    prepared: Option<Project>,
    msg: String,
}
impl Review {
    pub(super) fn compare_frames(
        f: impl FnOnce() -> Result<(Project, String)> + Send + 'static,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        Self {
            mode: "放入指定範圍",
            waiting: Some(rx),
            ..Default::default()
        }
    }
    /// Measures the shapes behind bare stitches. Large files take a moment.
    pub(super) fn recast(p: Project, id: usize) -> Self {
        let mut d = Self::compare_frames(move || {
            let (next, f) = p.recast(id)?;
            let kinds = [("填繡", f.fills), ("包針", f.satins), ("走線", f.runs)];
            let list: Vec<_> = kinds
                .iter()
                .filter(|k| k.1 > 0)
                .map(|(name, n)| format!("{name} {n} 件"))
                .collect();
            let same = f.same * 100.;
            let mut text = format!("找到{}，和原本針跡重合 {same:.0}%。", list.join("、"));
            if same < 92. {
                text += "細小或稀疏的部分可能變形，套用後請放大核對。";
            }
            Ok((next, text))
        });
        d.mode = RECAST;
        d
    }
    pub(super) fn compare_angles(f: impl FnOnce() -> Result<Vec<Fitted>> + Send + 'static) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        Self {
            mode: "角度與倍率",
            search: Some(rx),
            ..Default::default()
        }
    }
    pub(super) fn angles(result: Result<Vec<Fitted>>) -> Self {
        let mut d = Self {
            mode: "角度與倍率",
            ..Default::default()
        };
        match result {
            Ok(v) => {
                d.turns = v;
                d.take_turn(0);
            }
            Err(e) => d.msg = format!("{e:#}"),
        }
        d
    }
    fn take_turn(&mut self, i: usize) {
        let Some(f) = self.turns.get(i) else { return };
        self.index = i;
        self.prepared = Some(f.project.clone());
        self.info = format!(
            "{:.1}° · 等比 {:.1}% · 輸出方向 {:.1} × {:.1} mm{}，請核對文字朝向",
            f.angle,
            f.zoom * 100.,
            f.size[0],
            f.size[1],
            if f.centered {
                " · 已移至可繡區中央"
            } else {
                ""
            }
        );
    }
    pub(super) fn fit(result: Result<(Project, String)>) -> Self {
        match result {
            Ok((p, info)) => Self {
                info,
                ..Self::change("放入指定範圍", Ok(p))
            },
            Err(e) => Self::change("放入指定範圍", Err(e)),
        }
    }
    pub(super) fn fill(result: Result<(Project, String)>) -> Self {
        match result {
            Ok((p, info)) => Self {
                info,
                ..Self::change("填繡列重排", Ok(p))
            },
            Err(e) => Self::change("填繡列重排", Err(e)),
        }
    }
    pub(super) fn applique(result: Result<(Project, Vec<u8>)>) -> Self {
        match result {
            Ok((p, svg)) => Self {
                cut: Some(svg),
                ..Self::change("閉合線製作貼布", Ok(p))
            },
            Err(e) => Self::change("閉合線製作貼布", Err(e)),
        }
    }
    pub(super) fn fills(l: &Layer) -> Self {
        let ranges = stitch_design::fabric::fills(&l.points);
        Self {
            mode: "填繡分段重排",
            selected: vec![true; ranges.len()],
            share: vec![[0., 1.]; ranges.len()],
            ranges,
            pitch: 0.4,
            step: 2.,
            stagger: true,
            ..Default::default()
        }
    }
    pub(super) fn gradient_demo(l: &Layer) -> Self {
        Self {
            ramp: true,
            pitch: 0.4,
            last_pitch: 1.2,
            ..Self::columns(l)
        }
    }
    pub(super) fn width_demo(l: &Layer) -> Self {
        Self {
            by_width: true,
            ..Self::columns(l)
        }
    }
    pub(super) fn clearance_demo(p: &Project) -> Self {
        let l = &p.layers[0];
        let mut d = Self::width_demo(l);
        d.extra = 0.2;
        let parts = d
            .ranges
            .iter()
            .map(|r| (r.clone(), [0., 1.]))
            .collect::<Vec<_>>();
        let q = l.refit_parts(&parts, Recipe::Width(d.extra)).unwrap();
        let next = p.checked_patch(0, q).unwrap();
        let scan = next.column_clearance(0, &d.ranges, &d.selected).unwrap();
        d.near = scan.pairs;
        d.neighbors = scan.neighbors;
        d.pair = d.near.iter().position(|t| t.1 >= d.whole.len());
        d.prepared = Some(next);
        d
    }
    pub(super) fn split_demo(l: &Layer) -> Self {
        let mut d = Self::gradient_demo(l);
        d.split(&l.points);
        d
    }
    pub(super) fn rethread_demo(stock: Vec<Spool>, slots: &[Spool], limit: f32) -> Self {
        let rules = Default::default();
        let plan = stitch_design::matching::rethread(slots, &stock, rules, limit as f64).unwrap();
        Self {
            swaps: plan.swaps,
            loaded: stock,
            limit,
            ..Self::rack((plan.threads, plan.delta), plan.stock)
        }
    }
    fn recipe(&self, i: usize) -> Recipe {
        if self.by_width {
            Recipe::Width(self.extra)
        } else {
            let end = if self.ramp {
                self.last_pitch
            } else {
                self.pitch
            };
            Recipe::Pitch(self.pitch, end).part(self.share[i])
        }
    }
    /// Cut the ticked columns where the settings do not work.
    fn split(&mut self, points: &[Point]) {
        // Always start from the original runs. Never re-enable a manually
        // excluded subrange when new split boundaries straddle it.
        let omitted: Vec<_> = self
            .ranges
            .iter()
            .zip(&self.selected)
            .filter(|(_, on)| !**on)
            .map(|(r, _)| r.clone())
            .collect();
        let selected = self.auto_split.get_or_insert_with(|| self.selected.clone());
        for (r, on) in self.whole.iter().zip(selected.iter_mut()) {
            let k = self.ranges.partition_point(|x| x.end <= r.start);
            if self.ranges.get(k) == Some(r) {
                *on = self.selected[k];
            }
        }
        self.ranges = self.whole.clone();
        self.selected = selected.clone();
        self.share = vec![[0., 1.]; self.ranges.len()];
        self.near.clear();
        self.pair = None;
        let whole = |i: &Self, k: usize| {
            let [a, b] = i.share[k];
            move |[from, to]: [f32; 2]| [a + (b - a) * from, a + (b - a) * to]
        };
        let mut next = (vec![], vec![], vec![]);
        let (mut cut, mut kept) = (0, 0);
        for (k, r) in self.ranges.iter().enumerate() {
            let run = &points[r.clone()];
            if !self.selected[k] || self.recipe(k).apply(run).is_ok() {
                next.0.push(r.clone());
                next.1.push(self.share[k]);
                next.2.push(self.selected[k]);
                continue;
            }
            let parts = repair::split_to_fit(run, self.recipe(k));
            cut += 1;
            kept += run.len() - parts.iter().map(|p| p.0.len()).sum::<usize>();
            let place = whole(self, k);
            for (q, share) in parts {
                next.0.push(r.start + q.start..r.start + q.end);
                next.1.push(place(share));
                next.2.push(true);
            }
        }
        for (r, on) in next.0.iter().zip(&mut next.2) {
            let k = omitted.partition_point(|x| x.end <= r.start);
            if omitted.get(k).is_some_and(|x| x.start < r.end) {
                *on = false;
            }
        }
        if next.0.is_empty() {
            self.selected.fill(false);
            self.auto_split = None;
            self.stale();
            self.msg = "這組參數無法拆出可重排的範圍。請調整參數再選取。".into();
            return;
        }
        (self.ranges, self.share, self.selected) = next;
        self.index = self.index.min(self.ranges.len().saturating_sub(1));
        self.prepared = None;
        self.msg.clear();
        self.tip = if cut == 0 {
            "勾選段落都能處理，不需拆段。".into()
        } else {
            format!("已拆開 {cut} 段，其中 {kept} 針維持原樣。請核對後試算。")
        };
    }
    pub(super) fn columns(l: &Layer) -> Self {
        let ranges = repair::candidates(&l.points);
        Self {
            mode: "包針分段重排",
            selected: vec![true; ranges.len()],
            share: vec![[0., 1.]; ranges.len()],
            whole: ranges.clone(),
            ranges,
            extra: 0.15,
            gap_limit: 2,
            pitch: 0.6,
            last_pitch: 1.0,
            ..Default::default()
        }
    }
    pub(super) fn sampler(l: &Layer) -> Self {
        Self {
            mode: "整張字樣轉字庫",
            ranges: glyph::sections(&l.points, 0),
            ..Default::default()
        }
    }
    pub(super) fn rack(data: (Vec<Spool>, Vec<f64>), stock: Vec<Spool>) -> Self {
        Self {
            mode: "機台針位配色",
            stock,
            limit: 8.,
            selected: data.1.iter().map(|&v| v <= 8.).collect(),
            ..Self::color(data)
        }
    }
    pub(super) fn color(data: (Vec<Spool>, Vec<f64>)) -> Self {
        Self {
            mode: "整件比對品牌線卡",
            selected: vec![true; data.0.len()],
            threads: data.0,
            delta: data.1,
            ..Default::default()
        }
    }
    pub(super) fn change(mode: &'static str, p: Result<Project>) -> Self {
        match p {
            Ok(next) => Self {
                mode,
                prepared: Some(next),
                ..Default::default()
            },
            Err(e) => Self {
                mode,
                msg: format!("{e:#}"),
                ..Default::default()
            },
        }
    }
    fn select(&mut self, ui: &mut Ui) {
        acts(ui, |ui| {
            for (label, v) in [("全選", true), ("清除", false)] {
                if ui.button(label).clicked() {
                    self.selected.fill(v);
                    self.stale();
                }
            }
            small(
                ui,
                format!(
                    "已選 {} / {}",
                    self.selected.iter().filter(|v| **v).count(),
                    self.selected.len()
                ),
            );
        });
    }
    /// A setting changed, so the last trial no longer counts.
    fn stale(&mut self) {
        self.near.clear();
        self.pair = None;
        self.tip.clear();
        self.prepared = None;
        self.msg.clear();
    }
}
fn sketch(ui: &mut Ui, pts: &[Point], height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 6., BG);
    if pts.is_empty() {
        return;
    }
    let (mut min, mut max) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    let xy = |q: &Point| vec2(q.x as f32, -(q.y as f32));
    for q in pts {
        min = min.min(xy(q));
        max = max.max(xy(q));
    }
    let k =
        ((r.width() - 24.) / (max.x - min.x).max(1.)).min((height - 20.) / (max.y - min.y).max(1.));
    let at = |q: &Point| r.center() + (xy(q) - (min + max) * 0.5) * k;
    for pair in pts.windows(2).take(20000) {
        if pair[1].op == Kind::Sew {
            p.line_segment([at(&pair[0]), at(&pair[1])], Stroke::new(1.1_f32, CYAN));
        }
    }
    if pts.len() <= 1600 {
        for q in pts.iter().filter(|q| q.op == Kind::Sew) {
            p.circle_filled(at(q), 1.35, Color32::from_rgb(177, 233, 247));
        }
    }
    if let Some(first) = pts.iter().find(|q| q.op == Kind::Sew) {
        p.circle_filled(at(first), 3., Color32::WHITE);
    }
    if let Some(last) = pts.iter().rfind(|q| q.op == Kind::Sew) {
        p.circle_filled(at(last), 3., ORANGE);
    }
}
/// Two pictures next to each other, each with a caption.
fn versus(ui: &mut Ui, height: f32, sides: [(String, &[Point]); 2]) {
    pad(ui, |ui| {
        ui.columns(2, |col| {
            for (ui, (name, pts)) in col.iter_mut().zip(sides) {
                small(ui, name);
                sketch(ui, pts, height);
            }
        });
    });
}
/// A thread as a colour chip and its code, always equally wide.
fn thread_cell(ui: &mut Ui, s: &Spool, width: f32) {
    let l = look(ui);
    let (r, res) = ui.allocate_exact_size(vec2(width, 24.), Sense::hover());
    let [red, green, blue] = s.rgb;
    let spot = Rect::from_center_size(r.left_center() + vec2(10., 0.), Vec2::splat(20.));
    let col = Color32::from_rgb(red, green, blue);
    let edge = Stroke::new(1_f32, l.off);
    ui.painter().rect(spot, 5, col, edge, StrokeKind::Inside);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(r.with_min_x(r.left() + 27.))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.add(Label::new(format!("{} {}", s.code, s.name)).truncate());
    res.on_hover_text(format!(
        "{} {} {}　{} {}",
        s.brand, s.code, s.name, s.material, s.weight
    ));
}
/// What a review dialog asks for once it is drawn.
#[derive(Default)]
struct Answer {
    close: bool,
    apply: Option<Project>,
    save: Option<Vec<u8>>,
    template: bool,
    table: bool,
    refine: Option<(f64, bool)>,
}
impl Studio {
    /// Combines two stitch fonts. Returns false while no such dialog is open.
    fn merge_fonts(&mut self, ctx: &eg::Context) -> bool {
        let Some((mut m, mut i)) = self.bench.merge.take() else {
            return false;
        };
        let mut export = false;
        let title = "合併兩份開放字庫";
        let close = dialog(ctx, "combine-fonts", title, "取消合併", 540., |ui| {
            card(ui, |ui| {
                note(
                    ui,
                    format!(
                        "新增 {} 字 · 重複 {} 字 · 採用補充字形 {} 字",
                        m.additions,
                        m.conflicts.len(),
                        m.conflicts.iter().filter(|v| v.1).count()
                    ),
                );
                if m.conflicts.is_empty() {
                    return;
                }
                note(ui, "點選重複字比對。預設沿用主字庫，字寬與基線隨字形保留。");
                pad(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("duplicates")
                        .max_height(94.)
                        .show_rows(ui, 30., m.conflicts.len().div_ceil(7), |ui, rows| {
                            for row in rows {
                                ui.horizontal(|ui| {
                                    for (j, &(ch, pick)) in
                                        m.conflicts.iter().enumerate().skip(row * 7).take(7)
                                    {
                                        ui.selectable_value(
                                            &mut i,
                                            j,
                                            format!("{ch} · {}", if pick { "補" } else { "主" }),
                                        );
                                    }
                                });
                            }
                        });
                });
                let (ch, mut choice) = m.conflicts[i];
                if let Some(paths) = m.comparison(ch) {
                    let names = [0, 1].map(|k| {
                        format!(
                            "{}「{ch}」 · {} 針",
                            ["主字庫", "補充字庫"][k],
                            stats(paths[k]).stitches
                        )
                    });
                    let names = [names[0].as_str(), names[1].as_str()];
                    if let Some(k) = segs(ui, Some(usize::from(choice)), &names) {
                        choice = k == 1;
                    }
                    ui.columns(2, |cols| {
                        for (k, col) in cols.iter_mut().enumerate() {
                            sketch(col, paths[k], 138.);
                        }
                    });
                    ui.add_space(8.);
                    m.conflicts[i].1 = choice;
                }
            });
            dock(ui, |ui| {
                small(ui, "請只合併有權使用的字庫。兩份來源都會保留。");
                export = primary(ui, "另存合併字庫");
            });
        });
        if export {
            self.local_file("Merged.stitchfont", m.export());
        }
        if !close {
            self.bench.merge = Some((m, i));
        }
        true
    }
    pub(super) fn review_edits(&mut self, ctx: &eg::Context) {
        if self.order_dialog(ctx) || self.merge_fonts(ctx) {
            return;
        }
        let Some(mut d) = self.bench.review.take() else {
            return;
        };
        if let Some(rx) = &d.waiting {
            match rx.try_recv() {
                Ok(v) => {
                    d = Review {
                        mode: d.mode,
                        ..Review::fit(v)
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(60))
                }
                Err(_) => d = Review::fit(Err(anyhow::anyhow!("試算中斷，請重新選取物件"))),
            }
        }
        if let Some(rx) = &d.search {
            match rx.try_recv() {
                Ok(v) => {
                    let prior = std::mem::take(&mut d.prior);
                    d = Review::angles(v);
                    d.prior = prior;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(60))
                }
                Err(_) => d = Review::angles(Err(anyhow::anyhow!("試算中斷，請重新選取物件"))),
            }
        }
        if self.p.layers.get(self.chosen).is_none() {
            return;
        }
        let mut answer = Answer::default();
        let id = ("edit-review", d.mode);
        let shut = dialog(ctx, id, d.mode, "取消並返回", 560., |ui| {
            if d.waiting.is_some() || d.search.is_some() {
                let text = if d.mode == RECAST {
                    "正在從針跡反推輪廓、針法與走向…"
                } else if d.search.is_some() {
                    "正在比較所選角度的落針、移框及禁區…"
                } else {
                    "正在比較兩個方向的落針、移框及禁區…"
                };
                card(ui, |ui| {
                    acts(ui, |ui| {
                        ui.spinner();
                        ui.label(text);
                    });
                    acts(ui, |ui| answer.close = ui.button("取消預覽").clicked());
                });
                return;
            }
            if !d.prior.is_empty() && ui.button("返回上次角度清單").clicked() {
                let (turns, index) = d.prior.pop().unwrap();
                d.turns = turns;
                d.msg.clear();
                d.take_turn(index);
            }
            match d.mode {
                "整件比對品牌線卡" | "機台針位配色" => {
                    self.review_colors(ui, &mut d, &mut answer)
                }
                "整張字樣轉字庫" => self.review_letters(ui, &mut d, &mut answer),
                "包針分段重排" | "填繡分段重排" => self.review_ranges(ui, &mut d),
                "角度與倍率" if !d.turns.is_empty() => {
                    review_turns(ui, &mut d, &mut answer, self.fit_radius())
                }
                _ => {}
            }
            self.review_result(ui, &mut d, &mut answer);
        });
        let Answer {
            close,
            apply,
            save,
            template,
            table,
            refine,
        } = answer;
        let close = close || shut;
        if let Some((angle, tenths)) = refine {
            self.refine_fit_angle(angle, tenths);
            if let Some(next) = &mut self.bench.review {
                if d.prior.len() == 2 {
                    d.prior.remove(0);
                }
                d.prior.push((d.turns, d.index));
                next.prior = d.prior;
            }
        } else if let Some(p) = apply {
            self.checkpoint();
            if d.mode == RECAST {
                // Every new shape is chosen, ready to be moved or resized together.
                let n = (p.layers.len() + 1).saturating_sub(self.p.layers.len());
                self.desk.multi = (self.chosen..self.chosen + n).collect();
                self.desk.design = 1;
                self.bench.nodes = false;
            }
            if d.cut.is_some() {
                let ids = self.selected();
                self.chosen = ids[0];
                self.desk.multi = (ids[0]..ids[0] + ids.len() * 3).collect();
                self.bench.nodes = false;
            }
            self.p = p;
            self.clear_cursor();
            self.ctl.overwrite = false;
            self.bench.range_key = None;
            self.nav.sizing = Default::default();
            self.play = false;
            self.progress = 1.;
            self.status = Status::done(if d.mode == RECAST {
                let n = self.desk.multi.len();
                format!("已轉成 {n} 件圖形，可框選、改尺寸與針法。請核對後試繡")
            } else {
                format!("已套用{} · 請核對針距、配線及繡框", d.mode)
            });
        } else if template {
            self.local_file("Cut.svg", Ok(d.cut.clone().unwrap()));
            self.bench.review = Some(d);
        } else if table {
            self.local_file(
                "Needles-new.csv",
                stitch_design::matching::rack_csv(&d.stock),
            );
            self.bench.review = Some(d);
        } else if let Some(bytes) = save {
            self.local_file("Sampler.stitchfont", Ok(bytes));
        } else if !close {
            self.bench.review = Some(d);
        }
    }
    /// Thread by thread: the colour in the design, the suggestion and how far apart they are.
    fn review_colors(&self, ui: &mut Ui, d: &mut Review, answer: &mut Answer) {
        let old = self.p.schedule(&self.p.layers);
        if old.len() != d.threads.len() {
            answer.close = true;
            return;
        }
        let rack = !d.stock.is_empty();
        card(ui, |ui| {
            if !rack {
                let brand = &d.threads[0].brand;
                note(ui, format!("{brand} · 保留原針位，取消勾選可保留原線。"));
                return;
            }
            fold(ui, "rules", "配線條件", "", false, |ui| {
                acts(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 18.;
                    check(ui, &mut d.rules.material, "同材質");
                    check(ui, &mut d.rules.weight, "同粗細");
                    check(ui, &mut d.rules.fixed, "固定原針位");
                });
                note(
                    ui,
                    "原線空白規格不限，針位 0 可自由分配。修改後按下方按鈕重算。",
                );
            });
            acts(ui, |ui| {
                let single = ui
                    .button("逐色最近")
                    .on_hover_text("每段各選最近色，允許共用針位")
                    .clicked();
                let unique = ui
                    .button("不同色分針")
                    .on_hover_text("每組線色規格分配獨立針位，總色差最小。重新計算將取代手動分配。")
                    .clicked();
                if single || unique {
                    let plan = d.rules.suggest(&old, &d.stock, unique);
                    match plan {
                        Ok((v, cost)) => {
                            d.threads = v;
                            d.delta = cost;
                            d.selected = d.delta.iter().map(|&x| x <= d.limit as f64).collect();
                            d.msg.clear();
                        }
                        Err(e) => d.msg = e.to_string(),
                    }
                }
                if ui
                    .button("換線建議")
                    .on_hover_text("保留色差上限內的現有針位，找出最少要換的線。不會改動機台。")
                    .clicked()
                {
                    let base = if d.loaded.is_empty() {
                        d.stock.clone()
                    } else {
                        d.loaded.clone()
                    };
                    let limit = d.limit as f64;
                    match stitch_design::matching::rethread(&old, &base, d.rules, limit) {
                        Ok(plan) => {
                            d.msg.clear();
                            d.selected = vec![true; old.len()];
                            (d.stock, d.swaps) = (plan.stock, plan.swaps);
                            (d.threads, d.delta) = (plan.threads, plan.delta);
                            d.loaded = base;
                        }
                        Err(e) => d.msg = e.to_string(),
                    }
                }
                let mut seen = [None; 16];
                let clash = old
                    .iter()
                    .zip(&d.threads)
                    .zip(&d.selected)
                    .any(|((a, b), &yes)| {
                        let n = if yes { b.needle } else { a.needle } as usize;
                        n != 0
                            && seen
                                .get_mut(n)
                                .is_some_and(|x| x.replace(a.rgb).is_some_and(|rgb| rgb != a.rgb))
                    });
                if clash {
                    caution(ui, "不同原色共用針位");
                } else {
                    small(ui, "點針位可手動改配");
                }
            });
            row(ui, "色差上限", |ui| {
                if ui.button("勾選符合色段").clicked() {
                    d.selected = d.delta.iter().map(|&v| v <= d.limit as f64).collect();
                    d.msg.clear();
                }
                val(ui, &mut d.limit, 0., 100., 0.5, "");
            });
        });
        if !d.loaded.is_empty() {
            card(ui, |ui| answer.table = swap_list(ui, d, &old));
        }
        card(ui, |ui| {
            d.select(ui);
            note(ui, "色段　原線 → 新線　　ΔE₀₀ 越小越接近，請核對實體線卡。");
            ScrollArea::vertical()
                .id_salt("inks")
                .max_height(7.5 * LINE)
                .show_rows(ui, LINE, old.len(), |ui, rows| {
                    for i in rows {
                        self.color_row(ui, d, &old[i], i);
                    }
                });
            ui.add_space(4.);
        });
        let invalid = old
            .iter()
            .zip(&d.threads)
            .zip(&d.selected)
            .position(|((a, b), &selected)| selected && !d.rules.compatible(a, b));
        dock(ui, |ui| {
            if let Some(i) = invalid {
                caution(ui, format!("第 {} 色段不符配線條件，請重算或改配。", i + 1));
            }
            let ready = invalid.is_none() && d.selected.iter().any(|v| *v);
            ui.add_enabled_ui(ready, |ui| {
                if primary_or(ui, "套用勾選色段", "請先勾選符合條件的色段") {
                    let mut next = self.p.clone();
                    let slots: Vec<_> = old
                        .into_iter()
                        .enumerate()
                        .map(|(i, c)| {
                            if d.selected[i] {
                                d.threads[i].clone()
                            } else {
                                c
                            }
                        })
                        .collect();
                    let apply_result = if d.stock.is_empty() {
                        Ok(())
                    } else {
                        stitch_design::matching::check_rack(&slots, &d.stock)
                    };
                    match apply_result.and_then(|_| next.put_schedule(&slots)) {
                        Ok(()) => answer.apply = Some(next),
                        Err(e) => d.msg = e.to_string(),
                    }
                }
            });
        });
    }
    fn color_row(&self, ui: &mut Ui, d: &mut Review, a: &Spool, i: usize) {
        let rack = !d.stock.is_empty();
        let b = &mut d.threads[i];
        let size = vec2(ui.available_width(), LINE);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(size);
            ui.spacing_mut().item_spacing.x = 8.;
            check(ui, &mut d.selected[i], &format!("{:02}", i + 1));
            let wide = ((ui.available_width() - if rack { 208. } else { 132. }) / 2.).max(80.);
            thread_cell(ui, a, wide);
            thread_cell(ui, b, wide);
            if rack {
                choices(("use-slot", i), 78.)
                    .selected_text(format!(
                        "{} → {}",
                        if a.needle == 0 {
                            "待".to_owned()
                        } else {
                            a.needle.to_string()
                        },
                        b.needle
                    ))
                    .show_ui(ui, |ui| {
                        for thread in d.stock.iter().filter(|t| d.rules.compatible(a, t)) {
                            if ui
                                .selectable_label(
                                    thread.needle == b.needle,
                                    format!(
                                        "針 {}　{} {} · {} {}",
                                        thread.needle,
                                        thread.code,
                                        thread.name,
                                        thread.material,
                                        thread.weight
                                    ),
                                )
                                .clicked()
                            {
                                *b = thread.clone();
                                use zigzag_core::formats::{delta_e2000, rgb_to_lab};
                                d.delta[i] = delta_e2000(rgb_to_lab(a.rgb), rgb_to_lab(b.rgb));
                                d.selected[i] = true;
                                d.msg.clear();
                            }
                        }
                    });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !rack {
                    small(
                        ui,
                        if a.needle == 0 {
                            "待配".to_owned()
                        } else {
                            format!("針 {}", a.needle)
                        },
                    );
                }
                let far = rack && d.delta[i] > d.limit as f64;
                let col = if far { warn(ui) } else { ink(ui) };
                ui.colored_label(col, format!("Δ {:.1}", d.delta[i]));
                let mismatch = (!a.material.is_empty() && a.material != b.material)
                    || (!a.weight.is_empty() && a.weight != b.weight);
                if rack && mismatch {
                    ui.colored_label(warn(ui), "異線").on_hover_text(format!(
                        "原線 {} {} → {} {}\n請展開配線條件，勾選同材質或同粗細後重算。",
                        a.material, a.weight, b.material, b.weight
                    ));
                }
            });
        });
    }
    /// Cuts a stitched alphabet into letters.
    fn review_letters(&self, ui: &mut Ui, d: &mut Review, answer: &mut Answer) {
        let l = &self.p.layers[self.chosen];
        let mut missing = String::new();
        card(ui, |ui| {
            note(ui, "請只使用已授權的字樣。依車縫順序逐段配字。");
            let mut split = d.split;
            match segs(ui, Some(usize::from(split > 0)), &["依換色", "換色與剪線"]) {
                Some(0) => split = 0,
                Some(_) => split = self.p.trim,
                None => {}
            }
            if split > 0 {
                num(ui, "連續零跳", &mut split, 1, 9, 0.2, " 次");
            }
            if d.split != split {
                d.split = split;
                d.ranges = glyph::sections(&l.points, split);
                d.index = 0;
                d.msg.clear();
            }
            if d.ranges.is_empty() || d.ranges.len() > 1000 {
                alert(ui, "需有 1–1000 個字形段。");
                return;
            }
            missing = self.letter_fields(ui, d);
        });
        if d.ranges.is_empty() || d.ranges.len() > 1000 {
            return;
        }
        let range = &d.ranges[d.index];
        card(ui, |ui| {
            pad(ui, |ui| {
                small(
                    ui,
                    format!(
                        "第 {} 段 · 指令 {}–{}　白點起針、橘點收針",
                        d.index + 1,
                        range.start + 1,
                        range.end
                    ),
                );
                sketch(ui, &l.points[range.clone()], 118.);
                if range.len() > 20000 {
                    small(ui, "長段預覽只畫前兩萬筆。");
                }
            });
        });
        dock(ui, |ui| {
            ui.add_enabled_ui(missing.is_empty(), |ui| {
                if primary_or(ui, "建立 .stitchfont 字庫", &missing) {
                    match glyph::from_groups(l, &d.chars, &d.ranges) {
                        Ok(data) => answer.save = Some(data),
                        Err(e) => d.msg = e.to_string(),
                    }
                }
            });
        });
    }
    /// The letters and how the stitches are cut. Returns what is still missing.
    fn letter_fields(&self, ui: &mut Ui, d: &mut Review) -> String {
        let l = &self.p.layers[self.chosen];
        let edit = pad(ui, |ui| {
            let wide = ui.available_width();
            limited(ui, &mut d.chars, "例如　山海工坊", wide, 1000)
        });
        if edit.changed() {
            d.msg.clear();
        }
        let chars: Vec<_> = d.chars.chars().collect();
        let mut seen = std::collections::BTreeSet::new();
        let hint = if let Some((idx, ch)) = chars
            .iter()
            .enumerate()
            .find(|(_, c)| c.is_whitespace() || !seen.insert(**c))
        {
            if ch.is_whitespace() {
                format!("第 {} 字為空白", idx + 1)
            } else {
                format!("第 {} 字「{ch}」重複", idx + 1)
            }
        } else if chars.len() < d.ranges.len() {
            format!("還需輸入 {} 字", d.ranges.len() - chars.len())
        } else if chars.len() > d.ranges.len() {
            format!("多了 {} 字，請核對分段", chars.len() - d.ranges.len())
        } else {
            String::new()
        };
        note(
            ui,
            format!(
                "{} 字 ／ {} 段　{}",
                chars.len(),
                d.ranges.len(),
                if hint.is_empty() {
                    "逐段檢查筆畫是否完整"
                } else {
                    &hint
                }
            ),
        );
        pad(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("chars")
                .max_height(92.)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for i in 0..d.ranges.len() {
                            let name = format!("{}  {}", i + 1, chars.get(i).unwrap_or(&'？'));
                            ui.selectable_value(&mut d.index, i, name);
                        }
                    });
                });
        });
        acts(ui, |ui| {
            let can_join = d.index + 1 < d.ranges.len()
                && !l.points[d.ranges[d.index].end..d.ranges[d.index + 1].start]
                    .iter()
                    .any(|p| p.op == Kind::Color);
            if ui
                .add_enabled(can_join, Button::new("合併下一筆畫"))
                .on_hover_text("同一字有多筆畫時合併，保留字內剪線。不可跨換色。")
                .clicked()
            {
                let next = d.ranges.remove(d.index + 1);
                d.ranges[d.index].end = next.end;
                d.msg.clear();
            }
            if ui.button("重設分段").clicked() {
                d.ranges = glyph::sections(&l.points, d.split);
                d.index = 0;
                d.msg.clear();
            }
        });
        if d.ranges.len() < 1000 && d.ranges[d.index].len() >= 4 {
            fold(ui, "cut", "手動分字", "", false, |ui| {
                let r = d.ranges[d.index].clone();
                let min = r.start + 2;
                let max = r.end - 2;
                if !(min..=max).contains(&d.boundary) {
                    d.boundary = r.start + r.len() / 2;
                }
                acts(ui, |ui| {
                    ui.label("在指令");
                    val(ui, &mut d.boundary, min, max, 0.2, "");
                    ui.label("之後切開");
                });
                match glyph::split_at(&l.points, r, d.boundary) {
                    Ok(parts) => {
                        ui.columns(2, |col| {
                            for (i, r) in parts.iter().enumerate() {
                                sketch(&mut col[i], &l.points[r.clone()], 72.);
                            }
                        });
                        if acts(ui, |ui| ui.button("確認分成兩字").clicked()) {
                            d.ranges.splice(d.index..=d.index, parts);
                            d.msg.clear();
                        }
                    }
                    Err(e) => note(ui, e.to_string()),
                }
            });
        }
        hint
    }
    /// Satin columns or fills found in a stitch file, spaced anew together.
    fn review_ranges(&self, ui: &mut Ui, d: &mut Review) {
        use stitch_design::fabric::Rows;
        let id = self.chosen;
        let l = &self.p.layers[id];
        let fill = d.mode == "填繡分段重排";
        let compact_overlay = d.pair.is_some() && ui.ctx().content_rect().height() < 700.;
        if d.ranges.is_empty() {
            card(ui, |ui| note(ui, "未找到符合的規則針段，請回到原段編輯。"));
            return;
        }
        card(ui, |ui| {
            d.select(ui);
            if !compact_overlay {
                note(
                    ui,
                    "勾選要重排的段落，點選範圍可比較針路。兩端固定，移框與換色保留。",
                );
            }
            ScrollArea::vertical()
                .id_salt("columns")
                .max_height(if compact_overlay { LINE } else { 4.4 * LINE })
                .show_rows(ui, LINE, d.ranges.len(), |ui, rows| {
                    for i in rows {
                        range_row(ui, d, &l.points, i, fill);
                    }
                });
            ui.add_space(4.);
        });
        card(ui, |ui| {
            let mut changed = false;
            if !fill
                && let Some(k) = segs(ui, Some(usize::from(d.by_width)), &["重排密度", "調整針寬"])
            {
                changed = d.by_width != (k == 1);
                d.by_width = k == 1;
            }
            changed |= if fill {
                num(ui, "列距", &mut d.pitch, 0.2, 2., 0.05, " mm")
                    | num(ui, "針長上限", &mut d.step, 0.6, 10., 0.1, " mm")
                    | switch(ui, &mut d.stagger, "隔列錯開半針").changed()
            } else if d.by_width {
                let edited = num(ui, "每側增減", &mut d.extra, -1., 1., 0.05, " mm");
                let mut threshold_changed = false;
                acts(ui, |ui| {
                    small(ui, "間距警示");
                    for n in [2, 3, 5, 10] {
                        threshold_changed |= ui
                            .selectable_value(
                                &mut d.gap_limit,
                                n,
                                format!("{:.1} mm", n as f32 / 10.),
                            )
                            .changed();
                    }
                });
                if !compact_overlay {
                    small(ui, "正值加寬，負值收窄。點警示可查看兩段疊圖。");
                }
                edited || threshold_changed
            } else {
                num(ui, "同側目標", &mut d.pitch, 0.2, 5., 0.05, " mm")
                    | switch(ui, &mut d.ramp, "漸變密度")
                        .on_hover_text("沿車縫方向由同側目標漸變至末端，保留起訖。")
                        .changed()
            };
            if !fill && !d.by_width && d.ramp {
                row(ui, "末端", |ui| {
                    changed |= entry(ui, &mut d.last_pitch, 0.2, 5., 0.05, " mm");
                    if ui.button("交換疏密").clicked() {
                        std::mem::swap(&mut d.pitch, &mut d.last_pitch);
                        changed = true;
                    }
                });
            }
            if changed {
                d.stale();
                if d.auto_split.is_some() {
                    d.split(&l.points);
                }
            }
            if d.auto_split.is_some() {
                small(ui, "已開啟自動重拆。修改參數後請核對勾選範圍。");
            }
        });
        if d.pair.is_none() {
            let pts = &l.points[d.ranges[d.index].clone()];
            let preview = if fill {
                Rows::detect(pts).and_then(|r| r.rebuild(d.pitch, d.step, d.stagger))
            } else {
                d.recipe(d.index).apply(pts)
            };
            card(ui, |ui| {
                let mut after = String::new();
                let mut next = vec![];
                match preview {
                    Ok(v) => {
                        after = if fill {
                            let mean = Rows::detect(&v).map_or(0., |r| r.pitch);
                            format!("試算 · {} 針　平均 {mean:.2} mm", v.len())
                        } else if d.by_width {
                            let (a, b) = (mean_width(pts), mean_width(&v));
                            format!("試算 · 平均寬 {a:.2} → {b:.2} mm")
                        } else {
                            let mean = repair::rails(&v).unwrap_or_default();
                            format!("試算 · {} 針　平均 {mean:.2} mm", v.len())
                        };
                        next = v;
                    }
                    Err(e) => alert(ui, e.to_string()),
                }
                versus(
                    ui,
                    98.,
                    [
                        (format!("原段 · {} 針", pts.len()), pts),
                        (after, next.as_slice()),
                    ],
                );
            });
        }
        let trial = dock(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if !fill
                    && ui
                        .button("拆開無法重排段")
                        .on_hover_text(
                            "在轉折或過疏處切開，保留能處理的部分。漸變沿原段延續，其餘針路不變。",
                        )
                        .clicked()
                {
                    d.split(&l.points);
                }
                if !fill && d.auto_split.is_some() && ui.button("還原分段").clicked() {
                    d.auto_split = None;
                    d.ranges = d.whole.clone();
                    d.share = vec![[0., 1.]; d.ranges.len()];
                    d.selected = vec![true; d.ranges.len()];
                    d.index = 0;
                    d.stale();
                }
                if !fill
                    && ui
                        .button("只勾選可重排段")
                        .on_hover_text("逐段檢查幾何條件，保留無法重排的原針路。整件仍需通過試算。")
                        .clicked()
                {
                    d.selected = (0..d.ranges.len())
                        .map(|i| {
                            let run = &l.points[d.ranges[i].clone()];
                            d.recipe(i).apply(run).is_ok()
                        })
                        .collect();
                    d.stale();
                    d.tip = format!(
                        "保留 {} 段原針路。請核對勾選項目。",
                        d.selected.iter().filter(|v| !**v).count()
                    );
                }
                tool(ui, "calc", "試算勾選段落").clicked()
            })
            .inner
        });
        if trial {
            let parts: Vec<repair::Part> = d
                .ranges
                .iter()
                .zip(&d.share)
                .zip(&d.selected)
                .filter(|(_, v)| **v)
                .map(|((r, share), _)| (r.clone(), *share))
                .collect();
            let layer = if fill {
                let ranges: Vec<_> = parts.iter().map(|p| p.0.clone()).collect();
                l.refit_fills(&ranges, d.pitch, d.step, d.stagger)
            } else if d.by_width {
                l.refit_parts(&parts, Recipe::Width(d.extra))
            } else {
                let end = if d.ramp { d.last_pitch } else { d.pitch };
                l.refit_parts(&parts, Recipe::Pitch(d.pitch, end))
            };
            d.near.clear();
            d.pair = None;
            match layer.and_then(|layer| self.p.checked_patch(id, layer)) {
                Ok(p) => {
                    d.msg.clear();
                    if d.by_width {
                        let selected = d
                            .whole
                            .iter()
                            .map(|w| {
                                let i = parts.partition_point(|(r, _)| r.end <= w.start);
                                parts.get(i).is_some_and(|(r, _)| r.start < w.end)
                            })
                            .collect::<Vec<_>>();
                        match p.column_clearance_at(id, &d.whole, &selected, d.gap_limit) {
                            Ok(v) => {
                                d.near = v.pairs;
                                d.neighbors = v.neighbors;
                            }
                            Err(e) => d.msg = format!("未完成間距檢查 · {e}"),
                        }
                    }
                    d.prepared = Some(p);
                }
                Err(e) => {
                    d.prepared = None;
                    d.msg = format!("{e:#}");
                }
            }
        }
    }
    /// The outcome of a trial and the button that applies it.
    fn review_result(&self, ui: &mut Ui, d: &mut Review, answer: &mut Answer) {
        let ranges = matches!(d.mode, "包針分段重排" | "填繡分段重排");
        let mut total = String::new();
        let mut trouble = None;
        if let Some(next) = &d.prepared {
            let count = |p: &Project| {
                p.layers
                    .iter()
                    .map(|l| stats(&l.points).stitches)
                    .sum::<usize>()
            };
            total = format!("作品落針　{} → {} 針", count(&self.p), count(next));
            if d.cut.is_some() {
                let ids = self.selected();
                let n = ids.len();
                if n == 0
                    || next.layers.len() != self.p.layers.len() + 2 * n
                    || ids[0] + 3 * n > next.layers.len()
                {
                    card(ui, |ui| alert(ui, "選取範圍已改變，請重新預覽。"));
                    return;
                }
                card(ui, |ui| {
                    if !d.info.is_empty() {
                        note(ui, &d.info);
                    }
                    answer.template = cut_card(ui, next, ids[0], n);
                });
            } else if !ranges {
                card(ui, |ui| self.trial_card(ui, d, next));
                trouble = next
                    .planned(&next.layers)
                    .and_then(|v| expand(&v, next.trim))
                    .and_then(|v| next.profile.check_path(&v, next.hoop))
                    .err();
            }
        }
        if !d.near.is_empty() {
            card(ui, |ui| {
                caution(
                    ui,
                    format!(
                        "{} 組包針間距 ≤ {:.1} mm，請核對針寬與勾選範圍。",
                        d.near.len(),
                        d.gap_limit as f32 / 10.
                    ),
                );
                ScrollArea::vertical()
                    .id_salt("near")
                    .max_height(2.5 * LINE)
                    .show_rows(ui, LINE, d.near.len(), |ui, rows| {
                        for k in rows {
                            let (i, j, mm) = d.near[k];
                            let a = &d.whole[i];
                            let (label, b, layer) = if j >= d.whole.len() {
                                let other = &d.neighbors[j - d.whole.len()];
                                (
                                    format!(
                                        "原段 {} ↔ 物件 {} 第 {} 段",
                                        i + 1,
                                        other.layer + 1,
                                        other.column + 1
                                    ),
                                    &other.range,
                                    other.layer,
                                )
                            } else {
                                (
                                    format!("原段 {} ↔ {}", i + 1, j + 1),
                                    &d.whole[j],
                                    self.chosen,
                                )
                            };
                            if item(ui, None, &label, &format!("{mm:.2} mm"), d.pair == Some(k))
                                .on_hover_text(format!(
                                    "{} · 指令 {}–{} ／ {}–{}",
                                    self.p.layers[layer].name,
                                    a.start + 1,
                                    a.end,
                                    b.start + 1,
                                    b.end
                                ))
                                .clicked()
                            {
                                let span = if layer == self.chosen
                                    && a.contains(&d.ranges[d.index].start)
                                {
                                    b
                                } else {
                                    a
                                };
                                if let Some(idx) =
                                    d.ranges.iter().position(|r| span.contains(&r.start))
                                {
                                    d.index = idx;
                                    d.pair = (d.pair != Some(k)).then_some(k);
                                }
                            }
                        }
                    });
                if let Some(k) = d.pair
                    && let Some(p) = &d.prepared
                {
                    let (a, b, _) = d.near[k];
                    let left = &p.layers[self.chosen];
                    let (right, range, caption) = if b < d.whole.len() {
                        (
                            left,
                            &d.whole[b],
                            format!("青色為原段 {}，橘色為原段 {} · 同物件試算", a + 1, b + 1),
                        )
                    } else {
                        let other = &d.neighbors[b - d.whole.len()];
                        let right = &p.layers[other.layer];
                        (
                            right,
                            &other.range,
                            format!(
                                "青色為{}預覽，橘色為物件 {}「{}」",
                                if d.extra > 0. { "加寬" } else { "針寬" },
                                other.layer + 1,
                                right.name
                            ),
                        )
                    };
                    small(ui, caption);
                    let height = if ui.ctx().content_rect().height() < 700. {
                        62.
                    } else {
                        84.
                    };
                    let (area, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                    let painter = ui.painter_at(area);
                    painter.rect_filled(area, 6., BG);
                    let points = |l: &Layer, r: Range<usize>| {
                        l.points[r]
                            .iter()
                            .map(|pt| pos2((pt.x + l.x) as f32, -((pt.y + l.y) as f32)))
                            .collect::<Vec<_>>()
                    };
                    let paths = [
                        points(left, d.whole[a].clone()),
                        points(right, range.clone()),
                    ];
                    let mut bounds = Rect::NOTHING;
                    for &pt in paths.iter().flatten() {
                        bounds.extend_with(pt);
                    }
                    let scale =
                        (area.shrink(8.).size() / bounds.size().max(Vec2::splat(1.))).min_elem();
                    for (mut path, color) in paths.into_iter().zip([CYAN, ORANGE]) {
                        for pt in &mut path {
                            *pt = area.center() + (*pt - bounds.center()) * scale;
                        }
                        painter.add(Shape::line(path, Stroke::new(1.3_f32, color)));
                    }
                }
            });
        }
        if d.prepared.is_none() && d.msg.is_empty() && d.tip.is_empty() {
            return;
        }
        dock(ui, |ui| {
            if let Some(e) = trouble {
                caution(ui, format!("請調整位置後再輸出 · {e}"));
            }
            if !d.msg.is_empty() {
                caution(ui, &d.msg);
            } else if d.prepared.is_none() && !d.tip.is_empty() {
                done(ui, &d.tip);
            }
            if d.prepared.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(total);
                    if !d.near.is_empty() {
                        caution(ui, format!("間距警示 {} 組 · 請核對", d.near.len()));
                    }
                });
                if primary(ui, "確認套用，可復原") {
                    answer.apply = d.prepared.take();
                }
            }
        });
    }
    /// Before and after for a change of size, position or fill.
    fn trial_card(&self, ui: &mut Ui, d: &Review, next: &Project) {
        let id = self.chosen;
        let ids = self.selected();
        if !d.info.is_empty() {
            note(ui, &d.info);
        }
        if d.mode == RECAST {
            let n = (next.layers.len() + 1).saturating_sub(self.p.layers.len());
            let Some(new) = next.layers.get(id..id + n) else {
                return;
            };
            let flat = |layers: &[Layer]| {
                let mut pts = vec![];
                for (k, l) in layers.iter().enumerate() {
                    let Some(first) = l.points.first() else {
                        continue;
                    };
                    let op = if l.color && k > 0 {
                        Kind::Color
                    } else {
                        Kind::Jump
                    };
                    pts.push(Point::new(first.x + l.x, first.y + l.y, op));
                    let moved = |v: &Point| Point::new(v.x + l.x, v.y + l.y, v.op);
                    pts.extend(l.points.iter().map(moved));
                }
                pts
            };
            let (old, new) = (flat(&self.p.layers[id..=id]), flat(new));
            let low = ui.ctx().content_rect().height() < 700.;
            let sides = [
                ("原本針跡".into(), old.as_slice()),
                (format!("轉換後 · {n} 件圖形"), new.as_slice()),
            ];
            versus(ui, if low { 130. } else { 200. }, sides);
            note(
                ui,
                "每個形狀會成為一個物件，可改尺寸、節點、針法與配色。起收針和接線會重新計算，請試繡後再生產。",
            );
            return;
        }
        if let Ok([x, y, u, v]) = next.sewn_box(&ids) {
            let (w, h) = ((u - x) as f32 / 10., (v - y) as f32 / 10.);
            pad(ui, |ui| fact(ui, "選取範圍", format!("{w:.1} × {h:.1} mm")));
        }
        let a = &next.layers[id];
        if matches!(d.mode, "尺寸與針數試算" | "放入指定範圍" | "角度與倍率") {
            let preview = |p: &Project| {
                let mut pts = vec![];
                for &i in &ids {
                    let layer = &p.layers[i];
                    if let Some(first) = layer.points.first() {
                        let (x, y) = (first.x + layer.x, first.y + layer.y);
                        pts.push(Point::new(x, y, Kind::Jump));
                    }
                    let moved = |v: &Point| Point::new(v.x + layer.x, v.y + layer.y, v.op);
                    pts.extend(layer.points.iter().map(moved));
                }
                pts
            };
            let (old, new) = (preview(&self.p), preview(next));
            let names = ["原選取範圍".into(), "調整後".into()];
            let [before, after] = names;
            let height = if ui.ctx().content_rect().height() < 700. {
                90.
            } else {
                146.
            };
            versus(ui, height, [(before, &old), (after, &new)]);
            if !a.note.is_empty() {
                note(ui, &a.note);
            }
        } else if d.mode == "填繡列重排" {
            let old = &self.p.layers[id].points;
            versus(
                ui,
                146.,
                [("原針路".into(), old), ("重排後".into(), &a.points)],
            );
        } else {
            pad(ui, |ui| sketch(ui, &a.points, 146.));
        }
        note(ui, "預覽依各圖縮放，白點起針、橘點收針。長段只畫前兩萬筆。");
    }
}
/// The orientations that fit, largest first.
fn review_turns(ui: &mut Ui, d: &mut Review, answer: &mut Answer, radius: u8) {
    card(ui, |ui| {
        note(
            ui,
            format!(
                "{} 個角度可用，由大到小排列。點選後核對下方預覽。",
                d.turns.len()
            ),
        );
        let mut take = None;
        ScrollArea::vertical()
            .id_salt("turns")
            .max_height(if ui.ctx().content_rect().height() < 700. {
                3. * LINE
            } else {
                5. * LINE
            })
            .show_rows(ui, LINE, d.turns.len(), |ui, rows| {
                for i in rows {
                    let f = &d.turns[i];
                    let name = format!("{:.1}°　等比 {:.1}%", f.angle, f.zoom * 100.);
                    let tail = format!(
                        "{}{:.1} × {:.1} mm",
                        if f.centered { "置中　" } else { "" },
                        f.size[0],
                        f.size[1]
                    );
                    if item(ui, None, &name, &tail, i == d.index).clicked() {
                        take = Some(i);
                    }
                }
            });
        ui.add_space(4.);
        if let Some(i) = take {
            d.take_turn(i);
        }
        ui.horizontal_wrapped(|ui| {
            small(ui, format!("以 {:.1}° 為中心", d.turns[d.index].angle));
            if ui
                .button("以選取角度逐度細找")
                .on_hover_text(format!("左右各 {radius}°，每 1° 試算"))
                .clicked()
            {
                answer.refine = Some((d.turns[d.index].angle, false));
            }
            if ui.button("細找 ±1° · 每 0.1°").clicked() {
                answer.refine = Some((d.turns[d.index].angle, true));
            }
        });
    });
}
/// The needles to rethread. Returns true to save the new needle table.
fn swap_list(ui: &mut Ui, d: &mut Review, old: &[Spool]) -> bool {
    if d.swaps.is_empty() {
        note(ui, "現有針位都在色差上限內，不需要換線。");
    } else {
        head(ui, &format!("需要換線 {} 支", d.swaps.len()));
        ScrollArea::vertical()
            .id_salt("swaps")
            .max_height(3.4 * LINE)
            .show_rows(ui, LINE, d.swaps.len(), |ui, rows| {
                for s in &d.swaps[rows] {
                    let size = vec2(ui.available_width(), LINE);
                    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_size(size);
                        ui.add_space(12.);
                        ui.label(format!("針 {:02}", s.needle));
                        let wide = ((ui.available_width() - 48.) / 2.).max(80.);
                        match &s.old {
                            Some(t) => thread_cell(ui, t, wide),
                            None => {
                                let area = vec2(wide, 24.);
                                let left = Layout::left_to_right(Align::Center);
                                ui.allocate_ui_with_layout(area, left, |ui| {
                                    ui.set_min_size(area);
                                    small(ui, "空針位");
                                });
                            }
                        }
                        small(ui, "→");
                        thread_cell(ui, &s.new, wide);
                    });
                }
            });
        note(ui, "先在機台換線並核對，再套用配色。這裡只改專案配線。");
    }
    acts(ui, |ui| {
        let table = ui.button("另存新針位表 CSV").clicked();
        if ui.button("還原原針位表").clicked() {
            d.stock = std::mem::take(&mut d.loaded);
            d.swaps.clear();
            // The thread choices belonged to the plan, so choose again.
            match d.rules.suggest(old, &d.stock, false) {
                Ok((v, cost)) => {
                    d.selected = cost.iter().map(|&x| x <= d.limit as f64).collect();
                    (d.threads, d.delta) = (v, cost);
                    d.msg.clear();
                }
                Err(e) => {
                    d.selected.fill(false);
                    d.msg = e.to_string();
                }
            }
        }
        table
    })
}
fn mean_width(v: &[Point]) -> f32 {
    let d = |q: &[Point]| ((q[1].x - q[0].x) as f32).hypot((q[1].y - q[0].y) as f32);
    v.windows(2).map(d).sum::<f32>() / (v.len().max(2) - 1) as f32 / 10.
}
/// One stretch of stitches in the list of columns or fills.
fn range_row(ui: &mut Ui, d: &mut Review, points: &[Point], i: usize, fill: bool) {
    let r = d.ranges[i].clone();
    let size = vec2(ui.available_width(), LINE);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(size);
        let mark = check(ui, &mut d.selected[i], &format!("{:02}", i + 1));
        if mark.changed() {
            d.stale();
        }
        let tail = if fill {
            stitch_design::fabric::Rows::detect(&points[r.clone()])
                .map(|rows| format!("{} 列 · {:.2} mm", rows.count(), rows.pitch))
        } else {
            repair::rails(&points[r.clone()]).map(|mm| format!("同側 {mm:.2} mm"))
        };
        let name = format!("指令 {}–{}　{} 針", r.start + 1, r.end, r.len());
        let tail = if d.near.iter().any(|&(a, b, _)| {
            d.whole[a].contains(&r.start) || d.whole.get(b).is_some_and(|w| w.contains(&r.start))
        }) {
            "間距警示".into()
        } else {
            tail.unwrap_or_default()
        };
        if item(ui, None, &name, &tail, d.index == i).clicked() {
            d.index = i;
            d.pair = None;
        }
    });
}
/// The three stages of an applique. Returns true to save the cutting template.
fn cut_card(ui: &mut Ui, next: &Project, first: usize, n: usize) -> bool {
    let holes = next.layers[first..first + n]
        .iter()
        .filter(|v| v.name.contains(" · 孔 "))
        .count();
    note(
        ui,
        format!(
            "裁片 {} 件 · 內孔 {holes} 件 · 共 {} 個可編輯物件",
            n - holes,
            3 * n
        ),
    );
    if n - holes > 1 {
        note(ui, "內片需獨立裁切與定位，請依定位線逐片放置。");
    }
    pad(ui, |ui| {
        ui.columns(3, |c| {
            for (i, col) in c.iter_mut().enumerate() {
                let start = first + i * n;
                let stage = &next.layers[start..start + n];
                let pts: Vec<_> = stage
                    .iter()
                    .flat_map(|l| l.points.iter().copied())
                    .collect();
                small(
                    col,
                    format!("{}  {}針", stage[0].name, stats(&pts).stitches),
                );
                sketch(col, &pts, 100.);
            }
        });
    });
    note(
        ui,
        "分別預覽各段。裁片以原尺寸輸出，列印選 100%。貼布三檔限單組作品。",
    );
    acts(ui, |ui| ui.button("另存裁片 SVG").clicked())
}

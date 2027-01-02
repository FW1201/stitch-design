//! The open canvas around the hoop, and the tools that float over it.
//! Moving or zooming the view never touches the design.
use super::*;
use stitch_design::production::Profile;

/// Space kept free around the hoop for the floating tools.
const SIDE: f32 = 28.;
const LOW: f32 = 66.;

/// The part of the canvas that stays clear of the floating tools.
pub(super) fn clear(r: Rect, tools: bool) -> Rect {
    let top = if tools { 84. } else { 44. };
    let area = Rect::from_min_max(
        r.min + vec2(SIDE.min(r.width() * 0.2), top),
        r.max - vec2(SIDE.min(r.width() * 0.2), LOW),
    );
    if area.height() > 60. {
        area
    } else {
        r.shrink(r.height().min(r.width()) * 0.2)
    }
}
/// The shift and zoom that bring `art` into `room`. `art` is given in points at
/// zoom 1, relative to the origin of the design.
fn fit(room: Vec2, art: Rect) -> (Vec2, f32) {
    let zoom = (room.x / art.width().max(1.))
        .min(room.y / art.height().max(1.))
        .clamp(workspace::ZOOM[0], 1.);
    (-art.center().to_vec2() * zoom, zoom)
}
/// The hoop together with all stitches, in points at zoom 1.
fn extent(k: f32, hoop: Rect, v: &[Point]) -> Rect {
    let mut art = hoop;
    for p in v.iter().filter(|p| p.op == Kind::Sew) {
        art.extend_with((vec2(p.x as f32, -(p.y as f32)) * (k / 10.)).to_pos2());
    }
    art
}
fn sight(pan: Vec2, zoom: f32, view: Rect, art: Rect) -> Vec2 {
    const EDGE: f32 = 60.;
    let axis = |pan: f32, from: f32, to: f32, a: f32, b: f32| {
        pan.clamp(
            from + EDGE - b * zoom,
            (to - EDGE - a * zoom).max(from + EDGE - b * zoom),
        )
    };
    vec2(
        axis(pan.x, view.left(), view.right(), art.left(), art.right()),
        axis(pan.y, view.top(), view.bottom(), art.top(), art.bottom()),
    )
}
/// Whether a needle point lies in the area that may be sewn. The same rule as `check_path`.
fn within(p: &Profile, hoop: [f32; 2], x: i32, y: i32) -> bool {
    let [a, b] = hoop.map(|w| (w - 2. * p.inset) as f64 * 5.);
    let u = (x as f64 - p.frame_center[0] as f64) / a;
    let v = (y as f64 - p.frame_center[1] as f64) / b;
    a > 0.
        && b > 0.
        && if p.oval {
            u * u + v * v <= 1.0000001
        } else {
            u.abs().max(v.abs()) <= 1.0000001
        }
}
impl Studio {
    /// Objects with needle points outside the hoop. Empty while the machine turns or moves
    /// the design, because the drawing then differs from what the hoop will hold.
    pub(super) fn strays(&self) -> Vec<usize> {
        let p = &self.p.profile;
        if p.angle != 0 || p.mirror_x || p.mirror_y || p.center || p.offset != [0, 0] {
            return vec![];
        }
        let out = |l: &Layer| {
            l.points
                .iter()
                .any(|a| a.op == Kind::Sew && !within(p, self.p.hoop, a.x + l.x, a.y + l.y))
        };
        (0..self.p.layers.len())
            .filter(|&i| out(&self.p.layers[i]))
            .collect()
    }
    /// How far each stray object has to move to fit, groups as one. None when one cannot.
    fn way_back(&self, strays: &[usize]) -> Option<Vec<(usize, [i32; 2])>> {
        let p = &self.p.profile;
        let layers = &self.p.layers;
        let mut moves: Vec<(usize, [i32; 2])> = vec![];
        for &i in strays {
            if moves.iter().any(|m| m.0 == i) {
                continue;
            }
            let g = layers[i].group;
            let set: Vec<_> = (0..layers.len())
                .filter(|&j| j == i || (g != 0 && layers[j].group == g))
                .collect();
            if set.iter().any(|&j| layers[j].locked) {
                return None;
            }
            let [x, y, u, v] = self.p.sewn_box(&set).ok()?;
            let inside = |d: [i32; 2]| {
                set.iter().all(|&j| {
                    let l = &layers[j];
                    l.points
                        .iter()
                        .filter(|a| a.op == Kind::Sew)
                        .all(|a| within(p, self.p.hoop, a.x + l.x + d[0], a.y + l.y + d[1]))
                })
            };
            let [a, b] = self.p.hoop.map(|w| ((w - 2. * p.inset) * 5.) as i32);
            let c = p.frame_center;
            let step = |lo: i32, hi: i32, half: i32, mid: i32| {
                (mid - half - lo).max(0) + (mid + half - hi).min(0)
            };
            let side = [step(x, u, a, c[0]), step(y, v, b, c[1])];
            let middle = [c[0] - (x + u) / 2, c[1] - (y + v) / 2];
            // The shortest way is enough for a square hoop. A round one may need more.
            let d = std::iter::once(side)
                .chain((1..=20).map(|n| {
                    let t = |k: usize| side[k] + (middle[k] - side[k]) * n / 20;
                    [t(0), t(1)]
                }))
                .find(|&d| inside(d))?;
            moves.extend(set.iter().map(|&j| (j, d)));
        }
        (!moves.is_empty()).then_some(moves)
    }
    pub(super) fn zoom_by(&mut self, by: f32) {
        (self.pan, self.zoom) = zoom_at(self.pan, self.zoom, by, Vec2::ZERO);
    }
    /// Shows the hoop and every object, also those parked beside the hoop.
    pub(super) fn show_all(&mut self, room: Vec2, k: f32, hoop: Rect, v: &[Point]) {
        (self.pan, self.zoom) = fit(room, extent(k, hoop, v));
    }
    /// Stops a fling before the last corner of the work leaves the canvas.
    /// `view` is the canvas as seen from the middle of its free part.
    pub(super) fn keep_in_sight(&mut self, view: Rect, k: f32, hoop: Rect, v: &[Point]) {
        self.pan = sight(self.pan, self.zoom, view, extent(k, hoop, v));
    }
    /// The grid covers the whole surface. Its step grows when the lines would crowd.
    pub(super) fn surface(&self, paint: &Painter, r: Rect, mid: Pos2, k: f32, light: bool) -> f32 {
        let step = [10., 50., 100., 500.]
            .into_iter()
            .find(|s| s * k >= 9.)
            .unwrap_or(500.);
        if !self.ctl.draw_grid || k <= 0. {
            return step;
        }
        let pen = |n: i32| {
            let strong = n == 0;
            let col = if light {
                Color32::from_rgba_unmultiplied(40, 74, 128, if strong { 90 } else { 30 })
            } else {
                Color32::from_rgba_unmultiplied(150, 190, 235, if strong { 90 } else { 34 })
            };
            Stroke::new(0.7_f32, col)
        };
        let gap = step * k;
        let range = |from: f32, to: f32, at: f32| {
            ((from - at) / gap).ceil() as i32..=((to - at) / gap).floor() as i32
        };
        for n in range(r.left(), r.right(), mid.x) {
            paint.vline(mid.x + n as f32 * gap, r.y_range(), pen(n));
        }
        for n in range(r.top(), r.bottom(), mid.y) {
            paint.hline(r.x_range(), mid.y + n as f32 * gap, pen(n));
        }
        step
    }
    /// Marks the objects that stick out of the hoop.
    pub(super) fn mark_strays(&self, paint: &Painter, mid: Pos2, k: f32, strays: &[usize]) {
        for &i in strays {
            if self.p.layers[i].hidden {
                continue;
            }
            let Ok([x, y, u, v]) = self.p.sewn_box(&[i]) else {
                continue;
            };
            let b = Rect::from_min_max(
                mid + vec2(x as f32, -v as f32) * k / 10.,
                mid + vec2(u as f32, -y as f32) * k / 10.,
            )
            .expand(3.);
            let pen = Stroke::new(1.8_f32, ORANGE);
            let c = [
                b.left_top(),
                b.right_top(),
                b.right_bottom(),
                b.left_bottom(),
                b.left_top(),
            ];
            paint.extend(Shape::dashed_line(&c, pen, 6., 4.));
        }
    }
    /// Says what sticks out and offers the way back. Never hidden while it is true.
    pub(super) fn stray_note(&mut self, ui: &mut Ui, at: Rect, strays: &[usize]) {
        let Some(&first) = strays.first() else {
            return;
        };
        let text = if strays.len() == 1 {
            let name: String = self.p.layers[first].name.chars().take(10).collect();
            format!("「{name}」超出繡框")
        } else {
            format!("{} 件超出繡框", strays.len())
        };
        let moves = self.way_back(strays);
        let mut go = false;
        shelf(ui, at, "strays", |ui| {
            ui.add_space(6.);
            ui.add(svg(ui, "warn", 17., warn(ui)));
            ui.add_space(4.);
            ui.add(Label::new(RichText::new(text).color(warn(ui)).strong()).extend());
            ui.add_space(6.);
            if moves.is_some() {
                go = ui.button("移回繡框內").clicked();
            } else {
                small(ui, "請縮小或換較大的繡框");
                ui.add_space(6.);
            }
        });
        if go
            && !self.guard_draft()
            && let Some(moves) = moves
        {
            self.checkpoint();
            for (i, [x, y]) in moves {
                let l = &mut self.p.layers[i];
                l.x += x;
                l.y += y;
            }
            self.status = Status::done("已移回繡框內，可按復原取消");
        }
    }
    /// View settings at the lower edge of the canvas.
    pub(super) fn view_tools(&mut self, ui: &mut Ui, at: Rect, light: bool, preview: bool) {
        let tight = at.width() < 420.;
        shelf(ui, at, "view", |ui| {
            if toggle(ui, "grid", self.ctl.draw_grid, "格線").clicked() {
                self.ctl.draw_grid = !self.ctl.draw_grid;
            }
            if toggle(ui, "hop", self.jumps, "移框路線").clicked() {
                self.jumps = !self.jumps;
            }
            let tip = if light {
                "布色 · 改看深色布，右鍵恢復自動"
            } else {
                "布色 · 改看淺色布，右鍵恢復自動"
            };
            let cloth = symbol(ui, "cloth", tip);
            if cloth.clicked() {
                self.ctl.light = Some(!light);
            }
            if cloth.secondary_clicked() {
                self.ctl.light = None;
            }
            if !tight {
                ui.separator();
            }
            if symbol(ui, "minus", &format!("縮小 · {}", keys("-"))).clicked() {
                self.zoom_by(1. / 1.2);
            }
            let zoom = Label::new(format!("{:.0}%", self.zoom * 100.));
            ui.add_sized([48., 30.], zoom);
            if symbol(ui, "plus", &format!("放大 · {}", keys("+"))).clicked() {
                self.zoom_by(1.2);
            }
            if symbol(ui, "all", &format!("看全部 · {}", keys("0"))).clicked() {
                self.nav.fit = true;
            }
            if preview {
                ui.separator();
                self.render_tools(ui);
            }
        });
    }
    /// Tools for the chosen objects at the upper edge of the canvas.
    pub(super) fn select_tools(&mut self, ui: &mut Ui, at: Rect) {
        let ids = self.selected();
        let Some(&first) = ids.first() else {
            return;
        };
        let last = ids[ids.len() - 1];
        let many = ids.len() > 1;
        let all = |f: fn(&Layer) -> bool| ids.iter().all(|&i| f(&self.p.layers[i]));
        let locked = ids.iter().any(|&i| self.p.layers[i].locked);
        let (shut, hidden) = (all(|l| l.locked), all(|l| l.hidden));
        let g = self.p.layers[first].group;
        let grouped = g != 0 && ids.iter().all(|&i| self.p.layers[i].group == g);
        let roomy = at.width() > 690.;
        let mut act = Act::None;
        shelf(ui, at, "select", |ui| {
            if many && roomy {
                ui.add_space(6.);
                ui.strong(format!("已選 {} 件", ids.len()));
                ui.add_space(4.);
                ui.separator();
            }
            for (icon, tip, what) in [
                ("copy", "複製一份", Act::Copy),
                ("fore", "先繡 · 往前一位", Act::Earlier),
                ("back", "後繡 · 往後一位", Act::Later),
            ] {
                if symbol(ui, icon, tip).clicked() {
                    act = what;
                }
            }
            ui.separator();
            ui.add_enabled_ui(!locked, |ui| {
                for (icon, tip, what) in [
                    ("rotl", "左轉 90°", Act::Shape([1.; 2], 90., false)),
                    ("rotr", "右轉 90°", Act::Shape([1.; 2], -90., false)),
                    ("mx", "左右翻面", Act::Shape([-1., 1.], 0., false)),
                    ("my", "上下翻面", Act::Shape([1., -1.], 0., false)),
                    ("center", "移至原點", Act::Shape([1.; 2], 0., true)),
                ] {
                    if symbol(ui, icon, tip).clicked() {
                        act = what;
                    }
                }
                if many {
                    ui.separator();
                    let (icon, tip) = if grouped {
                        ("ungroup", "解散群組")
                    } else {
                        ("group", "群組")
                    };
                    if symbol(ui, icon, tip).clicked() {
                        act = Act::Group(grouped);
                    }
                    let face = Button::image(svg(ui, "ach", 19., ink(ui)))
                        .frame_when_inactive(false)
                        .min_size(vec2(34., 34.));
                    let menu = eg::containers::menu::MenuButton::from_button(face).ui(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.;
                            for (n, (icon, tip)) in ALIGN.iter().enumerate() {
                                if symbol(ui, icon, tip).clicked() {
                                    act = Act::Align(n);
                                    ui.close();
                                }
                            }
                        });
                    });
                    menu.0.on_hover_text("對齊");
                }
            });
            ui.separator();
            let (icon, tip) = if shut {
                ("lock", "已鎖定 · 按一下解除")
            } else {
                ("unlock", "鎖定，避免誤改")
            };
            if toggle(ui, icon, shut, tip).clicked() {
                act = Act::Lock(!shut);
            }
            let (icon, tip) = if hidden {
                ("hide", "畫布已隱藏，仍會繡 · 按一下顯示")
            } else {
                ("eye", "只在畫布隱藏，仍會繡")
            };
            if toggle(ui, icon, hidden, tip).clicked() {
                act = Act::Hide(!hidden);
            }
            ui.separator();
            let gone = ui.add_enabled_ui(!locked, |ui| {
                if at.width() > 540. {
                    let face = Button::image_and_text(svg(ui, "trash", 18., ink(ui)), "移除");
                    ui.add(face.frame_when_inactive(false).min_size(vec2(0., 34.)))
                } else {
                    symbol(ui, "trash", "移除")
                }
            });
            if gone
                .inner
                .on_hover_text("移除選取的物件 · Delete")
                .clicked()
            {
                act = Act::Remove;
            }
        });
        if !matches!(act, Act::None) && self.guard_draft() {
            return;
        }
        match act {
            Act::None => {}
            Act::Copy => {
                if self.copy_set(false) {
                    self.paste_set();
                }
            }
            Act::Earlier => self.reorder(first, self.step(first, false)),
            Act::Later => self.reorder(last, self.step(last, true)),
            Act::Shape(scale, angle, center) => self.apply_shape(&ids, scale, angle, center),
            Act::Group(clear) => self.group(clear),
            Act::Align(n) => self.align(n),
            Act::Lock(on) => {
                self.checkpoint();
                for i in ids {
                    self.p.layers[i].locked = on;
                }
            }
            Act::Hide(on) => {
                self.checkpoint();
                for i in ids {
                    self.p.layers[i].hidden = on;
                }
            }
            Act::Remove => self.remove_set(),
        }
    }
    pub(super) fn remove_set(&mut self) {
        let ids = self.selected();
        if ids.is_empty() {
            return;
        }
        if ids.iter().any(|&i| self.p.layers[i].locked) {
            self.status = Status::hint("選取範圍含鎖定物件，請先解除鎖定");
            return;
        }
        self.checkpoint();
        for &i in ids.iter().rev() {
            self.p.layers.remove(i);
        }
        self.desk.multi.clear();
        self.chosen = self.chosen.min(self.p.layers.len().saturating_sub(1));
        self.bench.nodes = false;
        self.point = 0;
        self.ctl.overwrite = false;
        self.p.sync_colors();
        self.status = Status::done(format!("已移除 {} 件，可按復原取回", ids.len()));
    }
    /// What to begin with on an empty canvas.
    pub(super) fn starts(&mut self, ui: &mut Ui, r: Rect) {
        let size = vec2((r.width() - 56.).min(480.), 236.);
        let at = Rect::from_center_size(r.center() - vec2(0., 12.), size);
        let mut go = None;
        let mut open = None;
        let recent = self.library.latest();
        let child = &mut ui.new_child(UiBuilder::new().max_rect(at));
        child.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(12., 8.);
            let l = look(ui);
            let wide = (size.x - 24.) / 3.;
            ui.horizontal(|ui| {
                for (i, (icon, name, tip)) in [
                    ("text", "打字", "輸入名字或短句，立刻看到針跡"),
                    ("folder", "放圖案", "SVG、PNG、JPEG 或舊繡檔"),
                    ("batch", "匯入名單", "CSV 或 Excel，一次排好整批"),
                ]
                .iter()
                .enumerate()
                {
                    let (c, res) = ui.allocate_exact_size(vec2(wide, 124.), Sense::click());
                    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, *name));
                    let t = ui.ctx().animate_bool(res.id, res.hovered());
                    let pen = Stroke::new(1.2_f32, l.line.lerp_to_gamma(l.key, t));
                    let back = l.card.lerp_to_gamma(l.soft, t);
                    ui.painter().rect(c, 14, back, pen, StrokeKind::Inside);
                    let spot = Rect::from_center_size(c.center() - vec2(0., 16.), vec2(40., 40.));
                    svg(ui, icon, 40., l.key).paint_at(ui, spot);
                    let text = words(ui, name, 16., l.ink, wide, false);
                    let x = c.center().x - text.size().x * 0.5;
                    put(ui, pos2(x, c.center().y + 34.), text, l.ink);
                    if res
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(*tip)
                        .clicked()
                    {
                        go = Some(i);
                    }
                }
            });
            if !recent.is_empty() {
                ui.add_space(4.);
                card(ui, |ui| {
                    for path in &recent {
                        let name = path.file_stem().unwrap_or_default().to_string_lossy();
                        if item(ui, None, &name, "最近作品", false).clicked() {
                            open = Some(path.clone());
                        }
                    }
                });
            }
        });
        if let Some(path) = open {
            self.library.request = Some(path);
        }
        match go {
            Some(0) => {
                self.switch_page(0, Some(0));
                self.nav.typing = true;
            }
            Some(1) => self.import_art(),
            Some(_) => {
                self.switch_page(1, None);
                self.import_names();
            }
            None => {}
        }
    }
}
pub(super) const ALIGN: [(&str, &str); 6] = [
    ("al", "靠左"),
    ("ar", "靠右"),
    ("at", "靠上"),
    ("ab", "靠下"),
    ("ach", "水平居中"),
    ("acv", "垂直居中"),
];
#[derive(Clone, Copy)]
enum Act {
    None,
    Copy,
    Earlier,
    Later,
    Shape([f64; 2], f64, bool),
    Group(bool),
    Align(usize),
    Lock(bool),
    Hide(bool),
    Remove,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn block(x: i32, y: i32) -> Layer {
        let mut l = Layer::new(
            "方塊",
            vec![
                Point::new(-50, -50, Kind::Jump),
                Point::new(-50, -50, Kind::Sew),
                Point::new(50, 50, Kind::Sew),
            ],
        );
        (l.x, l.y) = (x, y);
        l
    }
    #[test]
    fn hoop_marks_agree_with_the_output_check() {
        let mut p = Profile::default();
        for oval in [false, true] {
            p.oval = oval;
            p.inset = 2.;
            p.frame_center = [30, -20];
            for x in (-700..=700).step_by(35) {
                for y in (-500..=500).step_by(35) {
                    // The origin has to be inside as well for a whole path.
                    let path = p.check_path(&[Point::new(x, y, Kind::Sew)], [100., 60.]);
                    assert_eq!(
                        within(&p, [100., 60.], x, y),
                        path.is_ok(),
                        "{x} {y} {oval}"
                    );
                }
            }
        }
    }
    #[test]
    fn parked_objects_are_reported_and_brought_back_in_one_step() {
        for oval in [false, true] {
            let mut a = Studio::new();
            a.p.hoop = [100., 60.];
            a.p.profile.oval = oval;
            a.p.layers = vec![block(0, 0), block(900, 300)];
            assert_eq!(a.strays(), [1]);
            assert!(a.p.output("A1").is_err(), "the output check still stops it");
            let moves = a.way_back(&[1]).unwrap();
            for (i, [x, y]) in moves {
                a.p.layers[i].x += x;
                a.p.layers[i].y += y;
            }
            assert!(a.strays().is_empty());
            assert_eq!((a.p.layers[0].x, a.p.layers[0].y), (0, 0));
            a.p.layers[1].x = 900;
            a.p.layers[1].locked = true;
            assert!(a.way_back(&[1]).is_none());
        }
        let mut a = Studio::new();
        a.p.hoop = [100., 60.];
        a.p.layers = vec![block(0, 0), block(480, 0)];
        for l in &mut a.p.layers {
            l.group = 3;
        }
        // A group moves as one.
        assert_eq!(a.way_back(&[1]).unwrap(), [(0, [-30, 0]), (1, [-30, 0])]);
        a.p.profile.angle = 1;
        assert!(a.strays().is_empty());
    }
    #[test]
    fn everything_fits_into_view() {
        let room = vec2(500., 300.);
        let hoop = Rect::from_center_size(Pos2::ZERO, vec2(480., 290.));
        let (pan, zoom) = fit(room, hoop);
        assert_eq!((pan, zoom), (Vec2::ZERO, 1.));
        let far = hoop.union(Rect::from_min_size(pos2(900., 400.), vec2(80., 60.)));
        let (pan, zoom) = fit(room, far);
        for q in [far.min, far.max] {
            let at = pan + q.to_vec2() * zoom;
            assert!(at.x.abs() <= 250.1 && at.y.abs() <= 150.1, "{at}");
        }
    }
    #[test]
    fn a_fling_cannot_lose_the_work() {
        let view = Rect::from_center_size(Pos2::ZERO, vec2(600., 400.));
        let art = Rect::from_center_size(Pos2::ZERO, vec2(480., 290.));
        for zoom in [0.05, 1., 40.] {
            assert_eq!(sight(vec2(30., -20.), zoom, view, art), vec2(30., -20.));
            for far in [vec2(9e4, -9e4), vec2(-9e4, 9e4)] {
                let pan = sight(far, zoom, view, art);
                let seen = Rect::from_center_size(pan.to_pos2(), art.size() * zoom);
                assert!(seen.intersects(view), "{zoom} {pan}");
            }
        }
    }
    #[test]
    fn removing_objects_can_be_undone_and_spares_locked_ones() {
        let mut a = Studio::new();
        a.p.layers = vec![block(0, 0), block(20, 0), block(40, 0)];
        a.p.sync_colors();
        let old = a.p.clone();
        a.chosen = 2;
        a.desk.multi = vec![1, 2];
        a.p.layers[1].locked = true;
        a.remove_set();
        assert_eq!(a.p.layers.len(), 3);
        a.p.layers[1].locked = false;
        a.remove_set();
        assert_eq!((a.p.layers.len(), a.chosen), (1, 0));
        assert!(a.history.last().unwrap() == &old);
    }
}

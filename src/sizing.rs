//! Direct manipulation uses the sewn bounding box in design coordinates.
//! Only release commits a new design. A drag does not change output settings.
use super::*;
#[derive(Default)]
pub(super) struct Sizing {
    key: Option<(Vec<usize>, [i32; 4])>,
    pub free: bool,
    fit: [f64; 2],
    inset: f64,
    middle: bool,
    radius: Option<u8>,
    scale: [f64; 2],
    angle: f64,
}
pub(super) struct Handle {
    ids: Vec<usize>,
    bounds: [i32; 4],
    start: Vec2,
    turn: bool,
    scale: [f64; 2],
    angle: f64,
}
fn dims([x, y, u, v]: [i32; 4]) -> [f64; 2] {
    [(u - x) as f64 / 10., (v - y) as f64 / 10.]
}
fn drag_ratio(start: Vec2, end: Vec2, free: bool) -> [f64; 2] {
    let limit = |v: f32| f64::from(v).clamp(0.2, 3.);
    if !free {
        [limit(start.dot(end) / start.length_sq().max(1.)); 2]
    } else {
        let axis = |s: f32, e: f32| if s.abs() < 1. { 1. } else { limit(e / s) };
        [axis(start.x, end.x), axis(start.y, end.y)]
    }
}
fn turn_angle(d: Vec2, snap: bool) -> f64 {
    let angle = f64::from((-d.x).atan2(-d.y).to_degrees());
    let unit = if snap { 15. } else { 0.1 };
    (angle / unit).round() * unit
}
impl Studio {
    pub(super) fn fit_radius(&self) -> u8 {
        self.nav.sizing.radius.unwrap_or(7)
    }
    /// Refine a selected comparison result against the unchanged source project.
    pub(super) fn refine_fit_angle(&mut self, angle: f64, tenths: bool) {
        let ids = self.selected();
        let state = &mut self.nav.sizing;
        if state.fit == [0.; 2] {
            state.fit = self.p.hoop.map(f64::from);
        }
        let box_mm = state.fit.map(|n| n - 2. * state.inset);
        let (middle, radius) = (state.middle, Some(*state.radius.get_or_insert(7)));
        let (pivot, regenerate, density) =
            (self.bench.pivot, self.bench.regenerate, self.bench.density);
        let source = self.p.clone();
        self.bench.review = Some(assist::Review::compare_angles(move || {
            if tenths {
                return source
                    .refine_tenths(&ids, box_mm, angle, pivot, regenerate, density, middle);
            }
            source.search_angles(
                &ids, box_mm, angle, pivot, regenerate, density, middle, radius,
            )
        }));
    }
    fn apply_shape(&mut self, ids: &[usize], scale: [f64; 2], angle: f64, center: bool) {
        if !center && scale == [1., 1.] && angle == 0. {
            return;
        }
        let mut next = self.p.clone();
        let result = if center {
            next.transform_set(ids, 6, 1., false)
        } else {
            next.pivot_shape(
                ids,
                scale,
                angle,
                self.bench.regenerate,
                self.bench.density,
                self.bench.pivot,
            )
        };
        match result {
            Ok(()) => {
                let Ok(b) = next.sewn_box(ids) else {
                    self.status = Status::hint("變形後沒有落針，已保留原作");
                    return;
                };
                let [w, h] = dims(b);
                let count = |p: &Project| {
                    ids.iter()
                        .map(|&i| stats(&p.layers[i].points).stitches)
                        .sum::<usize>()
                };
                let old = count(&self.p);
                let new = count(&next);
                self.checkpoint();
                self.p = next;
                self.progress = 1.;
                self.play = false;
                self.bench.range_key = None;
                self.ctl.hotspot = None;
                self.ctl.overwrite = false;
                self.nav.sizing.key = None;
                self.status = Status::done(format!(
                    "{} 件 · 實際 {w:.1} × {h:.1} mm · {old} → {new} 落針，請核對密度與繡框",
                    ids.len()
                ));
            }
            Err(e) => self.status = Status::fail(format!("未變更 · {e:#}")),
        }
    }
    pub(super) fn sizing(&mut self, ui: &mut Ui) {
        let ids = self.selected();
        let Ok(bounds) = self.p.sewn_box(&ids) else {
            card(ui, |ui| note(ui, "請先選取物件"));
            return;
        };
        let original = dims(bounds);
        let state = &mut self.nav.sizing;
        if !state
            .key
            .as_ref()
            .is_some_and(|(a, b)| a == &ids && *b == bounds)
        {
            state.key = Some((ids.clone(), bounds));
            state.scale = [1.; 2];
            state.angle = 0.;
        }
        let tail = format!(
            "{} 件　{:.1} × {:.1} mm",
            ids.len(),
            original[0],
            original[1]
        );
        group_with(ui, "尺寸與方向", &tail, |ui| {
            self.size_rows(ui, original);
            let labels = [
                "左上", "上中", "右上", "左中", "中心", "右中", "左下", "下中", "右下",
            ];
            let pivot = &mut self.bench.pivot;
            let head = format!("固定位置 · {}", labels[*pivot]);
            fold(ui, "anchor-grid", &head, "", *pivot != 4, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                for i in [0, 3, 6] {
                    let on = pivot.checked_sub(i).filter(|n| *n < 3);
                    if let Some(n) = strip(ui, on, &labels[i..i + 3], ui.available_width()) {
                        *pivot = i + n;
                    }
                }
                note(ui, "拖曳其他角調整大小，旋轉也以此點為中心。");
            });
            fold(ui, "fit", "放入指定範圍", "", false, |ui| {
                self.fit_rows(ui, &ids, labels[self.bench.pivot])
            });
            self.trial(ui, &ids);
            note(ui, "角點縮放，圓點旋轉。按住 Shift 每次轉 15°。");
        });
        let mut action = None;
        group(ui, "旋轉與翻面", |ui| {
            acts(ui, |ui| {
                for (icon, name, scale, angle, center) in [
                    ("rotl", "左轉 90°", [1.; 2], 90., false),
                    ("rotr", "右轉 90°", [1.; 2], -90., false),
                    ("mx", "左右翻面", [-1., 1.], 0., false),
                    ("my", "上下翻面", [1., -1.], 0., false),
                    ("center", "移至原點", [1.; 2], 0., true),
                ] {
                    if tool(ui, icon, name).clicked() {
                        action = Some((scale, angle, center))
                    }
                }
            });
        });
        if dock(ui, |ui| primary(ui, "套用尺寸與角度")) {
            let state = &self.nav.sizing;
            action = Some((state.scale, state.angle, false));
        }
        if let Some((s, a, c)) = action {
            self.apply_shape(&ids, s, a, c);
        }
    }
    fn size_rows(&mut self, ui: &mut Ui, original: [f64; 2]) {
        let state = &mut self.nav.sizing;
        for (i, name) in ["寬", "高"].into_iter().enumerate() {
            let mut mm = original[i] * state.scale[i];
            let real = original[i] > 0.;
            let value = DragValue::new(&mut mm)
                .range(original[i] * 0.2..=original[i] * 3.)
                .speed(0.1)
                .fixed_decimals(1)
                .suffix(" mm");
            let edit = row(ui, name, |ui| {
                ui.add_enabled_ui(real, |ui| field(ui, value, WIDE)).inner
            });
            if edit.changed() && real {
                let r = (mm / original[i]).clamp(0.2, 3.);
                state.scale[i] = r;
                if !state.free {
                    state.scale = [r; 2];
                }
            }
        }
        row(ui, "比例", |ui| {
            if state.free {
                small(ui, "自由比例");
                return;
            }
            let mut percent = state.scale[0] * 100.;
            if entry(ui, &mut percent, 20., 300., 1., " %") {
                state.scale = [percent / 100.; 2];
            }
        });
        row(ui, "旋轉", |ui| {
            let value = DragValue::new(&mut state.angle)
                .range(-360.0..=360.)
                .speed(1.)
                .suffix("°");
            field(ui, value, WIDE);
            small(ui, "正值向左");
        });
        let mut lock = !state.free;
        if switch(ui, &mut lock, "鎖定比例")
            .on_hover_text("點選切換，鎖定時寬高連動")
            .changed()
        {
            state.free = !lock;
            if lock {
                state.scale = [state.scale[usize::from(original[0] == 0.)]; 2];
            }
        }
    }
    /// Checks the values that are typed in but not applied yet.
    fn trial(&mut self, ui: &mut Ui, ids: &[usize]) {
        let state = &mut self.nav.sizing;
        let changed = state.scale != [1.; 2] || state.angle != 0.;
        let (mut run, mut reset) = (false, false);
        acts(ui, |ui| {
            ui.add_enabled_ui(changed, |ui| {
                let why = "寬、高、比例和旋轉都沒有變更";
                run = tool(ui, "find", "試算尺寸與針數")
                    .on_disabled_hover_text(why)
                    .clicked();
                reset = symbol(ui, "reset", "重設未套用的數值").clicked();
            });
        });
        if reset {
            state.scale = [1.; 2];
            state.angle = 0.;
        }
        if run {
            let mut next = self.p.clone();
            let result = next
                .pivot_shape(
                    ids,
                    state.scale,
                    state.angle,
                    self.bench.regenerate,
                    self.bench.density,
                    self.bench.pivot,
                )
                .map(|_| next);
            self.bench.review = Some(assist::Review::change("尺寸與針數試算", result));
        }
    }
    fn fit_rows(&mut self, ui: &mut Ui, ids: &[usize], anchor: &str) {
        let state = &mut self.nav.sizing;
        if state.fit == [0.; 2] {
            state.fit = self.p.hoop.map(f64::from);
        }
        for (v, name) in state.fit.iter_mut().zip(["寬", "高"]) {
            num(ui, name, v, 0.1, 2000., 0.1, " mm");
        }
        num(ui, "四邊各留", &mut state.inset, 0., 200., 0.1, " mm");
        switch(ui, &mut state.middle, "比較角度時加試可繡區中央")
            .on_hover_text("原位置放不下或明顯較小時，改用置中位置。");
        let radius = state.radius.get_or_insert(7);
        num(ui, "細找左右", radius, 0, 15, 1., "°");
        small(ui, "以旋轉欄角度為中心，每 1° 比較。設 0° 可固定朝向。");
        note(
            ui,
            format!(
                "依 {:.1}° 和{anchor}定位等比例試算，取代上方縮放值。",
                state.angle
            ),
        );
        acts(ui, |ui| {
            if ui.button("取繡框尺寸").clicked() {
                state.fit = self.p.hoop.map(f64::from);
            }
            let box_mm = state.fit.map(|n| n - 2. * state.inset);
            if tool(ui, "find", "試算放入範圍").clicked() {
                let result = self
                    .p
                    .fit_sewn(
                        ids,
                        box_mm,
                        state.angle,
                        self.bench.pivot,
                        self.bench.regenerate,
                        self.bench.density,
                    )
                    .map(|(q, z)| {
                        (
                            q,
                            format!(
                                "可用 {:.1} × {:.1} mm · 等比 {:.1}% · {:.1}°",
                                box_mm[0],
                                box_mm[1],
                                100. * z,
                                state.angle
                            ),
                        )
                    });
                self.bench.review = Some(assist::Review::fit(result));
            }
            if tool(ui, "rotl", "比較原角與左轉 90°")
                .on_hover_text("按輸出方向比較兩個角度。若超框或碰到夾具，逐步縮小後再試。")
                .clicked()
            {
                let source = self.p.clone();
                let set = ids.to_vec();
                let (angle, pivot, regenerate, density) = (
                    state.angle,
                    self.bench.pivot,
                    self.bench.regenerate,
                    self.bench.density,
                );
                self.bench.review = Some(assist::Review::compare_frames(move || {
                    source.fit_frame(&set, box_mm, angle, pivot, regenerate, density)
                }));
            }
            let fine = tool(ui, "find", "逐度細找").clicked();
            if tool(ui, "rotr", "比較 12 個角度")
                .on_hover_text("以目前角度為準，每 15° 試算一次，由你挑選方向。")
                .clicked()
                || fine
            {
                let radius = if fine { state.radius } else { None };
                let source = self.p.clone();
                let set = ids.to_vec();
                let (angle, middle, pivot, regenerate, density) = (
                    state.angle,
                    state.middle,
                    self.bench.pivot,
                    self.bench.regenerate,
                    self.bench.density,
                );
                self.bench.review = Some(assist::Review::compare_angles(move || {
                    source.search_angles(
                        &set, box_mm, angle, pivot, regenerate, density, middle, radius,
                    )
                }));
            }
        });
    }
    pub(super) fn rebuild_options(&mut self, ui: &mut Ui) {
        let ids = self.selected();
        if self.p.sewn_box(&ids).is_err() {
            return;
        }
        fold(ui, "rebuild", "重算向量與走線", "", false, |ui| {
            switch(ui, &mut self.bench.regenerate, "按來源重算，針跡自動分針");
            if self.bench.regenerate
                && ids.iter().any(|&i| {
                    let l = &self.p.layers[i];
                    l.modified || (l.source.is_none() && l.line.is_none())
                })
            {
                switch(ui, &mut self.bench.density, "維持包針與規則填繡間距")
                    .on_hover_text("辨識混合段內的規則填繡與包針。變形後無法辨識的區域僅補針。");
                if self.bench.density {
                    note(ui, "含混合段。鎖針、折返與不規則區域請逐針核對。");
                }
                let limit = &mut self.p.profile.max_stitch;
                num(ui, "補針上限", limit, 0.5, 12.1, 0.1, " mm");
                note(ui, "與輸出針距提示共用設定。");
            }
            note(ui, "依實際落針顯示尺寸。重算後可能有少許差異。");
        });
    }
    pub(super) fn handles(&mut self, r: &Response, paint: &Painter, mid: Pos2, k: f32) -> bool {
        let ids = self.selected();
        let Ok(bounds) = self.p.sewn_box(&ids) else {
            self.nav.hand = None;
            return false;
        };
        if ids
            .iter()
            .any(|&i| self.p.layers[i].locked || self.p.layers[i].hidden)
            || k <= 0.
        {
            self.nav.hand = None;
            return false;
        }
        let [x, y, u, v] = bounds;
        let b = Rect::from_min_max(
            mid + vec2(x as f32, -v as f32) * k / 10.,
            mid + vec2(u as f32, -y as f32) * k / 10.,
        )
        .expand(6.);
        let pivot = self.bench.pivot;
        let c = b.center()
            + vec2((pivot % 3) as f32 - 1., (pivot / 3) as f32 - 1.) * b.shrink(6.).size() * 0.5;
        let top = b.center_top();
        let rotate = top - vec2(0., 26.);
        let corners = [
            b.left_top(),
            b.right_top(),
            b.left_bottom(),
            b.right_bottom(),
        ];
        let col = if self.ctl.light == Some(true) {
            Color32::from_rgb(9, 103, 83)
        } else {
            Color32::from_rgb(31, 174, 151)
        };
        let stroke = Stroke::new(1.5_f32, col);
        paint.rect_stroke(b, 2., stroke, StrokeKind::Outside);
        paint.line_segment([top, rotate], stroke);
        for q in corners {
            let rect = Rect::from_center_size(q, Vec2::splat(9.));
            paint.rect(rect, 2., Color32::WHITE, stroke, StrokeKind::Outside);
        }
        paint.circle(rotate, 5.5, Color32::WHITE, stroke);
        if pivot != 4 && self.tab == 0 && self.desk.design == 1 {
            paint.circle(c, 4., ORANGE, Stroke::new(1_f32, Color32::WHITE));
        }
        let hit = |p: Pos2| {
            if p.distance(rotate) < 12. {
                Some(4)
            } else {
                corners
                    .iter()
                    .position(|q| q.distance(p) < 11. && q.distance(c) > 8.6)
            }
        };
        if r.hovered()
            && let Some(i) = r.hover_pos().and_then(hit)
        {
            r.ctx.set_cursor_icon(match i {
                4 => CursorIcon::Grab,
                0 | 3 => CursorIcon::ResizeNwSe,
                _ => CursorIcon::ResizeNeSw,
            });
            if r.clicked() {
                self.nav.files = false;
                self.desk.design = 1;
                return true;
            }
        }
        if r.drag_started()
            && let Some(q) = r.ctx.input(|i| i.pointer.press_origin())
            && let Some(i) = hit(q)
        {
            self.nav.hand = Some(Handle {
                ids: ids.clone(),
                bounds,
                start: q - c,
                turn: i == 4,
                scale: [1.; 2],
                angle: 0.,
            });
            self.desk.moving.clear();
        }
        let Some(h) = &mut self.nav.hand else {
            return false;
        };
        if ids != h.ids || bounds != h.bounds || r.ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.nav.hand = None;
            return true;
        }
        if let Some(p) = r.interact_pointer_pos() {
            let d = p - c;
            if h.turn {
                let deg = turn_angle(d, false) - turn_angle(h.start, false);
                let a = (deg + 180.).rem_euclid(360.) - 180.;
                h.angle = if r.ctx.input(|i| i.modifiers.shift) {
                    (a / 15.).round() * 15.
                } else {
                    a
                }
            } else {
                h.scale = drag_ratio(h.start, d, self.nav.sizing.free);
            }
            let angle = (-h.angle).to_radians();
            let (s, cos) = (angle.sin() as f32, angle.cos() as f32);
            let mut frame = vec![];
            for q in corners {
                let t = (q - c) * vec2(h.scale[0] as f32, h.scale[1] as f32);
                frame.push(c + vec2(t.x * cos - t.y * s, t.x * s + t.y * cos));
            }
            paint.add(Shape::closed_line(frame, Stroke::new(2_f32, ORANGE)));
            let [w, hgt] = dims(bounds);
            let text = if h.turn {
                format!("{:.1}°", h.angle)
            } else {
                format!("{:.1} × {:.1} mm", w * h.scale[0], hgt * h.scale[1])
            };
            let on_label = Color32::from_rgb(26, 48, 47);
            let pos = r.rect.shrink2(vec2(86., 19.)).clamp(p + vec2(0., 30.));
            paint.rect_filled(Rect::from_center_size(pos, vec2(160., 30.)), 6., on_label);
            paint.text(
                pos,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(15.),
                Color32::WHITE,
            );
        }
        if r.drag_stopped() {
            let h = self.nav.hand.take().unwrap();
            self.apply_shape(&ids, h.scale, h.angle, false);
            self.nav.files = false;
            self.desk.design = 1;
        } else if !r.dragged() {
            self.nav.hand = None;
        }
        true
    }
}
#[test]
fn direct_controls() {
    assert_eq!(turn_angle(vec2(-1., 0.), false), 90.);
    assert_eq!(turn_angle(vec2(0.9, -1.), true), -45.);
    assert_eq!(drag_ratio(vec2(2., 2.), vec2(2., 4.), false), [1.5; 2]);
    assert_eq!(drag_ratio(vec2(2., 2.), vec2(2., 4.), true), [1., 2.]);
}

#[cfg(test)]
mod interaction {
    use super::*;
    use eg::Event;
    fn pointer(p: Pos2, down: bool) -> Event {
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: down,
            modifiers: Modifiers::default(),
        }
    }
    fn frame(ctx: &eg::Context, app: &mut Studio, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let (_, r) = ui.allocate_exact_size(vec2(600., 450.), Sense::click_and_drag());
                if !app.handles(&r, ui.painter(), pos2(300., 220.), 10.) {
                    app.select_canvas(&r, ui.painter(), pos2(300., 220.), 10.);
                }
            });
        });
    }
    fn drag(app: &mut Studio, from: Pos2, to: Pos2) {
        let ctx = eg::Context::default();
        frame(&ctx, app, vec![]);
        frame(
            &ctx,
            app,
            vec![Event::PointerMoved(from), pointer(from, true)],
        );
        frame(&ctx, app, vec![Event::PointerMoved(to)]);
        assert!(app.nav.hand.is_some());
        frame(&ctx, app, vec![pointer(to, false)]);
        assert!(app.nav.hand.is_none());
    }
    #[test]
    fn pointer_drag_commits_once_and_can_undo() {
        let mut app = Studio::new();
        app.p.layers = vec![Layer::new(
            "test",
            vec![
                Point::new(-40, -20, Kind::Jump),
                Point::new(-40, -20, Kind::Sew),
                Point::new(40, 20, Kind::Sew),
            ],
        )];
        let old = app.p.clone();
        drag(&mut app, pos2(346., 246.), pos2(369., 259.));
        assert_eq!(app.p.sewn_box(&[0]).unwrap(), [-60, -30, 60, 30]);
        assert_eq!(app.history.len(), 1);
        assert!(app.history[0] == old);
        drag(&mut app, pos2(300., 158.), pos2(365., 220.));
        assert_eq!(app.p.sewn_box(&[0]).unwrap(), [-30, -60, 30, 60]);
        assert_eq!(app.history.len(), 2);
        assert!(!app.confirmed);
    }
}

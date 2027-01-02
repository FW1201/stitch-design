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
    pub scale: [f64; 2],
    angle: f64,
}
impl Sizing {
    /// Starts from the real size again when the selection is another one.
    pub(super) fn hold(&mut self, ids: &[usize], bounds: [i32; 4]) {
        if !(self.key.as_ref()).is_some_and(|(a, b)| a == ids && *b == bounds) {
            self.key = Some((ids.to_vec(), bounds));
            self.scale = [1.; 2];
            self.angle = 0.;
        }
    }
}
pub(super) struct Handle {
    ids: Vec<usize>,
    bounds: [i32; 4],
    /// Where the drag began, from the middle of the frame.
    start: Vec2,
    /// The point that stayed in place in the last frame.
    pivot: usize,
    /// What is being dragged: 0 to 3 a corner, 4 the turning knob, 5 to 8 an edge.
    grip: usize,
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
/// The scale a dragged corner or edge asks for. An edge only changes its own direction.
fn grip_ratio(grip: usize, start: Vec2, end: Vec2, free: bool) -> [f64; 2] {
    let r = drag_ratio(start, end, free || grip > 4);
    match grip {
        5 | 7 => [1., r[1]],
        6 | 8 => [r[0], 1.],
        _ => r,
    }
}
fn turn_angle(d: Vec2, snap: bool) -> f64 {
    let angle = f64::from((-d.x).atan2(-d.y).to_degrees());
    let unit = if snap { 15. } else { 0.1 };
    (angle / unit).round() * unit
}
const PIVOT: [&str; 9] = [
    "左上", "上中", "右上", "左中", "中心", "右中", "左下", "下中", "右下",
];
/// The point that stays in place, shown as nine dots around the object.
fn anchor(ui: &mut Ui, pivot: &mut usize) {
    let text = format!("固定點 · {}", PIVOT[*pivot]);
    row(ui, "", |ui| {
        ui.set_min_height(84.);
        let (r, area) = ui.allocate_exact_size(vec2(96., 76.), Sense::hover());
        let l = look(ui);
        let frame = r.shrink2(vec2(16., 13.));
        let pen = Stroke::new(1.3_f32, l.off);
        ui.painter().rect_stroke(frame, 2, pen, StrokeKind::Middle);
        for (i, name) in PIVOT.iter().enumerate() {
            let t = vec2((i % 3) as f32 * 0.5, (i / 3) as f32 * 0.5);
            let at = frame.lerp_inside(t);
            let cell = Rect::from_center_size(at, vec2(32., 25.));
            let res = ui.interact(cell, area.id.with(i), Sense::click());
            let on = *pivot == i;
            res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *name));
            let size = if on || res.hovered() { 6. } else { 4. };
            let fill = if on { l.key } else { l.card };
            let pen = Stroke::new(1.5_f32, if on { l.key } else { l.off });
            ui.painter().circle(at, size, fill, pen);
            if res
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(format!("{name} · 縮放與旋轉時不動"))
                .clicked()
            {
                *pivot = i;
            }
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(text));
    });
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
    pub(super) fn apply_shape(&mut self, ids: &[usize], scale: [f64; 2], angle: f64, center: bool) {
        if !center && scale == [1., 1.] && angle == 0. {
            return;
        }
        let mut next = self.p.clone();
        let result = if center {
            next.transform_set(ids, 6, 1., false)
        } else {
            // One step covers 20 to 300 %. More is reached in several.
            let need = |s: &f64| match s.abs() {
                s if s > 3. => (s.ln() / 3_f64.ln()).ceil() as i32,
                s if s > 0. && s < 0.2 => (s.ln() / 0.2_f64.ln()).ceil() as i32,
                _ => 1,
            };
            let steps = scale.iter().map(need).max().unwrap_or(1);
            let part = scale.map(|s| s.signum() * s.abs().powf(1. / f64::from(steps)));
            (0..steps).try_for_each(|n| {
                // Turning and mirroring happen once.
                let (part, angle) = if n == 0 {
                    (part, angle)
                } else {
                    (part.map(f64::abs), 0.)
                };
                next.pivot_shape(
                    ids,
                    part,
                    angle,
                    self.bench.regenerate,
                    self.bench.density,
                    self.bench.pivot,
                )
            })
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
        self.nav.sizing.hold(&ids, bounds);
        let tail = format!(
            "{} 件　{:.1} × {:.1} mm",
            ids.len(),
            original[0],
            original[1]
        );
        group_with(ui, "尺寸與方向", &tail, |ui| {
            self.size_rows(ui, original);
            self.level(ui, &ids);
            anchor(ui, &mut self.bench.pivot);
            fold(ui, "fit", "放入指定範圍", "", false, |ui| {
                self.fit_rows(ui, &ids, PIVOT[self.bench.pivot])
            });
            self.rebuild_options(ui);
        });
        let go = dock(ui, |ui| {
            let go = primary(ui, "套用尺寸與角度");
            self.trial(ui, &ids);
            go
        });
        if go {
            let (scale, angle) = (self.nav.sizing.scale, self.nav.sizing.angle);
            self.apply_shape(&ids, scale, angle, false);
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
    }
    /// Shows how far the objects are turned by now, with a way back.
    fn level(&mut self, ui: &mut Ui, ids: &[usize]) {
        let spin = self.p.layers[ids[0]].spin;
        let same = |i: &usize| (self.p.layers[*i].spin - spin).abs() < 0.05;
        if spin.abs() < 0.05 || !ids.iter().all(same) {
            return;
        }
        let mut back = false;
        row(ui, "目前", |ui| {
            back = ui
                .button("回正")
                .on_hover_text("轉回 0°。手畫線和匯入針跡會回到原本的落針")
                .clicked();
            small(ui, format!("已轉 {spin:+.1}°"));
        });
        if back {
            self.apply_shape(ids, [1.; 2], -spin, false);
        }
    }
    /// Checks the values that are typed in but not applied yet.
    fn trial(&mut self, ui: &mut Ui, ids: &[usize]) {
        let state = &mut self.nav.sizing;
        let changed = state.scale != [1.; 2] || state.angle != 0.;
        let (mut run, mut reset) = (false, false);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(changed, |ui| {
                let why = "寬、高、比例和旋轉都沒有變更";
                run = tool(ui, "calc", "先看針數變化")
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
            if tool(ui, "calc", "試算放入範圍").clicked() {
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
            if tool(ui, "calc", "比較原角與左轉 90°")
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
            let fine = tool(ui, "calc", "逐度細找").clicked();
            if tool(ui, "calc", "比較 12 個角度")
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
        let [x, y, u, v] = bounds;
        let b = Rect::from_min_max(
            mid + vec2(x as f32, -v as f32) * k / 10.,
            mid + vec2(u as f32, -y as f32) * k / 10.,
        )
        .expand(6.);
        let fixed = |i: &usize| self.p.layers[*i].locked || self.p.layers[*i].hidden;
        if ids.iter().any(fixed) || k <= 0. {
            self.nav.hand = None;
            if k > 0. {
                let pen = Stroke::new(1.3_f32, MUTED);
                paint.rect_stroke(b, 2., pen, StrokeKind::Outside);
            }
            return false;
        }
        // The same point the change is calculated around.
        let middle = self.p.pivot_of(&ids).unwrap_or_default();
        let place = |pivot: usize| {
            if pivot == 4 {
                let [x, y] = middle;
                mid + vec2(x as f32, -y as f32) * k / 10.
            } else {
                let side = vec2((pivot % 3) as f32 - 1., (pivot / 3) as f32 - 1.);
                b.center() + side * b.shrink(6.).size() * 0.5
            }
        };
        let pivot = self.bench.pivot;
        // A grip moves away from the other side. With Option it moves both sides.
        let both = r.ctx.input(|i| i.modifiers.alt);
        let stay = move |grip: usize| match grip {
            4 => pivot,
            _ if pivot != 4 || both => pivot,
            0..4 => [8, 6, 2, 0][grip],
            _ => [7, 3, 1, 5][grip - 5],
        };
        let c = place(pivot);
        let top = b.center_top();
        let rotate = top - vec2(0., 26.);
        let corners = [
            b.left_top(),
            b.right_top(),
            b.left_bottom(),
            b.right_bottom(),
        ];
        let edges = [
            b.center_top(),
            b.right_center(),
            b.center_bottom(),
            b.left_center(),
        ];
        // The side that stays in place has nothing to drag, and short sides have no room.
        let usable = |i: usize| {
            let (q, upright) = (edges[i], i % 2 == 1);
            if upright {
                b.height() > 34. && (q.x - c.x).abs() > 8.6
            } else {
                b.width() > 34. && (q.y - c.y).abs() > 8.6
            }
        };
        let col = self.mark();
        let stroke = Stroke::new(1.5_f32, col);
        paint.rect_stroke(b, 2., stroke, StrokeKind::Outside);
        paint.line_segment([top, rotate], stroke);
        for (i, q) in edges.into_iter().enumerate().filter(|e| usable(e.0)) {
            let size = if i % 2 == 1 {
                vec2(6., 15.)
            } else {
                vec2(15., 6.)
            };
            let rect = Rect::from_center_size(q, size);
            paint.rect(rect, 3., Color32::WHITE, stroke, StrokeKind::Outside);
        }
        for q in corners {
            let rect = Rect::from_center_size(q, Vec2::splat(9.));
            paint.rect(rect, 2., Color32::WHITE, stroke, StrokeKind::Outside);
        }
        paint.circle(rotate, 5.5, Color32::WHITE, stroke);
        if pivot != 4 && self.tab == 0 {
            paint.circle(c, 4., ORANGE, Stroke::new(1_f32, Color32::WHITE));
        }
        let hit = |p: Pos2| {
            if p.distance(rotate) < 12. {
                return Some(4);
            }
            let corner = corners
                .iter()
                .position(|q| q.distance(p) < 11. && q.distance(c) > 8.6);
            let edge = || {
                (0..4).find(|&i| {
                    let d = (edges[i] - p).abs();
                    let (along, across) = if i % 2 == 1 { (d.y, d.x) } else { (d.x, d.y) };
                    usable(i) && along < 13. && across < 9.
                })
            };
            corner.or_else(|| edge().map(|i| i + 5))
        };
        if r.hovered()
            && let Some(i) = r.hover_pos().and_then(hit)
        {
            r.ctx.set_cursor_icon(match i {
                4 => CursorIcon::Grab,
                0 | 3 => CursorIcon::ResizeNwSe,
                5 | 7 => CursorIcon::ResizeVertical,
                6 | 8 => CursorIcon::ResizeHorizontal,
                _ => CursorIcon::ResizeNeSw,
            });
            if r.clicked() {
                self.nav.files = false;
                self.desk.design = 1;
                return true;
            }
        }
        let [w, hgt] = dims(bounds);
        if r.drag_started_by(PointerButton::Primary)
            && let Some(q) = r.ctx.input(|i| i.pointer.press_origin())
            && let Some(grip) = hit(q)
        {
            self.nav.hand = Some(Handle {
                ids: ids.clone(),
                bounds,
                start: q - b.center(),
                pivot,
                grip,
                scale: [1.; 2],
                angle: 0.,
            });
            self.desk.moving.clear();
        }
        let Some(h) = &mut self.nav.hand else {
            // Values that are typed in but not applied yet.
            let s = &self.nav.sizing;
            let same = s
                .key
                .as_ref()
                .is_some_and(|(a, b)| *a == ids && *b == bounds);
            if same && self.desk.moving.is_empty() && (s.scale != [1.; 2] || s.angle != 0.) {
                self.ghost(paint, &ids, (mid, k), c, s.scale, s.angle);
            }
            return false;
        };
        if ids != h.ids || bounds != h.bounds || r.ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.nav.hand = None;
            return true;
        }
        if let Some(p) = r.interact_pointer_pos() {
            h.pivot = stay(h.grip);
            let c = place(h.pivot);
            let (d, start) = (p - c, b.center() + h.start - c);
            let shift = r.ctx.input(|i| i.modifiers.shift);
            if h.grip == 4 {
                let deg = turn_angle(d, false) - turn_angle(start, false);
                let a = (deg + 180.).rem_euclid(360.) - 180.;
                h.angle = if shift { (a / 15.).round() * 15. } else { a }
            } else {
                h.scale = grip_ratio(h.grip, start, d, self.nav.sizing.free != shift);
            }
            let angle = (-h.angle).to_radians();
            let (s, cos) = (angle.sin() as f32, angle.cos() as f32);
            let mut frame = vec![];
            for i in [0, 1, 3, 2] {
                let t = (corners[i] - c) * vec2(h.scale[0] as f32, h.scale[1] as f32);
                frame.push(c + vec2(t.x * cos - t.y * s, t.x * s + t.y * cos));
            }
            paint.add(Shape::closed_line(frame, Stroke::new(2_f32, ORANGE)));
            let (scale, turn) = (h.scale, h.angle);
            self.ghost(paint, &ids, (mid, k), c, scale, turn);
            let h = self.nav.hand.as_mut().unwrap();
            let text = if h.grip == 4 {
                format!("{:+.1}°", h.angle)
            } else {
                let [a, b] = h.scale;
                let end = [a, b].iter().any(|z| *z <= 0.2 || *z >= 3.);
                let share = if (a - b).abs() < 1e-6 {
                    format!("{:.0}%", a * 100.)
                } else {
                    format!("寬 {:.0}% 高 {:.0}%", a * 100., b * 100.)
                };
                let size = format!("{:.1} × {:.1} mm　{share}", w * a, hgt * b);
                size + if end { "　已到極限" } else { "" }
            };
            tag(paint, board::open(r.rect), p + vec2(0., 34.), &text, true);
        }
        if r.drag_stopped() {
            let h = self.nav.hand.take().unwrap();
            // Typed sizes keep the fixed point of the panel.
            let typed = std::mem::replace(&mut self.bench.pivot, h.pivot);
            self.apply_shape(&ids, h.scale, h.angle, false);
            self.bench.pivot = typed;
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
    // Edges keep the other direction, whatever the lock says.
    for free in [false, true] {
        assert_eq!(grip_ratio(6, vec2(2., 2.), vec2(4., 9.), free), [2., 1.]);
        assert_eq!(grip_ratio(7, vec2(2., 2.), vec2(4., 5.), free), [1., 2.5]);
    }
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
        // The opposite corner stays where it is.
        drag(&mut app, pos2(346., 246.), pos2(389., 269.));
        assert_eq!(app.p.sewn_box(&[0]).unwrap(), [-40, -40, 80, 20]);
        assert_eq!(app.history.len(), 1);
        assert!(app.history[0] == old);
        drag(&mut app, pos2(320., 168.), pos2(385., 230.));
        assert_eq!(app.p.sewn_box(&[0]).unwrap(), [-10, -70, 50, 50]);
        assert_eq!(app.history.len(), 2);
        assert!(!app.confirmed);
    }
    /// An edge stretches one direction. Typing the same size gives the same file.
    #[test]
    fn edge_drag_matches_the_typed_size() {
        for (from, to, want, pivot) in [
            (pos2(346., 220.), pos2(389., 231.), [1.5, 1.], 3),
            (pos2(300., 246.), pos2(312., 269.), [1., 1.5], 1),
        ] {
            let mut a = Studio::new();
            a.p.layers = vec![Layer::new(
                "test",
                vec![
                    Point::new(-40, -20, Kind::Jump),
                    Point::new(-40, -20, Kind::Sew),
                    Point::new(40, 20, Kind::Sew),
                ],
            )];
            let old = a.p.clone();
            drag(&mut a, from, to);
            assert_eq!(a.history.len(), 1);
            let mut b = Studio::new();
            b.p = old;
            b.bench.pivot = pivot;
            b.apply_shape(&[0], want, 0., false);
            assert_eq!(a.p.output("A1").unwrap(), b.p.output("A1").unwrap());
            assert_ne!(
                a.p.output("A1").unwrap(),
                b.history[0].output("A1").unwrap()
            );
        }
    }
}

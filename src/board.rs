//! Picking, moving and sizing objects directly on the open canvas.
use super::*;

/// How close to a stitch the pointer has to be, and how far off still counts when nothing
/// else is there. In points on the screen.
const NEAR: f32 = 6.;
const LOOSE: f32 = 20.;

/// What the pointer does to the objects, in design units with y pointing down.
#[derive(Default)]
pub(super) struct Board {
    /// The one object of `chosen` is not selected, as long as both numbers stay the same.
    off: Option<(usize, usize)>,
    /// Where a frame around objects began.
    band: Option<Vec2>,
    /// The objects, time and revision of the last step with an arrow key.
    nudge: Option<(Vec<usize>, f64, u64)>,
    /// A drag moves the canvas, whatever lies below.
    pub hand: bool,
    /// Where the origin is on the screen, and the points per millimetre.
    pub view: (Pos2, f32),
    /// Size of the hoop and of one cell, for the status bar.
    pub note: String,
}
/// The canvas without the tools at its lower edge.
pub(super) fn open(r: Rect) -> Rect {
    r.with_max_y(r.bottom() - 52.)
}
fn gap(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let t = if d == Vec2::ZERO {
        0.
    } else {
        ((p - a).dot(d) / d.length_sq()).clamp(0., 1.)
    };
    (a + d * t - p).length()
}
/// The stitches of an object as lines, in design units with y pointing down.
fn stitches(l: &Layer) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    let mut last: Option<Vec2> = None;
    l.points.iter().filter_map(move |p| {
        let q = vec2((p.x + l.x) as f32, -((p.y + l.y) as f32));
        let a = last.replace(q);
        (p.op == Kind::Sew).then(|| (a.unwrap_or(q), q))
    })
}
fn frame_of(l: &Layer) -> Option<Rect> {
    desk::bounds(l).map(|[x, y, u, v]| {
        Rect::from_min_max(pos2(x as f32, -v as f32), pos2(u as f32, -y as f32))
    })
}
/// The shift that brings one of `own` onto one of `others`, if one is within `near`.
fn meet(own: [f32; 3], others: &[(f32, Rect)], near: f32) -> Option<(f32, f32, Rect)> {
    others
        .iter()
        .flat_map(|&(x, r)| own.map(|o| (x - o, x, r)))
        .filter(|d| d.0.abs() <= near)
        .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}
fn three(a: f32, b: f32) -> [f32; 3] {
    [a, (a + b) / 2., b]
}

impl Studio {
    /// Whether no object is selected.
    pub(super) fn bare(&self) -> bool {
        self.desk.multi.is_empty() && self.board.off == Some((self.chosen, self.p.layers.len()))
    }
    /// The object the pages are about.
    pub(super) fn subject(&self) -> Option<&Layer> {
        self.p.layers.get(self.chosen).filter(|_| !self.bare())
    }
    /// Selects nothing. The text box is free for a new text then.
    pub(super) fn let_all_go(&mut self) {
        self.desk.multi.clear();
        self.bench.nodes = false;
        let old = self.p.layers.get(self.chosen);
        if old.is_some_and(|l| l.recipe.as_ref().is_some_and(|r| r.0 == self.text)) {
            self.text.clear();
        }
        self.board.off = Some((self.chosen, self.p.layers.len()));
        self.sync_editor();
    }
    /// Selects one object, or adds it to the others and takes it away again.
    pub(super) fn take_object(&mut self, i: usize, more: bool) {
        let old = self.selected();
        self.desk.multi.clear();
        let mut now = i;
        if more {
            let g = self.p.layers[i].group;
            if old.contains(&i) {
                let rest: Vec<_> = old
                    .into_iter()
                    .filter(|&j| j != i && (g == 0 || self.p.layers[j].group != g))
                    .collect();
                let Some(&last) = rest.last() else {
                    self.let_all_go();
                    return;
                };
                now = last;
                self.desk.multi = rest;
            } else {
                self.desk.multi = old;
                self.desk.multi.push(i);
            }
        }
        self.show_object(now);
    }
    /// Makes an object the current one and shows the page that fits.
    pub(super) fn show_object(&mut self, i: usize) {
        self.board.off = None;
        self.bench.nodes = false;
        self.bench.drag = None;
        self.chosen = i;
        self.bench.range_key = None;
        self.bench.run = 1;
        self.point = 0;
        self.ctl.overwrite = false;
        self.desk.slot = self.slot_of(i);
        if self.tab != 0 {
            return;
        }
        self.sync_editor();
        let l = &self.p.layers[i];
        let one = self.selected().len() == 1;
        // The page stays as long as it has something to say about the object.
        self.desk.design = match self.desk.design {
            2 if one && l.source.is_some() => 2,
            1 if !self.nav.files => 1,
            _ if one && l.recipe.is_some() => 0,
            _ => 1,
        };
    }
    /// The object below the pointer: the topmost with a stitch there, or the nearest one.
    fn under(&self, q: Pos2, mid: Pos2, k: f32) -> Option<usize> {
        let at = (q - mid) * 10. / k;
        let scale = k / 10.;
        let mut best: Option<(f32, usize)> = None;
        for (i, l) in self.p.layers.iter().enumerate().rev() {
            if l.hidden
                || !frame_of(l).is_some_and(|b| b.expand(NEAR / scale).contains(at.to_pos2()))
            {
                continue;
            }
            let d = stitches(l)
                .map(|(a, b)| gap(at, a, b))
                .fold(f32::MAX, f32::min)
                * scale;
            if d <= NEAR {
                return Some(i);
            }
            if d <= LOOSE && best.is_none_or(|b| d < b.0) {
                best = Some((d, i));
            }
        }
        best.map(|b| b.1)
    }
    /// The objects with a stitch in a frame, groups as one.
    fn inside(&self, r: Rect) -> Vec<usize> {
        let layers = &self.p.layers;
        let free = |l: &Layer| !l.hidden && !l.locked;
        let hit = |l: &Layer| {
            free(l)
                && frame_of(l).is_some_and(|b| b.intersects(r))
                && stitches(l).any(|(a, b)| {
                    (0..=4).any(|n| r.contains((a + (b - a) * (n as f32 / 4.)).to_pos2()))
                })
        };
        let set: Vec<_> = layers.iter().map(hit).collect();
        let groups: Vec<_> = (0..layers.len())
            .filter(|&i| set[i] && layers[i].group != 0)
            .map(|i| layers[i].group)
            .collect();
        (0..layers.len())
            .filter(|&i| set[i] || (free(&layers[i]) && groups.contains(&layers[i].group)))
            .collect()
    }
    fn rings(&self, paint: &Painter, mid: Pos2, k: f32, ids: &[usize], pen: Stroke) {
        for &i in ids {
            if let Some(b) = self
                .p
                .layers
                .get(i)
                .filter(|l| !l.hidden)
                .and_then(frame_of)
            {
                let s = k / 10.;
                let b = Rect::from_min_max(mid + b.min.to_vec2() * s, mid + b.max.to_vec2() * s);
                paint.rect_stroke(b.expand(3.), 2., pen, StrokeKind::Outside);
            }
        }
    }
    pub(super) fn mark(&self) -> Color32 {
        if self.nav.light {
            Color32::from_rgb(9, 103, 83)
        } else {
            Color32::from_rgb(31, 174, 151)
        }
    }
    /// Moves the canvas along while something is dragged to its edge.
    fn edge_pan(&mut self, r: &Response, p: Pos2) {
        let room = r.rect.shrink(26.);
        let over = p - room.clamp(p);
        if room.is_positive() && over != Vec2::ZERO {
            self.pan -= over.clamp(Vec2::splat(-60.), Vec2::splat(60.)) * 0.25;
            r.ctx.request_repaint();
        }
    }
    /// A click on another page chooses the object, a drag still moves the canvas.
    pub(super) fn point_out(&mut self, r: &Response, paint: &Painter, mid: Pos2, k: f32) {
        if let Some(i) = r.hover_pos().and_then(|q| self.under(q, mid, k)) {
            if i != self.chosen {
                let pen = Stroke::new(1_f32, self.mark().gamma_multiply(0.7));
                self.rings(paint, mid, k, &[i], pen);
                r.ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            if r.clicked() {
                self.desk.multi.clear();
                self.show_object(i);
            }
        }
        self.rings(
            paint,
            mid,
            k,
            &[self.chosen],
            Stroke::new(1.3_f32, self.mark()),
        );
    }
    pub(super) fn select_canvas(&mut self, r: &Response, paint: &Painter, mid: Pos2, k: f32) {
        let main = PointerButton::Primary;
        let (held, stop) = r.ctx.input(|i| (i.modifiers, i.key_pressed(Key::Escape)));
        let more = held.shift || held.command;
        let spot = |p: Pos2| (p - mid) * 10. / k;
        let origin = r
            .ctx
            .input(|i| i.pointer.press_origin())
            .or_else(|| r.interact_pointer_pos());
        if r.clicked()
            && let Some(q) = origin
        {
            match self.under(q, mid, k) {
                Some(i) => {
                    let text = r.double_clicked() && self.p.layers[i].recipe.is_some();
                    self.take_object(i, more && !text);
                    self.nav.files = false;
                    // Twice on a text goes on typing in it.
                    if text {
                        self.desk.design = 0;
                        self.nav.typing = true;
                    }
                }
                None if !more => self.let_all_go(),
                None => {}
            }
        }
        if r.drag_started_by(main)
            && let Some(q) = origin
        {
            self.desk.moving.clear();
            self.board.band = None;
            let ids = self.selected();
            let within = || {
                let all = ids.iter().filter_map(|&i| frame_of(&self.p.layers[i]));
                let all = all.reduce(|a, b| a.union(b));
                all.is_some_and(|b| b.contains(spot(q).to_pos2()))
            };
            let hit = self.under(q, mid, k).or_else(|| {
                // The free space within the selection belongs to it.
                (!more && within()).then_some(self.chosen)
            });
            if let Some(i) = hit {
                if !ids.contains(&i) {
                    self.take_object(i, more);
                    self.nav.files = false;
                }
                let ids = self.selected();
                if ids.iter().any(|&i| self.p.layers[i].locked) {
                    self.status = Status::hint("選取範圍含鎖定物件，請先解除鎖定再移動");
                } else {
                    // The press already holds the undo step. A second one here
                    // would make undo stop a hair short of the old place.
                    self.desk.anchor = Some(spot(q).to_pos2());
                    self.desk.moving = ids
                        .into_iter()
                        .map(|i| (i, self.p.layers[i].x, self.p.layers[i].y))
                        .collect();
                }
            } else {
                self.board.band = Some(spot(q));
            }
        }
        let now = r.interact_pointer_pos();
        if let (Some(p), Some(start), true) = (
            now,
            self.desk.anchor,
            r.dragged_by(main) && !self.desk.moving.is_empty(),
        ) {
            self.edge_pan(r, p);
            self.carry(r, paint, mid, k, p, spot(p) - start.to_vec2(), held);
        }
        let mut ring = vec![];
        if let (Some(a), Some(p)) = (self.board.band, now) {
            self.edge_pan(r, p);
            let frame = Rect::from_two_pos(a.to_pos2(), spot(p).to_pos2());
            ring = self.inside(frame);
            let shown = Rect::from_two_pos(mid + a * k / 10., p);
            let col = self.mark();
            paint.rect(
                shown,
                1.,
                col.gamma_multiply(0.10),
                Stroke::new(1.2_f32, col),
                StrokeKind::Inside,
            );
            let text = match ring.len() {
                0 => "框住要選的物件".into(),
                n => format!("框到 {n} 件"),
            };
            tag(paint, open(r.rect), p + vec2(0., 30.), &text, true);
            if r.drag_stopped() {
                self.board.band = None;
                let old = if more { self.selected() } else { vec![] };
                ring.extend(old);
                ring.sort_unstable();
                ring.dedup();
                match ring.last() {
                    Some(&last) => {
                        self.nav.files = false;
                        self.desk.multi.clone_from(&ring);
                        self.show_object(last);
                    }
                    None => self.let_all_go(),
                }
            }
        }
        if stop || !(r.dragged() || r.drag_started()) {
            self.board.band = None;
        }
        if r.drag_stopped() {
            self.desk.moving.clear();
            self.desk.anchor = None;
        }
        let ids = self.selected();
        let thin = Stroke::new(1_f32, self.mark().gamma_multiply(0.75));
        if ids.len() > 1 {
            self.rings(paint, mid, k, &ids, thin);
        }
        self.rings(paint, mid, k, &ring, thin);
        if !r.dragged()
            && let Some(q) = r.hover_pos()
            && r.ctx.output(|o| o.cursor_icon) == CursorIcon::Default
            && let Some(i) = self.under(q, mid, k)
        {
            r.ctx.set_cursor_icon(CursorIcon::PointingHand);
            if ids.contains(&i) {
                r.ctx.set_cursor_icon(CursorIcon::Move);
            } else {
                let g = self.p.layers[i].group;
                let set: Vec<_> = (0..self.p.layers.len())
                    .filter(|&j| j == i || (g != 0 && self.p.layers[j].group == g))
                    .collect();
                self.rings(paint, mid, k, &set, Stroke::new(1.5_f32, self.mark()));
            }
        }
    }
    /// Moves the selection by `d` and lets it settle on the edges and middles of others.
    #[allow(clippy::too_many_arguments)]
    fn carry(
        &mut self,
        r: &Response,
        paint: &Painter,
        mid: Pos2,
        k: f32,
        p: Pos2,
        mut d: Vec2,
        held: Modifiers,
    ) {
        let (_, x0, y0) = self.desk.moving[0];
        let first = self.desk.moving[0].0;
        let ids: Vec<_> = self.desk.moving.iter().map(|m| m.0).collect();
        let all = ids
            .iter()
            .filter_map(|&i| frame_of(self.p.layers.get(i)?))
            .reduce(|a, b| a.union(b));
        let Some(own) = all.filter(|_| ids.iter().all(|&i| i < self.p.layers.len())) else {
            self.desk.moving.clear();
            return;
        };
        let l = &self.p.layers[first];
        let own = own.translate(-vec2((l.x - x0) as f32, (y0 - l.y) as f32));
        // Shift keeps to one direction.
        if held.shift {
            if d.x.abs() > d.y.abs() {
                d.y = 0.
            } else {
                d.x = 0.
            }
        }
        let mut lines = vec![];
        if !held.command {
            let [w, h] = self.p.hoop.map(|v| v * 10.);
            let c = self.p.profile.frame_center;
            let hoop = Rect::from_center_size(pos2(c[0] as f32, -c[1] as f32), vec2(w, h));
            let seen = Rect::from_min_max(
                ((r.rect.min - mid) * 10. / k).to_pos2(),
                ((r.rect.max - mid) * 10. / k).to_pos2(),
            );
            let (mut xs, mut ys) = (vec![(hoop.center().x, hoop)], vec![(hoop.center().y, hoop)]);
            for (i, l) in self.p.layers.iter().enumerate() {
                if !l.hidden
                    && ids.binary_search(&i).is_err()
                    && let Some(b) = frame_of(l).filter(|b| b.intersects(seen))
                {
                    xs.extend(three(b.left(), b.right()).map(|x| (x, b)));
                    ys.extend(three(b.top(), b.bottom()).map(|y| (y, b)));
                }
            }
            let near = NEAR * 10. / k;
            let to = own.translate(d);
            if d.x != 0.
                && let Some((s, x, b)) = meet(three(to.left(), to.right()), &xs, near)
            {
                d.x += s;
                lines.push((true, x, b));
            }
            if d.y != 0.
                && let Some((s, y, b)) = meet(three(to.top(), to.bottom()), &ys, near)
            {
                d.y += s;
                lines.push((false, y, b));
            }
        }
        let to = own.translate(d);
        let at = |x: f32, y: f32| mid + vec2(x, y) * k / 10.;
        for (upright, v, b) in lines {
            let u = b.union(to);
            let ends = if upright {
                [at(v, u.top()), at(v, u.bottom())]
            } else {
                [at(u.left(), v), at(u.right(), v)]
            };
            paint.line_segment(ends, Stroke::new(1.2_f32, ORANGE));
        }
        for &(i, x, y) in &self.desk.moving {
            let l = &mut self.p.layers[i];
            l.x = (x + d.x.round() as i32).clamp(-9999, 9999);
            l.y = (y - d.y.round() as i32).clamp(-9999, 9999);
        }
        let text = format!(
            "X {:+.1}　Y {:+.1} mm",
            d.x.round() / 10.,
            -d.y.round() / 10.
        );
        tag(paint, open(r.rect), p + vec2(0., 32.), &text, true);
    }
    /// Arrow keys move the selection by 1 mm, with Shift by 10 mm, with Option by 0.1 mm.
    pub(super) fn nudge(&mut self, ctx: &eg::Context) {
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let (d, now) = ctx.input(|i| {
            let mut d = [0; 2];
            for e in &i.events {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers: m,
                    ..
                } = e
                else {
                    continue;
                };
                let n = if m.alt {
                    1
                } else if m.shift {
                    100
                } else {
                    10
                };
                match key {
                    _ if m.command || m.ctrl => {}
                    Key::ArrowLeft => d[0] -= n,
                    Key::ArrowRight => d[0] += n,
                    Key::ArrowDown => d[1] -= n,
                    Key::ArrowUp => d[1] += n,
                    _ => {}
                }
            }
            (d, i.time)
        });
        let ids = self.selected();
        if d == [0; 2] || ids.is_empty() {
            return;
        }
        if ids.iter().any(|&i| self.p.layers[i].locked) {
            self.status = Status::hint("選取範圍含鎖定物件，請先解除鎖定再移動");
            return;
        }
        // Steps in a row are taken back together.
        let goes_on = self
            .board
            .nudge
            .as_ref()
            .is_some_and(|(set, t, n)| *set == ids && now - t < 1. && *n == self.revision);
        if goes_on {
            self.pending = None;
            self.revision += 1;
        } else {
            self.checkpoint();
        }
        for &i in &ids {
            let l = &mut self.p.layers[i];
            l.x = (l.x + d[0]).clamp(-9999, 9999);
            l.y = (l.y + d[1]).clamp(-9999, 9999);
        }
        self.board.nudge = Some((ids, now, self.revision));
    }
    /// Size and route of the selection, always at the same place below its tools.
    pub(super) fn size_card(&mut self, ui: &mut Ui, at: Rect) {
        let ids = self.selected();
        let Ok(bounds) = self.p.sewn_box(&ids) else {
            return;
        };
        let many = ids.len() > 1;
        let locked = ids.iter().any(|&i| self.p.layers[i].locked);
        self.nav.sizing.hold(&ids, bounds);
        let size = [
            (bounds[2] - bounds[0]) as f64 / 10.,
            (bounds[3] - bounds[1]) as f64 / 10.,
        ];
        let state = &mut self.nav.sizing;
        let (mut go, mut plan) = (false, false);
        shelf(ui, at, "size", |ui| {
            if many {
                ui.add_space(6.);
                ui.strong(format!("已選 {} 件", ids.len()));
                ui.add_space(4.);
                ui.separator();
            }
            ui.add_enabled_ui(!locked, |ui| {
                ui.horizontal(|ui| {
                    for (i, name) in ["寬", "高"].into_iter().enumerate() {
                        ui.add_space(4.);
                        ui.label(name);
                        let real = size[i] > 0.;
                        let mut mm = size[i] * state.scale[i];
                        let value = DragValue::new(&mut mm)
                            .range(size[i] * 0.05..=size[i] * 10.)
                            .speed(0.2)
                            .fixed_decimals(1)
                            .update_while_editing(false);
                        let edit = ui
                            .add_enabled_ui(real, |ui| field(ui, value, 62.))
                            .inner
                            .on_hover_text("點一下輸入，或按住左右拖曳。單位 mm");
                        if edit.changed() && real {
                            let n = mm / size[i];
                            if state.free {
                                state.scale[i] = n;
                            } else {
                                state.scale = [n; 2];
                            }
                        }
                        go |= edit.lost_focus() || edit.drag_stopped();
                    }
                    small(ui, "mm");
                    let (icon, tip) = if state.free {
                        ("unlock", "寬高分開調整 · 按一下鎖定比例")
                    } else {
                        ("lock", "寬高一起縮放 · 按一下分開調整")
                    };
                    if toggle(ui, icon, !state.free, tip).clicked() {
                        state.free = !state.free;
                    }
                });
                if many {
                    ui.separator();
                    let face = Button::image_and_text(svg(ui, "hop", 18., ink(ui)), "計算走線");
                    plan = ui
                        .add(face.min_size(vec2(0., 34.)))
                        .on_hover_text("只排選取的物件：同色一起繡、少移框。上下重疊的順序不變")
                        .clicked();
                }
            });
        });
        let scale = self.nav.sizing.scale;
        if go && scale != [1.; 2] && !self.guard_draft() {
            self.apply_shape(&ids, scale, 0., false);
        } else if plan && !self.guard_draft() {
            self.plan_route(&ids);
        }
    }
    /// The stitches as they will lie after a change that is not applied yet.
    pub(super) fn ghost(
        &self,
        paint: &Painter,
        ids: &[usize],
        (mid, k): (Pos2, f32),
        c: Pos2,
        scale: [f64; 2],
        angle: f64,
    ) {
        let (s, cos) = (
            (-angle).to_radians().sin() as f32,
            angle.to_radians().cos() as f32,
        );
        let to = |q: Vec2| {
            let t = (mid + q * k / 10. - c) * vec2(scale[0] as f32, scale[1] as f32);
            c + vec2(t.x * cos - t.y * s, t.x * s + t.y * cos)
        };
        let pen = Stroke::new(1_f32, ORANGE.gamma_multiply(0.55));
        let total: usize = ids.iter().map(|&i| self.p.layers[i].points.len()).sum();
        // Enough to judge the shape, also of a large design.
        let every = total / 12000 + 1;
        for &i in ids {
            let v: Vec<_> = stitches(&self.p.layers[i])
                .step_by(every)
                .map(|(_, q)| to(q))
                .collect();
            paint.add(Shape::line(v, pen));
        }
    }
    /// Finds the order with the least travel for the selection, and shows the result.
    pub(super) fn plan_route(&mut self, ids: &[usize]) {
        let mut next = self.p.clone();
        match next.arrange_set(ids) {
            Err(e) => self.status = Status::hint(format!("{e:#}")),
            Ok(s) => {
                self.jumps = true;
                if !s.moved {
                    self.status = Status::done(format!(
                        "{} 件已是最順的走線 · 移框 {:.1} mm · 換色 {} 次",
                        ids.len(),
                        s.travel[0],
                        s.changes[0]
                    ));
                    return;
                }
                self.checkpoint();
                self.p = next;
                self.invalidate();
                self.chosen = s.ids[s.ids.len() - 1];
                self.desk.multi = s.ids;
                self.desk.slot = self.slot_of(self.chosen);
                self.progress = 1.;
                self.play = false;
                self.status = Status::done(format!(
                    "走線已重算 · 移框 {:.1} → {:.1} mm · 換色 {} → {} 次",
                    s.travel[0], s.travel[1], s.changes[0], s.changes[1]
                ));
            }
        }
    }
    /// The place in the sewing order at the first stitch of every object.
    pub(super) fn numbers(&self, paint: &Painter, mid: Pos2, k: f32) {
        let layers = || self.p.layers.iter().filter(|l| !l.points.is_empty());
        if !self.jumps || !(2..=80).contains(&layers().count()) {
            return;
        }
        for (n, l) in layers().enumerate() {
            let Some((_, q)) = stitches(l).next().filter(|_| !l.hidden) else {
                continue;
            };
            let at = mid + q * k / 10.;
            paint.circle(
                at,
                9.,
                Color32::from_rgb(176, 78, 16),
                Stroke::new(1_f32, Color32::WHITE),
            );
            paint.text(
                at,
                Align2::CENTER_CENTER,
                n + 1,
                FontId::proportional(11.5),
                Color32::WHITE,
            );
        }
    }
}

//! Tools used directly on the canvas: the direction of the rows, where sewing starts and
//! ends, and cuts. Stitches follow while the pointer moves.
use super::*;
use anyhow::ensure;
use std::hash::{DefaultHasher, Hash, Hasher};
use stitch_design::steer::Face;
use zigzag_core::geom::P;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum Tool {
    #[default]
    Off,
    Aim,
    Ends,
    Cut,
}
/// What the pointer holds.
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    /// An end of a straight direction line, turning around the middle. The sign tells which.
    Turn(f64),
    /// A point of the curve.
    Point(usize),
    /// A new line, from where it was started.
    Fresh(P),
    Start,
    End,
    Knife(P),
}
#[derive(Default)]
pub(super) struct Aid {
    pub tool: Tool,
    /// The direction goes to all shapes of the object.
    pub every: bool,
    /// The object whose letters or edited stitches may be replaced.
    agreed: Option<usize>,
    grip: Option<Grip>,
    line: Vec<P>,
    shown: Vec<P>,
    /// The objects as they were before the drag.
    before: Vec<Layer>,
    took: f64,
    tried: f64,
    faces: Option<(u64, Rc<Vec<Face>>)>,
    trip: Option<(u64, [P; 2])>,
}
/// Number of points a direction curve can have on the canvas.
const MOST: usize = 12;
const REACH: f32 = 13.;

fn toward(c: P, deg: f64) -> [P; 2] {
    let (s, x) = deg.to_radians().sin_cos();
    [c - P::new(x, s) * 100., c + P::new(x, s) * 100.]
}
fn bearing(a: P, b: P) -> f64 {
    (b.y - a.y).atan2(b.x - a.x).to_degrees()
}
/// Degrees to the left from level, as people read them: −90 to 90.
fn readable(deg: f64) -> f64 {
    let a = (-deg).rem_euclid(180.);
    let a = if a > 90.05 { a - 180. } else { a };
    (a * 10.).round() / 10. + 0.
}
impl Studio {
    /// Opens a canvas tool, or closes it when it is open already.
    pub(super) fn take(&mut self, tool: Tool) {
        let aid = &mut self.bench.aid;
        let tool = if aid.tool == tool { Tool::Off } else { tool };
        self.drop_aid();
        if tool == Tool::Off {
            return;
        }
        if !self.aidable() {
            self.status = Status::hint("請先選一件可以重算的圖案或文字，並解除鎖定與隱藏");
            return;
        }
        self.bench.aid.tool = tool;
        self.bench.nodes = false;
        self.nav.files = false;
        self.tab = 0;
        let l = &self.p.layers[self.chosen];
        if tool != Tool::Cut && l.recipe.is_none() {
            self.desk.design = 2;
        }
    }
    pub(super) fn drop_aid(&mut self) {
        let every = self.bench.aid.every;
        self.bench.aid = Aid {
            every,
            ..Default::default()
        };
    }
    /// Forgets a drag and what was agreed to, and leaves the tool open.
    pub(super) fn let_go(&mut self) {
        let tool = self.bench.aid.tool;
        self.drop_aid();
        self.bench.aid.tool = tool;
    }
    /// Whether the chosen object can be worked on with these tools.
    pub(super) fn aidable(&self) -> bool {
        let one = self.selected().len() == 1;
        let l = self.p.layers.get(self.chosen);
        one && l.is_some_and(|l| l.source.is_some() && !l.locked && !l.hidden)
    }
    /// Closes the tool when the page or the selection no longer fits it.
    pub(super) fn aiding(&mut self) -> bool {
        if self.bench.aid.tool == Tool::Off {
            return false;
        }
        let fits = self.tab == 0
            && !self.ctl.review
            && self.row_view.is_none()
            && !self.work.draft
            && !self.nav.files
            && !self.bench.nodes
            && !self.play
            && self.aidable();
        if !fits {
            self.drop_aid();
        }
        fits
    }
    fn faces(&mut self) -> Option<(u64, Rc<Vec<Face>>)> {
        let l = self.p.layers.get(self.chosen)?;
        let mut h = DefaultHasher::new();
        (self.chosen, &l.source).hash(&mut h);
        let key = h.finish();
        if let Some((k, f)) = &self.bench.aid.faces
            && *k == key
        {
            return Some((key, f.clone()));
        }
        let f = Rc::new(l.faces().ok()?);
        self.bench.aid.faces = Some((key, f.clone()));
        Some((key, f))
    }
    /// What has to be agreed to before the tool may change this object.
    fn objection(&self) -> Option<&'static str> {
        let l = &self.p.layers[self.chosen];
        if self.bench.aid.agreed == Some(self.chosen) {
            None
        } else if l.modified {
            Some("手改過的針跡會重新計算")
        } else if l.recipe.is_some() && self.bench.aid.tool != Tool::Aim {
            Some("文字會變成圖形，之後不能再改字")
        } else {
            None
        }
    }
    /// The object with the tool applied to how it was before the drag.
    fn aided(&self, line: &[P]) -> Result<Layer> {
        let aid = &self.bench.aid;
        let l = aid
            .before
            .get(self.chosen)
            .unwrap_or(&self.p.layers[self.chosen]);
        let i = self.ctl.shape;
        match aid.grip {
            Some(Grip::Knife(_)) => l.cut(line[0], line[1]),
            Some(grip @ (Grip::Start | Grip::End)) => {
                let faces = l.faces()?;
                let f = faces.get(i).context("找不到選取的圖形")?;
                let t = f.along(line[0]);
                if grip == Grip::Start {
                    l.ends(i, t, f.end)
                } else {
                    l.ends(i, f.start, t)
                }
            }
            _ if l.recipe.is_some() && aid.agreed != Some(self.chosen) => self.aimed_text(l, line),
            _ => l.steer(i, aid.every, line),
        }
    }
    /// Letters keep their text: only the direction they are made with changes.
    fn aimed_text(&self, l: &Layer, line: &[P]) -> Result<Layer> {
        let (text, style) = l.recipe.as_ref().context("請選可編輯文字")?;
        let font = self.font()?;
        ensure!(
            l.font_id.is_none_or(|id| id == crc32fast::hash(font)),
            "來源字型不同，請先到「文字」重新指定字型"
        );
        let [u, v, w, z] = l.text_transform.unwrap_or([1., 0., 0., 1.]);
        let d = line[line.len() - 1] - line[0];
        // Back through the turns and mirrors that the letters went through since.
        let local = P::new(z * d.x + w * d.y, v * d.x + u * d.y);
        let mut style = style.clone();
        let side = if u * z - v * w < 0. { -1. } else { 1. };
        let deg = bearing(P::new(0., 0.), local * side);
        style.angle = (-readable(deg)).round() as i32;
        l.reletter(text, &style, font)
    }
    fn apply_aid(&mut self, now: f64) -> bool {
        let line = self.bench.aid.line.clone();
        let start = std::time::Instant::now();
        let next = self.aided(&line);
        let aid = &mut self.bench.aid;
        aid.took = start.elapsed().as_secs_f64();
        aid.tried = now;
        aid.shown = line;
        match next {
            Ok(l) => {
                if !aid.before.is_empty() {
                    self.p.layers = aid.before.clone();
                }
                self.p.replace(self.chosen, l);
                true
            }
            Err(e) => {
                self.status = Status::fail(format!("未變更 · {e:#}"));
                false
            }
        }
    }
    pub(super) fn aid_canvas(&mut self, r: &Response, paint: &Painter, mid: Pos2, k: f32) {
        if k < 0.01 {
            return;
        }
        let Some((key, faces)) = self.faces().filter(|f| !f.1.is_empty()) else {
            return;
        };
        self.ctl.shape = self.ctl.shape.min(faces.len() - 1);
        let tool = self.bench.aid.tool;
        let l = &self.p.layers[self.chosen];
        let (x, y) = (l.x as f32, l.y as f32);
        let text = l.recipe.is_some() && self.bench.aid.agreed != Some(self.chosen);
        let place = |p: P| mid + vec2(p.x as f32 + x, p.y as f32 - y) * k / 10.;
        let source = |q: Pos2| {
            let d = (q - mid) * 10. / k;
            P::new((d.x - x) as f64, (d.y + y) as f64)
        };
        let accent = if self.nav.light {
            Color32::from_rgb(9, 103, 83)
        } else {
            Color32::from_rgb(64, 214, 187)
        };
        let all = tool == Tool::Cut || tool == Tool::Aim && (self.bench.aid.every || text);
        for (i, f) in faces.iter().enumerate() {
            let on = all || i == self.ctl.shape;
            let width = if on { 2_f32 } else { 1. };
            let col = accent.gamma_multiply(if on { 1. } else { 0.45 });
            for l in &f.lines {
                let v = l.iter().map(|p| place(*p)).collect();
                paint.add(Shape::line(v, Stroke::new(width, col)));
            }
        }
        let asks = self.objection().is_some();
        let pointer = r.interact_pointer_pos().or(r.hover_pos());
        let (esc, shift, time) = r
            .ctx
            .input(|i| (i.key_pressed(Key::Escape), i.modifiers.shift, i.time));
        if esc {
            if self.bench.aid.grip.take().is_some() {
                self.p.layers = std::mem::take(&mut self.bench.aid.before);
                self.bench.aid.line.clear();
                self.status = Status::hint("已取消這次調整");
            } else {
                self.drop_aid();
            }
            return;
        }
        let face = &faces[self.ctl.shape];
        let c = face.center();
        let bends = face.bends && !text;
        // The handles of the open tool: where they are, and what they do.
        let mut grips: Vec<(Pos2, Grip, bool)> = vec![];
        let mut guide: Vec<P> = vec![];
        let mut far = 0.;
        match tool {
            Tool::Aim if face.aims => {
                guide = face.guide.clone();
                if guide.is_empty() {
                    let [_, b] = toward(c, face.angle);
                    let d = (b - c) * 0.01;
                    far = face
                        .lines
                        .iter()
                        .flatten()
                        .map(|p| (*p - c).dot(d).abs())
                        .fold(0., f64::max);
                    let most = (r.rect.width().min(r.rect.height()) * 0.36).max(40.);
                    let reach = (far as f32 * k / 10. + 24.).clamp(38., most);
                    let d = d * (reach * 10. / k) as f64;
                    guide = vec![c - d, c + d];
                    grips.push((place(guide[0]), Grip::Turn(-1.), true));
                    grips.push((place(guide[1]), Grip::Turn(1.), true));
                } else {
                    for (i, p) in guide.iter().enumerate() {
                        grips.push((place(*p), Grip::Point(i), true));
                    }
                }
            }
            Tool::Ends => {
                // Every shape has its own ends.
                let key = key.wrapping_add(self.ctl.shape as u64);
                let auto = match self.bench.aid.trip {
                    Some((k, t)) if k == key => Some(t),
                    _ if self.bench.aid.grip.is_some() => self.bench.aid.trip.map(|t| t.1),
                    _ => {
                        let t = self.p.layers[self.chosen].trip(self.ctl.shape);
                        self.bench.aid.trip = t.map(|t| (key, t));
                        t
                    }
                };
                let spot = |t: Option<f64>, n: usize| {
                    let set = t.and_then(|t| face.at(t));
                    set.or(auto.map(|a| a[n])).unwrap_or(c)
                };
                let (a, b) = (place(spot(face.start, 0)), place(spot(face.end, 1)));
                // Both in one place would hide one of them.
                let b = if a.distance(b) < 22. && face.end.is_none() {
                    a + vec2(24., 0.)
                } else {
                    b
                };
                grips.push((a, Grip::Start, face.start.is_some()));
                grips.push((b, Grip::End, face.end.is_some()));
            }
            _ => {}
        }
        let held = self.bench.aid.grip;
        // While something is dragged, the line under the pointer is the true one.
        if let Some(Grip::Turn(_) | Grip::Point(_) | Grip::Fresh(_)) = held {
            guide = self.bench.aid.line.clone();
        }
        let mut bows = vec![];
        if guide.len() >= 2 {
            let path = stitch_design::steer::smooth(&guide);
            let mut v = vec![];
            for (i, j) in path.segments() {
                v.extend(zigzag_core::bezier::sample(&path.cubic(i, j), 24));
            }
            let v: Vec<Pos2> = v.into_iter().map(place).collect();
            paint.add(Shape::line(v.clone(), Stroke::new(5_f32, BG)));
            paint.add(Shape::line(v, Stroke::new(2.5_f32, ORANGE)));
            if held.is_none() && bends && guide.len() < MOST {
                for (i, j) in path.segments() {
                    let [a, b, c, d] = path.cubic(i, j);
                    let m = (a + (b + c) * 3. + d) * 0.125;
                    bows.push((place(m), j, m));
                }
            }
        }
        for (q, ..) in &bows {
            paint.circle(*q, 4.5, ORANGE, Stroke::new(1.5_f32, FG));
        }
        for (q, grip, set) in &grips {
            match grip {
                Grip::Start | Grip::End => {
                    let (name, col) = if *grip == Grip::Start {
                        ("起", CYAN)
                    } else {
                        ("收", ORANGE)
                    };
                    let (fill, ink) = if *set { (col, BG) } else { (BG, col) };
                    paint.circle(
                        *q,
                        11.,
                        fill,
                        Stroke::new(2_f32, if *set { FG } else { col }),
                    );
                    let font = FontId::proportional(13.);
                    paint.text(*q, Align2::CENTER_CENTER, name, font, ink);
                }
                _ if held.is_none() => {
                    paint.circle(*q, 7., FG, Stroke::new(2.5_f32, ORANGE));
                }
                _ => {}
            }
        }
        let hit = |q: Pos2| {
            let near = |p: &Pos2| p.distance(q) < REACH;
            let best = grips.iter().filter(|g| near(&g.0));
            let best = best.min_by(|a, b| a.0.distance(q).total_cmp(&b.0.distance(q)));
            best.map(|g| (g.1, None)).or_else(|| {
                let bow = bows.iter().find(|b| near(&b.0))?;
                Some((Grip::Point(bow.1), Some(bow.2)))
            })
        };
        if let Some(q) = r.hover_pos().filter(|_| held.is_none()) {
            r.ctx.set_cursor_icon(if hit(q).is_some() {
                CursorIcon::Grab
            } else if tool == Tool::Ends || tool == Tool::Aim && !face.aims {
                CursorIcon::Default
            } else {
                CursorIcon::Crosshair
            });
        }
        // A right click takes a point out of the curve.
        if r.secondary_clicked()
            && !asks
            && let Some((Grip::Point(i), None)) = pointer.and_then(hit)
            && guide.len() > 2
        {
            guide.remove(i);
            self.bench.aid.before.clear();
            self.bench.aid.line = guide;
            self.checkpoint();
            self.apply_aid(time);
            return;
        }
        if r.clicked()
            && let Some(q) = pointer
            && hit(q).is_none()
        {
            self.pick_face(&faces, source(q), (6. * 10. / k) as f64);
            return;
        }
        if r.drag_started()
            && let Some(q) = r.ctx.input(|i| i.pointer.press_origin())
        {
            if let Some(why) = self.objection() {
                self.status = Status::hint(format!("{why}，請先在上方按「同意」"));
                return;
            }
            let p = source(q);
            let grip = match (hit(q), tool) {
                (Some((Grip::Point(i), Some(new))), _) => {
                    if face.guide.is_empty() {
                        // The curve ends at the shape, not at the handles beyond it.
                        let d = (guide[1] - c) * (far / guide[1].dist(c)).min(1.);
                        guide = vec![c - d, c + d];
                    }
                    guide.insert(i, new);
                    Some(Grip::Point(i))
                }
                (Some((grip, _)), _) => Some(grip),
                (None, Tool::Aim) if face.aims => {
                    // A line drawn over another shape is meant for that one.
                    let over = faces.iter().rposition(|f| f.holds(p, 0.));
                    if let Some(i) = over.filter(|i| faces[*i].aims && !text) {
                        self.ctl.shape = i;
                    }
                    Some(Grip::Fresh(p))
                }
                (None, Tool::Cut) => Some(Grip::Knife(p)),
                _ => None,
            };
            if grip.is_some() {
                let aid = &mut self.bench.aid;
                aid.grip = grip;
                aid.line = guide.clone();
                aid.shown = guide;
                aid.before = self.p.layers.clone();
                (aid.took, aid.tried) = (0., 0.);
            }
        }
        let (Some(grip), Some(q)) = (self.bench.aid.grip, r.interact_pointer_pos()) else {
            if self.bench.aid.grip.is_some() && !r.dragged() {
                self.bench.aid.grip = None;
                self.bench.aid.before.clear();
            }
            return;
        };
        r.ctx.set_cursor_icon(CursorIcon::Grabbing);
        let p = source(q);
        let snap = |a: P, b: P| {
            if !shift {
                return b;
            }
            let deg = (bearing(a, b) / 15.).round() * 15.;
            let (s, x) = deg.to_radians().sin_cos();
            a + P::new(x, s) * a.dist(b)
        };
        let mut ready = true;
        match grip {
            Grip::Turn(side) => {
                let b = snap(c, p);
                ready = b.dist(c) > 1.;
                let half = self.bench.aid.line[0].dist(self.bench.aid.line[1]) / 2.;
                if ready {
                    let d = (b - c) * (side * half / b.dist(c));
                    self.bench.aid.line = vec![c - d, c + d];
                }
            }
            Grip::Point(i) => self.bench.aid.line[i] = p,
            Grip::Fresh(a) | Grip::Knife(a) => {
                let b = snap(a, p);
                ready = place(a).distance(place(b)) > 14.;
                self.bench.aid.line = vec![a, b];
            }
            Grip::Start | Grip::End => {
                let t = face.along(p);
                let on = t.and_then(|t| face.at(t)).unwrap_or(p);
                self.bench.aid.line = vec![on];
                let col = if grip == Grip::Start { CYAN } else { ORANGE };
                paint.circle_stroke(place(on), 15., Stroke::new(2.5_f32, col));
            }
        }
        let line = self.bench.aid.line.clone();
        if let Grip::Knife(_) = grip {
            let ends = [place(line[0]), place(line[1])];
            paint.add(Shape::line_segment(ends, Stroke::new(5_f32, BG)));
            paint.extend(Shape::dashed_line(
                &ends,
                Stroke::new(2.5_f32, ORANGE),
                8.,
                5.,
            ));
            let through = faces
                .iter()
                .flat_map(|f| f.crossings(line[0], line[1]))
                .collect::<Vec<_>>();
            for p in &through {
                paint.circle(place(*p), 5., ORANGE, Stroke::new(1.5_f32, FG));
            }
            let say = if through.len() < 2 {
                "拉到圖形另一側外面"
            } else {
                "放開就切開"
            };
            tag(paint, r.rect, q + vec2(0., 34.), say, true);
        } else if let Grip::Turn(_) | Grip::Fresh(_) = grip {
            for p in &line {
                paint.circle(place(*p), 7., FG, Stroke::new(2.5_f32, ORANGE));
            }
            let deg = readable(bearing(line[0], line[1]));
            let say = format!("走向 {deg:+.0}°");
            tag(paint, r.rect, q + vec2(0., 34.), &say, true);
        } else if let Grip::Point(_) = grip {
            for p in &line {
                paint.circle(place(*p), 6., FG, Stroke::new(2.5_f32, ORANGE));
            }
        }
        let moved = line != self.bench.aid.shown;
        if r.drag_stopped() {
            let done = ready && (moved || matches!(grip, Grip::Knife(_)));
            let good = !done || self.apply_aid(time);
            if !ready || !good {
                self.p.layers = self.bench.aid.before.clone();
            }
            if ready && good {
                self.status = Status::done(match grip {
                    Grip::Knife(_) => "已切開，點選其中一塊可單獨調整針法",
                    Grip::Start => "已設定起針點",
                    Grip::End => "已設定收針點",
                    _ => "已更新走向",
                });
            }
            let aid = &mut self.bench.aid;
            aid.grip = None;
            aid.before.clear();
            aid.line.clear();
            return;
        }
        // Stitches follow the pointer as fast as they can be worked out.
        if ready && moved && !matches!(grip, Grip::Knife(_)) {
            let wait = self.bench.aid.tried + self.bench.aid.took * 1.5 - time;
            if wait <= 0. && !self.apply_aid(time) {
                self.p.layers = self.bench.aid.before.clone();
            }
            r.ctx.request_repaint();
        }
    }
    /// A click chooses a shape of the object, or another object.
    fn pick_face(&mut self, faces: &[Face], p: P, reach: f64) {
        if let Some(i) = faces.iter().rposition(|f| f.holds(p, reach)) {
            self.ctl.shape = i;
            (self.ctl.subpath, self.ctl.node) = (0, 0);
            return;
        }
        let l = &self.p.layers[self.chosen];
        let (x, y) = (p.x + l.x as f64, l.y as f64 - p.y);
        let over = self.p.layers.iter().rposition(|l| {
            !l.hidden
                && l.source.is_some()
                && desk::bounds(l).is_some_and(|[a, b, u, v]| {
                    (a as f64..=u as f64).contains(&x) && (b as f64..=v as f64).contains(&y)
                })
        });
        if let Some(i) = over.filter(|i| *i != self.chosen) {
            self.chosen = i;
            self.desk.multi.clear();
            self.ctl.shape = 0;
            self.ctl.overwrite = false;
            self.desk.slot = self.slot_of(i);
            if let Some((t, s)) = &self.p.layers[i].recipe {
                self.text = t.clone();
                self.work.editor = Some(s.clone());
                self.desk.design = 0;
            } else if self.desk.design == 0 {
                self.desk.design = 2;
            }
        }
    }
    /// What the open tool does, and its few choices, above the canvas.
    pub(super) fn aid_bar(&mut self, ui: &mut Ui, at: Rect) {
        let Some((_, faces)) = self.faces() else {
            return;
        };
        let Some(face) = faces.get(self.ctl.shape.min(faces.len().max(1) - 1)) else {
            return;
        };
        let tool = self.bench.aid.tool;
        let asks = self.objection();
        let text = self.p.layers[self.chosen].recipe.is_some();
        let (icon, say) = match tool {
            Tool::Aim if !face.aims => ("aim", "這種針法會沿著形狀走，不用設定走向"),
            Tool::Aim if text => ("aim", "拉一條線，整段文字照這個方向繡"),
            Tool::Aim => ("aim", "拉一條線決定走向，拖中間的圓點可以彎"),
            Tool::Ends => ("ends", "把「起」「收」拖到想要的位置"),
            _ => ("cut", "從圖形外面拉一條線，穿到另一側"),
        };
        let (mut agree, mut close, mut plain) = (false, false, false);
        shelf(ui, at, "aid", |ui| {
            ui.add_space(8.);
            if let Some(why) = asks {
                ui.add(svg(ui, "warn", 17., warn(ui)));
                ui.add_space(5.);
                ui.add(Label::new(RichText::new(why).color(warn(ui)).strong()).extend());
                ui.add_space(8.);
                ui.spacing_mut().item_spacing.x = 8.;
                agree = ui.button("同意").clicked();
                close = ui.button("取消").clicked();
                return;
            }
            ui.add(svg(ui, icon, 18., accent(ui)));
            ui.add_space(5.);
            ui.add(Label::new(RichText::new(say).strong()).extend());
            ui.add_space(8.);
            ui.spacing_mut().item_spacing.x = 8.;
            if tool == Tool::Aim && face.aims {
                if faces.len() > 1 && !text {
                    let every = &mut self.bench.aid.every;
                    if toggle(ui, "layers", *every, "同一件的圖形一起改").clicked() {
                        *every = !*every;
                    }
                }
                if !face.guide.is_empty() {
                    plain = ui.button("拉直").clicked();
                }
            }
            if tool == Tool::Ends && (face.start.is_some() || face.end.is_some()) {
                plain = ui
                    .button("恢復自動")
                    .on_hover_text("由程式決定這個圖形從哪裡開始、在哪裡結束")
                    .clicked();
            }
            close |= ui.button("完成").clicked();
        });
        if agree {
            self.bench.aid.agreed = Some(self.chosen);
        }
        if close {
            self.drop_aid();
        }
        if plain {
            let l = &self.p.layers[self.chosen];
            let next = if tool == Tool::Aim {
                l.steer(self.ctl.shape, false, &toward(face.center(), face.angle))
            } else {
                l.ends(self.ctl.shape, None, None)
            };
            match next {
                Ok(l) => {
                    self.checkpoint();
                    self.p.replace(self.chosen, l);
                }
                Err(e) => self.status = Status::fail(format!("未變更 · {e:#}")),
            }
        }
    }
}
#[test]
fn angles_read_to_the_left() {
    for (deg, want) in [
        (0., 0.),
        (-30., 30.),
        (30., -30.),
        (150., 30.),
        (180., 0.),
        (90., 90.),
        (-90., 90.),
    ] {
        assert_eq!(readable(deg), want, "{deg}");
    }
    let [a, b] = toward(P::new(5., 5.), -45.);
    assert!((readable(bearing(a, b)) - 45.).abs() < 0.01);
}

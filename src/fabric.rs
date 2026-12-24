//! Inference is limited to uninterrupted, nearly parallel rows with short turns.
use crate::{dst::*, model::Project, production::*};
use anyhow::{Context, Result, ensure};
use zigzag_core::{
    boolean,
    geom::{FillRule, P},
};

fn delta(a: Point, b: Point) -> [f64; 2] {
    [b.x as f64 - a.x as f64, b.y as f64 - a.y as f64]
}
fn norm(d: [f64; 2]) -> f64 {
    libm::hypot(d[0], d[1])
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
#[derive(Debug)]
pub struct Rows {
    edges: Vec<[Point; 2]>,
    pub pitch: f32,
    pub step: f32,
}
impl Rows {
    pub fn count(&self) -> usize {
        self.edges.len()
    }
    pub fn detect(v: &[Point]) -> Result<Self> {
        ensure!(
            (12..=50000).contains(&v.len())
                && v.iter().all(|p| p.op == Kind::Sew
                    && p.x.unsigned_abs() <= 99999
                    && p.y.unsigned_abs() <= 99999),
            "請指定 12–50000 個連續落針"
        );
        let dir = delta(v[0], v[1]);
        let d = norm(dir);
        ensure!(d >= 6., "請避開起針與鎖針");
        // Estimate direction over the first full row. One rounded DST step
        // can point several degrees away from an otherwise straight diagonal.
        let initial = dir.map(|v| v / d);
        let mut last = 1;
        while last + 1 < v.len() {
            let u = delta(v[last], v[last + 1]);
            if dot(initial, u) <= 0.95 * norm(u) {
                break;
            }
            last += 1;
        }
        let chord = delta(v[0], v[last]);
        let axis = chord.map(|x| x / norm(chord));
        let normal = [-axis[1], axis[0]];
        let mut edges = vec![];
        let mut along = 1.;
        let mut start = 0;
        let mut length: f64 = 0.;
        for i in 1..=v.len() {
            if i < v.len() {
                let a = delta(v[i - 1], v[i]);
                let len = norm(a);
                ensure!((1. ..=122.).contains(&len), "請避開重複點或長針");
                if dot(a, axis) * along > 0.975 * len {
                    ensure!(
                        dot(delta(v[start], v[i]), normal).abs() <= 2.,
                        "針列偏離直線"
                    );
                    length = length.max(len);
                    continue;
                }
                ensure!(
                    len <= 25. && dot(a, normal).abs() >= len * 0.70,
                    "含斜跨、折返或不規則轉角"
                );
            }
            ensure!(i >= start + 3, "每列至少要有三個落針");
            let mut pair = [v[start], v[i - 1]];
            if along < 0. {
                pair.reverse()
            }
            let row = delta(pair[0], pair[1]);
            ensure!(
                dot(row, axis) >= 12. && dot(row, normal).abs() <= 2.,
                "列寬不足或針列偏斜"
            );
            edges.push(pair);
            along = -along;
            start = i;
        }
        ensure!(edges.len() >= 4, "至少需要四列往返填繡");
        let total = dot(delta(edges[0][0], edges.last().unwrap()[0]), normal);
        let spacing = total / (edges.len() - 1) as f64;
        ensure!((1.95..=20.05).contains(&spacing.abs()), "未辨識出規則列距");
        for pair in edges.windows(2) {
            for j in 0..2 {
                let step = delta(pair[0][j], pair[1][j]);
                ensure!(
                    (dot(step, normal) - spacing).abs() <= 1.55
                        && dot(step, axis).abs() <= spacing.abs() + 1.5,
                    "針列方向或外緣不連續"
                );
            }
        }
        Ok(Self {
            edges,
            pitch: (spacing.abs() / 10.) as f32,
            step: (length / 10.) as f32,
        })
    }
    pub fn rebuild(&self, pitch: f32, step: f32, stagger: bool) -> Result<Vec<Point>> {
        ensure!(
            (0.2..=2.).contains(&pitch) && (0.6..=10.).contains(&step),
            "列距 0.2–2 mm，針長 0.6–10 mm"
        );
        let span = self.count() - 1;
        let gap = span % 2;
        let intervals = ((((span as f64 * self.pitch as f64 / pitch as f64 - gap as f64) / 2.)
            .round() as usize)
            * 2
            + gap)
            .max(4 - gap);
        ensure!(intervals <= 15000, "列數超限");
        let mut out = Vec::new();
        let lerp = |a: Point, b: Point, t: f64| {
            Point::new(
                (a.x as f64 + (b.x - a.x) as f64 * t).round() as i32,
                (a.y as f64 + (b.y - a.y) as f64 * t).round() as i32,
                Kind::Sew,
            )
        };
        for j in 0..=intervals {
            let t = j as f64 * span as f64 / intervals as f64;
            let i = (t as usize).min(span - 1);
            let edge =
                |side: usize| lerp(self.edges[i][side], self.edges[i + 1][side], t - i as f64);
            let (a, b) = (edge(j % 2), edge(1 - j % 2));
            let n = (norm(delta(a, b)) / (step as f64 * 10.)).ceil().max(2.) as usize;
            ensure!(out.len() + n + 2 <= 50000, "重建後超過 50000 針");
            out.push(a);
            let shift = stagger && j % 2 == 1;
            for k in 1..n + usize::from(shift) {
                out.push(lerp(
                    a,
                    b,
                    (k as f64 - if shift { 0.5 } else { 0. }) / n as f64,
                ))
            }
            out.push(b);
        }
        Self::detect(&out).context("新針列無法維持規則間距，請調整列距或針長")?;
        Ok(out)
    }
}

/// Detect disjoint straight rows within a sew run. Test groups of four,
/// then grow exponentially so a long fill is not rescanned for every row.
pub fn fills(points: &[Point]) -> Vec<std::ops::Range<usize>> {
    let mut result = vec![];
    let mut base = 0;
    for run in points.split(|p| p.op != Kind::Sew) {
        if run.len() >= 12 {
            let mut rows = Vec::new();
            let mut i = 0;
            while i + 2 < run.len() {
                let a = delta(run[i], run[i + 1]);
                let len = norm(a);
                if !(6. ..=122.).contains(&len) {
                    i += 1;
                    continue;
                }
                let mut end = i + 2;
                while end < run.len() {
                    let b = delta(run[end - 1], run[end]);
                    let n = norm(b);
                    if !(1. ..=122.).contains(&n) || dot(a, b) <= 0.95 * len * n {
                        break;
                    }
                    end += 1;
                }
                if end >= i + 3 {
                    rows.push(i..end);
                    i = end;
                } else {
                    i += 1;
                }
            }
            let mut j = 0;
            while j + 4 <= rows.len() {
                let start = rows[j].start;
                let valid = |n: usize| {
                    let end = rows[j + n - 1].end;
                    end - start <= 50000
                        && Rows::detect(&run[start..end]).is_ok_and(|x| x.count() == n)
                };
                if !valid(4) {
                    j += 1;
                    continue;
                }
                let mut n = 4;
                while j + 2 * n <= rows.len() && valid(2 * n) {
                    n *= 2;
                }
                let mut hi = (2 * n).min(rows.len() - j + 1);
                while n + 1 < hi {
                    let mid = (hi + n) / 2;
                    if valid(mid) {
                        n = mid;
                    } else {
                        hi = mid;
                    }
                }
                result.push(base + start..base + rows[j + n - 1].end);
                j += n;
            }
        }
        base += run.len() + 1;
    }
    result
}

/// One accepted orientation of a selection, ready to apply.
pub struct Fitted {
    pub project: Project,
    pub angle: f64,
    pub zoom: f64,
    /// Sewn width and height in the output direction, in millimetres.
    pub size: [f64; 2],
    pub centered: bool,
}

impl Project {
    /// Size in machine axes after rotation. Each trial is regenerated from
    /// the original, including any line width and rounding on the DST grid.
    pub fn fit_sewn(
        &self,
        ids: &[usize],
        target: [f64; 2],
        angle: f64,
        pivot: usize,
        redraw: bool,
        density: bool,
    ) -> Result<(Project, f64)> {
        ensure!(
            target.iter().all(|v| (0.1..=2000.).contains(v)) && angle.abs() <= 360.,
            "請指定有效的外框與角度"
        );
        self.sewn_box(ids)?;
        let (s, c) = (libm::sin(angle.to_radians()), libm::cos(angle.to_radians()));
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for &i in ids {
            let l = &self.layers[i];
            for p in l.points.iter().filter(|p| p.op == Kind::Sew) {
                let (x, y) = ((p.x + l.x) as f64, (p.y + l.y) as f64);
                let v = [x * c - y * s, x * s + y * c];
                for k in 0..2 {
                    low[k] = low[k].min(v[k]);
                    high[k] = high[k].max(v[k]);
                }
            }
        }
        let limit = target.map(|n| (n * 10.).round());
        let ratio = |w: f64, h: f64| (limit[0] / w.max(0.00001)).min(limit[1] / h.max(0.00001));
        ensure!(low != high, "請選有尺寸的物件");
        let mut zoom = ratio(high[0] - low[0], high[1] - low[1]).clamp(0.2, 3.);
        for _ in 0..6 {
            let mut q = self.clone();
            q.pivot_shape(ids, [zoom; 2], angle, redraw, density, pivot)?;
            let [x, y, u, v] = q.sewn_box(ids)?;
            let r = ratio((u - x) as f64, (v - y) as f64);
            if r >= 1. {
                ensure!(x != u || y != v, "縮放後所有落針重疊");
                q.profile
                    .check_path(&expand(&q.planned(&q.layers)?, q.trim)?, q.hoop)?;
                return Ok((q, zoom));
            }
            if zoom <= 0.2 {
                break;
            }
            zoom = (zoom * r * 0.999).max(0.2);
        }
        anyhow::bail!("無法在 20–300% 範圍內放入指定尺寸，請檢查角度、針寬與留白")
    }
    /// Compare two orientations after full routing, including the actual frame
    /// and clamp exclusions. Probe from large to small, without assuming that
    /// fitting the frame is monotonic in the presence of clamps or a side pivot.
    pub fn fit_frame(
        &self,
        ids: &[usize],
        target: [f64; 2],
        angle: f64,
        pivot: usize,
        redraw: bool,
        density: bool,
    ) -> Result<(Project, String)> {
        ensure!(
            target.iter().all(|v| (0.1..=2000.).contains(v)) && angle.abs() <= 360. && pivot < 9,
            "請核對可用範圍、定位和角度"
        );
        self.sewn_box(ids)?;
        ensure!(
            ids.iter()
                .all(|&i| !self.layers[i].locked && !self.layers[i].hidden),
            "請解除鎖定並選取可見物件"
        );
        let mut best: Option<(Project, f64, f64)> = None;
        let mut notes = Vec::new();
        let rotated = if angle > 270. {
            angle - 270.
        } else {
            angle + 90.
        };
        for deg in [angle, rotated] {
            let mut bounds = target;
            if self.profile.angle % 2 == 1 {
                bounds.swap(0, 1);
            }
            let attempt = |z: f64| -> Result<Project> {
                let mut q = self.clone();
                q.pivot_shape(ids, [z; 2], deg, redraw, density, pivot)?;
                let [x, y, u, v] = q.sewn_box(ids)?;
                ensure!(
                    (x != u || y != v)
                        && (u - x) as f64 <= (bounds[0] * 10.).round()
                        && (v - y) as f64 <= (bounds[1] * 10.).round(),
                    "超出指定範圍"
                );
                q.profile
                    .check_path(&expand(&q.planned(&q.layers)?, q.trim)?, q.hoop)?;
                Ok(q)
            };
            let mut upper = 3.;
            let mut found = None;
            for i in 0..=14 {
                let mut lower = (3. - 0.2 * i as f64).max(0.2);
                if let Ok(mut q) = attempt(lower) {
                    if i > 0 {
                        for _ in 0..7 {
                            let mid = (lower + upper) / 2.;
                            if let Ok(p) = attempt(mid) {
                                q = p;
                                lower = mid;
                            } else {
                                upper = mid;
                            }
                        }
                    }
                    found = Some((q, lower));
                    break;
                }
                upper = lower;
            }
            if let Some((q, z)) = found {
                notes.push(format!("{deg:.1}° 約 {:.1}%", z * 100.));
                if best.as_ref().is_none_or(|b| z > b.1) {
                    best = Some((q, z, deg));
                }
            } else {
                notes.push(format!("{deg:.1}° 未找到可用倍率"));
            }
        }
        let (q, _, deg) = best
            .context("兩個方向皆未找到可用倍率。請核對繡框、夾具禁區、定位與尺寸，或手動試算。")?;
        let [x, y, u, v] = q.sewn_box(ids)?;
        let mut dims = [(u - x) as f64 / 10., (v - y) as f64 / 10.];
        if self.profile.angle % 2 == 1 {
            dims.swap(0, 1);
        }
        Ok((
            q,
            format!(
                "{}　·　採用 {deg:.1}°\n輸出方向 {:.1} × {:.1} mm，請核對文字朝向",
                notes.join(" ／ "),
                dims[0],
                dims[1]
            ),
        ))
    }
    /// Twelve orientations, 15 degrees apart, largest first. Each result is a
    /// complete project, so the operator chooses by reading direction as well.
    #[allow(clippy::too_many_arguments)]
    pub fn fit_angles(
        &self,
        ids: &[usize],
        target: [f64; 2],
        angle: f64,
        pivot: usize,
        redraw: bool,
        density: bool,
        center: bool,
    ) -> Result<Vec<Fitted>> {
        self.search_angles(ids, target, angle, pivot, redraw, density, center, None)
    }
    /// Restrict orientation to a symmetric window around the operator's angle.
    #[allow(clippy::too_many_arguments)]
    pub fn search_angles(
        &self,
        ids: &[usize],
        target: [f64; 2],
        angle: f64,
        pivot: usize,
        redraw: bool,
        density: bool,
        center: bool,
        radius: Option<u8>,
    ) -> Result<Vec<Fitted>> {
        let window = if let Some(deg) = radius {
            ensure!(deg <= 15, "細找角度請設在左右 0–15°");
            (-(deg as i32)..=deg as i32, 1.)
        } else {
            (-5..=6, 15.)
        };
        self.angle_window(ids, target, angle, pivot, redraw, density, center, window)
    }
    /// Compare 21 orientations around a candidate, using the original geometry.
    #[allow(clippy::too_many_arguments)]
    pub fn refine_tenths(
        &self,
        ids: &[usize],
        target: [f64; 2],
        angle: f64,
        pivot: usize,
        redraw: bool,
        density: bool,
        center: bool,
    ) -> Result<Vec<Fitted>> {
        self.angle_window(
            ids,
            target,
            angle,
            pivot,
            redraw,
            density,
            center,
            (-10..=10, 0.1),
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn angle_window(
        &self,
        ids: &[usize],
        target: [f64; 2],
        angle: f64,
        pivot: usize,
        redraw: bool,
        density: bool,
        center: bool,
        (steps, stride): (std::ops::RangeInclusive<i32>, f64),
    ) -> Result<Vec<Fitted>> {
        ensure!(
            target.iter().all(|v| (0.1..=2000.).contains(v)) && angle.abs() <= 360. && pivot < 9,
            "請核對可用範圍、定位和角度"
        );
        self.sewn_box(ids)?;
        ensure!(
            ids.iter()
                .all(|&i| !self.layers[i].locked && !self.layers[i].hidden),
            "請解除鎖定並選取可見物件"
        );
        let turns: Vec<f64> = steps
            .map(|k| (angle + stride * k as f64 + 180.).rem_euclid(360.) - 180.)
            .collect();
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(6));
        let mut found = Vec::new();
        for group in turns.chunks(threads) {
            found.extend(std::thread::scope(|s| {
                let jobs: Vec<_> = group
                    .iter()
                    .map(|&deg| {
                        s.spawn(move || {
                            let try_at = |middle| {
                                self.fit_turn(ids, target, deg, pivot, [redraw, density], middle)
                            };
                            let kept = try_at(false);
                            let moved = if center { try_at(true) } else { None };
                            match (kept, moved) {
                                // Stay in place unless moving is worth it.
                                (Some(a), Some(b)) if b.zoom > a.zoom + 0.002 => Some(b),
                                (Some(a), _) => Some(a),
                                (None, b) => b,
                            }
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .filter_map(|j| j.join().ok().flatten())
                    .collect::<Vec<_>>()
            }));
        }
        ensure!(
            !found.is_empty(),
            "所選方向未找到可用倍率。請核對繡框、夾具禁區、定位與尺寸。"
        );
        // Equal sizes: least turning first, then the one that rises to the right.
        let turn = |f: &Fitted| (f.angle - angle + 180.).rem_euclid(360.) - 180.;
        let size = |f: &Fitted| (f.zoom * 1000.).round();
        found.sort_by(|a, b| {
            size(b)
                .total_cmp(&size(a))
                .then_with(|| turn(a).abs().total_cmp(&turn(b).abs()))
                .then_with(|| turn(b).total_cmp(&turn(a)))
        });
        Ok(found)
    }
    /// Largest accepted scale for one orientation. Start from the outline
    /// ratio, then walk down, as clamps can leave gaps in the usable sizes.
    fn fit_turn(
        &self,
        ids: &[usize],
        target: [f64; 2],
        angle: f64,
        pivot: usize,
        [redraw, density]: [bool; 2],
        middle: bool,
    ) -> Option<Fitted> {
        let mut bounds = target.map(|v| (v * 10.).round());
        if self.profile.angle % 2 == 1 {
            bounds.swap(0, 1);
        }
        let attempt = |zoom: f64| -> Result<(Fitted, f64)> {
            let mut q = self.clone();
            q.pivot_shape(ids, [zoom; 2], angle, redraw, density, pivot)?;
            if middle {
                q.center_in_frame(ids)?;
            }
            let [x, y, u, v] = q.sewn_box(ids)?;
            let (w, h) = ((u - x) as f64, (v - y) as f64);
            ensure!((x != u || y != v) && w <= bounds[0] && h <= bounds[1]);
            q.profile
                .check_path(&expand(&q.planned(&q.layers)?, q.trim)?, q.hoop)?;
            let mut size = [w / 10., h / 10.];
            if self.profile.angle % 2 == 1 {
                size.swap(0, 1);
            }
            let spare = (bounds[0] / w.max(1.)).min(bounds[1] / h.max(1.));
            let fitted = Fitted {
                project: q,
                angle,
                zoom,
                size,
                centered: middle,
            };
            Ok((fitted, spare))
        };
        let (s, c) = (libm::sin(angle.to_radians()), libm::cos(angle.to_radians()));
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for l in ids.iter().map(|&i| &self.layers[i]) {
            for p in l.points.iter().filter(|p| p.op == Kind::Sew) {
                let (x, y) = ((p.x + l.x) as f64, (p.y + l.y) as f64);
                for (k, v) in [x * c - y * s, x * s + y * c].into_iter().enumerate() {
                    low[k] = low[k].min(v);
                    high[k] = high[k].max(v);
                }
            }
        }
        let ratio = (0..2)
            .map(|k| bounds[k] / (high[k] - low[k]).max(1.))
            .fold(f64::INFINITY, f64::min);
        let mut zoom = ratio.clamp(0.2, 3.);
        let mut best: Option<Fitted> = None;
        let mut fail = None;
        // Fixed stitch widths do not grow with the outline, so try to use the rest.
        for _ in 0..5 {
            let Ok((q, spare)) = attempt(zoom) else {
                fail = Some(zoom);
                break;
            };
            best = Some(q);
            if spare < 1.002 || zoom >= 3. {
                break;
            }
            zoom = (zoom * spare).min(3.);
        }
        while best.is_none() && zoom > 0.2 {
            fail = Some(zoom);
            zoom = (zoom * 0.93).max(0.2);
            best = attempt(zoom).ok().map(|v| v.0);
        }
        if let (Some(q), Some(mut upper)) = (&mut best, fail) {
            for _ in 0..6 {
                let mid = (q.zoom + upper) / 2.;
                match attempt(mid) {
                    Ok(v) => *q = v.0,
                    Err(_) => upper = mid,
                }
            }
        }
        best
    }
    /// Shift the selection so its outline is centred in the sewable area,
    /// allowing for the mirroring, turning and offset of the output.
    fn center_in_frame(&mut self, ids: &[usize]) -> Result<()> {
        let c = &self.profile;
        if c.center {
            return Ok(());
        }
        let [x, y, u, v] = self.sewn_box(ids)?;
        let flip = |a: i32, on: bool| if on { -a } else { a };
        let (mut a, mut b) = (flip((x + u) / 2, c.mirror_x), flip((y + v) / 2, c.mirror_y));
        for _ in 0..c.angle {
            (a, b) = (-b, a);
        }
        let mut dx = c.frame_center[0] - c.offset[0] - a;
        let mut dy = c.frame_center[1] - c.offset[1] - b;
        for _ in 0..c.angle {
            (dx, dy) = (dy, -dx);
        }
        let (dx, dy) = (flip(dx, c.mirror_x), flip(dy, c.mirror_y));
        for &i in ids {
            self.layers[i].x += dx;
            self.layers[i].y += dy;
        }
        Ok(())
    }
    /// Pivot indices run from upper left to lower right in screen order.
    pub fn pivot_shape(
        &mut self,
        ids: &[usize],
        scale: [f64; 2],
        angle: f64,
        redraw: bool,
        density: bool,
        pivot: usize,
    ) -> Result<()> {
        ensure!(pivot <= 8, "定位點無效");
        if pivot == 4 {
            return self.reshape(ids, scale, angle, redraw, density);
        }
        let [x, y, u, v] = self.sewn_box(ids)?;
        let dx = (pivot as i32 % 3 - 1) as f64 * (u - x) as f64 / 2.;
        let dy = (1 - pivot as i32 / 3) as f64 * (v - y) as f64 / 2.;
        let (s, c) = match angle.rem_euclid(360.) {
            0. => (0., 1.),
            90. => (1., 0.),
            180. => (0., -1.),
            270. => (-1., 0.),
            _ => (libm::sin(angle.to_radians()), libm::cos(angle.to_radians())),
        };
        let ox = (dx - c * scale[0] * dx + s * scale[1] * dy).round() as i32;
        let oy = (dy - s * scale[0] * dx - c * scale[1] * dy).round() as i32;
        let mut next = self.clone();
        next.reshape(ids, scale, angle, redraw, density)?;
        for &i in ids {
            next.layers[i].x += ox;
            next.layers[i].y += oy;
        }
        expand(&next.planned(&next.layers)?, next.trim)?;
        *self = next;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Applique {
    pub inset: f32,
    pub width: f32,
    pub step: f32,
    pub allowance: f32,
    pub triple: bool,
}
impl Default for Applique {
    fn default() -> Self {
        Self {
            inset: 0.6,
            width: 2.5,
            step: 0.4,
            allowance: 0.,
            triple: false,
        }
    }
}
type Ring = Vec<[i32; 2]>;
fn ring(line: &Line) -> Result<Ring> {
    ensure!(
        line.closed && line.knots.len() <= 512,
        "請選取 3–512 點的閉合原走線"
    );
    let mut pts = if line.smooth {
        let sample = Line {
            mode: 0,
            lock: 0,
            step: 0.5,
            ..line.clone()
        }
        .build()?;
        sample.points.iter().skip(1).map(|p| [p.x, p.y]).collect()
    } else {
        line.knots.clone()
    };
    pts.dedup();
    if pts.first() == pts.last() {
        pts.pop();
    }
    simple(&pts)?;
    Ok(pts)
}
fn simple(pts: &[[i32; 2]]) -> Result<()> {
    ensure!(
        (3..=2048).contains(&pts.len()) && pts.iter().flatten().all(|v| v.unsigned_abs() <= 9999),
        "輪廓過小、過大或節點過多"
    );
    let cross = |a: [i32; 2], b: [i32; 2], c: [i32; 2]| {
        (b[0] - a[0]) as i64 * (c[1] - a[1]) as i64 - (b[1] - a[1]) as i64 * (c[0] - a[0]) as i64
    };
    let n = pts.len();
    let mut area = 0;
    for i in 0..n {
        let (a, b, c) = (pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        area += cross([0, 0], a, b);
        ensure!(
            a != b && (cross(a, b, c) != 0 || (0..2).all(|k| (b[k] - a[k]) * (c[k] - b[k]) >= 0)),
            "請清除重疊或折返節點"
        );
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (pts[j], pts[(j + 1) % n]);
            let overlap = (0..2)
                .all(|k| a[k].min(b[k]) <= c[k].max(d[k]) && c[k].min(d[k]) <= a[k].max(b[k]));
            ensure!(
                !overlap
                    || cross(a, b, c).signum() * cross(a, b, d).signum() > 0
                    || cross(c, d, a).signum() * cross(c, d, b).signum() > 0,
                "輪廓自交或相切，請調整節點"
            );
        }
    }
    ensure!(area.abs() >= 100, "輪廓面積過小");
    Ok(())
}
fn offset(pts: &[[i32; 2]], mm: f32) -> Result<Ring> {
    if mm == 0. {
        return Ok(pts.to_vec());
    }
    let path = pts
        .iter()
        .map(|p| P::new(p[0] as f64, p[1] as f64))
        .collect();
    let mut rings = boolean::offset(&[path], FillRule::EvenOdd, mm as f64 * 10.);
    ensure!(rings.len() == 1, "偏移後輪廓消失或分裂，請減少偏移");
    let mut v: Ring = rings
        .pop()
        .unwrap()
        .iter()
        .map(|p| [p.x.round() as i32, p.y.round() as i32])
        .collect();
    v.dedup();
    if v.first() == v.last() {
        v.pop();
    }
    simple(&v)?;
    let first = v
        .iter()
        .enumerate()
        .min_by_key(|(_, p)| (p[0] - pts[0][0]).pow(2) + (p[1] - pts[0][1]).pow(2))
        .unwrap()
        .0;
    v.rotate_left(first);
    Ok(v)
}
// Test all segment pairs, including tangency and collinear overlap,
// before using a point-in-polygon test for containment.
fn disjoint(a: &Ring, b: &Ring) -> bool {
    let turn = |p: [i32; 2], q: [i32; 2], r: [i32; 2]| {
        ((q[0] - p[0]) as i64 * (r[1] - p[1]) as i64 - (q[1] - p[1]) as i64 * (r[0] - p[0]) as i64)
            .signum()
    };
    for i in 0..a.len() {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        for j in 0..b.len() {
            let (r, s) = (b[j], b[(j + 1) % b.len()]);
            if (0..2).all(|k| p[k].min(q[k]) <= r[k].max(s[k]) && r[k].min(s[k]) <= p[k].max(q[k]))
                && turn(p, q, r) * turn(p, q, s) <= 0
                && turn(r, s, p) * turn(r, s, q) <= 0
            {
                return false;
            }
        }
    }
    true
}
fn inside(ring: &Ring, [x, y]: [i32; 2]) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > y) != (b[1] > y)
            && ((x - a[0]) as f64) < (y - a[1]) as f64 * (b[0] - a[0]) as f64 / (b[1] - a[1]) as f64
        {
            odd = !odd;
        }
    }
    odd
}
/// Each bit records a containing contour. Compare the entire ancestry after
/// offsetting, since two rings can switch places without crossing at the end.
fn ancestry(rings: &[Ring]) -> Result<Vec<u16>> {
    ensure!(
        rings.iter().map(Vec::len).sum::<usize>() <= 4096,
        "輪廓共用節點上限為 4096"
    );
    let mut parents = vec![0u16; rings.len()];
    for i in 1..rings.len() {
        for j in 0..i {
            ensure!(
                disjoint(&rings[i], &rings[j]),
                "輪廓 {} 與 {} 相碰，請拉開或縮小包邊",
                j + 1,
                i + 1
            );
            if inside(&rings[j], rings[i][0]) {
                parents[i] |= 1 << j;
            } else if inside(&rings[i], rings[j][0]) {
                parents[j] |= 1 << i;
            }
        }
        ensure!(parents[i] & 1 == 1, "輪廓 {} 超出首件外框", i + 1);
    }
    Ok(parents)
}
impl Applique {
    pub fn make(&self, p: &Project, id: usize) -> Result<(Project, Vec<u8>)> {
        self.make_set(p, &[id])
    }
    /// Keep the sewing order of other objects and use the outer layer's frame.
    pub fn make_set(&self, p: &Project, ids: &[usize]) -> Result<(Project, Vec<u8>)> {
        self.make_contours(p, ids, false)
    }
    pub fn make_contours(
        &self,
        p: &Project,
        ids: &[usize],
        nested: bool,
    ) -> Result<(Project, Vec<u8>)> {
        ensure!(
            (1..=13).contains(&ids.len())
                && ids.windows(2).all(|q| q[0].checked_add(1) == Some(q[1])),
            "依物件順序連續選取一個外框與最多 12 個孔"
        );
        let id = ids[0];
        let l = p.layers.get(id).context("請選取外框")?;
        ensure!(
            (1.0..=8.).contains(&self.width)
                && (0.3..=1.5).contains(&self.step)
                && (0.1..=self.width / 2.).contains(&self.inset)
                && (0.0..=self.width / 2.).contains(&self.allowance),
            "內縮及裁片外放不可超過包邊半寬"
        );
        let mut bases = vec![];
        for (j, &idx) in ids.iter().enumerate() {
            let obj = p.layers.get(idx).context("選取物件不存在")?;
            ensure!(
                !obj.modified
                    && !obj.hidden
                    && !obj.locked
                    && obj.x.unsigned_abs() <= 10000
                    && obj.y.unsigned_abs() <= 10000,
                "請先解除鎖定並選擇可見的原走線"
            );
            ensure!(
                j == 0 || (!obj.color && obj.group == l.group),
                "請選同一色段與群組的閉合原走線"
            );
            let mut path = ring(obj.line.as_ref().context("請選取閉合走線")?)?;
            for point in &mut path {
                point[0] += obj.x - l.x;
                point[1] += obj.y - l.y;
            }
            simple(&path)?;
            bases.push(path);
        }
        let parents = ancestry(&bases)?;
        let depths: Vec<_> = parents.iter().map(|v| v.count_ones()).collect();
        ensure!(
            nested || depths.iter().all(|&n| n <= 1),
            "含孔中裁片，請勾選「允許巢狀裁片」再預覽"
        );
        let is_hole = |i: usize| depths[i] % 2 == 1;
        // On a hole the fabric lies outside the ring. Invert both offsets.
        let shifted = |mm: f32| -> Result<Vec<Ring>> {
            let rings = bases
                .iter()
                .enumerate()
                .map(|(i, b)| offset(b, if is_hole(i) { -mm } else { mm }))
                .collect::<Result<Vec<_>>>()?;
            ensure!(
                ancestry(&rings)? == parents,
                "偏移造成內外輪廓順序改變，請縮小設定"
            );
            Ok(rings)
        };
        shifted(-self.width / 2.)?;
        if bases.len() > 1 {
            shifted(self.width / 2.)?;
        }
        let tacks = shifted(-self.inset)?;
        let cuts = shifted(self.allowance)?;
        let mut output = Vec::new();
        for (i, paths) in [&bases, &tacks, &bases].into_iter().enumerate() {
            for (j, path) in paths.iter().enumerate() {
                let knots = path.clone();
                let mut s = Line {
                    knots,
                    closed: true,
                    mode: if i == 2 {
                        3
                    } else if i == 1 && self.triple {
                        1
                    } else {
                        0
                    },
                    width: self.width,
                    step: if i == 2 { self.step } else { 2. },
                    corner: 3,
                    ..Default::default()
                }
                .build()?;
                s.keep_properties(l);
                s.name = ["貼布 · 定位", "貼布 · 固定", "貼布 · 包邊"][i].into();
                if j > 0 {
                    let role = if is_hole(j) { "孔" } else { "內片" };
                    s.name.push_str(&format!(" · {role} {j}"));
                }
                if i != 0 || j != 0 {
                    s.color = i != 0 && j == 0;
                    s.link = Link::Trim;
                }
                output.push(s);
            }
        }
        let mut next = p.clone();
        next.layers.splice(id..id + ids.len(), output);
        next.sync_colors();
        let paths = expand(&next.planned(&next.layers)?, next.trim)?;
        next.profile.check_path(&paths, next.hoop)?;
        let cut = &cuts[0];
        let x = cut.iter().map(|v| v[0]).min().unwrap();
        let y = cut.iter().map(|v| v[1]).max().unwrap();
        let w = cut.iter().map(|v| v[0] - x).max().unwrap();
        let h = cut.iter().map(|v| y - v[1]).max().unwrap();
        let mut polygons = String::new();
        // Inner profiles first so an outer cut never detaches an unfinished piece.
        let mut order: Vec<usize> = (0..cuts.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(depths[i]));
        for i in order {
            let cut = &cuts[i];
            let role = if is_hole(i) { "hole" } else { "piece" };
            let points = cut
                .iter()
                .map(|v| format!("{},{}", v[0] - x, y - v[1]))
                .collect::<Vec<_>>()
                .join(" ");
            polygons.push_str(&format!(
                r#"<polygon points="{points}" id="{role}-{i}" data-depth="{}" fill="none" stroke="black" stroke-width="1"/>"#,depths[i]
            ));
        }
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {w} {h}">{polygons}</svg>"#,
            w as f64 / 10.,
            h as f64 / 10.
        );
        Ok((next, svg.into_bytes()))
    }
}

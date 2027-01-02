//! Sizing and turning without wear. An object keeps the shape it had before the first change
//! and the sum of all changes since, so many small turns end where one large turn would.
use crate::{dst::*, model::*, production::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

type M = [f64; 4];
const SAME: M = [1., 0., 0., 1.];

/// What a chain of changes started from.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Start {
    points: Vec<Point>,
    #[serde(default)]
    knots: Option<Vec<[i32; 2]>>,
    modified: bool,
    reusable: bool,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Turn {
    /// All changes since the start, as one matrix.
    sum: M,
    /// The exact place of the origin, less the whole tenths kept in the object.
    rest: [f64; 2],
    /// The point everything turned around, seen from the origin of the object.
    pivot: [f64; 2],
    /// How many objects were changed together.
    with: usize,
    /// Recalculate long stitches, and keep the spacing of fills and satin.
    redraw: bool,
    pitch: bool,
    /// The state the last change left behind. Any other edit makes this record void.
    stamp: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<Start>,
}
fn stamp(l: &Layer) -> u32 {
    let mut h = crc32fast::Hasher::new();
    for p in &l.points {
        h.update(&p.x.to_le_bytes());
        h.update(&p.y.to_le_bytes());
        h.update(&[p.op as u8]);
    }
    for k in l.line.iter().flat_map(|s| &s.knots) {
        h.update(&k[0].to_le_bytes());
        h.update(&k[1].to_le_bytes());
    }
    h.finalize()
}
fn apply([a, b, c, d]: M, [x, y]: [f64; 2]) -> [f64; 2] {
    [x * a + y * c, x * b + y * d]
}
/// First `p`, then `q`.
fn then(p: M, q: M) -> M {
    let [a, b] = apply(q, [p[0], p[1]]);
    let [c, d] = apply(q, [p[2], p[3]]);
    [a, b, c, d]
}
fn scales([a, b, c, d]: M) -> [f64; 2] {
    [libm::hypot(a, b), libm::hypot(c, d)]
}
fn resized(m: M) -> bool {
    scales(m).iter().any(|s| (s - 1.).abs() > 1e-7)
}
fn exact(m: M) -> bool {
    m.iter().zip(SAME).all(|(a, b)| (a - b).abs() < 1e-9)
}
fn wrap(degrees: f64) -> f64 {
    let a = (degrees + 180.).rem_euclid(360.) - 180.;
    let a = (a * 1000.).round() / 1000.;
    if a == -180. { 180. } else { a + 0. }
}
impl Layer {
    fn turn_now(&self) -> Option<&Turn> {
        self.turn.as_ref().filter(|t| t.stamp == stamp(self))
    }
    /// Transforms the needle points of this object from where the chain started.
    fn carry(&mut self, m: M, redraw: bool, pitch: bool, limit: f32) -> Result<Turn> {
        let old = self.turn_now().cloned();
        let mut t = Turn {
            sum: m,
            rest: [0.; 2],
            pivot: [0.; 2],
            with: 1,
            redraw,
            pitch,
            stamp: 0,
            start: None,
        };
        // Another choice for long stitches or spacing starts from what is there now.
        let joined = old
            .filter(|o| !resized(o.sum) || !resized(m) || (o.redraw, o.pitch) == (redraw, pitch));
        if let Some(o) = joined
            && o.start.is_some()
        {
            if !resized(m) {
                (t.redraw, t.pitch) = (o.redraw, o.pitch);
            }
            t.sum = then(o.sum, m);
            t.start = o.start;
        }
        let start = t.start.get_or_insert_with(|| Start {
            points: self.points.clone(),
            knots: self.line.as_ref().map(|l| l.knots.clone()),
            modified: self.modified,
            reusable: self.reusable,
        });
        let local = |x: i32, y: i32| apply(t.sum, [x as f64, y as f64]).map(|v| v.round() as i32);
        if let (Some(line), Some(knots)) = (&mut self.line, &start.knots) {
            line.knots = knots.iter().map(|k| local(k[0], k[1])).collect();
        }
        if exact(t.sum) {
            self.points.clone_from(&start.points);
            self.modified = start.modified;
            self.reusable = start.reusable;
            self.note = "已回到原本的針跡".into();
            return Ok(t);
        }
        if redraw
            && !start.modified
            && let Some(line) = &self.line
        {
            let out = line.build()?;
            self.points = out.points;
            self.modified = false;
            self.note = out.note;
            return Ok(t);
        }
        self.points = start.points.clone();
        for p in &mut self.points {
            [p.x, p.y] = local(p.x, p.y);
        }
        self.modified = true;
        self.reusable = false;
        let pre = stats(&self.points).stitches;
        let mut runs = 0;
        let size = scales(t.sum);
        let redraw = t.redraw && resized(t.sum);
        if redraw && t.pitch {
            (self.points, runs) = crate::repair::keep_pitch(&start.points, &self.points)?;
        }
        // A slanted stitch can outgrow one record of the file just by turning.
        let long = |v: &[Point]| {
            v.windows(2).any(|w| {
                w[1].op == Kind::Sew && (w[1].x - w[0].x).abs().max((w[1].y - w[0].y).abs()) > 121
            })
        };
        if redraw {
            self.points = crate::finishing::restep(
                &self.points,
                limit.clamp(0.3, 12.1),
                size[0].min(size[1]) < 1.,
            )?;
        } else if long(&self.points) {
            self.points = crate::finishing::restep(&self.points, 12.1, false)?;
        }
        let post = stats(&self.points).stitches;
        self.note = if redraw {
            format!("分針 {pre} → {post} 針 · 重排 {runs} 段包針或填繡，請核對密度")
        } else if resized(t.sum) {
            "針跡變形，請核對密度。日後重算會取代這次針點變形。".into()
        } else if post != pre {
            format!("已旋轉，過長的落針多分 {} 針", post - pre)
        } else {
            "已旋轉，針跡未增減".into()
        };
        Ok(t)
    }
}
impl Project {
    /// The point a change of these objects turns around: the middle of the sewn box. It stays
    /// put over a chain of changes, also when the box of the turned shape has another middle.
    pub fn pivot_of(&self, ids: &[usize]) -> Result<[f64; 2]> {
        let [x, y, u, v] = self.sewn_box(ids)?;
        let middle = [(x + u) as f64 / 2., (y + v) as f64 / 2.];
        let held = |i: &usize| {
            let l = &self.layers[*i];
            let t = l.turn_now().filter(|t| t.with == ids.len())?;
            Some([l.x as f64 + t.pivot[0], l.y as f64 + t.pivot[1]])
        };
        let Some(first) = held(&ids[0]) else {
            return Ok(middle);
        };
        let near = |p: [f64; 2]| (0..2).all(|k| (p[k] - first[k]).abs() < 0.01);
        Ok(if ids.iter().all(|i| held(i).is_some_and(near)) {
            first
        } else {
            middle
        })
    }
    pub(crate) fn transform_selection(
        &mut self,
        ids: &[usize],
        m: M,
        center: bool,
        redraw: bool,
        keep_pitch: bool,
    ) -> Result<()> {
        let [x0, y0, x1, y1] = self.sewn_box(ids)?;
        let mut seen = std::collections::HashSet::new();
        for &id in ids {
            ensure!(seen.insert(id), "選取物件重複");
            ensure!(!self.layers[id].locked, "選取範圍含鎖定物件");
        }
        let mut next = self.layers.clone();
        if center {
            let (cx, cy) = ((x0 + x1) as f64 / 2., (y0 + y1) as f64 / 2.);
            for &id in ids {
                let l = &mut next[id];
                l.x = (l.x as f64 - cx).round() as i32;
                l.y = (l.y as f64 - cy).round() as i32;
            }
        } else {
            let pivot = self.pivot_of(ids)?;
            let flipped = m[0] * m[3] - m[1] * m[2] < 0.;
            for &id in ids {
                let l = &mut next[id];
                let rest = l.turn_now().map_or([0.; 2], |t| t.rest);
                let at = [l.x as f64 + rest[0], l.y as f64 + rest[1]];
                let [dx, dy] = apply(m, [at[0] - pivot[0], at[1] - pivot[1]]);
                let to = [pivot[0] + dx, pivot[1] + dy];
                let spin = if flipped {
                    -l.spin
                } else {
                    l.spin + libm::atan2(m[1], m[0]).to_degrees()
                };
                let mut turn = if redraw && !l.modified && l.source.is_some() && l.line.is_none() {
                    *l = l.transform_vector(m)?;
                    Turn {
                        sum: SAME,
                        rest: [0.; 2],
                        pivot: [0.; 2],
                        with: 1,
                        redraw,
                        pitch: keep_pitch,
                        stamp: 0,
                        start: None,
                    }
                } else {
                    l.carry(m, redraw, keep_pitch, self.profile.max_stitch)?
                };
                l.spin = wrap(spin);
                [l.x, l.y] = to.map(|v| v.round() as i32);
                turn.rest = [to[0] - l.x as f64, to[1] - l.y as f64];
                turn.pivot = [pivot[0] - l.x as f64, pivot[1] - l.y as f64];
                turn.with = ids.len();
                turn.stamp = stamp(l);
                l.turn = Some(turn);
            }
        }
        expand(&route(&next, &self.profile)?, self.trim)?;
        self.layers = next;
        self.sync_colors();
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
        let c = self.pivot_of(ids)?;
        let held = [
            (x + u) as f64 / 2. + (pivot as i32 % 3 - 1) as f64 * (u - x) as f64 / 2.,
            (y + v) as f64 / 2. + (1 - pivot as i32 / 3) as f64 * (v - y) as f64 / 2.,
        ];
        let d = [held[0] - c[0], held[1] - c[1]];
        let moved = apply(matrix(scale, angle), d);
        let shift = [d[0] - moved[0], d[1] - moved[1]];
        let whole = shift.map(|v| v.round() as i32);
        let mut next = self.clone();
        next.reshape(ids, scale, angle, redraw, density)?;
        for &i in ids {
            let l = &mut next.layers[i];
            l.x += whole[0];
            l.y += whole[1];
            let t = l.turn.as_mut().context("旋轉紀錄遺失")?;
            for k in 0..2 {
                let part = shift[k] - whole[k] as f64;
                t.rest[k] += part;
                t.pivot[k] += part;
            }
        }
        expand(&next.planned(&next.layers)?, next.trim)?;
        *self = next;
        Ok(())
    }
}
/// Scale in design axes, then turn to the left.
pub(crate) fn matrix([x, y]: [f64; 2], degrees: f64) -> M {
    let (s, c) = match degrees.rem_euclid(360.) {
        0. => (0., 1.),
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        _ => (
            libm::sin(degrees.to_radians()),
            libm::cos(degrees.to_radians()),
        ),
    };
    [x * c, x * s, -y * s, y * c]
}

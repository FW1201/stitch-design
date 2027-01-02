//! Turns stitches without a source, such as a DST, back into shapes that can be edited.
//! A DST holds needle points only. Outline, kind of stitch, direction and spacing are
//! measured from them, and the result is compared with the old stitches before it is used.
use crate::{dst::*, model::*, production::Spool, repair};
use anyhow::{Context, Result, ensure};
use std::ops::Range;
use zigzag_core::{document::Document, params::Kind as Stitch, svg::shapes_bounds};

/// What was found, and how well the new stitches cover the same places.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub fills: usize,
    pub satins: usize,
    pub runs: usize,
    /// Share of the area sewn by both, from 0 to 1.
    pub same: f64,
    pub stitches: [usize; 2],
}
/// Cells of 0.1 mm.
#[derive(Clone)]
struct Mask {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    on: Vec<bool>,
}
const PAD: i32 = 16;
const BIG: u16 = u16::MAX - 8;
impl Mask {
    fn new([x, y, u, v]: [i32; 4]) -> Result<Self> {
        let (w, h) = ((u - x + 2 * PAD) as usize, (v - y + 2 * PAD) as usize);
        ensure!(w * h <= 24_000_000, "範圍過大，請先按色段拆開再轉換");
        Ok(Self {
            x: x - PAD,
            y: y - PAD,
            w,
            h,
            on: vec![false; w * h],
        })
    }
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let (u, v) = (x - self.x, y - self.y);
        (u >= 0 && v >= 0 && (u as usize) < self.w && (v as usize) < self.h)
            .then(|| v as usize * self.w + u as usize)
    }
    fn has(&self, x: i32, y: i32) -> bool {
        self.at(x, y).is_some_and(|i| self.on[i])
    }
    fn line(&mut self, a: [i32; 2], b: [i32; 2]) {
        for [x, y] in steps(a, b) {
            if let Some(i) = self.at(x, y) {
                self.on[i] = true;
            }
        }
    }
    fn triangle(&mut self, t: [[i32; 2]; 3]) {
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            self.line(t[a], t[b]);
        }
        let side = |a: [i32; 2], b: [i32; 2], x: i32, y: i32| {
            i64::from(b[0] - a[0]) * i64::from(y - a[1])
                - i64::from(b[1] - a[1]) * i64::from(x - a[0])
        };
        let range = |k: usize| {
            let v = t.map(|p| p[k]);
            v.into_iter().min().unwrap()..=v.into_iter().max().unwrap()
        };
        for y in range(1) {
            for x in range(0) {
                let s = [
                    side(t[0], t[1], x, y),
                    side(t[1], t[2], x, y),
                    side(t[2], t[0], x, y),
                ];
                if (s.iter().all(|v| *v >= 0) || s.iter().all(|v| *v <= 0))
                    && let Some(i) = self.at(x, y)
                {
                    self.on[i] = true;
                }
            }
        }
    }
    /// Distance to the nearest cell that is `on`, three units for each cell.
    fn far(&self, on: bool) -> Vec<u16> {
        let (w, h) = (self.w, self.h);
        let mut d: Vec<u16> = self
            .on
            .iter()
            .map(|&v| if v == on { 0 } else { BIG })
            .collect();
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let mut best = d[i];
                if x > 0 {
                    best = best.min(d[i - 1] + 3);
                }
                if y > 0 {
                    best = best.min(d[i - w] + 3);
                    if x > 0 {
                        best = best.min(d[i - w - 1] + 4);
                    }
                    if x + 1 < w {
                        best = best.min(d[i - w + 1] + 4);
                    }
                }
                d[i] = best.min(BIG);
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let i = y * w + x;
                let mut best = d[i];
                if x + 1 < w {
                    best = best.min(d[i + 1] + 3);
                }
                if y + 1 < h {
                    best = best.min(d[i + w] + 3);
                    if x + 1 < w {
                        best = best.min(d[i + w + 1] + 4);
                    }
                    if x > 0 {
                        best = best.min(d[i + w - 1] + 4);
                    }
                }
                d[i] = best.min(BIG);
            }
        }
        d
    }
    fn grown(&self, r: u16) -> Self {
        let on = self.far(true).into_iter().map(|d| d <= 3 * r).collect();
        Self { on, ..*self }
    }
    fn shrunk(&self, r: u16) -> Self {
        let on = self.far(false).into_iter().map(|d| d > 3 * r).collect();
        Self { on, ..*self }
    }
    fn closed(&self, r: u16) -> Self {
        self.grown(r).shrunk(r)
    }
    /// The solid parts, without single lines.
    fn solid(&self, r: u16) -> Self {
        let core = self.shrunk(r).grown(r + 2);
        let mut m = self.clone();
        for (a, b) in m.on.iter_mut().zip(&core.on) {
            *a &= b;
        }
        m.shrunk(1).grown(1)
    }
    fn join(&mut self, other: &Self) {
        for v in 0..other.h {
            for u in 0..other.w {
                if other.on[v * other.w + u]
                    && let Some(i) = self.at(other.x + u as i32, other.y + v as i32)
                {
                    self.on[i] = true;
                }
            }
        }
    }
    fn count(&self) -> usize {
        self.on.iter().filter(|v| **v).count()
    }
    /// The edges of all parts and holes, as corners of cells.
    fn rings(&self) -> Vec<Vec<[i32; 2]>> {
        let (w, h) = (self.w as i32, self.h as i32);
        let on =
            |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && self.on[(y * w + x) as usize];
        // For each corner the directions in which an edge with the inside on its left leaves.
        let mut out = vec![0u8; ((w + 1) * (h + 1)) as usize];
        let id = |x: i32, y: i32| (y * (w + 1) + x) as usize;
        for y in 0..h {
            for x in 0..w {
                if !on(x, y) {
                    continue;
                }
                if !on(x, y - 1) {
                    out[id(x, y)] |= 1;
                }
                if !on(x + 1, y) {
                    out[id(x + 1, y)] |= 2;
                }
                if !on(x, y + 1) {
                    out[id(x + 1, y + 1)] |= 4;
                }
                if !on(x - 1, y) {
                    out[id(x, y + 1)] |= 8;
                }
            }
        }
        const WAY: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
        let mut rings = vec![];
        for y in 0..=h {
            for x in 0..=w {
                while out[id(x, y)] != 0 {
                    let (mut px, mut py) = (x, y);
                    let mut dir = out[id(x, y)].trailing_zeros() as usize;
                    let mut ring = vec![];
                    loop {
                        ring.push([px + self.x, py + self.y]);
                        out[id(px, py)] &= !(1 << dir);
                        px += WAY[dir][0];
                        py += WAY[dir][1];
                        let left = out[id(px, py)];
                        // Keeps parts that only touch at a corner apart.
                        let Some(next) = [1, 0, 3]
                            .map(|t| (dir + t) % 4)
                            .into_iter()
                            .find(|t| left & (1 << t) != 0)
                        else {
                            break;
                        };
                        dir = next;
                    }
                    rings.push(ring);
                }
            }
        }
        rings
    }
}
fn steps(a: [i32; 2], b: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    let n = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).max(1);
    let at = move |k: usize, i: i32| {
        a[k] + (f64::from(b[k] - a[k]) * f64::from(i) / f64::from(n)).round() as i32
    };
    (0..=n).map(move |i| [at(0, i), at(1, i)])
}
fn bounds(v: &[[i32; 2]]) -> [i32; 4] {
    v.iter().fold(
        [i32::MAX, i32::MAX, i32::MIN, i32::MIN],
        |[x, y, u, w], p| [x.min(p[0]), y.min(p[1]), u.max(p[0]), w.max(p[1])],
    )
}
fn length(v: &[[i32; 2]]) -> f64 {
    v.windows(2)
        .map(|q| f64::from(q[1][0] - q[0][0]).hypot(f64::from(q[1][1] - q[0][1])))
        .sum()
}
/// Keeps the corners that are more than `tol` away from a straight line.
fn thin(v: &[[i32; 2]], tol: f64) -> Vec<[i32; 2]> {
    if v.len() < 3 {
        return v.to_vec();
    }
    let mut keep = vec![false; v.len()];
    (keep[0], keep[v.len() - 1]) = (true, true);
    let mut todo = vec![(0, v.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let p = v[a].map(f64::from);
        let d = [f64::from(v[b][0]) - p[0], f64::from(v[b][1]) - p[1]];
        let len = d[0].hypot(d[1]);
        let off = |q: [i32; 2]| {
            let e = [f64::from(q[0]) - p[0], f64::from(q[1]) - p[1]];
            if len < 1e-9 {
                e[0].hypot(e[1])
            } else {
                (d[0] * e[1] - d[1] * e[0]).abs() / len
            }
        };
        let best = (a + 1..b).max_by(|&i, &j| off(v[i]).total_cmp(&off(v[j])));
        if let Some(i) = best.filter(|&i| off(v[i]) > tol) {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    v.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}
fn round(ring: &[[i32; 2]], tol: f64) -> Vec<[i32; 2]> {
    let far = (0..ring.len())
        .max_by_key(|&i| {
            let d = [ring[i][0] - ring[0][0], ring[i][1] - ring[0][1]];
            i64::from(d[0]).pow(2) + i64::from(d[1]).pow(2)
        })
        .unwrap_or(0);
    let mut a = thin(&ring[..=far], tol);
    let mut back = ring[far..].to_vec();
    back.push(ring[0]);
    let b = thin(&back, tol);
    a.pop();
    a.extend_from_slice(&b[..b.len() - 1]);
    a
}
/// The area inside a ring, negative for a hole.
fn turn_of(ring: &[[i32; 2]]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            f64::from(a[0]) * f64::from(b[1]) - f64::from(b[0]) * f64::from(a[1])
        })
        .sum::<f64>()
        / 2.
}
/// The difference between two directions, from 0 to 90 degrees.
fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(180.);
    d.min(180. - d)
}
fn lean(a: [i32; 2], b: [i32; 2]) -> f64 {
    f64::from(b[1] - a[1])
        .atan2(f64::from(b[0] - a[0]))
        .to_degrees()
        .rem_euclid(180.)
}
/// The direction most of the thread runs in.
fn main_lean(v: &[[i32; 2]]) -> f64 {
    let mut bins = [0.; 180];
    for q in v.windows(2) {
        let len = length(q);
        // Short steps point anywhere, as needle points are whole tenths of a millimetre.
        if len >= 8. {
            bins[lean(q[0], q[1]) as usize % 180] += len;
        }
    }
    let near = |i: usize| (0..9).map(|k| bins[(i + 176 + k) % 180]).sum::<f64>();
    let top = (0..180)
        .max_by(|&a, &b| near(a).total_cmp(&near(b)))
        .unwrap_or(0);
    let (mut sum, mut all) = (0., 0.);
    for q in v.windows(2) {
        let len = length(q);
        let d = (lean(q[0], q[1]) - top as f64 + 90.).rem_euclid(180.) - 90.;
        if len >= 8. && d.abs() <= 6. {
            sum += d * len;
            all += len;
        }
    }
    (top as f64 + if all > 0. { sum / all } else { 0. }).rem_euclid(180.)
}
/// Thread in the rows, without the steps from one row to the next.
fn along(v: &[[i32; 2]], angle: f64) -> f64 {
    v.windows(2)
        .filter(|q| apart(lean(q[0], q[1]), angle) < 40.)
        .map(length)
        .sum()
}
enum Kindred {
    Fill,
    Satin,
    Run(Vec<[i32; 2]>),
}
struct Part {
    first: usize,
    kind: Kindred,
    area: Mask,
    angle: f64,
    /// Length of the thread on the area, in units.
    thread: f64,
    /// Thread found below it, which holds the cloth.
    under: f64,
    pitch: f64,
    sparse: bool,
}
/// Splits a run where the direction of its rows changes for good.
fn turns(v: &[[i32; 2]]) -> Vec<Range<usize>> {
    let mut out = vec![];
    let (mut from, mut odd, mut since) = (0, 0., 0);
    let mut way: Option<f64> = None;
    for i in 1..v.len() {
        let len = length(&v[i - 1..=i]);
        if len < 12. {
            continue;
        }
        let a = lean(v[i - 1], v[i]);
        let Some(w) = way else {
            way = Some(a);
            continue;
        };
        if apart(a, w) < 20. {
            odd = 0.;
            continue;
        }
        if odd == 0. {
            since = i - 1;
        }
        odd += len;
        if odd > 260. {
            out.push(from..since + 1);
            (from, odd, way) = (since, 0., None);
        }
    }
    out.push(from..v.len());
    out
}
/// Finds areas and lines in one colour.
fn parts(points: &[Point], base: usize, found: &mut Vec<Part>) -> Result<()> {
    let xy = |p: &Point| [p.x, p.y];
    let mut lines: Vec<(Range<usize>, Vec<[i32; 2]>)> = vec![];
    let start = found.len();
    let mut satins = vec![];
    for r in repair::candidates(points) {
        let run = &points[r.clone()];
        let v: Vec<_> = run.iter().map(xy).collect();
        let Ok(pitch) = repair::rails(run) else {
            continue;
        };
        if pitch > 0.9 {
            continue;
        }
        let mut area = Mask::new(bounds(&v))?;
        for q in v.windows(3) {
            area.triangle([q[0], q[1], q[2]]);
        }
        let angle = main_lean(&v);
        satins.push((r, area.closed(2), angle, along(&v, angle), pitch));
    }
    // What is left between the columns, one piece for each direction.
    let mut rest: Vec<Range<usize>> = vec![];
    let mut at = 0;
    let mut stop = |a: usize, b: usize| {
        let mut i = a;
        while i < b {
            if points[i].op != Kind::Sew {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < b && points[j].op == Kind::Sew {
                j += 1;
            }
            let v: Vec<_> = points[i..j].iter().map(xy).collect();
            rest.extend(turns(&v).into_iter().map(|r| i + r.start..i + r.end));
            i = j;
        }
    };
    for (r, ..) in &satins {
        stop(at, r.start + 1);
        at = r.end - 1;
    }
    stop(at, points.len());
    for r in rest {
        let v: Vec<_> = points[r.clone()].iter().map(xy).collect();
        if v.len() < 2 {
            continue;
        }
        let mut plain = Mask::new(bounds(&v))?;
        for q in v.windows(2) {
            plain.line(q[0], q[1]);
        }
        let all = plain.count();
        let mut hit = None;
        for (gap, sparse) in [(3, false), (5, true), (7, true)] {
            let area = plain.closed(gap).solid(if sparse { 5 } else { 3 });
            let near = area.grown(1);
            let inside = plain.on.iter().zip(&near.on).filter(|(a, b)| **a && **b);
            if inside.count() * 10 >= all * 6 {
                hit = Some((area, near, sparse));
                break;
            }
        }
        let Some((area, near, sparse)) = hit else {
            // A line with corners stays one line.
            match lines.last_mut() {
                Some((last, line)) if last.end == r.start + 1 => {
                    last.end = r.end;
                    line.extend_from_slice(&v[1..]);
                }
                _ => lines.push((r, v)),
            }
            continue;
        };
        // Ways to and from the area.
        let mut open: Vec<[i32; 2]> = vec![];
        for q in v.windows(2) {
            let out = steps(q[0], q[1]).filter(|p| !near.has(p[0], p[1])).count();
            if out as f64 > length(q) * 0.5 {
                if open.is_empty() {
                    open.push(q[0]);
                }
                open.push(q[1]);
            } else if open.len() > 1 {
                lines.push((r.start..r.start, std::mem::take(&mut open)));
            }
        }
        if open.len() > 1 {
            lines.push((r.end..r.end, open));
        }
        let angle = main_lean(&v);
        let thread = along(&v, angle);
        found.push(Part {
            first: base + r.start,
            kind: Kindred::Fill,
            pitch: area.count() as f64 / thread.max(1.) / 10.,
            area,
            angle,
            thread,
            under: 0.,
            sparse,
        });
    }
    // The narrow end of a fill has rows of one stitch and looks like a column.
    for (r, area, angle, thread, pitch) in satins {
        let fits = found[start..].iter().any(|p| {
            matches!(p.kind, Kindred::Fill)
                && apart(p.angle, angle) < 12.
                && p.thread > thread
                && touch(&p.area, &area)
        });
        found.push(Part {
            first: base + r.start,
            kind: if fits { Kindred::Fill } else { Kindred::Satin },
            area,
            angle,
            thread,
            under: 0.,
            pitch,
            sparse: false,
        });
    }
    // Rows of one direction that touch belong to one fill.
    let mut i = start;
    while i < found.len() {
        let mate = (i + 1..found.len()).find(|&j| {
            let (a, b) = (&found[i], &found[j]);
            matches!((&a.kind, &b.kind), (Kindred::Fill, Kindred::Fill))
                && a.sparse == b.sparse
                && apart(a.angle, b.angle) < 10.
                && touch(&a.area, &b.area)
        });
        let Some(j) = mate else {
            i += 1;
            continue;
        };
        let b = found.remove(j);
        let a = &mut found[i];
        let box_of = |m: &Mask| {
            [
                m.x + PAD,
                m.y + PAD,
                m.x + m.w as i32 - PAD,
                m.y + m.h as i32 - PAD,
            ]
        };
        let (p, q) = (box_of(&a.area), box_of(&b.area));
        let mut all = Mask::new([
            p[0].min(q[0]),
            p[1].min(q[1]),
            p[2].max(q[2]),
            p[3].max(q[3]),
        ])?;
        all.join(&a.area);
        all.join(&b.area);
        a.area = all.closed(4);
        if b.thread > a.thread {
            a.angle = b.angle;
        }
        a.thread += b.thread;
        a.under += b.under;
        a.first = a.first.min(b.first);
        a.pitch = a.area.count() as f64 / a.thread / 10.;
        // The larger area may reach others now.
        i = start;
    }
    // Rows far apart below another area hold the cloth. The new stitches bring their own.
    let mut i = start;
    while i < found.len() {
        let over = (start..found.len()).find(|&j| {
            let (a, b) = (&found[i], &found[j]);
            a.sparse && !b.sparse && shared(&a.area, &b.area) * 10 >= a.area.count() * 7
        });
        if let Some(j) = over {
            found[j].under += found[i].thread;
            found.remove(i);
        } else {
            i += 1;
        }
    }
    let areas: Vec<_> = found[start..].iter().map(|p| p.area.grown(3)).collect();
    for (at, v) in lines {
        // Lock stitches, underlay and ways below an area are not lines of their own.
        let mut open: Vec<[i32; 2]> = vec![];
        let mut first = at.start;
        for (k, q) in v.windows(2).enumerate() {
            let all = steps(q[0], q[1]).count();
            let below = areas.iter().enumerate().find(|(_, m)| {
                steps(q[0], q[1]).filter(|p| m.has(p[0], p[1])).count() * 10 >= all * 7
            });
            if let Some((n, _)) = below {
                found[start + n].under += length(q);
                line(base + first, std::mem::take(&mut open), found)?;
                continue;
            }
            if open.is_empty() {
                open.push(q[0]);
                first = at.start + k;
            }
            open.push(q[1]);
        }
        line(base + first, open, found)?;
    }
    Ok(())
}
fn line(first: usize, v: Vec<[i32; 2]>, found: &mut Vec<Part>) -> Result<()> {
    let long = length(&v);
    if long < 12. {
        return Ok(());
    }
    let longest = v.windows(2).map(length).fold(0., f64::max);
    found.push(Part {
        first,
        kind: Kindred::Run(thin(&v, 1.)),
        area: Mask::new([0; 4])?,
        angle: 0.,
        thread: long,
        under: 0.,
        pitch: (longest / 10.).clamp(1., 7.),
        sparse: false,
    });
    Ok(())
}
fn shared(a: &Mask, b: &Mask) -> usize {
    (0..a.h)
        .flat_map(|v| (0..a.w).map(move |u| (u, v)))
        .filter(|&(u, v)| a.on[v * a.w + u] && b.has(a.x + u as i32, a.y + v as i32))
        .count()
}
fn touch(a: &Mask, b: &Mask) -> bool {
    a.x < b.x + b.w as i32
        && b.x < a.x + a.w as i32
        && a.y < b.y + b.h as i32
        && b.y < a.y + a.h as i32
        && shared(&a.grown(6), b) > 0
}
/// The cloth covered by thread of 0.4 mm.
fn cover(v: &[Point], frame: [i32; 4]) -> Result<Mask> {
    let mut m = Mask::new(frame)?;
    for q in v.windows(2).filter(|q| q[1].op == Kind::Sew) {
        m.line([q[0].x, q[0].y], [q[1].x, q[1].y]);
    }
    Ok(m.grown(3))
}
fn sewn(l: &Layer) -> Vec<[i32; 2]> {
    let v = l.points.iter().filter(|p| p.op == Kind::Sew);
    v.map(|p| [p.x, p.y]).collect()
}
/// One shape of its own, with the holes in it.
struct Piece {
    first: usize,
    part: usize,
    ink: usize,
    rings: Vec<Vec<[i32; 2]>>,
}
/// Outlines that lie apart become pieces of their own.
fn pieces(p: &Part, points: &[Point]) -> Vec<(usize, Vec<Vec<[i32; 2]>>)> {
    let (mut outer, mut holes) = (vec![], vec![]);
    for r in p
        .area
        .rings()
        .into_iter()
        .filter(|r| turn_of(r).abs() >= 30.)
    {
        if turn_of(&r) > 0. {
            outer.push((bounds(&r), vec![r]));
        } else {
            holes.push(r);
        }
    }
    let within = |b: &[i32; 4], x: i32, y: i32| b[0] <= x && b[1] <= y && x <= b[2] && y <= b[3];
    let room = |b: &[i32; 4]| i64::from(b[2] - b[0]) * i64::from(b[3] - b[1]);
    for h in holes {
        let [x, y, u, v] = bounds(&h);
        let home = outer
            .iter_mut()
            .filter(|(b, _)| within(b, x, y) && within(b, u, v))
            .min_by_key(|(b, _)| room(b));
        if let Some((_, rings)) = home {
            rings.push(h);
        }
    }
    let first = |b: &[i32; 4]| {
        points[p.first..]
            .iter()
            .position(|q| q.op == Kind::Sew && within(b, q.x, q.y))
            .map_or(p.first, |n| p.first + n)
    };
    outer.into_iter().map(|(b, r)| (first(&b), r)).collect()
}
impl Layer {
    /// Shapes in place of bare stitches, in sewing order. The object itself stays as it is.
    pub fn recast(&self) -> Result<(Vec<Self>, Found)> {
        ensure!(!self.locked, "請先解鎖物件");
        ensure!(self.source.is_none(), "這個物件已經可以編輯");
        ensure!(self.points.len() <= 300_000, "針數過多，請先按色段拆開");
        let old = sewn(self);
        ensure!(old.len() >= 2, "沒有落針可以轉換");
        let mut found = vec![];
        let mut list = vec![];
        let mut lines = vec![];
        let mut at = 0;
        for (ink, part) in self.points.split(|p| p.op == Kind::Color).enumerate() {
            let from = found.len();
            parts(part, at, &mut found)?;
            at += part.len() + 1;
            for (n, p) in found.iter().enumerate().skip(from) {
                if let Kindred::Run(v) = &p.kind {
                    lines.push(list.len());
                    list.push(Piece {
                        first: p.first,
                        part: n,
                        ink,
                        rings: vec![v.clone()],
                    });
                    continue;
                }
                let shapes = pieces(p, &self.points);
                list.extend(shapes.into_iter().map(|(first, rings)| Piece {
                    first,
                    part: n,
                    ink,
                    rings,
                }));
            }
        }
        // A way that a later colour covers was never meant to be seen.
        for &k in lines.iter().rev() {
            let piece: &Piece = &list[k];
            let later: Vec<_> = list
                .iter()
                .filter(|q| q.ink > piece.ink && !matches!(found[q.part].kind, Kindred::Run(_)))
                .map(|q| &found[q.part].area)
                .collect();
            let way = piece.rings[0].windows(2).flat_map(|q| steps(q[0], q[1]));
            let (mut all, mut hid) = (0, 0);
            for p in way {
                all += 1;
                hid += usize::from(later.iter().any(|m| m.has(p[0], p[1])));
            }
            if hid * 10 >= all * 7 {
                list.remove(k);
            }
        }
        ensure!(!list.is_empty(), "沒有找到可以轉換的填繡、包針或線條");
        ensure!(
            list.len() <= MOST,
            "這份針跡太零碎，會變成 {} 個圖形。請先按色段拆開，再逐件轉換",
            list.len()
        );
        list.sort_by_key(|p| (p.ink, p.first));
        let mut report = Found {
            stitches: [old.len(), 0],
            ..Default::default()
        };
        let mut out: Vec<Self> = vec![];
        let mut last = 0;
        for piece in &list {
            let p = &found[piece.part];
            let (kind, n) = match p.kind {
                Kindred::Fill => ("填繡", &mut report.fills),
                Kindred::Satin => ("包針", &mut report.satins),
                Kindred::Run(_) => ("走線", &mut report.runs),
            };
            let ink = self.inks.get(piece.ink).cloned();
            let Some(mut l) = shape(
                p,
                &piece.rings,
                &ink.unwrap_or_else(|| Spool::new(piece.ink)),
            )?
            else {
                continue;
            };
            *n += 1;
            l.name = format!("{kind} {n}");
            (l.x, l.y) = (l.x + self.x, l.y + self.y);
            (l.hidden, l.group) = (self.hidden, self.group);
            if out.is_empty() {
                (l.color, l.link) = (self.color, self.link.clone());
            } else {
                l.color = last != piece.ink;
            }
            last = piece.ink;
            out.push(l);
        }
        ensure!(!out.is_empty(), "圖形太小，無法轉換");
        let [mut x, mut y, mut u, mut v] = bounds(&old);
        let mut now = vec![];
        for l in &out {
            let (dx, dy) = (l.x - self.x, l.y - self.y);
            now.push(Point::new(0, 0, Kind::Trim));
            now.extend(
                l.points
                    .iter()
                    .map(|p| Point::new(p.x + dx, p.y + dy, p.op)),
            );
        }
        for p in now.iter().filter(|p| p.op == Kind::Sew) {
            (x, y, u, v) = (x.min(p.x), y.min(p.y), u.max(p.x), v.max(p.y));
            report.stitches[1] += 1;
        }
        let (one, two) = (
            cover(&self.points, [x, y, u, v])?,
            cover(&now, [x, y, u, v])?,
        );
        let both = shared(&one, &two);
        report.same = both as f64 / (one.count() + two.count() - both).max(1) as f64;
        Ok((out, report))
    }
}
/// The most shapes that are still easy to handle.
const MOST: usize = 400;
/// One object with the stitches that were found. None if it is too small to sew.
fn shape(p: &Part, rings: &[Vec<[i32; 2]>], ink: &Spool) -> Result<Option<Layer>> {
    let line = matches!(p.kind, Kindred::Run(_));
    // The edges of cells lie half a cell before the needle points.
    let half = if line { 0. } else { 0.5 };
    let rings: Vec<Vec<[f64; 2]>> = rings
        .iter()
        .map(|r| if line { r.clone() } else { round(r, 2.) })
        .filter(|r| r.len() >= if line { 2 } else { 3 })
        .map(|r| r.iter().map(|q| q.map(|n| f64::from(n) - half)).collect())
        .collect();
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in rings.iter().flatten() {
        for k in 0..2 {
            (low[k], high[k]) = (low[k].min(q[k]), high[k].max(q[k]));
        }
    }
    if rings.is_empty() {
        return Ok(None);
    }
    let d: String = rings
        .iter()
        .map(|r| {
            let v: Vec<_> = r
                .iter()
                .map(|q| format!("{} {}", q[0] - low[0], high[1] - q[1]))
                .collect();
            format!("M{}{}", v.join("L"), if line { "" } else { "Z" })
        })
        .collect();
    let [r, g, b] = ink.rgb;
    let paint = if line {
        format!("fill='none' stroke='#{r:02x}{g:02x}{b:02x}' stroke-width='3'")
    } else {
        format!("fill-rule='evenodd' fill='#{r:02x}{g:02x}{b:02x}'")
    };
    let [w, h] = [0, 1].map(|k| high[k] - low[k] + 2.);
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{}mm' height='{}mm' viewBox='0 0 {w} {h}'><path {paint} d='{d}'/></svg>",
        w / 10.,
        h / 10.
    );
    let mut d = Document::from_svg(&svg, "ART", None).context("無法建立圖形")?;
    ensure!(d.shapes.len() == 1, "無法建立圖形，已保留原針跡");
    if !line {
        // Curves with few nodes are easier to edit than many short lines.
        let mut smooth = Document::from_svg(&svg, "ART", None)?;
        if smooth.simplify_paths(&[0], 2.5).is_ok() {
            d = smooth;
        }
    }
    let s = &mut d.shapes[0].params;
    s.thread = Some(ink.rgb);
    s.pull = Some(0.);
    if line {
        s.kind = Some(Stitch::Run);
        s.len = Some(p.pitch);
        s.underlay = Some(false);
    } else {
        let fill = matches!(p.kind, Kindred::Fill);
        s.kind = Some(if fill { Stitch::Fill } else { Stitch::Satin });
        // Clockwise on the drawing, whose rows run downwards.
        s.angle = Some((180. - p.angle).rem_euclid(180.));
        s.spacing = Some(p.pitch.clamp(0.25, 2.));
        s.underlay = Some(p.under > p.thread * 0.04);
    }
    let Ok(mut new) = Layer::svg("圖形", d.to_svg()?) else {
        return Ok(None);
    };
    new.inks = vec![ink.clone()];
    // The drawing says where the shape belongs, not the stitches.
    let b = shapes_bounds(&new.doc()?.shapes);
    let put = |old: f64, now: f64| libm::round(old - now) as i32;
    new.x = put((low[0] + high[0]) / 2., (b.min.x + b.max.x) / 2.);
    new.y = put((low[1] + high[1]) / 2., -(b.min.y + b.max.y) / 2.);
    Ok(Some(new))
}
impl Project {
    /// The same work with one object turned into shapes, each of them an object.
    pub fn recast(&self, id: usize) -> Result<(Self, Found)> {
        let (items, report) = self.layers.get(id).context("來源已移除")?.recast()?;
        let mut next = self.clone();
        next.layers.splice(id..=id, items);
        next.sync_colors();
        Ok((next, report))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The bare stitches of a drawing, as a DST would bring them.
    fn bare(svg: &str, set: impl Fn(&mut Document)) -> (Layer, Layer) {
        let mut d = Document::from_svg(svg, "ART", None).unwrap();
        set(&mut d);
        let full = Layer::svg("圖", d.to_svg().unwrap()).unwrap();
        let data = encode(&full.points, "ART", 4).unwrap();
        let mut l = Layer::new("舊檔", read(&data).unwrap().points);
        l.inks = full.inks.clone();
        l.x = 130;
        l.original = Some(data);
        (l, full)
    }
    fn svg(body: &str) -> String {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='60mm' height='40mm' viewBox='0 0 60 40'>{body}</svg>"
        )
    }
    fn report(name: &str, l: &Layer) -> (Vec<Layer>, Found) {
        l.recast().unwrap_or_else(|e| panic!("{name}: {e:#}"))
    }
    #[test]
    fn shapes_come_back_from_bare_stitches() {
        let leaf = "<path fill='#208040' d='M30 2Q58 20 30 38Q2 20 30 2Z'/>";
        for angle in [0., 30., 90., 135.] {
            let (l, _) = bare(&svg(leaf), |d| {
                d.shapes[0].params.kind = Some(Stitch::Fill);
                d.shapes[0].params.angle = Some(angle);
            });
            let (new, f) = report(&format!("leaf {angle}"), &l);
            assert_eq!((f.fills, f.satins, f.runs), (1, 0, 0), "{f:?}");
            assert!(f.same > 0.9, "{f:?}");
            let d = new[0].doc().unwrap();
            let got = d.shapes[0].params.fill_angle();
            assert!(apart(got, angle) < 4., "{angle} {got}");
            let share = f.stitches[1] as f64 / f.stitches[0] as f64;
            assert!((0.75..1.3).contains(&share), "{f:?}");
        }
        let (l, _) = bare(
            &svg("<path fill='#c03030' d='M4 4H56V36H4ZM20 14V26H40V14Z' fill-rule='evenodd'/>"),
            |d| d.shapes[0].params.kind = Some(Stitch::Fill),
        );
        let (_, f) = report("frame", &l);
        assert!(f.same > 0.9 && f.fills == 1, "{f:?}");
        let (l, _) = bare(
            &svg(
                "<path fill='#c03030' d='M5 5H8V35H5Z'/><path fill='#3060c0' d='M20 5C30 5 50 15 50 34L46 34C46 18 30 9 20 9Z'/>",
            ),
            |d| {
                for s in &mut d.shapes {
                    s.params.kind = Some(Stitch::Satin);
                }
            },
        );
        let (new, f) = report("columns", &l);
        assert!(f.same > 0.85 && f.satins >= 2 && f.fills == 0, "{f:?}");
        assert_eq!(new.len(), f.satins);
        assert!(new.iter().skip(1).any(|l| l.color), "the second colour");
        let (l, _) = bare(
            &svg(
                "<path fill='none' stroke='#202020' stroke-width='.3' d='M4 30L20 6L36 30L54 8'/>",
            ),
            |d| {
                d.shapes[0].params.kind = Some(Stitch::Run);
            },
        );
        let (_, f) = report("line", &l);
        assert!(
            f.same > 0.8 && f.runs == 1 && f.fills + f.satins == 0,
            "{f:?}"
        );
    }
    #[test]
    fn colours_places_and_holes_survive() {
        let (l, full) = bare(
            &svg(
                "<path fill='#208040' d='M30 2Q58 20 30 38Q2 20 30 2Z'/><circle cx='30' cy='20' r='7' fill='#e0b020'/><path fill='#c03030' d='M46 2H58V6H46ZM46 32H58V36H46Z'/>",
            ),
            |_| (),
        );
        let (new, f) = l.recast().unwrap();
        // The leaf, the circle on it and two bars that lie apart.
        assert_eq!((new.len(), f.fills, f.runs), (4, 4, 0), "{f:?}");
        assert!(f.same > 0.93, "{f:?}");
        assert_eq!(new.iter().skip(1).filter(|l| l.color).count(), 2);
        assert_eq!(new[3].inks[0].rgb, full.inks[2].rgb);
        let mut p = Project {
            layers: vec![l.clone()],
            ..Default::default()
        };
        p.sync_colors();
        let (next, _) = p.recast(0).unwrap();
        let (a, b) = (
            p.sewn_box(&[0]).unwrap(),
            next.sewn_box(&[0, 1, 2, 3]).unwrap(),
        );
        for k in 0..4 {
            assert!((a[k] - b[k]).abs() <= 4, "{a:?} {b:?}");
        }
        assert_eq!(next.schedule(&next.layers).len(), 3);
        // A shape can be resized and sewn again like any other.
        let mut big = next.clone();
        big.reshape(&[1], [1.5, 1.5], 0., true, true).unwrap();
        assert!(next.recast(0).is_err(), "shapes are not turned again");
        let mut shut = l;
        shut.locked = true;
        assert!(shut.recast().is_err());
        assert!(Layer::new("空", vec![]).recast().is_err());
    }
}

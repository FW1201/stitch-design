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
        let axis = dir.map(|v| v / d);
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

impl Project {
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
impl Applique {
    pub fn make(&self, p: &Project, id: usize) -> Result<(Project, Vec<u8>)> {
        let l = p.layers.get(id).context("請選取物件")?;
        ensure!(!l.locked && !l.modified, "請選未鎖定且保有原走線的物件");
        ensure!(
            (1.0..=8.).contains(&self.width)
                && (0.3..=1.5).contains(&self.step)
                && (0.1..=self.width / 2.).contains(&self.inset)
                && (0.0..=self.width / 2.).contains(&self.allowance),
            "內縮及裁片外放不可超過包邊半寬"
        );
        let base = ring(l.line.as_ref().context("請選取閉合走線")?)?;
        let tack = offset(&base, -self.inset)?;
        let cut = offset(&base, self.allowance)?;
        let _inner = offset(&base, -self.width / 2.)?;
        let mut output = Vec::new();
        for (i, knots) in [base.clone(), tack, base].into_iter().enumerate() {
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
            if i != 0 {
                s.color = true;
                s.link = Link::Trim;
            }
            output.push(s);
        }
        let mut next = p.clone();
        next.layers.splice(id..=id, output);
        next.sync_colors();
        let paths = expand(&next.planned(&next.layers)?, next.trim)?;
        next.profile.check_path(&paths, next.hoop)?;
        let x = cut.iter().map(|v| v[0]).min().unwrap();
        let y = cut.iter().map(|v| v[1]).max().unwrap();
        let w = cut.iter().map(|v| v[0] - x).max().unwrap();
        let h = cut.iter().map(|v| y - v[1]).max().unwrap();
        let points = cut
            .iter()
            .map(|v| format!("{},{}", v[0] - x, y - v[1]))
            .collect::<Vec<_>>()
            .join(" ");
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {w} {h}"><polygon points="{points}" fill="none" stroke="black" stroke-width="1"/></svg>"#,
            w as f64 / 10.,
            h as f64 / 10.
        );
        Ok((next, svg.into_bytes()))
    }
}

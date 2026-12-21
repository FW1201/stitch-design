//! Machine coordinates in tenths of a millimetre. Contact with an exclusion edge counts.
use crate::{dst::*, production::Profile};
use anyhow::{Context, Result, ensure};
pub type Vertex = [i32; 2];
fn cross(a: Vertex, b: Vertex, c: Vertex) -> i64 {
    (b[0] as i64 - a[0] as i64) * (c[1] as i64 - a[1] as i64)
        - (b[1] as i64 - a[1] as i64) * (c[0] as i64 - a[0] as i64)
}
fn meet(a: Vertex, b: Vertex, c: Vertex, d: Vertex) -> bool {
    (0..2).all(|k| a[k].min(b[k]) <= c[k].max(d[k]) && c[k].min(d[k]) <= a[k].max(b[k]))
        && cross(a, b, c).signum() * cross(a, b, d).signum() <= 0
        && cross(c, d, a).signum() * cross(c, d, b).signum() <= 0
}
fn edges(v: &[Vertex]) -> impl Iterator<Item = (Vertex, Vertex)> + '_ {
    v.iter().copied().zip(v.iter().copied().cycle().skip(1))
}
pub fn valid(zones: &[Vec<Vertex>]) -> Result<()> {
    ensure!(zones.len() <= 16, "最多 16 個禁區");
    for v in zones {
        ensure!(
            (3..=64).contains(&v.len()) && v.iter().flatten().all(|n| n.unsigned_abs() <= 10000),
            "禁區須有 3–64 個頂點，座標限 ±1000 mm"
        );
        let mut area = 0;
        for (i, (a, b)) in edges(v).enumerate() {
            area += cross([0, 0], a, b);
            let q = v[(i + 2) % v.len()];
            ensure!(
                a != b && (cross(a, b, q) != 0 || (!meet(a, b, q, q) && !meet(b, q, a, a))),
                "禁區有重複點或折返"
            );
            for (j, (c, d)) in edges(v).enumerate().skip(i + 2) {
                ensure!(
                    (i == 0 && j == v.len() - 1) || !meet(a, b, c, d),
                    "禁區邊線不可自交"
                );
            }
        }
        ensure!(area != 0, "禁區面積為零");
    }
    Ok(())
}
pub fn parse_polygon(text: &str) -> Result<Vec<Vertex>> {
    let mut v = vec![];
    for pair in text
        .split([';', '；', '\n'])
        .filter(|s| !s.trim().is_empty())
    {
        let parts: Vec<_> = pair
            .trim()
            .split([',', '，', ' ', '\t'])
            .filter(|s| !s.is_empty())
            .collect();
        ensure!(parts.len() == 2, "每行請填 X,Y，單位 mm");
        let mut a = [0; 2];
        for i in 0..2 {
            let n = parts[i].parse::<f64>().context("請輸入數字")?;
            ensure!(
                n.abs() <= 1000. && (n * 10. - (n * 10.).round()).abs() < 1e-6,
                "請輸入 0.1 mm 的倍數"
            );
            a[i] = (n * 10.).round() as i32;
        }
        v.push(a);
    }
    if v.len() > 3 && v.first() == v.last() {
        v.pop();
    }
    valid(std::slice::from_ref(&v))?;
    Ok(v)
}
impl Profile {
    pub fn check_path(&self, points: &[Point], hoop: [f32; 2]) -> Result<()> {
        self.validate()?;
        let [a, b] = hoop.map(|w| (w - 2. * self.inset) as f64 * 5.);
        ensure!(
            a > 0. && b > 0. && a.is_finite() && b.is_finite(),
            "繡框或安全內縮無效"
        );
        let bounds: Vec<_> = self
            .zones
            .iter()
            .map(|v| {
                v.iter().fold(
                    [i32::MAX, i32::MIN, i32::MAX, i32::MIN],
                    |[l, r, b, t], &[x, y]| [l.min(x), r.max(x), b.min(y), t.max(y)],
                )
            })
            .collect();
        let mut last = [0, 0];
        for (i, [x, y]) in std::iter::once([0, 0])
            .chain(points.iter().map(|p| [p.x, p.y]))
            .chain(std::iter::once([0, 0]))
            .enumerate()
        {
            let u = (x as f64 - self.frame_center[0] as f64) / a;
            let v = (y as f64 - self.frame_center[1] as f64) / b;
            ensure!(
                if self.oval {
                    u * u + v * v <= 1.0000001
                } else {
                    u.abs().max(v.abs()) <= 1.0000001
                },
                "第 {i} 筆超出可繡區（{:.1}, {:.1} mm）",
                x as f64 / 10.,
                y as f64 / 10.
            );
            for (j, (&[l, r, bot, t], poly)) in bounds.iter().zip(&self.zones).enumerate() {
                if x.max(last[0]) < l
                    || x.min(last[0]) > r
                    || y.max(last[1]) < bot
                    || y.min(last[1]) > t
                {
                    continue;
                }
                // Once the origin is outside, entry requires a boundary crossing.
                let mut inner = false;
                for (p, q) in edges(poly) {
                    ensure!(
                        !meet(last, [x, y], p, q),
                        "第 {i} 筆碰觸禁區 {}（0 為原點）",
                        j + 1
                    );
                    if i == 0
                        && (p[1] > 0) != (q[1] > 0)
                        && (cross(p, q, [0, 0]) > 0) == (q[1] > p[1])
                    {
                        inner = !inner;
                    }
                }
                ensure!(!inner, "原點位於禁區 {} 內", j + 1);
            }
            last = [x, y];
        }
        Ok(())
    }
    pub fn inside(&self, points: &[Point], hoop: [f32; 2]) -> bool {
        self.check_path(points, hoop).is_ok()
    }
}
impl Profile {
    // Conservative bound for an ellipse, exact point-to-edge distances for clamps.
    pub fn disc_clearance(&self, hoop: [f32; 2], x: f64, y: f64, r: f64) -> Result<()> {
        ensure!(
            x.is_finite() && y.is_finite() && r > 0. && r.is_finite(),
            "圓片座標或半徑無效"
        );
        let [a, b] = hoop.map(|v| v as f64 * 0.5 - self.inset as f64);
        let u = (x - self.frame_center[0] as f64 / 10.).abs();
        let v = (y - self.frame_center[1] as f64 / 10.).abs();
        ensure!(
            a > r
                && b > r
                && if self.oval {
                    libm::hypot(u / a, v / b) + r / a.min(b) < 1. - 1e-7
                } else {
                    u + r < a - 1e-7 && v + r < b - 1e-7
                },
            "接近或超出可繡區"
        );
        for (j, poly) in self.zones.iter().enumerate() {
            let mut inside = false;
            for (p, q) in edges(poly) {
                let [px, py] = p.map(|n| n as f64 / 10.);
                let [qx, qy] = q.map(|n| n as f64 / 10.);
                let (dx, dy) = (qx - px, qy - py);
                let (a, b) = (x - px, y - py);
                let f = ((a * dx + b * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                ensure!(
                    libm::hypot(a - dx * f, b - dy * f) > r + 1e-7,
                    "碰觸禁區 {}",
                    j + 1
                );
                if (py > y) != (qy > y) && x < px + b * dx / dy {
                    inside = !inside;
                }
            }
            ensure!(!inside, "位於禁區 {} 內", j + 1);
        }
        Ok(())
    }
}

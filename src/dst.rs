//! TEMX candidate rules. Distances are 0.1 mm, origin at centre, Y up.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Sew,
    Jump,
    Color,
    Trim,
}
use Kind::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
    pub op: Kind,
}
impl Point {
    pub fn new(x: i32, y: i32, op: Kind) -> Self {
        Self { x, y, op }
    }
}
pub const MAX: usize = 1_000_000;
#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub bounds: [i32; 4],
    pub stitches: usize,
    pub jumps: usize,
    pub changes: usize,
    pub fours: usize,
    pub longest: usize,
    pub short: usize,
    pub end: (i32, i32),
}
impl Stats {
    pub fn size(&self) -> (f32, f32) {
        (
            (self.bounds[0] + self.bounds[1]) as f32 / 10.,
            (self.bounds[2] + self.bounds[3]) as f32 / 10.,
        )
    }
    pub fn fits(&self, w: f32, h: f32) -> bool {
        let [r, l, t, b] = self.bounds;
        w > 0.
            && h > 0.
            && w.is_finite()
            && h.is_finite()
            && (r.max(l) as f32) <= w * 5.
            && (t.max(b) as f32) <= h * 5.
    }
}
pub fn stats(data: &[Point]) -> Stats {
    let mut s = Stats::default();
    let (mut zeros, mut jumps) = (0, 0);
    for &Point { x, y, op } in data {
        if op != Jump {
            jumps = 0
        }
        if op != Jump || (x, y) != s.end {
            zeros = 0
        }
        match op {
            Sew => {
                s.stitches += 1;
                if i64::from(x - s.end.0).pow(2) + i64::from(y - s.end.1).pow(2) < 9 {
                    s.short += 1
                }
            }
            Jump => {
                s.jumps += 1;
                jumps += 1;
                s.longest = s.longest.max(jumps);
                if (x, y) == s.end {
                    zeros += 1;
                    if zeros == 4 {
                        s.fours += 1;
                        zeros = 0;
                    }
                }
            }
            Color => s.changes += 1,
            Trim => {}
        }
        for (b, v) in s.bounds.iter_mut().zip([x, -x, y, -y]) {
            *b = (*b).max(v)
        }
        s.end = (x, y);
    }
    s
}
// Weight 1,3,9,27,81. Each trit occupies a positive and a negative bit.
const X: [(usize, u8, u8); 5] = [(0, 1, 2), (1, 1, 2), (0, 4, 8), (1, 4, 8), (2, 4, 8)];
const Y: [(usize, u8, u8); 5] = [
    (0, 128, 64),
    (1, 128, 64),
    (0, 32, 16),
    (1, 32, 16),
    (2, 32, 16),
];
fn axis(b: &[u8], map: [(usize, u8, u8); 5]) -> Result<i32> {
    let mut v = 0;
    for (i, p, n) in map.into_iter().rev() {
        ensure!(b[i] & (p | n) != p | n, "方向位元衝突");
        v = 3 * v + i32::from(b[i] & p != 0) - i32::from(b[i] & n != 0)
    }
    Ok(v)
}
fn record(dx: i32, dy: i32, op: Kind) -> Result<[u8; 3]> {
    let mut b = [
        0,
        0,
        match op {
            Sew => 3,
            Jump => 131,
            Color => 195,
            Trim => bail!("剪線尚未展開"),
        },
    ];
    for (mut v, map) in [(dx, X), (dy, Y)] {
        for (i, p, n) in map {
            let t = (v + 1).rem_euclid(3) - 1;
            b[i] |= match t {
                1 => p,
                -1 => n,
                _ => 0,
            };
            v = (v - t) / 3;
        }
        ensure!(v == 0, "位移超出 DST 單軸範圍")
    }
    Ok(b)
}
#[derive(Debug)]
pub struct Original {
    pub bytes: Vec<u8>,
    pub points: Vec<Point>,
    pub reported: [i32; 6],
}
pub fn read(bytes: &[u8]) -> Result<Original> {
    ensure!(
        bytes.len() >= 515 && bytes.starts_with(b"LA:"),
        "DST 檔頭不完整"
    );
    let mut reported = [0; 6];
    for (field, key) in reported
        .iter_mut()
        .zip(["ST:", "CO:", "+X:", "-X:", "+Y:", "-Y:"])
    {
        let v = bytes[..512]
            .split(|&c| c == 13 || c == 10)
            .find_map(|s| s.strip_prefix(key.as_bytes()))
            .with_context(|| format!("缺少 {key}"))?;
        *field = std::str::from_utf8(v)?
            .trim()
            .parse()
            .with_context(|| format!("檔頭欄位錯誤 {key}"))?;
    }
    let mut points = vec![];
    let (mut x, mut y) = (0, 0);
    for (i, b) in bytes[512..].chunks(3).enumerate() {
        let offset = 512 + 3 * i;
        ensure!(b.len() == 3, "位元組 {offset} 指令截斷");
        if b == [0, 0, 243] {
            ensure!(
                bytes[offset + 3..].iter().all(|b| matches!(b, 0 | 26 | 32)),
                "結束碼後仍有資料"
            );
            ensure!(points.iter().any(|p: &Point| p.op == Sew), "無落針");
            return Ok(Original {
                bytes: bytes.to_vec(),
                points,
                reported,
            });
        }
        ensure!(i < MAX, "超出試驗版指令上限");
        let op = match b[2] & 195 {
            3 => Sew,
            131 => Jump,
            195 => Color,
            _ => bail!("位元組 {offset} 為未支援指令"),
        };
        x += axis(b, X).with_context(|| format!("位元組 {offset}"))?;
        y += axis(b, Y).with_context(|| format!("位元組 {offset}"))?;
        ensure!(
            x.abs() <= 99999 && y.abs() <= 99999,
            "位元組 {offset} 超出座標上限"
        );
        points.push(Point { x, y, op });
    }
    bail!("檔尾缺少結束碼")
}
pub fn valid_code(code: &str) -> bool {
    (1..=8).contains(&code.len())
        && code
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && !matches!(code, "CON" | "PRN" | "AUX" | "NUL")
        && !(code.len() == 4
            && (code.starts_with("COM") || code.starts_with("LPT"))
            && code.as_bytes()[3].is_ascii_digit())
}
fn travel(out: &mut Vec<Point>, (x, y): (i32, i32), (a, b): (i32, i32)) {
    let n = ((a - x).abs().max((b - y).abs()) + 120) / 121;
    for i in 1..=n {
        out.push(Point::new(x + (a - x) * i / n, y + (b - y) * i / n, Jump))
    }
}
pub fn expand(input: &[Point], trim: usize) -> Result<Vec<Point>> {
    ensure!((1..=9).contains(&trim), "剪線跳針須為 1 至 9");
    let mut out = vec![];
    let mut last = (0, 0);
    for (i, &p) in input.iter().enumerate() {
        let target = (p.x, p.y);
        ensure!(
            p.x.unsigned_abs() <= 99999 && p.y.unsigned_abs() <= 99999,
            "第 {} 筆座標無效",
            i + 1
        );
        match p.op {
            Trim => out.extend(std::iter::repeat_n(Point::new(last.0, last.1, Jump), trim)),
            Jump if target != last => travel(&mut out, last, target),
            Sew => {
                ensure!(
                    (p.x - last.0).abs().max((p.y - last.1).abs()) <= 121,
                    "第 {} 筆落針過長，請補針",
                    i + 1
                );
                out.push(p)
            }
            _ => out.push(p),
        }
        if p.op != Trim {
            last = target
        }
        ensure!(out.len() <= MAX, "指令過多");
    }
    travel(&mut out, last, (0, 0));
    ensure!(out.len() <= MAX, "含回原點超出上限");
    Ok(out)
}
pub fn encode(input: &[Point], code: &str, trim: usize) -> Result<Vec<u8>> {
    ensure!(valid_code(code), "請用 1 至 8 碼大寫英數，避開系統保留名稱");
    let points = expand(input, trim)?;
    let s = stats(&points);
    let co = s.changes + 1;
    ensure!(s.stitches > 0 && co <= 999, "無落針或色段過多");
    // Raw imported runs keep the four-zero convention. Only semantic trims are configurable.
    let st = points.len()
        - (trim - 1) * input.iter().filter(|p| p.op == Trim).count()
        - 3 * stats(input).fours;
    let [r, l, t, b] = s.bounds;
    let h = format!(
        "LA:{code:<16}\rST:{st:>7}\rCO:{co:>3}\r+X:{r:>5}\r-X:{l:>5}\r+Y:{t:>5}\r-Y:{b:>5}\rAX:+    0\rAY:+    0\rMX:+    0\rMY:+    0\rPD:******\r\x1a"
    );
    let mut out = h.into_bytes();
    ensure!(out.len() == 125, "檔頭欄位超長");
    out.resize(512, 32);
    let (mut x, mut y) = (0, 0);
    for p in &points {
        out.extend(record(p.x - x, p.y - y, p.op)?);
        x = p.x;
        y = p.y;
    }
    out.extend([0, 0, 243]);
    ensure!(read(&out)?.points == points, "回讀不一致");
    Ok(out)
}
#[test]
fn every_step() {
    for x in -121..=121 {
        for y in -121..=121 {
            let b = record(x, y, Sew).unwrap();
            assert_eq!((axis(&b, X).unwrap(), axis(&b, Y).unwrap()), (x, y));
        }
    }
}

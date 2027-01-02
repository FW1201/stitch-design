//! Per-object thread ownership, physical path generation and output profile.
use crate::{dst::*, model::*};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const SWATCHES: [([u8; 3], &str); 16] = [
    ([88, 216, 188], "青綠"),
    ([255, 181, 93], "蜜橙"),
    ([150, 181, 255], "霧藍"),
    ([238, 137, 159], "薔薇"),
    ([252, 244, 224], "米白"),
    ([58, 70, 92], "墨藍"),
    ([226, 59, 65], "正紅"),
    ([254, 215, 81], "金黃"),
    ([109, 177, 92], "葉綠"),
    ([58, 135, 214], "海藍"),
    ([179, 137, 239], "紫藤"),
    ([193, 135, 98], "銅棕"),
    ([217, 220, 226], "銀灰"),
    ([94, 185, 227], "天藍"),
    ([245, 161, 209], "粉紅"),
    ([32, 32, 34], "炭黑"),
];
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spool {
    pub rgb: [u8; 3],
    pub name: String,
    pub brand: String,
    pub code: String,
    pub needle: u8,
    #[serde(default)]
    pub material: String,
    #[serde(default)]
    pub weight: String,
}
impl Spool {
    pub fn new(i: usize) -> Self {
        let (rgb, name) = SWATCHES[i % SWATCHES.len()];
        Self {
            rgb,
            name: name.into(),
            brand: String::new(),
            code: String::new(),
            needle: 0,
            material: String::new(),
            weight: String::new(),
        }
    }
    pub fn hex(&self) -> String {
        let [r, g, b] = self.rgb;
        format!("#{r:02X}{g:02X}{b:02X}")
    }
    pub fn valid(&self) -> bool {
        self.needle <= 15
            && [
                &self.name,
                &self.brand,
                &self.code,
                &self.weight,
                &self.material,
            ]
            .iter()
            .all(|s| s.len() <= 256)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
#[derive(PartialEq)]
pub struct Profile {
    pub zones: Vec<Vec<[i32; 2]>>,
    pub oval: bool,
    pub inset: f32,
    pub frame_center: [i32; 2],
    pub fabric_mm: f32,
    pub waste: f32,
    pub tail_mm: f32,
    pub setup_secs: f32,
    pub exchange_secs: f32,
    pub efficiency: f32,
    pub angle: u8,
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub center: bool,
    pub offset: [i32; 2],
    pub min_trim: f32,
    /// Inside an object, leave the thread over moves shorter than this. 0 cuts all.
    pub near: f32,
    pub bridge: f32,
    pub min_stitch: f32,
    pub max_stitch: f32,
    pub jump: f32,
    pub speed: u32,
    pub slow: u32,
    pub trim_secs: f32,
    pub change_secs: f32,
    pub copies: u32,
    pub title: String,
    pub author: String,
    pub notes: String,
    pub batch_change: bool,
    pub max_colors: usize,
    pub require_needles: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            zones: vec![],
            oval: false,
            inset: 0.,
            frame_center: [0, 0],
            fabric_mm: 0.,
            waste: 0.,
            tail_mm: 0.,
            setup_secs: 0.,
            exchange_secs: 0.,
            efficiency: 100.,
            angle: 0,
            mirror_x: false,
            mirror_y: false,
            center: false,
            offset: [0, 0],
            min_trim: 3.,
            near: 0.,
            bridge: 2.5,
            min_stitch: 0.4,
            max_stitch: 12.,
            jump: 8.,
            speed: 600,
            slow: 300,
            trim_secs: 5.,
            change_secs: 10.,
            copies: 1,
            title: String::new(),
            author: String::new(),
            notes: String::new(),
            batch_change: true,
            max_colors: 999,
            require_needles: false,
        }
    }
}
impl Profile {
    pub fn validate(&self) -> Result<()> {
        crate::zones::valid(&self.zones)?;
        ensure!(
            self.frame_center.iter().all(|x| x.unsigned_abs() <= 5000)
                && (0.0..=200.).contains(&self.inset)
                && (0.0..=20.).contains(&self.fabric_mm)
                && (0.0..=200.).contains(&self.waste)
                && (0.0..=500.).contains(&self.tail_mm)
                && (0.0..=3600.).contains(&self.setup_secs)
                && (0.0..=3600.).contains(&self.exchange_secs)
                && (1.0..=100.).contains(&self.efficiency),
            "請核對繡框與耗材參數"
        );
        ensure!(
            self.angle < 4
                && self.offset.iter().all(|n| n.unsigned_abs() <= 9999)
                && (0.1..=100.).contains(&self.min_trim)
                && (0.0..=12.).contains(&self.near)
                && (0.5..=10.).contains(&self.bridge)
                && (0.1..=self.max_stitch).contains(&self.min_stitch)
                && (0.5..=12.1).contains(&self.max_stitch)
                && (0.1..=12.1).contains(&self.jump)
                && (1..=999).contains(&self.max_colors)
                && (1..=9999).contains(&self.copies)
                && (1..=3000).contains(&self.speed)
                && (1..=3000).contains(&self.slow)
                && (0.0..=600.).contains(&self.trim_secs)
                && (0.0..=600.).contains(&self.change_secs),
            "機器設定值超出範圍"
        );
        Ok(())
    }
    pub fn transform(&self, mut v: Vec<Point>) -> Result<Vec<Point>> {
        self.validate()?;
        if v.is_empty() {
            return Ok(v);
        }
        for p in &mut v {
            let (mut x, mut y) = (p.x, p.y);
            if self.mirror_x {
                x = -x
            }
            if self.mirror_y {
                y = -y
            }
            for _ in 0..self.angle {
                (x, y) = (-y, x)
            }
            p.x = x;
            p.y = y;
        }
        let [mut x, mut y] = self.offset;
        if self.center {
            let mut b = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];
            for p in v.iter().filter(|p| p.op == Kind::Sew) {
                b = [b[0].min(p.x), b[1].max(p.x), b[2].min(p.y), b[3].max(p.y)]
            }
            if b[0] <= b[1] {
                x -= (b[0] + b[1]) / 2;
                y -= (b[2] + b[3]) / 2;
            }
        }
        if (x, y) != (0, 0) {
            for p in &mut v {
                p.x += x;
                p.y += y
            }
            v.insert(0, Point::new(x, y, Kind::Jump));
        }
        Ok(v)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub enum Link {
    #[default]
    Trim,
    Auto,
    Jump,
    Sew,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Line {
    #[serde(default)]
    pub corner: u8,
    #[serde(default)]
    pub caps: u8,
    #[serde(default)]
    pub smooth: bool,
    pub knots: Vec<[i32; 2]>,
    pub step: f32,
    pub mode: usize,
    pub width: f32,
    pub closed: bool,
    pub lock: u8,
    pub lock_len: f32,
}
impl Default for Line {
    fn default() -> Self {
        Self {
            corner: 0,
            caps: 0,
            knots: vec![],
            smooth: false,
            step: 2.5,
            mode: 0,
            width: 2.,
            closed: false,
            lock: 0,
            lock_len: 0.7,
        }
    }
}
fn span(a: [i32; 2], b: [i32; 2]) -> f64 {
    libm::hypot((b[0] - a[0]) as f64, (b[1] - a[1]) as f64)
}
fn xy(p: Point) -> [i32; 2] {
    [p.x, p.y]
}
fn advance(a: [i32; 2], b: [i32; 2], step: f32, pts: &mut Vec<[i32; 2]>) -> Result<()> {
    let n = (span(a, b) / (step as f64 * 10.)).ceil() as usize;
    ensure!(n + pts.len() < MAX, "路線過長");
    for j in 1..=n {
        pts.push(std::array::from_fn(|i| {
            a[i] + ((b[i] - a[i]) as f64 * j as f64 / n as f64).round() as i32
        }))
    }
    Ok(())
}
impl Line {
    pub fn build(&self) -> Result<Layer> {
        ensure!(
            (2..=10000).contains(&self.knots.len())
                && self
                    .knots
                    .iter()
                    .flatten()
                    .all(|i| i.unsigned_abs() <= 9999),
            "請點選至少兩個有效節點"
        );
        ensure!(
            (0.3..=10.).contains(&self.step)
                && self.mode <= 3
                && (0.3..=10.).contains(&self.width)
                && self.lock <= 5
                && (0.2..=3.).contains(&self.lock_len),
            "走線參數錯誤"
        );
        let mut knots = self.knots.clone();
        knots.dedup();
        ensure!(knots.len() > 1, "起訖位置重疊");
        if self.closed && knots[0] != *knots.last().unwrap() {
            knots.push(knots[0])
        }
        let mut pts = vec![knots[0]];
        if self.smooth && knots.len() > 2 {
            // Interpolate through anchors and resample by arc length rather than parameter.
            for i in 0..knots.len() - 1 {
                let n = knots.len();
                let (a, b, c, d) = (
                    knots[if i > 0 {
                        i - 1
                    } else if self.closed {
                        n - 2
                    } else {
                        0
                    }],
                    knots[i],
                    knots[i + 1],
                    knots[if i + 2 < n {
                        i + 2
                    } else if self.closed {
                        1
                    } else {
                        n - 1
                    }],
                );
                let mut curve = vec![(0., b)];
                let mut length = 0.;
                for j in 1..=64 {
                    let t = j as f64 / 64.;
                    let p = std::array::from_fn(|axis| {
                        let [a, b, c, d] = [a, b, c, d].map(|v| v[axis] as f64);
                        (0.5 * (2. * b
                            + (-a + c) * t
                            + (2. * a - 5. * b + 4. * c - d) * t * t
                            + (-a + 3. * b - 3. * c + d) * t * t * t))
                            .round() as i32
                    });
                    let delta = span(curve.last().unwrap().1, p);
                    if delta > 0. {
                        length += delta;
                        curve.push((length, p));
                    }
                }
                let count = (length / (self.step as f64 * 10.)).ceil() as usize;
                ensure!(pts.len() + count < MAX, "曲線過長");
                let mut k = 1;
                for j in 1..=count {
                    let distance = length * j as f64 / count as f64;
                    while k + 1 < curve.len() && curve[k].0 < distance {
                        k += 1
                    }
                    let (u, p) = curve[k - 1];
                    let (v, q) = curve[k];
                    let at = std::array::from_fn(|axis| {
                        p[axis]
                            + ((q[axis] - p[axis]) as f64 * (distance - u) / (v - u)).round() as i32
                    });
                    if pts.last() != Some(&at) {
                        pts.push(at)
                    }
                }
            }
        } else {
            for pair in knots.windows(2) {
                advance(pair[0], pair[1], self.step, &mut pts)?
            }
        }
        ensure!(pts.len() > 1, "走線長度不足");
        match self.mode {
            1 => {
                ensure!(pts.len() <= MAX / 3, "三針數量超限");
                let mut triple = vec![pts[0]];
                for p in pts.windows(2) {
                    triple.extend([p[1], p[0], p[1]])
                }
                pts = triple
            }
            2 => {
                ensure!(pts.len() <= MAX / 2, "回程過長");
                pts.extend(pts.iter().rev().skip(1).copied().collect::<Vec<_>>())
            }
            3 => {
                pts = crate::finishing::satin(&pts, self)?;
            }
            _ => {}
        }
        if self.lock > 0 {
            for _ in 0..2 {
                let a = pts[0];
                let b = pts[1];
                let f = (self.lock_len as f64 * 10. / span(a, b).max(1.)).min(1.);
                let q = std::array::from_fn(|i| a[i] + ((b[i] - a[i]) as f64 * f).round() as i32);
                let mut locked = vec![a];
                for _ in 0..self.lock {
                    locked.extend([q, a]);
                }
                locked.extend_from_slice(&pts[1..]);
                locked.reverse();
                pts = locked;
            }
        }
        let mut v = vec![Point::new(pts[0][0], pts[0][1], Kind::Jump)];
        v.extend(pts.into_iter().map(|[x, y]| Point::new(x, y, Kind::Sew)));
        expand(&v, 4)?;
        let mut layer = Layer::new(["平針線", "三針線", "往返線", "斜包針線"][self.mode], v);
        layer.line = Some(self.clone());
        Ok(layer)
    }
}
impl Layer {
    pub fn keep_properties(&mut self, old: &Layer) {
        self.locked = old.locked;
        self.hidden = old.hidden;
        self.group = old.group;
        self.x = old.x;
        self.y = old.y;
        self.color = old.color;
        self.inks = old.inks.clone();
        self.link = old.link.clone();
        self.baseline = old.baseline;
        self.spin = old.spin;
    }
    pub fn parts(&self) -> usize {
        1 + self.points.iter().filter(|p| p.op == Kind::Color).count()
    }
}
pub fn route(layers: &[Layer], settings: &Profile) -> Result<Vec<Point>> {
    Ok(Way::plan(layers, settings)?.points)
}
/// Marks a command that belongs to no object: trims, thread changes and moves in between.
const NONE: [u32; 2] = [u32::MAX; 2];
/// The path over all objects, before long moves are split into single records.
struct Way {
    points: Vec<Point>,
    /// For each command its object and its place in there.
    from: Vec<[u32; 2]>,
    /// The first command of each object.
    starts: Vec<(usize, usize)>,
}
impl Way {
    fn push(&mut self, [x, y]: [i32; 2], op: Kind, from: [u32; 2]) {
        self.points.push(Point::new(x, y, op));
        self.from.push(from);
    }
    fn plan(layers: &[Layer], settings: &Profile) -> Result<Self> {
        settings.validate()?;
        let mut w = Way {
            points: vec![],
            from: vec![],
            starts: vec![],
        };
        let sewn = layers.iter().filter(|l| !l.points.is_empty()).count();
        // The thread is cut at the last command.
        let mut cut = false;
        for (ix, l) in layers.iter().enumerate() {
            ensure!(
                l.x.unsigned_abs() <= 10000
                    && l.y.unsigned_abs() <= 10000
                    && l.points
                        .iter()
                        .all(|p| p.x.unsigned_abs() <= 99999 && p.y.unsigned_abs() <= 99999),
                "物件座標無效"
            );
            if l.points.is_empty() {
                continue;
            }
            let id = |i: usize| [ix as u32, i as u32];
            let place = |p: &Point| [p.x + l.x, p.y + l.y];
            let old = l.original.is_some();
            if old && sewn == 1 && !l.modified && (l.x, l.y) == (0, 0) {
                // An imported file on its own leaves as it came.
                w.starts.push((ix, 0));
                w.from = (0..l.points.len()).map(id).collect();
                w.points.clone_from(&l.points);
                return Ok(w);
            }
            // The moves in front of an object lead to its first needle point. Go there at once,
            // not by way of the origin of the object.
            let lead = l.points.iter().take_while(|p| p.op == Kind::Jump).count();
            let (dest, first) = match lead {
                0 => (place(&l.points[0]), NONE),
                n => (place(&l.points[n - 1]), id(n - 1)),
            };
            if let Some(&last) = w.points.last() {
                let here = xy(last);
                let link = if l.color || cut || old {
                    Link::Trim
                } else {
                    l.link.clone()
                };
                let d = span(here, dest);
                if link == Link::Sew {
                    let mut steps = vec![];
                    advance(here, dest, settings.bridge, &mut steps)?;
                    for q in steps {
                        w.push(q, Kind::Sew, NONE);
                    }
                } else {
                    if !cut
                        && (link == Link::Trim
                            || link == Link::Auto && d >= settings.min_trim as f64 * 10.)
                    {
                        w.push(here, Kind::Trim, NONE);
                    }
                    if l.color {
                        w.push(here, Kind::Color, NONE);
                    }
                    if d > 0. {
                        w.push(dest, Kind::Jump, first);
                    }
                }
            } else {
                w.push(dest, Kind::Jump, first);
            }
            w.starts.push((ix, w.points.len()));
            let last = l.points.iter().rposition(|p| p.op == Kind::Sew);
            let end = match last {
                Some(i) if old => i + 1,
                _ => l.points.len(),
            };
            for (i, p) in l.points.iter().enumerate().take(end).skip(lead) {
                if p.op != Kind::Trim || old || !near(&l.points, i, settings.near) {
                    w.push(place(p), p.op, id(i));
                }
            }
            cut = w.points.last().is_some_and(|p| p.op == Kind::Trim);
            if end < l.points.len() {
                // Files return to the middle after the last needle point. Cut the thread before
                // moving on. A cut the file brought along, a few moves of no length, is kept.
                let at = place(&l.points[end - 1]);
                let tail = &l.points[end..];
                let still = tail
                    .iter()
                    .take_while(|p| p.op == Kind::Jump && place(p) == at)
                    .count();
                for i in end..end + still {
                    w.push(at, Kind::Jump, id(i));
                }
                if still < 3 {
                    w.push(at, Kind::Trim, NONE);
                }
                cut = true;
                for (i, _) in tail.iter().enumerate().filter(|(_, p)| p.op == Kind::Color) {
                    w.push(at, Kind::Color, id(end + i));
                }
            }
            ensure!(w.points.len() <= MAX, "合併後指令超出上限");
        }
        // Cut the thread before the frame goes home.
        if !cut
            && let Some(&p) = w.points.last()
            && p.op == Kind::Sew
        {
            w.push(xy(p), Kind::Trim, NONE);
        }
        Ok(w)
    }
}
/// Whether the needle goes on so close to the trim at `i` that the thread may stay.
fn near(v: &[Point], i: usize, mm: f32) -> bool {
    if mm <= 0. || i == 0 || v[i - 1].op != Kind::Sew {
        return false;
    }
    let moves = v[i + 1..].iter().take_while(|p| p.op == Kind::Jump).count();
    let next = i + 1 + moves;
    moves > 0
        && v.get(next).is_some_and(|p| p.op == Kind::Sew)
        && span(xy(v[i - 1]), xy(v[next - 1])) < mm as f64 * 10.
}
impl Project {
    pub fn planned(&self, layers: &[Layer]) -> Result<Vec<Point>> {
        self.profile.transform(route(layers, &self.profile)?)
    }
    pub fn schedule(&self, layers: &[Layer]) -> Vec<Spool> {
        let mut colors = vec![];
        for l in layers.iter().filter(|l| !l.points.is_empty()) {
            for i in 0..l.parts() {
                if i == 0 && !l.color && !colors.is_empty() {
                    continue;
                }
                let k = colors.len();
                colors.push(l.inks.get(i).cloned().unwrap_or_else(|| {
                    let mut s = Spool::new(k);
                    if let Some((rgb, t)) = self.threads.get(k) {
                        s.rgb = *rgb;
                        s.name = String::new();
                        s.code = t.clone()
                    }
                    s
                }));
            }
        }
        colors
    }
    /// How many jump commands in a row lead to an object that is reached without a cut.
    pub fn hops(&self, i: usize) -> usize {
        let sewn = |l: &Layer, last: bool| {
            let mut v = l.points.iter().filter(|p| p.op == Kind::Sew);
            let p = if last { v.next_back() } else { v.next() }?;
            Some(Point::new(p.x + l.x, p.y + l.y, Kind::Sew))
        };
        let a = self.layers[..i].iter().rev().find_map(|l| sewn(l, true));
        let b = self.layers.get(i).and_then(|l| sewn(l, false));
        let (Some(a), Some(b)) = (a, b) else {
            return 0;
        };
        if (a.x, a.y) == (b.x, b.y) {
            return 0;
        }
        let way = [Kind::Jump, Kind::Sew].map(|op| Point::new(b.x - a.x, b.y - a.y, op));
        expand(&way, self.trim).map_or(0, |v| v.iter().take_while(|p| p.op == Kind::Jump).count())
    }
    pub fn sync_colors(&mut self) {
        let seq = self.schedule(&self.layers);
        let mut k = 0;
        for l in self.layers.iter_mut().filter(|l| !l.points.is_empty()) {
            if k > 0 && !l.color {
                k -= 1
            }
            let n = l.parts();
            l.inks = seq[k..k + n].to_vec();
            k += n;
        }
        self.threads = seq.into_iter().map(|s| (s.rgb, s.code)).collect();
    }
    pub fn move_order(&mut self, order: &[usize]) -> Result<()> {
        ensure!(
            order.len() == self.layers.len()
                && order
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .eq(0..order.len()),
            "順序有重複或缺漏"
        );
        self.sync_colors();
        let mut sorted = Vec::<Layer>::new();
        for &i in order {
            let mut l = self.layers[i].clone();
            if let Some(prev) = sorted.last() {
                l.color |= prev.inks.last() != l.inks.first()
            } else {
                l.color = false
            }
            sorted.push(l)
        }
        self.layers = sorted;
        self.sync_colors();
        Ok(())
    }
    pub fn check_schedule(&self, layers: &[Layer]) -> Result<()> {
        let slots = self.schedule(layers);
        ensure!(slots.len() <= self.profile.max_colors, "超過色段上限");
        if self.profile.require_needles {
            let mut needles = std::collections::BTreeMap::new();
            for s in slots {
                ensure!((1..=15).contains(&s.needle), "還有色段未指定針位");
                if let Some(old) = needles.insert(s.needle, s.clone())
                    && old != s
                {
                    bail!("第 {} 針位配置不同繡線", s.needle)
                }
            }
        }
        Ok(())
    }
}

pub fn palette(bytes: &[u8]) -> Result<Vec<Spool>> {
    ensure!(bytes.len() < 2_000_000, "線卡過大");
    let mut chart: Vec<Spool> = serde_json::from_slice(bytes)?;
    ensure!(
        !chart.is_empty() && chart.len() <= 5000 && chart.iter().all(Spool::valid),
        "無效的線卡"
    );
    for t in &mut chart {
        t.needle = 0
    }
    Ok(chart)
}
pub fn nearest(rgb: [u8; 3], chart: &[Spool]) -> Option<usize> {
    chart
        .iter()
        .enumerate()
        .min_by(|a, b| {
            zigzag_core::formats::perceptual_distance(rgb, a.1.rgb)
                .total_cmp(&zigzag_core::formats::perceptual_distance(rgb, b.1.rgb))
        })
        .map(|(i, _)| i)
}
impl Line {
    pub fn preset(&self) -> Result<Vec<u8>> {
        let mut v = self.clone();
        v.knots.clear();
        Ok(serde_json::to_vec_pretty(&v)?)
    }
    pub fn apply_preset(&mut self, data: &[u8]) -> Result<()> {
        ensure!(data.len() < 4096, "預設檔過大");
        let mut p: Self = serde_json::from_slice(data)?;
        p.knots = vec![[0, 0], [60, 0], [60, 60]];
        p.build()?;
        p.knots = self.knots.clone();
        *self = p;
        Ok(())
    }
    pub fn border(layer: &Layer, margin: i32, oval: bool) -> Result<Self> {
        ensure!((0..=500).contains(&margin), "邊距不符");
        let mut b = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        for p in layer.points.iter().filter(|p| p.op == Kind::Sew) {
            b = [
                b[0].min(p.x + layer.x),
                b[1].min(p.y + layer.y),
                b[2].max(p.x + layer.x),
                b[3].max(p.y + layer.y),
            ]
        }
        ensure!(b[0] <= b[2], "沒有落針");
        let (x, y, u, v) = (b[0] - margin, b[1] - margin, b[2] + margin, b[3] + margin);
        let knots = if oval {
            (0..16)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / 16.;
                    [
                        ((x + u) as f64 / 2. + (u - x) as f64 * libm::cos(a) / 2.).round() as i32,
                        ((y + v) as f64 / 2. + (v - y) as f64 * libm::sin(a) / 2.).round() as i32,
                    ]
                })
                .collect()
        } else {
            vec![[x, y], [u, y], [u, v], [x, v]]
        };
        Ok(Self {
            knots,
            smooth: oval,
            closed: true,
            ..Default::default()
        })
    }
}

impl Project {
    pub fn view_mask(&self) -> Vec<bool> {
        let Ok(Way {
            points: v, from, ..
        }) = Way::plan(&self.layers, &self.profile)
        else {
            return vec![];
        };
        let visible = from
            .iter()
            .map(|f| *f == NONE || !self.layers[f[0] as usize].hidden);
        let mut at = (0, 0);
        let mut mask = vec![];
        for (p, show) in v.iter().zip(visible) {
            let size = expanded_count(p, at, self.trim);
            if mask.len() + size > MAX {
                return vec![];
            };
            mask.resize(mask.len() + size, show);
            if p.op != Kind::Trim {
                at = (p.x, p.y)
            }
        }
        mask
    }
    pub fn link_at(&self, index: usize) -> Option<usize> {
        let Way {
            points: v, starts, ..
        } = Way::plan(&self.layers, &self.profile).ok()?;
        let mut prev = (0, 0);
        let mut n = 0;
        for (i, p) in v.iter().enumerate() {
            n += expanded_count(p, prev, self.trim);
            if index < n {
                return starts.iter().find(|(_, start)| *start > i).map(|t| t.0);
            }
            if p.op != Kind::Trim {
                prev = (p.x, p.y)
            }
        }
        None
    }
    /// Map expanded positions to their source, leaving synthesized travel uneditable.
    pub fn source_at(&self, index: usize) -> Option<(usize, usize)> {
        let way = Way::plan(&self.layers, &self.profile).ok()?;
        let (mut x, mut y, mut n) = (0i32, 0i32, 0);
        for (p, from) in way.points.iter().zip(&way.from) {
            n += match p.op {
                Kind::Trim => self.trim,
                Kind::Jump => (((p.x - x).abs().max((p.y - y).abs()) + 120) / 121).max(1) as usize,
                _ => 1,
            };
            if index < n {
                return (*from != NONE).then_some((from[0] as usize, from[1] as usize));
            }
            if p.op != Kind::Trim {
                x = p.x;
                y = p.y;
            }
        }
        None
    }
}
fn expanded_count(p: &Point, at: (i32, i32), trim: usize) -> usize {
    match p.op {
        Kind::Trim => trim,
        Kind::Jump => (((p.x - at.0).abs().max((p.y - at.1).abs()) + 120) / 121).max(1) as usize,
        _ => 1,
    }
}

//! The settings one shape is sewn with, and the lines and points drawn on the canvas that
//! change them: direction, start and end, and cuts. Coordinates are those of the source
//! artwork: 0.1 mm, y downward.
use crate::{
    atelier::Digitize,
    model::{Layer, Project, Style},
    production::Spool,
};
use anyhow::{Context, Result, anyhow, ensure};
use zigzag_core::{
    bezier::{Anchor, SubPath},
    design,
    document::Document,
    geom::P,
    params::{FABRICS, Fabric, Kind, Params},
    svg::{Geometry, Shape, shapes_bounds},
};

/// The stitch settings of one shape, as the stitch page shows them.
#[derive(Clone, Debug, PartialEq)]
pub struct Method {
    pub ops: Digitize,
    pub style: Style,
    pub ink: [u8; 3],
    /// Its rows follow a drawn curve instead of one angle.
    pub curved: bool,
}

/// What the canvas tools draw for one shape.
#[derive(Clone, Debug)]
pub struct Face {
    pub geometry: Geometry,
    /// Its outlines, each as points.
    pub lines: Vec<Vec<P>>,
    pub low: P,
    pub high: P,
    /// Whether its stitches follow a direction at all, and whether that can be a curve.
    pub aims: bool,
    pub bends: bool,
    /// Degrees, clockwise on screen.
    pub angle: f64,
    /// The points of its direction curve, empty while it is straight.
    pub guide: Vec<P>,
    pub start: Option<f64>,
    pub end: Option<f64>,
}
impl Face {
    fn new(s: &Shape) -> Self {
        let b = shapes_bounds(std::slice::from_ref(s));
        let lines = match &s.geometry {
            Geometry::Fill { rings, .. } => rings.iter().map(|r| closed(r)).collect(),
            Geometry::Stroke { lines, .. } => lines
                .iter()
                .map(|(l, round)| if *round { closed(l) } else { l.to_vec() })
                .collect(),
        };
        let filled = matches!(s.geometry, Geometry::Fill { .. });
        let guide = design::fill_line_path(s);
        Self {
            geometry: s.geometry.clone(),
            lines,
            low: b.min,
            high: b.max,
            aims: filled && aims(&s.params),
            bends: filled && bends(&s.params),
            angle: s.params.fill_angle(),
            guide: guide.map_or(vec![], |g| g.anchors.iter().map(|a| a.p).collect()),
            start: s.params.start,
            end: s.params.end,
        }
    }
    pub fn center(&self) -> P {
        self.low.lerp(self.high, 0.5)
    }
    /// Whether a point lies in the shape, or on its line if it has no area.
    pub fn holds(&self, p: P, reach: f64) -> bool {
        let inside = self
            .lines
            .iter()
            .flat_map(|l| l.windows(2))
            .filter(|w| (w[0].y > p.y) != (w[1].y > p.y))
            .filter(|w| p.x < w[0].x + (p.y - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x))
            .count();
        let area = matches!(self.geometry, Geometry::Fill { .. });
        area && inside % 2 == 1 || self.distance(p) <= reach
    }
    /// How far a point is from the nearest outline.
    pub fn distance(&self, p: P) -> f64 {
        let all = self.lines.iter().flat_map(|l| l.windows(2));
        all.map(|w| near(p, w[0], w[1]).dist(p))
            .fold(f64::INFINITY, f64::min)
    }
    /// The place on the outline where sewing would start or end for a point nearby.
    pub fn along(&self, p: P) -> Option<f64> {
        design::outline_param(&self.geometry, p)
    }
    pub fn at(&self, t: f64) -> Option<P> {
        design::outline_at(&self.geometry, t)
    }
    /// Where a line crosses the outlines.
    pub fn crossings(&self, a: P, b: P) -> Vec<P> {
        let d = b - a;
        let cross = |u: P, v: P| u.x * v.y - u.y * v.x;
        let mut hits = vec![];
        for w in self.lines.iter().flat_map(|l| l.windows(2)) {
            let e = w[1] - w[0];
            let den = cross(d, e);
            if den.abs() < 1e-9 {
                continue;
            }
            let (t, u) = (cross(w[0] - a, e) / den, cross(w[0] - a, d) / den);
            if (0. ..=1.).contains(&t) && (0. ..1.).contains(&u) {
                hits.push(a.lerp(b, t));
            }
        }
        hits
    }
}
fn closed(line: &[P]) -> Vec<P> {
    let mut v = line.to_vec();
    if v.first() != v.last() {
        v.extend(line.first());
    }
    v
}
/// The point between `a` and `b` that is closest to `p`.
fn near(p: P, a: P, b: P) -> P {
    let d = b - a;
    let len = d.dot(d);
    let t = if len > 0. { (p - a).dot(d) / len } else { 0. };
    a.lerp(b, t.clamp(0., 1.))
}
fn aims(p: &Params) -> bool {
    matches!(
        p.kind.unwrap_or(Kind::Fill),
        Kind::Fill | Kind::Motif | Kind::Tartan | Kind::Photo
    )
}
fn bends(p: &Params) -> bool {
    p.kind.unwrap_or(Kind::Fill) == Kind::Fill
}
fn fabric(d: &Document) -> (usize, Fabric) {
    let i = FABRICS.iter().position(|f| f.id == d.settings.fabric);
    (i.unwrap_or(0), FABRICS[i.unwrap_or(0)])
}
/// Degrees from just over −180 to 180.
pub(crate) fn half(deg: f64) -> f64 {
    let a = deg.rem_euclid(360.);
    if a > 180. { a - 360. } else { a }
}
/// The other half of a two-colour fade: the same outline, fading the other way.
pub(crate) fn twin(d: &Document, i: usize) -> Option<usize> {
    let fade = d.shapes[i].params.fill_fade();
    if fade == 0. {
        return None;
    }
    let bounds = |k: usize| shapes_bounds(std::slice::from_ref(&d.shapes[k]));
    let own = bounds(i);
    (0..d.shapes.len()).find(|&k| {
        let b = bounds(k);
        k != i
            && d.shapes[k].params.fill_fade() * fade < 0.
            && b.min.dist(own.min) < 0.1
            && b.max.dist(own.max) < 0.1
    })
}

impl Digitize {
    /// The spacing a method is normally sewn with, mm.
    pub fn usual(mode: usize, fabric: usize) -> f32 {
        let f = FABRICS.get(fabric).unwrap_or(&FABRICS[0]);
        (match mode {
            1 | 10 => f.satin_spacing,
            3 | 4 => 0.45,
            5 | 6 => 2.5,
            7 => 3.,
            11 => 0.4,
            _ => 0.4_f64.max(f.fill_spacing),
        }) as f32
    }
    /// Whether a method has rows that run in one direction.
    pub fn aims(mode: usize) -> bool {
        matches!(mode, 0 | 8 | 9)
    }
}

impl Layer {
    /// The thread a colour of the artwork is sewn with. Recolouring an object changes its
    /// threads, not the artwork.
    fn threads(&self, d: &Document) -> Vec<([u8; 3], Spool)> {
        let Some(first) = d.shapes.first() else {
            return vec![];
        };
        if self.inks.is_empty() {
            return vec![];
        }
        if d.shapes.iter().all(|s| s.color == first.color) {
            return vec![(first.color, self.inks[0].clone())];
        }
        let blocks = d.plan().blocks;
        if blocks.len() != self.inks.len() {
            return vec![];
        }
        let pairs = blocks.iter().map(|b| b.color).zip(self.inks.clone());
        pairs.collect()
    }
    /// Gives new stitches the threads that the same colours had before.
    pub(crate) fn rethread(&self, old: &Document, colors: Vec<Spool>) -> Vec<Spool> {
        let known = self.threads(old);
        let named = |rgb: [u8; 3]| {
            let old = known.iter().find(|(c, _)| *c == rgb).map(|(_, s)| s);
            old.or_else(|| self.inks.iter().find(|s| s.rgb == rgb))
                .cloned()
        };
        colors
            .into_iter()
            .map(|t| named(t.rgb).unwrap_or(t))
            .collect()
    }
    pub(crate) fn thread_of(&self, d: &Document, i: usize) -> [u8; 3] {
        let c = d.shapes[i].color;
        let all = self.threads(d);
        all.iter().find(|(k, _)| *k == c).map_or(c, |(_, s)| s.rgb)
    }
    /// The settings a shape is sewn with now.
    pub fn method(&self, i: usize) -> Result<Method> {
        let d = self.doc()?;
        let shape = d.shapes.get(i).context("找不到選取的圖形")?;
        let (cloth, f) = fabric(&d);
        let p = &shape.params;
        let mut ops = Digitize {
            fabric: cloth,
            overlap: d.settings.remove_overlaps,
            minimum: d.settings.min_stitch_mm,
            split: p.split.unwrap_or(7.),
            short: p.short_stitches_on(),
            ..Default::default()
        };
        let mut ink = self.thread_of(&d, i);
        let kind = p.kind.unwrap_or(Kind::Fill);
        ops.mode = match kind {
            Kind::Satin => 1,
            Kind::Run => 2,
            Kind::Contour if p.spiral == Some(true) => 3,
            Kind::Contour => 4,
            Kind::Blanket => 5,
            Kind::Cross => 6,
            Kind::Meander => 7,
            Kind::Motif => 8,
            Kind::Applique => 10,
            _ => 0,
        };
        if let Some(j) = twin(&d, i) {
            ops.mode = 9;
            let other = self.thread_of(&d, j);
            (ink, ops.second) = if p.fill_fade() > 0. {
                (ink, other)
            } else {
                (other, ink)
            };
            // The pair keeps its overlap, which is not a setting of the cloth.
            ops.overlap = true;
        }
        if let (8, Some(m)) = (ops.mode, &p.motif) {
            let line = |l: &Vec<(f64, f64)>| {
                let v: Vec<_> = l.iter().map(|(x, y)| format!("{x},{y}")).collect();
                v.join(" ")
            };
            ops.motif = m.iter().map(line).collect::<Vec<_>>().join(" / ");
        }
        ops.tile = p.tile.map_or(ops.tile, |t| t.0);
        let spacing = match ops.mode {
            1 | 10 => p.satin_spacing(&f),
            3 | 4 => p.contour_spacing(),
            5 => p.spacing_set().unwrap_or(2.5),
            6 => p.cross_cell(),
            7 => p.meander_spacing(),
            _ => p.fill_spacing(&f),
        };
        let pull = match ops.mode {
            1 | 10 => p.satin_pull(&f),
            _ => p.fill_pull(&f),
        };
        Ok(Method {
            style: Style {
                spacing: tidy(spacing),
                angle: half(p.fill_angle()).round() as i32,
                pull: tidy(pull),
                length: p.len_set().map_or(0., tidy),
                underlay: p.underlay_on(),
                mode: ops.mode.min(2),
                ..Default::default()
            },
            curved: p.guide.is_some(),
            ops,
            ink,
        })
    }
    /// Outlines, directions and end points of all shapes.
    pub fn faces(&self) -> Result<Vec<Face>> {
        Ok(self.doc()?.shapes.iter().map(Face::new).collect())
    }
    /// Where a shape is entered and left while nothing is set, if it can be told.
    pub fn trip(&self, i: usize) -> Option<[P; 2]> {
        let mut d = self.doc().ok()?;
        let rest: Vec<_> = (0..d.shapes.len()).filter(|k| *k != i).collect();
        if !rest.is_empty() {
            d.delete_many(&rest).ok()?;
        }
        let plan = d.plan();
        let mut runs = plan.blocks.iter().flat_map(|b| &b.runs);
        let first = runs.next()?;
        let last = runs.last().unwrap_or(first);
        Some([*first.pts.first()?, *last.pts.last()?])
    }
    /// Lets the rows of a shape follow a line: two points give one direction, more give a
    /// curve through all of them.
    pub fn steer(&self, i: usize, every: bool, line: &[P]) -> Result<Self> {
        ensure!(!self.locked, "請先解鎖物件");
        ensure!(
            line.len() >= 2 && line.windows(2).all(|w| w[0].dist(w[1]) > 1e-3),
            "方向線太短，請拉長一點"
        );
        let mut d = self.doc()?;
        ensure!(i < d.shapes.len(), "找不到選取的圖形");
        let mut set: Vec<usize> = if every {
            (0..d.shapes.len()).collect()
        } else {
            [i].into_iter().chain(twin(&d, i)).collect()
        };
        let curve = line.len() > 2;
        set.retain(|&k| {
            let s = &d.shapes[k];
            let usable = if curve {
                bends(&s.params)
            } else {
                aims(&s.params)
            };
            usable && matches!(s.geometry, Geometry::Fill { .. })
        });
        ensure!(!set.is_empty(), "這種針法會沿著形狀走，沒有固定走向");
        let path = smooth(line);
        for k in set {
            design::set_fill_line(&mut d.shapes[k], Some(&path));
        }
        self.rebuilt(&d)
    }
    /// Sets where on its outline a shape starts and ends, 0–1. None lets the program choose.
    pub fn ends(&self, i: usize, start: Option<f64>, end: Option<f64>) -> Result<Self> {
        ensure!(!self.locked, "請先解鎖物件");
        let mut d = self.doc()?;
        let p = &mut d.shapes.get_mut(i).context("找不到選取的圖形")?.params;
        (p.start, p.end) = (start, end);
        self.rebuilt(&d)
    }
    /// Cuts every shape the line crosses from side to side.
    pub fn cut(&self, a: P, b: P) -> Result<Self> {
        let all = self.doc()?.shapes.len();
        self.part(&(0..all).collect::<Vec<_>>(), [a, b])
    }
    pub(crate) fn part(&self, set: &[usize], line: [P; 2]) -> Result<Self> {
        ensure!(!self.locked, "請先解鎖物件");
        let mut d = self.doc()?;
        let count = d.shapes.len();
        ensure!(set.iter().all(|i| *i < count), "找不到選取的圖形");
        let missed = || anyhow!("這條線沒有切開圖形，請從圖形外面拉到另一側外面");
        d.knife(set, &line).map_err(|_| missed())?;
        let now = d.shapes.len();
        ensure!(now > count, missed());
        let mut out = self.rebuilt(&d)?;
        out.note = format!("已切割 · 可分別編輯 {now} 個圖形");
        Ok(out)
    }
}
fn tidy(v: f64) -> f32 {
    ((v * 1000.).round() / 1000.) as f32
}
/// A path through the points. Two points stay a straight line.
pub fn smooth(line: &[P]) -> SubPath {
    let n = line.len();
    let anchors = (0..n)
        .map(|i| {
            let p = line[i];
            if n == 2 {
                return Anchor {
                    p,
                    h_in: p,
                    h_out: p,
                };
            }
            let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)]);
            let d = (b - a) * (1. / 6.);
            Anchor {
                p,
                h_in: if i == 0 { p } else { p - d },
                h_out: if i + 1 == n { p } else { p + d },
            }
        })
        .collect();
    SubPath {
        anchors,
        closed: false,
    }
}

fn same_thread(a: Option<&Spool>, b: Option<&Spool>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let code = a.code == b.code || a.code.is_empty() || b.code.is_empty();
            a.rgb == b.rgb && code
        }
        _ => true,
    }
}
impl Project {
    /// Puts recalculated stitches in the place of an object. The machine stops for a thread
    /// change only where the thread really differs, and the next object keeps its own.
    pub fn replace(&mut self, i: usize, mut layer: Layer) {
        self.sync_colors();
        let sewn = |l: &&Layer| !l.points.is_empty();
        let old = &self.layers[i];
        if let Some(prev) = self.layers[..i].iter().rev().find(sewn) {
            let now = same_thread(prev.inks.last(), layer.inks.first());
            let before = same_thread(prev.inks.last(), old.inks.first());
            // A stop between equal threads that was there already stays.
            layer.color = !now || old.color && before;
        } else {
            layer.color = old.color;
        }
        let kept = same_thread(old.inks.last(), layer.inks.last());
        if let Some(next) = self.layers[i + 1..]
            .iter_mut()
            .find(|l| !l.points.is_empty())
            && !next.color
            && !kept
        {
            next.color = true;
        }
        self.layers[i] = layer;
        self.sync_colors();
    }
}

//! Local stitch alphabets. Only deliberately mapped runs are saved.
use crate::{
    dst::*,
    model::{Layer, Style},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use zigzag_core::formats::bx::BxFont;

#[derive(Serialize, Deserialize)]
struct Alphabet {
    letters: BTreeMap<char, Vec<Point>>,
    #[serde(default)]
    baseline: BTreeMap<char, f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    widths: BTreeMap<char, f32>,
}

pub fn library(layers: &[Layer]) -> Result<Vec<u8>> {
    with_widths(layers, BTreeMap::new())
}
pub(crate) fn with_widths(layers: &[Layer], widths: BTreeMap<char, f32>) -> Result<Vec<u8>> {
    let mut letters = BTreeMap::new();
    let mut baseline = BTreeMap::new();
    for l in layers {
        ensure!(l.name.chars().count() == 1, "請把每個物件命名為一個字");
        let key = l.name.chars().next().unwrap();
        baseline.insert(key, l.baseline);
        ensure!(
            !key.is_whitespace() && letters.insert(key, l.points.clone()).is_none(),
            "字元重複或空白"
        );
        ensure!(l.points.iter().any(|p| p.op == Kind::Sew), "沒有落針");
    }
    ensure!(!letters.is_empty(), "請先加入要對應的字形");
    let mut data = if widths.is_empty() {
        b"STF1\n"
    } else {
        b"STF2\n"
    }
    .to_vec();
    data.extend(serde_json::to_vec(&Alphabet {
        letters,
        baseline,
        widths,
    })?);
    Ok(data)
}
pub fn validate(data: &[u8]) -> bool {
    if let Some(bytes) = data
        .strip_prefix(b"STF1\n")
        .or_else(|| data.strip_prefix(b"STF2\n"))
    {
        return serde_json::from_slice::<Alphabet>(bytes).is_ok();
    }
    if data.starts_with(b"BX001") {
        return BxFont::parse(data, "BX").is_ok();
    }
    ttf_parser::Face::parse(data, 0).is_ok()
}
pub fn layout(text: &str, s: &Style, font: &[u8]) -> Result<Layer> {
    let curve = crate::edit::Baseline::new(s)?;
    let mut map = BTreeMap::new();
    let mut base = BTreeMap::new();
    let mut widths = BTreeMap::new();
    let mut metrics = BTreeMap::new();
    if let Some(data) = font
        .strip_prefix(b"STF1\n")
        .or_else(|| font.strip_prefix(b"STF2\n"))
    {
        let alphabet = serde_json::from_slice::<Alphabet>(data)?;
        map = alphabet.letters;
        base = alphabet.baseline;
        widths = alphabet.widths;
    } else {
        let bx = BxFont::parse(font, "BX")?;
        for ch in text.chars().filter(|c| !c.is_whitespace()) {
            let g = bx
                .glyphs
                .get(&ch)
                .with_context(|| format!("BX 缺字「{ch}」"))?;
            metrics.insert(ch, (bx.cap as f32, g.baseline as f32));
            let mut pts = vec![];
            for run in &g.runs {
                if let Some(&(x, y)) = run.first() {
                    if let Some(&Point { x, y, .. }) = pts.last() {
                        pts.push(Point::new(x, y, Kind::Trim))
                    }
                    pts.push(Point::new(x, y, Kind::Jump));
                    pts.extend(run.iter().map(|&(x, y)| Point::new(x, y, Kind::Sew)));
                }
            }
            map.insert(ch, pts);
        }
    }
    let mut points = vec![];
    let rows = text.lines().count();
    for (row, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let across = (row as f32 - (rows - 1) as f32 * 0.5) * (s.height + s.gap) * 10.;
        let mut items = vec![];
        let mut length = 0.;
        let h = s.height * 10.;
        for ch in line.chars() {
            if ch.is_whitespace() {
                length += h / 2.;
                items.push((vec![], h / 2.));
                continue;
            }
            let glyph = map.get(&ch).with_context(|| format!("字庫缺字「{ch}」"))?;
            ensure!(
                glyph
                    .iter()
                    .all(|p| p.x.unsigned_abs() <= 99999 && p.y.unsigned_abs() <= 99999),
                "字形座標超出限制"
            );
            let ink: Vec<_> = glyph.iter().filter(|p| p.op == Kind::Sew).collect();
            let min_x = ink.iter().map(|p| p.x).min().context("字形無落針")?;
            let max_x = ink.iter().map(|p| p.x).max().unwrap();
            let min_y = ink.iter().map(|p| p.y).min().unwrap();
            let max_y = ink.iter().map(|p| p.y).max().unwrap();
            let span = if max_y == min_y {
                (max_x - min_x).max(1)
            } else {
                max_y - min_y
            } as f32;
            let (span, origin) = metrics.get(&ch).copied().unwrap_or((span, min_y as f32));
            let scale = h / span;
            let percent = widths.get(&ch).copied().unwrap_or(100.);
            ensure!((25.0..=300.).contains(&percent), "「{ch}」字寬超出範圍");
            let sx = scale * (percent / 100.);
            let width = (max_x - min_x) as f32 * sx;
            let advance = if s.vertical { h } else { width.max(h * 0.2) };
            let at = |x, y| {
                (
                    ((x - min_x) as f32 * sx - width / 2.),
                    ((y as f32 - origin) * scale - h / 2.
                        + base.get(&ch).copied().unwrap_or(0.) * 10.),
                )
            };
            let mut pts = vec![];
            let (x, y) = at(0, 0);
            if !font.starts_with(b"BX001") {
                pts.push((x, y, Kind::Jump))
            }
            for p in glyph {
                let (x, y) = at(p.x, p.y);
                pts.push((x, y, p.op));
            }
            length += advance;
            items.push((pts, advance));
        }
        let gaps = (items.len() - 1) as f32;
        let limit = curve.as_ref().map_or(s.width, |c| s.width.min(c.length)) * 10.;
        let gap = if s.fit_gap && gaps > 0. {
            (s.gap * 10.).min(((limit - length) / gaps).max(0.))
        } else {
            s.gap * 10.
        };
        let total = length + gap * gaps;
        let ratio = (limit / total).min(1.);
        ensure!(
            ratio >= 1. || (s.fit_width && ratio * 100. >= s.minimum),
            "字庫排版過長"
        );
        let mut pos = -total / 2.;
        let align = match s.align {
            0 => -0.5,
            2 => 0.5,
            _ => 0.,
        };
        let axis = (curve.as_ref().map_or(limit, |c| c.length * 10.) - total * ratio) * align;
        for (pts, advance) in items {
            if let Some(&Point { x, y, .. }) = points.last()
                && !pts.is_empty()
            {
                points.push(Point::new(x, y, Kind::Trim))
            }
            for (x, y, op) in pts {
                let offset = pos + advance / 2.;
                let (a, b) = if let Some(c) = &curve {
                    let (cx, cy, t) = c.at(c.length * 0.5 + (offset * ratio + axis) / 10.);
                    let (u, v) = (libm::cosf(t), libm::sinf(t));
                    (
                        cx * 10. + x * ratio * u + (y - across) * v,
                        -cy * 10. - x * ratio * v + (y - across) * u,
                    )
                } else if s.vertical {
                    (x + across, (y - offset) * ratio - axis)
                } else {
                    ((x + offset) * ratio + axis, y - across)
                };
                ensure!(a.abs() <= 99999. && b.abs() <= 99999., "字形超出可用範圍");
                points.push(Point::new(a.round() as i32, b.round() as i32, op));
            }
            pos += advance + gap;
        }
    }
    ensure!(!points.is_empty(), "請輸入有字形的文字");
    let mut l = Layer::new(text, crate::finishing::restep(&points, 12., false)?);
    l.recipe = Some((text.to_owned(), s.clone()));
    l.font_id = Some(crc32fast::hash(font));
    l.x = s.x;
    l.y = s.y;
    l.note = "針跡字庫依字高縮放，請檢查針距與基線".into();
    Ok(l)
}
pub fn coverage(font: &[u8], text: &str) -> Result<String> {
    let keys: std::collections::BTreeSet<_> = text.chars().filter(|c| !c.is_whitespace()).collect();
    ensure!(!keys.is_empty(), "請輸入文字或先載入名單");
    let mut detail = String::new();
    let missing: Vec<_> = if let Some(data) = font
        .strip_prefix(b"STF1\n")
        .or_else(|| font.strip_prefix(b"STF2\n"))
    {
        let alphabet = serde_json::from_slice::<Alphabet>(data)?;
        detail = format!("字庫共 {} 字", alphabet.letters.len());
        keys.iter()
            .filter(|c| !alphabet.letters.contains_key(*c))
            .copied()
            .collect()
    } else if font.starts_with(b"BX001") {
        let bx = BxFont::parse(font, "BX")?;
        detail = format!(
            "{} · {} 字\n{} {}",
            bx.name,
            bx.glyphs.len(),
            bx.copyright.unwrap_or_default(),
            bx.usage.unwrap_or_default()
        );
        keys.iter()
            .filter(|c| !bx.glyphs.contains_key(*c))
            .copied()
            .collect()
    } else {
        let face = ttf_parser::Face::parse(font, 0).map_err(|_| anyhow::anyhow!("不支援的字型"))?;
        keys.iter()
            .copied()
            .filter(|c| face.glyph_index(*c).is_none())
            .collect()
    };
    Ok(format!(
        "檢查 {} 字，缺 {} 字　{}\n{}",
        keys.len(),
        missing.len(),
        missing.into_iter().collect::<String>(),
        detail
    ))
}

/// Explicit separators only. Keep internal pen-up travel, discard inter-letter jumps.
pub fn sections(points: &[Point], split: usize) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = None;
    let mut last = 0;
    let mut jumps = 0;
    let mut prev = (0, 0);
    for (i, p) in points.iter().enumerate() {
        if p.op == Kind::Sew {
            start.get_or_insert(i);
            last = i;
        }
        jumps = if p.op == Kind::Jump && (p.x, p.y) == prev {
            jumps + 1
        } else {
            0
        };
        if (p.op == Kind::Color || (split > 0 && (p.op == Kind::Trim || jumps >= split)))
            && let Some(a) = start.take()
        {
            ranges.push(a..last + 1);
        }
        if p.op != Kind::Trim {
            prev = (p.x, p.y);
        }
    }
    if let Some(a) = start {
        ranges.push(a..last + 1);
    }
    ranges
}
pub fn from_sampler(l: &Layer, text: &str, split: usize) -> Result<Vec<u8>> {
    ensure!(split <= 9, "連跳設定須為 0–9");
    let parts = sections(&l.points, split);
    from_groups(l, text, &parts)
}
/// Group neighbouring pen strokes without losing their internal trims and jumps.
pub fn from_groups(l: &Layer, text: &str, parts: &[std::ops::Range<usize>]) -> Result<Vec<u8>> {
    ensure!(
        parts.windows(2).all(|r| r[0].end <= r[1].start)
            && parts.iter().all(|r| l
                .points
                .get(r.clone())
                .is_some_and(|v| !v.is_empty() && v.iter().all(|p| p.op != Kind::Color))),
        "分字範圍重疊、跨換色或已失效"
    );
    ensure!(
        (1..=1000).contains(&parts.len()) && parts.len() == text.chars().count(),
        "字數須與字形段數相同，最多一千字"
    );
    let mut layers = Vec::new();
    for (ch, r) in text.chars().zip(parts) {
        let mut points = l.points[r.clone()].to_vec();
        ensure!(
            points.len() > 1
                && points
                    .iter()
                    .any(|p| p.op == Kind::Sew && (p.x, p.y) != (points[0].x, points[0].y)),
            "「{ch}」缺少有效落針"
        );
        let (x, y) = (points[0].x, points[0].y);
        for p in &mut points {
            p.x = p.x.checked_sub(x).context("字形超出範圍")?;
            p.y = p.y.checked_sub(y).context("字形超出範圍")?;
        }
        layers.push(Layer::new(&ch.to_string(), points));
    }
    let bytes = library(&layers)?;
    ensure!(bytes.len() <= 25_000_000, "字庫過大，請分批轉入");
    Ok(bytes)
}

/// Boundary is the first instruction on the right, in zero-based storage.
pub fn split_at(
    points: &[Point],
    range: std::ops::Range<usize>,
    boundary: usize,
) -> Result<[std::ops::Range<usize>; 2]> {
    let source = points.get(range.clone()).context("分字範圍已失效")?;
    ensure!(
        boundary > range.start
            && boundary < range.end
            && source.iter().all(|p| p.op != Kind::Color),
        "請選字內分界，不可跨換色"
    );
    let trim = |r: std::ops::Range<usize>| -> Result<std::ops::Range<usize>> {
        let mut ink = r.filter(|&i| points[i].op == Kind::Sew);
        let first = ink.next().context("分界兩側都要有落針")?;
        let last = ink.next_back().context("每個字至少需兩個落針")?;
        ensure!(
            points[first..=last]
                .iter()
                .any(|p| p.op == Kind::Sew && *p != points[first]),
            "分界兩側都需要不同位置的落針"
        );
        Ok(first..last + 1)
    };
    Ok([trim(range.start..boundary)?, trim(boundary..range.end)?])
}

pub struct FontMerge {
    base: Alphabet,
    extra: Alphabet,
    pub conflicts: Vec<(char, bool)>,
    pub additions: usize,
}
impl FontMerge {
    pub fn inspect(first: &[u8], second: &[u8]) -> Result<Self> {
        let parse = |data: &[u8]| -> Result<Alphabet> {
            ensure!(data.len() <= 25_000_000, "單份字庫上限 25 MB");
            let bytes = data
                .strip_prefix(b"STF1\n")
                .or_else(|| data.strip_prefix(b"STF2\n"))
                .context("請選 Stitch Design 字庫")?;
            let font: Alphabet = serde_json::from_slice(bytes)?;
            ensure!(!font.letters.is_empty(), "空字庫");
            for (ch, points) in &font.letters {
                ensure!(
                    !ch.is_control()
                        && !ch.is_whitespace()
                        && points.len() <= MAX
                        && points.iter().any(|q| q.op == Kind::Sew)
                        && points
                            .iter()
                            .all(|q| q.x.unsigned_abs() <= 99999 && q.y.unsigned_abs() <= 99999)
                        && (-50.0..=50.).contains(font.baseline.get(ch).unwrap_or(&0.))
                        && (25.0..=300.).contains(font.widths.get(ch).unwrap_or(&100.)),
                    "字形或排版參數無效「{ch}」"
                );
            }
            Ok(font)
        };
        let base = parse(first)?;
        let extra = parse(second)?;
        let conflicts: Vec<_> = extra
            .letters
            .keys()
            .filter(|c| base.letters.contains_key(c))
            .map(|&c| (c, false))
            .collect();
        let additions = extra.letters.len() - conflicts.len();
        Ok(Self {
            base,
            extra,
            conflicts,
            additions,
        })
    }
    pub fn open(first: &std::path::Path, second: &std::path::Path) -> Result<Self> {
        for p in [first, second] {
            let meta = std::fs::metadata(p)?;
            ensure!(
                meta.is_file() && meta.len() <= 25_000_000,
                "請選取不超過 25 MB 的字庫"
            );
        }
        Self::inspect(&std::fs::read(first)?, &std::fs::read(second)?)
    }
    pub fn comparison(&self, ch: char) -> Option<[&[Point]; 2]> {
        Some([self.base.letters.get(&ch)?, self.extra.letters.get(&ch)?])
    }
    pub fn export(&self) -> Result<Vec<u8>> {
        let mut output = Alphabet {
            letters: BTreeMap::new(),
            baseline: BTreeMap::new(),
            widths: BTreeMap::new(),
        };
        for source in [&self.base, &self.extra] {
            for (&ch, pts) in &source.letters {
                if output.letters.contains_key(&ch)
                    && !self
                        .conflicts
                        .binary_search_by_key(&ch, |k| k.0)
                        .is_ok_and(|i| self.conflicts[i].1)
                {
                    continue;
                }
                output.letters.insert(ch, pts.clone());
                output
                    .baseline
                    .insert(ch, *source.baseline.get(&ch).unwrap_or(&0.));
                output
                    .widths
                    .insert(ch, *source.widths.get(&ch).unwrap_or(&100.));
            }
        }
        let mut out = b"STF2\n".to_vec();
        serde_json::to_writer(&mut out, &output)?;
        ensure!(out.len() <= 25_000_000, "合併後超過 25 MB");
        Ok(out)
    }
}

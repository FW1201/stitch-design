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
}

pub fn library(layers: &[Layer]) -> Result<Vec<u8>> {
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
    let mut data = b"STF1\n".to_vec();
    data.extend(serde_json::to_vec(&Alphabet { letters, baseline })?);
    Ok(data)
}
pub fn validate(data: &[u8]) -> bool {
    if let Some(bytes) = data.strip_prefix(b"STF1\n") {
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
    if let Some(data) = font.strip_prefix(b"STF1\n") {
        let alphabet = serde_json::from_slice::<Alphabet>(data)?;
        map = alphabet.letters;
        base = alphabet.baseline;
    } else {
        let bx = BxFont::parse(font, "BX")?;
        for ch in text.chars().filter(|c| !c.is_whitespace()) {
            let g = bx
                .glyphs
                .get(&ch)
                .with_context(|| format!("BX 缺字「{ch}」"))?;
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
            let scale = h / if max_y == min_y {
                (max_x - min_x).max(1)
            } else {
                max_y - min_y
            } as f32;
            let width = (max_x - min_x) as f32 * scale;
            let advance = if s.vertical { h } else { width.max(h * 0.2) };
            let at = |x, y| {
                (
                    ((x - min_x) as f32 * scale - width / 2.),
                    ((y - min_y) as f32 * scale - h / 2.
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
    let mut l = Layer::new(text, points);
    l.recipe = Some((text.to_owned(), s.clone()));
    l.font_id = Some(crc32fast::hash(font));
    l.x = s.x;
    l.y = s.y;
    l.note = "針跡字庫依字高縮放，請檢查針距與基線".into();
    Ok(l)
}

use crate::dst::*;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write as _,
    fs,
    io::{Read, Write},
    path::Path,
};
use zigzag_core::{document::Document, formats, trace};
pub const FONT: &[u8] = include_bytes!("../assets/NotoSansTC-Regular.otf");
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Style {
    pub height: f32,
    pub gap: f32,
    pub width: f32,
    pub minimum: f32,
    pub vertical: bool,
    pub fit_gap: bool,
    pub fit_width: bool,
    pub spacing: f32,
    pub angle: i32,
    pub underlay: bool,
    pub mode: usize,
    pub pull: f32,
    pub x: i32,
    pub y: i32,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            height: 13.,
            gap: 1.,
            width: 80.,
            minimum: 65.,
            vertical: false,
            fit_gap: true,
            fit_width: true,
            spacing: 0.4,
            angle: 30,
            underlay: true,
            mode: 0,
            pull: 0.1,
            x: 0,
            y: 0,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Layer {
    pub name: String,
    pub points: Vec<Point>,
    pub x: i32,
    pub y: i32,
    pub color: bool,
    pub source: Option<String>,
    pub original: Option<Vec<u8>>,
    pub note: String,
}
impl Layer {
    pub fn new(name: &str, points: Vec<Point>) -> Self {
        Self {
            name: name.into(),
            points,
            x: 0,
            y: 0,
            color: false,
            source: None,
            original: None,
            note: String::new(),
        }
    }
    pub fn svg(name: &str, svg: String) -> Result<Self> {
        ensure!(svg.len() <= 8_000_000, "圖案過大");
        let doc = Document::from_svg(&svg, "ART", None).context("SVG 無法解析")?;
        let design = doc.plan();
        ensure!(
            design
                .blocks
                .iter()
                .flat_map(|b| &b.runs)
                .flat_map(|r| &r.pts)
                .all(|p| p.x.abs() < 10000. && p.y.abs() < 10000.),
            "圖案範圍異常，請先縮小"
        );
        let mut points = vec![];
        for c in formats::dst::stream(&design) {
            use formats::Op;
            let op = match c.op {
                Op::Stitch => Kind::Sew,
                Op::Jump => Kind::Jump,
                Op::Trim => Kind::Trim,
                Op::ColorChange => Kind::Color,
                Op::End => continue,
            };
            points.push(Point::new(c.x as i32, -(c.y as i32), op));
        }
        ensure!(
            points.len() <= MAX && points.iter().any(|p| p.op == Kind::Sew),
            "沒有可用的落針或圖形過於複雜"
        );
        let mut layer = Self::new(name, points);
        layer.source = Some(svg);
        if !design.notes.is_empty() {
            layer.note = format!("打版引擎有 {} 項提示，請檢查針跡", design.notes.len())
        }
        Ok(layer)
    }
    pub fn import(path: &Path, width: f64, colors: u32, white: bool) -> Result<Self> {
        ensure!(fs::metadata(path)?.len() <= 25_000_000, "來源檔超過 25 MB");
        let bytes = fs::read(path)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.to_ascii_lowercase().ends_with(".dst") {
            let old = read(&bytes)?;
            let mut layer = Self::new(&name, old.points);
            let s = stats(&layer.points);
            layer.note = format!(
                "ST {}  CO {}  ·  {}",
                old.reported[0],
                old.reported[1],
                if old.reported[2..] != s.bounds {
                    "檔頭範圍有差異，依實際路徑"
                } else {
                    "尺寸相符"
                }
            );
            layer.original = Some(bytes);
            return Ok(layer);
        }
        let svg = if name.to_ascii_lowercase().ends_with(".svg") {
            String::from_utf8(bytes)?
        } else {
            trace::trace_bytes(
                &bytes,
                &trace::TraceOptions {
                    width_mm: width,
                    colors,
                    remove_background: white,
                    ..Default::default()
                },
            )
            .context("無法描圖，請改用清晰的圖案")?
            .svg
        };
        Self::svg(&name, svg)
    }
}
struct Outline(String);
impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "M{x} {y}");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "L{x} {y}");
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let _ = write!(self.0, "Q{a} {b} {x} {y}");
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let _ = write!(self.0, "C{a} {b} {c} {d} {x} {y}");
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}
pub fn lettering(text: &str, s: &Style, font: &[u8]) -> Result<Layer> {
    let text = text.trim();
    ensure!(
        !text.is_empty() && text.chars().count() <= 100,
        "請輸入 1 至 100 字"
    );
    ensure!(
        (3.0..=100.).contains(&s.height)
            && (3.0..=500.).contains(&s.width)
            && (0.0..=30.).contains(&s.gap)
            && (30.0..=100.).contains(&s.minimum)
            && s.mode <= 2
            && (0.2..=2.).contains(&s.spacing),
        "排版設定錯誤"
    );
    if font.starts_with(b"STF1\n") || font.starts_with(b"BX001") {
        return crate::glyph::layout(text, s, font);
    }
    let face = ttf_parser::Face::parse(font, 0).map_err(|_| anyhow::anyhow!("字型格式不符"))?;
    let scale = s.height / face.units_per_em() as f32;
    let mut body = String::new();
    let mut notes = vec![];
    let mut w = 0f32;
    let mut h = 0f32;
    for (line_no, line) in text.lines().enumerate() {
        let mut glyphs = vec![];
        for ch in line.chars() {
            let id = face
                .glyph_index(ch)
                .with_context(|| format!("缺字「{ch}」"))?;
            let mut outline = Outline(String::new());
            if !ch.is_whitespace() {
                ensure!(
                    face.outline_glyph(id, &mut outline).is_some(),
                    "字形無輪廓「{ch}」"
                )
            }
            let advance = if s.vertical {
                s.height
            } else {
                face.glyph_hor_advance(id).unwrap_or(face.units_per_em()) as f32 * scale
            };
            glyphs.push((outline.0, advance));
        }
        let len = glyphs.iter().map(|p| p.1).sum::<f32>();
        let gaps = glyphs.len().saturating_sub(1) as f32;
        let mut gap = s.gap;
        if s.fit_gap && gaps > 0. && len + gap * gaps > s.width {
            gap = ((s.width - len) / gaps).max(0.);
            notes.push(format!("字距 {gap:.1} mm"));
        }
        let ratio = (s.width / (len + gap * gaps).max(0.01)).min(1.);
        if ratio < 1. {
            ensure!(
                s.fit_width && ratio * 100. >= s.minimum,
                "字串過長，需壓至 {:.0}%，請調整字高或換行",
                ratio * 100.
            );
            notes.push(format!("縮至 {:.0}%", ratio * 100.));
        }
        let mut pos = 0.;
        let offset = line_no as f32 * (s.height + s.gap);
        for (i, (d, advance)) in glyphs.iter().enumerate() {
            let (x, y, sx, sy) = if s.vertical {
                (
                    offset,
                    (pos + s.height * 0.88) * ratio,
                    scale,
                    -scale * ratio,
                )
            } else {
                (pos * ratio, offset + s.height * 0.88, scale * ratio, -scale)
            };
            let mode = ["fill", "satin", "run"][s.mode];
            let paint = if s.mode == 2 {
                "fill='none' stroke='#217fa8' stroke-width='0.3'"
            } else {
                "fill='#217fa8'"
            };
            if !d.is_empty() {
                write!(
                    body,
                    "<path id='g{line_no}k{i}_{mode}_s={}_a={}_u={}_pc={}' {paint} transform='translate({x} {y}) scale({sx} {sy})' d='{d}'/>",
                    s.spacing, s.angle, s.underlay as u8, s.pull
                )?
            }
            pos += advance + gap;
        }
        w = w.max((len + gaps * gap) * ratio);
        h = offset + s.height;
    }
    if s.vertical {
        std::mem::swap(&mut w, &mut h)
    }
    let mut layer = Layer::svg(
        text,
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{w}mm' height='{h}mm' viewBox='0 0 {w} {h}'>{body}</svg>"
        ),
    )?;
    layer.x = s.x;
    layer.y = s.y;
    if !layer.note.is_empty() {
        notes.push(layer.note)
    }
    layer.note = notes.join(" · ");
    Ok(layer)
}
pub fn combine(layers: &[Layer]) -> Result<Vec<Point>> {
    let mut pts = vec![];
    for l in layers {
        ensure!(
            l.x.unsigned_abs() <= 10000 && l.y.unsigned_abs() <= 10000,
            "物件位置無效"
        );
        if l.points.is_empty() {
            continue;
        }
        if !pts.is_empty() {
            let last: Point = *pts.last().unwrap();
            if last.op != Kind::Trim {
                pts.push(Point::new(last.x, last.y, Kind::Trim))
            }
            if l.color {
                pts.push(Point::new(last.x, last.y, Kind::Color))
            }
        }
        if l.x != 0 || l.y != 0 || !pts.is_empty() {
            pts.push(Point::new(l.x, l.y, Kind::Jump))
        }
        for p in &l.points {
            ensure!(
                p.x.unsigned_abs() <= 99999 && p.y.unsigned_abs() <= 99999,
                "座標無效"
            );
            pts.push(Point::new(p.x + l.x, p.y + l.y, p.op));
        }
        ensure!(pts.len() <= MAX, "合併後指令超出上限");
    }
    Ok(pts)
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Row {
    pub hold: bool,
    pub code: String,
    pub name: String,
    pub id: String,
    pub done: bool,
    pub issue: String,
    pub selected: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub version: u8,
    pub style: Style,
    pub layers: Vec<Layer>,
    pub rows: Vec<Row>,
    pub hoop: [f32; 2],
    pub trim: usize,
    pub print_id: bool,
    pub custom: bool,
}
impl Default for Project {
    fn default() -> Self {
        Self {
            version: 1,
            style: Style::default(),
            layers: vec![],
            rows: vec![],
            hoop: [100., 60.],
            trim: 4,
            print_id: false,
            custom: false,
        }
    }
}
impl Project {
    pub fn save(&self, path: &Path, template: bool) -> Result<()> {
        let empty = Self {
            style: self.style.clone(),
            hoop: self.hoop,
            trim: self.trim,
            print_id: self.print_id,
            ..Default::default()
        };
        let json = serde_json::to_vec(if template { &empty } else { self })?;
        ensure!(json.len() <= 64_000_000, "專案過大");
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        z.start_file("project.json", zip::write::SimpleFileOptions::default())?;
        z.write_all(&json)?;
        let data = z.finish()?.into_inner();
        crate::transfer::save_new(path, &data)?;
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        let mut z = zip::ZipArchive::new(fs::File::open(path)?)?;
        let file = z.by_name("project.json")?;
        ensure!(file.size() <= 64_000_000, "專案過大");
        let p: Self = serde_json::from_reader(file.take(64_000_001))?;
        ensure!(
            p.version == 1 && p.style.mode < 3 && (1..=9).contains(&p.trim),
            "不支援此版本或設定"
        );
        combine(&p.layers)?;
        Ok(p)
    }
    pub fn output(&self, code: &str) -> Result<Vec<u8>> {
        let pts = combine(&self.layers)?;
        let data = encode(&pts, code, self.trim)?;
        ensure!(
            stats(&read(&data)?.points).fits(self.hoop[0], self.hoop[1]),
            "路徑超出可繡區"
        );
        Ok(data)
    }
}

use crate::{dst::*, production::*};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write as _,
    fs,
    io::{Read, Write},
    path::Path,
};
use zigzag_core::{document::Document, formats, trace};
pub static FONT: &[u8] = include_bytes!("../assets/NotoSansTC-Regular.otf");
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Style {
    pub length: f32,
    pub arc: f32,
    pub path: String,
    pub align: u8,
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
            length: 0.,
            height: 13.,
            arc: 0.,
            path: String::new(),
            align: 1,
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
fn level(v: &f64) -> bool {
    *v == 0.
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Layer {
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub group: u32,
    #[serde(default)]
    pub inks: Vec<Spool>,
    #[serde(default)]
    pub link: Link,
    #[serde(default)]
    pub line: Option<Line>,
    #[serde(default)]
    pub raster: Option<Vec<u8>>,
    #[serde(default)]
    pub reusable: bool,
    #[serde(default)]
    pub font_id: Option<u32>,
    #[serde(default)]
    pub recipe: Option<(String, Style)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_transform: Option<[f64; 4]>,
    #[serde(default)]
    pub baseline: f32,
    /// How far the object has been turned to the left, in degrees.
    #[serde(default, skip_serializing_if = "level")]
    pub spin: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<crate::turning::Turn>,
    #[serde(default)]
    pub modified: bool,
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
            locked: false,
            hidden: false,
            inks: vec![],
            group: 0,
            link: Link::Trim,
            line: None,
            name: name.into(),
            recipe: None,
            text_transform: None,
            raster: None,
            reusable: false,
            font_id: None,
            baseline: 0.,
            spin: 0.,
            turn: None,
            modified: false,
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
        layer.use_design_colors(&design);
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
        let legacy = matches!(
            path.extension()
                .and_then(|v| v.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "pxp" | "pfd"
        );
        if legacy || name.to_ascii_lowercase().ends_with(".dst") {
            let bytes = if legacy {
                crate::atelier::embedded(&bytes)?
            } else {
                bytes
            };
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
            if legacy {
                layer.note.push_str(" · 僅取出內嵌 DST，保留原始舊檔");
            }
            layer.original = Some(bytes);
            return Ok(layer);
        }
        if name.to_ascii_lowercase().ends_with(".svg") {
            let svg = String::from_utf8(bytes)?;
            if crate::artwork::complex(&svg)? {
                let mut l = Self::trace_raster(
                    &name,
                    crate::artwork::render(&svg)?,
                    width,
                    colors,
                    white,
                    0.5,
                )?;
                l.note = "SVG 特效已轉為圖像重新分色，請核對預覽".into();
                return Ok(l);
            }
            return crate::artwork::vector(&name, svg);
        }
        Self::trace_raster(&name, bytes, width, colors, white, 0.5)
    }
    pub fn trace_raster(
        name: &str,
        bytes: Vec<u8>,
        width: f64,
        colors: u32,
        white: bool,
        speckle: f64,
    ) -> Result<Self> {
        Self::trace_with(
            name,
            bytes,
            trace::TraceOptions {
                width_mm: width,
                speckle_mm: speckle,
                colors,
                remove_background: white,
                ..Default::default()
            },
        )
    }
    pub fn trace_with(name: &str, bytes: Vec<u8>, opts: trace::TraceOptions) -> Result<Self> {
        let svg = trace::trace_bytes(&bytes, &opts)
            .context("無法描圖，請改用清晰的圖案")?
            .svg;
        let mut l = Self::svg(name, svg)?;
        l.raster = Some(bytes);
        Ok(l)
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
    if font.starts_with(b"STF1\n") || font.starts_with(b"STF2\n") || font.starts_with(b"BX001") {
        return crate::glyph::layout(text, s, font);
    }
    let face = ttf_parser::Face::parse(font, 0).map_err(|_| anyhow::anyhow!("字型格式不符"))?;
    let curve = crate::edit::Baseline::new(s)?;
    let max_len = curve.as_ref().map_or(s.width, |c| c.length.min(s.width));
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
        if s.fit_gap && gaps > 0. && len + gap * gaps > max_len {
            gap = ((max_len - len) / gaps).max(0.);
            notes.push(format!("字距 {gap:.1} mm"));
        }
        let ratio = (max_len / (len + gap * gaps).max(0.01)).min(1.);
        if ratio < 1. {
            ensure!(
                s.fit_width && ratio * 100. >= s.minimum,
                "字串過長，需壓至 {:.0}%，請調整字高或換行",
                ratio * 100.
            );
            notes.push(format!("縮至 {:.0}%", ratio * 100.));
        }
        let mut pos = 0.;
        let line_size = (len + gaps * gap) * ratio;
        let factor = match s.align {
            0 => 0.,
            2 => 1.,
            _ => 0.5,
        };
        let offset_along = (curve.as_ref().map_or(max_len, |c| c.length) - line_size) * factor;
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
            let transform = if let Some(c) = &curve {
                let mid = *advance * ratio * 0.5;
                let (cx, cy, angle) = c.at(offset_along + x + mid);
                // Compose the glyph matrix here, avoiding OS-specific SVG rotate math.
                // Stabilize to far below a single DST step before planning stitches.
                let (sn, cs) = (libm::sinf(angle), libm::cosf(angle));
                let base = s.height * 0.38 + offset;
                let (tx, ty) = (cx - mid * cs - base * sn, cy - mid * sn + base * cs);
                format!(
                    "matrix({:.8} {:.8} {:.8} {:.8} {tx:.5} {ty:.5})",
                    cs * sx,
                    sn * sx,
                    -sn * sy,
                    cs * sy
                )
            } else {
                let (x, y) = if s.vertical {
                    (x, y + offset_along)
                } else {
                    (x + offset_along, y)
                };
                format!("translate({x} {y}) scale({sx} {sy})")
            };
            let len = if s.length == 0. {
                String::new()
            } else {
                ensure!((0.5..=10.).contains(&s.length), "針距超出範圍");
                format!("_l={}", s.length)
            };
            let mode = ["fill", "satin", "run"][s.mode];
            // A 30° fill puts vertical underlay turns exactly at ZigZag's
            // 3 mm split boundary. Keep the standard 1.5 mm row pitch just
            // below that tie (1e-9 mm), so CPU rounding cannot add a stitch.
            // Only new fill lettering uses this. Leave imported paths alone.
            let pitch = if s.mode == 0 && s.underlay {
                "_us=1.499999999"
            } else {
                ""
            };
            let paint = if s.mode == 2 {
                "fill='none' stroke='#217fa8' stroke-width='0.3'"
            } else {
                "fill='#217fa8'"
            };
            if !d.is_empty() {
                write!(
                    body,
                    "<path id='g{line_no}k{i}_{mode}_s={}_a={}_u={}{pitch}_pc={}{len}' {paint} transform='{transform}' d='{d}'/>",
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
    layer.font_id = Some(crc32fast::hash(font));
    layer.recipe = Some((text.to_owned(), s.clone()));
    layer.x = s.x;
    layer.y = s.y;
    if !layer.note.is_empty() {
        notes.push(layer.note)
    }
    layer.note = notes.join(" · ");
    Ok(layer)
}
pub fn combine(layers: &[Layer]) -> Result<Vec<Point>> {
    route(layers, &Profile::default())
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Row {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_rgb: String,
    #[serde(default)]
    pub layout: Option<Style>,
    #[serde(default)]
    pub line: usize,
    pub hold: bool,
    pub code: String,
    pub name: String,
    pub id: String,
    pub done: bool,
    pub issue: String,
    pub selected: bool,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    #[serde(default)]
    pub profile: Profile,
    #[serde(default)]
    pub batch_spool: Option<Spool>,
    #[serde(default)]
    pub external_font: Option<u32>,
    /// The name of that font on the computer where it was chosen, to find it again.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font_label: String,
    #[serde(default)]
    pub threads: Vec<([u8; 3], String)>,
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
            version: 4,
            profile: Profile::default(),
            batch_spool: None,
            external_font: None,
            font_label: String::new(),
            threads: vec![],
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
        crate::transfer::save_new(path, &self.package(template)?)
    }
    /// Verify that the reader accepts the archive before replacing a working file.
    pub fn checked_package(&self, template: bool) -> Result<Vec<u8>> {
        let data = self.package(template)?;
        Self::read_archive(std::io::Cursor::new(&data), template)?;
        Ok(data)
    }
    pub fn package(&self, template: bool) -> Result<Vec<u8>> {
        let mut clean = self.style.clone();
        clean.path.clear();
        let mut reusable = vec![];
        if template {
            for l in &self.layers {
                if !l.reusable {
                    continue;
                }
                ensure!(
                    l.original.is_none() && l.recipe.is_none() && !l.modified,
                    "只有共用向量圖案可以加入範本"
                );
                let mut art = Layer::new("共用圖案", l.points.clone());
                art.x = l.x;
                art.y = l.y;
                art.color = l.color;
                art.reusable = true;
                reusable.push(art);
            }
        }
        let mut config = self.profile.clone();
        config.title.clear();
        config.author.clear();
        config.notes.clear();
        let empty = Self {
            profile: config,
            layers: reusable,
            style: clean,
            hoop: self.hoop,
            trim: self.trim,
            print_id: self.print_id,
            ..Default::default()
        };
        let project = if template { &empty } else { self };
        let json = serde_json::to_vec(project)?;
        ensure!(json.len() <= 64_000_000, "專案過大");
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        z.start_file("project.json", zip::write::SimpleFileOptions::default())?;
        z.write_all(&json)?;
        let data = z.finish()?.into_inner();
        Ok(data)
    }
    pub fn load(path: &Path) -> Result<Self> {
        Self::read_archive(
            fs::File::open(path)?,
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("stitchtemplate")),
        )
    }
    /// Validate an in-memory project using the same limits as a selected file.
    pub fn from_package(bytes: &[u8]) -> Result<Self> {
        Self::read_archive(std::io::Cursor::new(bytes), false)
    }
    pub(crate) fn read_archive(
        source: impl std::io::Read + std::io::Seek,
        template: bool,
    ) -> Result<Self> {
        let mut z = zip::ZipArchive::new(source)?;
        let file = z.by_name("project.json")?;
        ensure!(file.size() <= 64_000_000, "專案過大");
        let mut p: Self = serde_json::from_reader(file.take(64_000_001))?;
        ensure!(
            (1..=4).contains(&p.version)
                && std::iter::once(&p.style)
                    .chain(
                        p.layers
                            .iter()
                            .filter_map(|l| l.recipe.as_ref().map(|(_, s)| s))
                    )
                    .chain(p.rows.iter().filter_map(|r| r.layout.as_ref()))
                    .all(|s| s.mode < 3 && s.align <= 2)
                && (1..=9).contains(&p.trim),
            "不支援此版本或設定"
        );
        ensure!(
            p.hoop
                .iter()
                .all(|v| v.is_finite() && *v > 0. && *v <= 1000.)
                && p.rows.len() <= 10000,
            "繡框或名單無效"
        );
        if template {
            p.rows.clear();
            p.threads.clear();
            p.external_font = None;
            p.font_label.clear();
            p.batch_spool = None;
            p.profile.author.clear();
            p.profile.title.clear();
            p.profile.notes.clear();
            p.custom = false;
            for l in &mut p.layers {
                ensure!(
                    l.reusable
                        && l.recipe.is_none()
                        && l.original.is_none()
                        && l.source.is_none()
                        && l.raster.is_none(),
                    "範本包含未核可的來源物件"
                );
                l.inks.clear();
                l.line = None;
                l.name = "共用圖案".into();
                l.note.clear();
            }
        }
        if p.version < 3 {
            p.sync_colors();
        }
        p.version = 4;
        p.profile.validate()?;
        ensure!(
            p.layers
                .iter()
                .flat_map(|l| l.inks.iter())
                .chain(p.batch_spool.iter())
                .all(Spool::valid),
            "繡線資料異常"
        );
        combine(&p.layers)?;
        Ok(p)
    }
    pub fn output(&self, code: &str) -> Result<Vec<u8>> {
        self.check_schedule(&self.layers)?;
        let pts = self.planned(&self.layers)?;
        let data = encode(&pts, code, self.trim)?;
        self.profile.check_path(&read(&data)?.points, self.hoop)?;
        Ok(data)
    }
}

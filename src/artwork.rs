//! Deliberate conversions only. Native vector import and rendered artwork stay distinct.
use crate::{dst::*, model::*};
use anyhow::{Context, Result, ensure};
use resvg::{tiny_skia, usvg};
use std::{
    fs,
    path::{Path, PathBuf},
};
use zigzag_core::{photo, trace};
pub fn complex(svg: &str) -> Result<bool> {
    ensure!(svg.len() <= 8_000_000, "SVG 過大");
    let xml = roxmltree::Document::parse(svg).context("無法解析 SVG")?;
    let mut flat = false;
    for node in xml.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        ensure!(
            !matches!(tag, "image" | "feImage" | "script" | "foreignObject"),
            "請先將連結圖片或嵌入物件輸出為 PNG"
        );
        ensure!(tag != "text", "SVG 文字請先轉輪廓或匯出 PNG，避免缺字");
        if matches!(
            tag,
            "linearGradient" | "radialGradient" | "pattern" | "mask" | "clipPath" | "filter"
        ) {
            flat = true
        }
    }
    Ok(flat)
}
pub fn render(svg: &str) -> Result<Vec<u8>> {
    complex(svg)?;
    let mut opt = usvg::Options::default();
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    opt.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_str(svg, &opt).context("無法轉換 SVG")?;
    let size = tree.size();
    let scale = 960. / size.width().max(size.height());
    let w = (size.width() * scale).round() as u32;
    let h = (size.height() * scale).round() as u32;
    ensure!(w >= 4 && h >= 4, "圖形比例過於狹長");
    let mut pix = tiny_skia::Pixmap::new(w, h).context("無法建立預覽")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pix.as_mut(),
    );
    let mut out = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(
        &mut out,
        &pix.take_demultiplied(),
        w,
        h,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )?;
    Ok(out.into_inner())
}
#[derive(Clone, Debug, PartialEq)]
pub struct ImageMode {
    pub mode: usize,
    pub threshold: u8,
    pub dark: bool,
    pub spacing: f64,
    pub angle: f64,
    pub contrast: f64,
    pub trim: [u32; 4],
    pub bright: f64,
    pub saturation: f64,
}
impl Default for ImageMode {
    fn default() -> Self {
        Self {
            mode: 0,
            threshold: 128,
            dark: false,
            spacing: 1.6,
            angle: 0.,
            contrast: 0.,
            trim: [0; 4],
            bright: 0.,
            saturation: 0.,
        }
    }
}
impl ImageMode {
    pub fn convert(&self, name: &str, bytes: &[u8], opts: &trace::TraceOptions) -> Result<Layer> {
        let img = trace::Image::decode(bytes).context("圖片解碼失敗")?;
        let (w, h) = img.size();
        let [l, t, r, b] = self.trim;
        ensure!(
            self.trim.iter().all(|v| *v < 100) && l + r < 100 && t + b < 100,
            "裁切後沒有畫面"
        );
        let crop = [l * w / 100, t * h / 100, w - r * w / 100, h - b * h / 100];
        ensure!(
            crop[2] - crop[0] >= 4 && crop[3] - crop[1] >= 4,
            "裁切後尺寸太小"
        );
        let image = img.edited(
            trace::ImageEdits {
                crop: Some(crop),
                brightness: self.bright,
                saturation: self.saturation,
                hue: 0.,
            },
            None,
        )?;
        let svg = match self.mode {
            0 => {
                trace::trace(&image, opts)
                    .context("沒有色塊，請調整去白或細節")?
                    .svg
            }
            1..=3 => {
                let sketch = trace::sketch(
                    &image,
                    &trace::LineFinder::new(
                        [
                            trace::LineMethod::Canny,
                            trace::LineMethod::Dog,
                            trace::LineMethod::Xdog,
                        ][self.mode - 1],
                        opts.detail,
                    ),
                );
                trace::trace_lines(
                    &sketch,
                    opts,
                    trace::LineDrawing {
                        threshold: self.threshold,
                        satin_mm: None,
                    },
                )
                .context("找不到邊線，請降低去雜點或調整閾值")?
                .svg
            }
            4 => {
                photo::flash(
                    &image,
                    &photo::FlashOptions {
                        width_mm: opts.width_mm,
                        spacing_mm: self.spacing,
                        angle: self.angle,
                        contrast: self.contrast,
                        dark_fabric: self.dark,
                        remove_background: opts.remove_background,
                        thread: if self.dark {
                            photo::LIGHT_THREAD
                        } else {
                            photo::FlashOptions::default().thread
                        },
                        ..Default::default()
                    },
                )
                .context("明暗繡失敗，請調整去背或尺寸")?
                .svg
            }
            _ => anyhow::bail!("不支援這個模式"),
        };
        let mut l = Layer::svg(name, svg)?;
        l.raster = Some(bytes.to_vec());
        Ok(l)
    }
}
pub fn alphabet(files: &[PathBuf]) -> Result<Vec<u8>> {
    ensure!(
        !files.is_empty() && files.len() <= 1000,
        "請選擇 1–1000 個已授權的單字 DST"
    );
    let mut layers = vec![];
    let mut total = 0;
    for f in files {
        let stem = f
            .file_stem()
            .and_then(|s| s.to_str())
            .context("字形檔名錯誤")?;
        let ch = if let Some(n) = stem.strip_prefix("U+") {
            u32::from_str_radix(n, 16).ok().and_then(char::from_u32)
        } else {
            stem.chars().next().filter(|_| stem.chars().count() == 1)
        }
        .with_context(|| format!("請以單字或 U+5C71 命名 · {stem}"))?;
        ensure!(
            !ch.is_control()
                && !ch.is_whitespace()
                && f.extension().is_some_and(|x| x.eq_ignore_ascii_case("dst")),
            "請使用單字 DST"
        );
        total += fs::metadata(f)?.len();
        ensure!(total <= 3_500_000, "字庫過大，請分組轉入");
        let mut pts = read(&fs::read(f)?)?.points;
        ensure!(
            !pts.iter().any(|p| p.op == Kind::Color),
            "「{ch}」含換色，請先拆色"
        );
        // Keep entry jumps up to the first stitch. A return to machine origin is not part of a letter.
        pts.truncate(
            pts.iter()
                .rposition(|p| p.op == Kind::Sew)
                .context("無落針")?
                + 1,
        );
        let mut l = Layer::new(&ch.to_string(), pts);
        l.note.clear();
        layers.push(l);
    }
    crate::glyph::library(&layers)
}
pub fn legacy_label(data: &[u8]) -> Result<&'static str> {
    if data.starts_with(b"AS98") {
        Ok("PFD · AS98")
    } else if data.get(4..=20) == Some(b"20 AutoStitch PXP") {
        Ok("PXP · AutoStitch")
    } else {
        anyhow::bail!("無法辨識舊檔標記")
    }
}
pub fn handoff(old: &Path, dst: &Path) -> Result<Layer> {
    ensure!(
        fs::metadata(old)?.len() <= 25_000_000 && fs::metadata(dst)?.len() <= 3_000_516,
        "來源檔過大"
    );
    let legacy = fs::read(old)?;
    let ty = legacy_label(&legacy)?;
    let data = fs::read(dst)?;
    let d = read(&data)?;
    let s = stats(&d.points);
    let mut l = Layer::new(
        dst.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .as_ref(),
        d.points,
    );
    l.original = Some(data);
    l.note = format!(
        "人工配對 {ty} · 原檔 CRC32 {:08X} · {} 落針 · {} 換色。請核對作品，未解析原生物件。",
        crc32fast::hash(&legacy),
        s.stitches,
        s.changes
    );
    Ok(l)
}

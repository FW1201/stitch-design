//! Only compare operator-selected local files. Scores are image overlap, never a file identity.
use crate::{artwork, atelier, dst::*, migration, model::*, production::*};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};
use zigzag_core::formats::{delta_e2000, rgb_to_lab};
const W: usize = 48;
pub type Mask = Vec<bool>;

fn crop(ink: &[(usize, usize)]) -> Mask {
    let mut result = vec![false; W * W];
    if ink.is_empty() {
        return result;
    }
    let left = ink.iter().map(|p| p.0).min().unwrap();
    let top = ink.iter().map(|p| p.1).min().unwrap();
    let w = ink.iter().map(|p| p.0).max().unwrap() - left;
    let h = ink.iter().map(|p| p.1).max().unwrap() - top;
    let span = w.max(h).max(1);
    for y in 0..W {
        for x in 0..W {
            let u = (x as f32 - 23.5) * span as f32 / 43. + w as f32 / 2.;
            let v = (y as f32 - 23.5) * span as f32 / 43. + h as f32 / 2.;
            if (0. ..=w as f32).contains(&u.round()) && (0. ..=h as f32).contains(&v.round()) {
                result[x + y * W] = ink
                    .binary_search(&(u.round() as usize + left, v.round() as usize + top))
                    .is_ok();
            }
        }
    }
    result
}
fn reference(raw: &[u8]) -> Option<Mask> {
    let png = migration::thumbnail(raw, false).ok()?;
    let pic = image::load_from_memory(&png).ok()?.to_luma8();
    let mut ink: Vec<_> = pic
        .enumerate_pixels()
        .filter(|p| p.2[0] < 180)
        .map(|p| (p.0 as usize, p.1 as usize))
        .collect();
    ink.sort_unstable();
    Some(crop(&ink))
}
pub fn silhouette(pts: &[Point]) -> Result<Mask> {
    let mut dots = pts.iter().filter(|p| p.op == Kind::Sew);
    let start = dots.next().context("沒有落針")?;
    let [x, y, r, b] = dots.fold([start.x, start.y, start.x, start.y], |[x, y, r, b], p| {
        [x.min(p.x), y.min(p.y), r.max(p.x), b.max(p.y)]
    });
    let (w, h) = (r as i64 - x as i64, b as i64 - y as i64);
    let k = 43. / (w.max(h).max(1) as f64);
    let pos = |p: &Point| {
        [
            23.5 + (p.x as f64 - x as f64 - w as f64 / 2.) * k,
            23.5 + (b as f64 - p.y as f64 - h as f64 / 2.) * k,
        ]
    };
    let mut out = vec![false; W * W];
    let mut last = None;
    for p in pts {
        if p.op != Kind::Sew {
            last = None;
            continue;
        }
        let d = pos(p);
        let [a, b] = last.unwrap_or(d);
        let n = (d[0] - a).abs().max((d[1] - b).abs()).ceil().max(1.) as usize;
        for i in 0..=n {
            let at = |a: f64, b: f64| {
                (a + (b - a) * i as f64 / n as f64).round().clamp(0., 47.) as usize
            };
            out[at(a, d[0]) + at(b, d[1]) * W] = true;
        }
        last = Some(d)
    }
    Ok(out)
}
fn spread(src: &[bool]) -> Mask {
    let mut m = src.to_vec();
    for (i, _) in src.iter().enumerate().filter(|(_, b)| **b) {
        for j in [i.wrapping_sub(W), i + W, i.wrapping_sub(1), i + 1] {
            if j < m.len() && (i % W).abs_diff(j % W) <= 1 {
                m[j] = true
            }
        }
    }
    m
}
fn overlap(a: &Mask, b: &Mask) -> (f32, bool) {
    let a = spread(a);
    let b = spread(b);
    let score = |flip: bool| {
        let mut both = 0;
        let mut either = 0;
        for (i, &p) in a.iter().enumerate() {
            let q = b[if flip { (W - 1 - i / W) * W + i % W } else { i }];
            both += usize::from(p && q);
            either += usize::from(p || q);
        }
        100. * both as f32 / either.max(1) as f32
    };
    let (s, t) = (score(false), score(true));
    (s.max(t), t > s)
}
// The orientation is applied to the thumbnail only. Never rotate machine coordinates.
fn rotate(mask: &Mask) -> Mask {
    (0..W * W)
        .map(|i| mask[(W - 1 - i % W) * W + i / W])
        .collect()
}
pub struct Candidate {
    pub quarter_turns: usize,
    pub file: String,
    pub mask: Mask,
    pub score: Option<(f32, bool)>,
    pub count: usize,
    pub changes: usize,
    pub size: (f32, f32),
    raw: Vec<u8>,
    path: PathBuf,
}
pub struct Comparison {
    pub source: String,
    pub mask: Option<Mask>,
    pub choices: Vec<Candidate>,
    pub skipped: usize,
    supplied: Option<(PathBuf, Vec<u8>)>,
    old: PathBuf,
    raw: Vec<u8>,
}
fn bytes(path: &Path, max: u64) -> Result<Vec<u8>> {
    let attr = fs::metadata(path)?;
    ensure!(attr.is_file() && attr.len() <= max, "檔案過大或格式不符");
    Ok(fs::read(path)?)
}
fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
impl Candidate {
    pub fn reference_view(&self, reference: &Mask) -> Mask {
        let mut m = reference.clone();
        for _ in 0..self.quarter_turns {
            m = rotate(&m);
        }
        if self.score.is_some_and(|(_, flip)| flip) {
            m = m
                .as_chunks::<W>()
                .0
                .iter()
                .rev()
                .flatten()
                .copied()
                .collect();
        }
        m
    }
    pub fn location(&self) -> &Path {
        &self.path
    }
    pub fn direction(&self) -> String {
        let flip = self.score.is_some_and(|s| s.1);
        match (self.quarter_turns, flip) {
            (0, false) => "正向".into(),
            (0, true) => "上下翻轉".into(),
            (n, f) => format!("右轉 {}°{}", n * 90, if f { " 再上下翻轉" } else { "" }),
        }
    }
}
impl Comparison {
    pub fn scan(old: PathBuf, files: Vec<PathBuf>) -> Result<Self> {
        ensure!((1..=60).contains(&files.len()), "請選擇 1–60 份 DST");
        let raw = bytes(&old, 25_000_000)?;
        artwork::legacy_label(&raw)?;
        let embedded = atelier::optional_embedded(&raw)?;
        let mask = reference(&raw).filter(|m| m.iter().any(|&b| b));
        let mut choices = Vec::new();
        let mut skipped = 0;
        let mut total = 0;
        for path in files {
            let Ok(data) = bytes(&path, 3_000_516) else {
                skipped += 1;
                continue;
            };
            total += data.len();
            ensure!(total <= 24_000_000, "這批 DST 超過 24 MB，請分批比較");
            if embedded
                .as_ref()
                .is_some_and(|b| b.as_slice() != data.as_slice())
            {
                skipped += 1;
                continue;
            }
            let Ok(dst) = read(&data) else {
                skipped += 1;
                continue;
            };
            let Ok(candidate) = silhouette(&dst.points) else {
                skipped += 1;
                continue;
            };
            let s = stats(&dst.points);
            choices.push(Candidate {
                quarter_turns: 0,
                file: label(&path),
                mask: candidate,
                score: None,
                count: s.stitches,
                changes: s.changes,
                size: {
                    let [x, y, r, b] = dst.points.iter().filter(|p| p.op == Kind::Sew).fold(
                        [i32::MAX, i32::MAX, i32::MIN, i32::MIN],
                        |[x, y, r, b], p| [x.min(p.x), y.min(p.y), r.max(p.x), b.max(p.y)],
                    );
                    ((r - x) as f32 / 10., (b - y) as f32 / 10.)
                },
                raw: data,
                path,
            });
        }
        ensure!(
            !choices.is_empty(),
            "沒有可比較的 DST，請檢查格式或內嵌針跡是否相符"
        );
        let mut result = Self {
            source: label(&old),
            mask,
            choices,
            skipped,
            supplied: None,
            old,
            raw,
        };
        result.rank();
        Ok(result)
    }
    fn rank(&mut self) {
        let views: Vec<_> = self
            .mask
            .iter()
            .flat_map(|m| std::iter::successors(Some(m.clone()), |m| Some(rotate(m))).take(4))
            .collect();
        for c in &mut self.choices {
            c.score = None;
            c.quarter_turns = 0;
            for (n, m) in views.iter().enumerate() {
                let pair = overlap(m, &c.mask);
                if c.score.is_none_or(|old| pair.0 > old.0) {
                    c.score = Some(pair);
                    c.quarter_turns = n;
                }
            }
        }
        self.choices.sort_by(|a, b| {
            b.score
                .map(|s| s.0)
                .partial_cmp(&a.score.map(|s| s.0))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.file.cmp(&b.file))
                .then_with(|| a.path.cmp(&b.path))
        });
    }
    pub fn photo_name(&self) -> Option<String> {
        self.supplied.as_ref().map(|(p, _)| label(p))
    }
    pub fn use_original(&mut self) {
        self.mask = reference(&self.raw).filter(|m| m.iter().any(|&v| v));
        self.supplied = None;
        self.rank();
    }
    pub fn use_photo(&mut self, path: PathBuf, dark_bg: bool, threshold: u8) -> Result<()> {
        let options = PhotoOptions {
            dark: dark_bg,
            threshold,
            ..Default::default()
        };
        self.apply_photo(&Photo::open(path)?, &options)
    }
    pub fn apply_photo(&mut self, photo: &Photo, options: &PhotoOptions) -> Result<()> {
        self.mask = Some(photo.mask(options)?);
        self.supplied = Some((photo.path.clone(), photo.raw.clone()));
        self.rank();
        Ok(())
    }
    pub fn confirm(&self, i: usize) -> Result<Layer> {
        if let Some((p, raw)) = &self.supplied {
            ensure!(bytes(p, 8_000_000)? == *raw, "外部參考圖已變更，請重新比對");
        }
        let choice = self.choices.get(i).context("請選一份 DST")?;
        ensure!(
            bytes(&self.old, 25_000_000)? == self.raw
                && bytes(&choice.path, 3_000_516)? == choice.raw,
            "檔案已變更，請重新比對"
        );
        let mut layer = Layer::new(&choice.file, read(&choice.raw)?.points);
        layer.original = Some(choice.raw.clone());
        layer.note = format!(
            "人工核對 {} · 原檔 CRC32 {:08X} · DST CRC32 {:08X}。僅轉入針跡。",
            artwork::legacy_label(&self.raw)?,
            crc32fast::hash(&self.raw),
            crc32fast::hash(&choice.raw)
        );
        if let Some((_, raw)) = &self.supplied {
            layer
                .note
                .push_str(&format!(" 外部參考圖 CRC32 {:08X}。", crc32fast::hash(raw)));
        }
        Ok(layer)
    }
}

/// How a photo or screenshot is read as an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhotoOptions {
    pub dark: bool,
    pub threshold: u8,
    /// Degrees, positive turns the picture to the left.
    pub turn: f32,
    /// Left, top, right and bottom edge of the used area, in 0–1.
    pub crop: [f32; 4],
    /// Normalised corners TL, TR, BR, BL in the rotated image.
    pub quad: Option<[[f32; 2]; 4]>,
    /// Width / height of the reference rectangle, zero estimates from its edges.
    pub aspect: f32,
}
pub const WHOLE: [f32; 4] = [0., 0., 1., 1.];
impl Default for PhotoOptions {
    fn default() -> Self {
        Self {
            dark: false,
            threshold: 150,
            turn: 0.,
            crop: WHOLE,
            quad: None,
            aspect: 0.,
        }
    }
}
/// A reference picture, read once and kept as a small grey copy.
pub struct Photo {
    path: PathBuf,
    raw: Vec<u8>,
    pic: image::GrayAlphaImage,
}
impl Photo {
    pub fn open(path: PathBuf) -> Result<Self> {
        let raw = bytes(&path, 8_000_000)?;
        let format = image::guess_format(&raw)?;
        ensure!(
            matches!(format, image::ImageFormat::Jpeg | image::ImageFormat::Png),
            "只接受 PNG 或 JPEG"
        );
        let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(&raw), format)
            .into_dimensions()?;
        ensure!(
            w >= 4 && h >= 4 && w <= 4096 && h <= 4096 && (w as u64 * h as u64) <= 8_000_000,
            "參考圖每邊 4–4096 像素，總計最多 800 萬像素"
        );
        let pic = image::load_from_memory_with_format(&raw, format)?
            .thumbnail(512, 512)
            .to_luma_alpha8();
        Ok(Self { path, raw, pic })
    }
    /// The straightened picture. Corners turned into view are transparent.
    pub fn view(&self, turn: f32) -> image::GrayAlphaImage {
        if turn == 0. {
            return self.pic.clone();
        }
        let (w, h) = self.pic.dimensions();
        let (s, c) = turn.to_radians().sin_cos();
        let (mx, my) = ((w as f32 - 1.) / 2., (h as f32 - 1.) / 2.);
        image::GrayAlphaImage::from_fn(w, h, |x, y| {
            let (dx, dy) = (x as f32 - mx, y as f32 - my);
            let (u, v) = (
                (dx * c - dy * s + mx).round(),
                (dx * s + dy * c + my).round(),
            );
            if u >= 0. && v >= 0. && u < w as f32 && v < h as f32 {
                *self.pic.get_pixel(u as u32, v as u32)
            } else {
                image::LumaA([0, 0])
            }
        })
    }
    /// Inverse map the destination rectangle into a convex source quadrilateral.
    pub fn rectified(&self, o: &PhotoOptions) -> Result<image::GrayAlphaImage> {
        ensure!(o.turn.abs() <= 45., "拉正角度超出範圍");
        let pic = self.view(o.turn);
        let Some(q) = o.quad else { return Ok(pic) };
        ensure!(
            q.iter().flatten().all(|v| (0. ..=1.).contains(v)),
            "四角超出圖片"
        );
        for i in 0..4 {
            let [a, b, c] = [q[i], q[(i + 1) % 4], q[(i + 2) % 4]];
            let turn = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let corner = (i + 1) % 4 + 1;
            ensure!(
                turn >= 0.,
                "請檢查第 {corner} 點，四角須順時針排列，不可交叉或內凹"
            );
            ensure!(
                turn > 0.002,
                "第 {corner} 點與相鄰兩點過近或接近直線，請拉開間距"
            );
        }
        let w = (pic.width() - 1) as f64;
        let h = (pic.height() - 1) as f64;
        let [a, b, c, d] = q.map(|[x, y]| [x as f64 * w, y as f64 * h]);
        let len = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
        let ratio = if o.aspect == 0. {
            (len(a, b) + len(c, d)) / (len(b, c) + len(d, a))
        } else {
            o.aspect as f64
        };
        ensure!((0.05..=20.).contains(&ratio), "請指定 0.05–20 之間的寬高比");
        let (ow, oh) = (
            (512. * ratio.min(1.)).round() as u32,
            (512. / ratio.max(1.)).round() as u32,
        );
        let sub = |p: [f64; 2], q: [f64; 2]| [p[0] - q[0], p[1] - q[1]];
        let cross = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
        let (u, v, t) = (sub(b, c), sub(d, c), sub(sub(a, b), sub(d, c)));
        let (g, k) = (cross(t, v) / cross(u, v), cross(u, t) / cross(u, v));
        Ok(image::GrayAlphaImage::from_fn(ow, oh, |x, y| {
            let (s, r) = (x as f64 / (ow - 1) as f64, y as f64 / (oh - 1) as f64);
            let at = |i: usize, limit: f64| {
                ((a[i] * (1. - s - r) + s * (1. + g) * b[i] + r * (1. + k) * d[i])
                    / (1. + g * s + k * r))
                    .round()
                    .clamp(0., limit) as u32
            };
            *pic.get_pixel(at(0, w), at(1, h))
        }))
    }
    fn mask(&self, o: &PhotoOptions) -> Result<Mask> {
        let [left, top, right, bottom] = o.crop;
        ensure!(
            o.crop.iter().all(|v| (0. ..=1.).contains(v))
                && right - left >= 0.02
                && bottom - top >= 0.02
                && o.turn.abs() <= 45.,
            "裁切範圍太小或拉正角度超過 45°"
        );
        let pic = self.rectified(o)?;
        let (pw, ph) = (pic.width() as f32, pic.height() as f32);
        let mut ink = vec![];
        let mut area = 0;
        for (x, y, px) in pic.enumerate_pixels() {
            let (u, v) = ((x as f32 + 0.5) / pw, (y as f32 + 0.5) / ph);
            if u < left || u > right || v < top || v > bottom {
                continue;
            }
            area += 1;
            if o.is_ink(px.0) {
                ink.push((x as usize, y as usize));
            }
        }
        ensure!(
            ink.len() >= 3 && ink.len() * 100 < area * 98,
            "輪廓太少或背景過多，請調整底色或閾值"
        );
        // Project all foreground pixels into the common grid so thin lines survive reduction.
        let x = ink.iter().map(|p| p.0).min().unwrap();
        let y = ink.iter().map(|p| p.1).min().unwrap();
        let w = ink.iter().map(|p| p.0 - x).max().unwrap();
        let h = ink.iter().map(|p| p.1 - y).max().unwrap();
        let k = 43. / w.max(h).max(1) as f64;
        let mut mask = vec![false; W * W];
        for (u, v) in ink {
            let xx = (23.5 + ((u - x) as f64 - w as f64 / 2.) * k).round() as usize;
            let yy = (23.5 + ((v - y) as f64 - h as f64 / 2.) * k).round() as usize;
            mask[yy * W + xx] = true;
        }
        Ok(mask)
    }
}
impl PhotoOptions {
    pub fn is_ink(&self, [grey, alpha]: [u8; 2]) -> bool {
        alpha >= 128
            && if self.dark {
                grey > self.threshold
            } else {
                grey < self.threshold
            }
    }
}

pub const THREAD_SAMPLE: &str = "\u{feff}針位,品牌,線號,色名,RGB,材質,粗細\r\n1,範例,T01,海松綠,#106659,聚酯,40\r\n2,範例,T02,杏黃,#FFC763,聚酯,40\r\n3,範例,T03,深藍,#213A73,聚酯,40\r\n";
pub fn rack(bytes: &[u8]) -> Result<Vec<Spool>> {
    ensure!(bytes.len() <= 64000, "針位表不得超過 64 KB");
    let mut csv = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(bytes);
    ensure!(
        csv.headers()?
            .iter()
            .eq(["針位", "品牌", "線號", "色名", "RGB", "材質", "粗細"]),
        "請依針位表範例欄名輸入"
    );
    let mut result = vec![];
    let mut used = [false; 16];
    for (i, row) in csv.records().enumerate() {
        let r = row?;
        let needle: usize = r[0]
            .parse()
            .with_context(|| format!("第 {} 列針位不是數字", i + 2))?;
        ensure!(
            (1..=15).contains(&needle) && !used[needle],
            "第 {} 列針位重複或超出 1–15",
            i + 2
        );
        used[needle] = true;
        let hex = r[4].strip_prefix('#').unwrap_or(&r[4]);
        ensure!(
            hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "第 {} 列請用六碼 RGB",
            i + 2
        );
        let n = u32::from_str_radix(hex, 16)?;
        let spool = Spool {
            needle: needle as u8,
            brand: r[1].into(),
            code: r[2].into(),
            name: r[3].into(),
            rgb: [(n >> 16) as u8, (n >> 8) as u8, n as u8],
            material: r[5].into(),
            weight: r[6].into(),
        };
        ensure!(
            !spool.code.is_empty()
                && spool.valid()
                && r.iter()
                    .all(|t| !t.starts_with(['+', '-', '@', '='])
                        && !t.chars().any(char::is_control)),
            "第 {} 列線號、長度或文字無效",
            i + 2
        );
        result.push(spool);
    }
    ensure!(!result.is_empty(), "請先填寫機台針位");
    result.sort_by_key(|s| s.needle);
    Ok(result)
}
pub fn rack_match(p: &Project, stock: &[Spool]) -> Result<(Vec<Spool>, Vec<f64>)> {
    RackRules::default().suggest(&p.schedule(&p.layers), stock, false)
}
#[derive(Default, Clone, Copy)]
pub struct RackRules {
    pub material: bool,
    pub weight: bool,
    pub fixed: bool,
}
impl RackRules {
    pub fn compatible(self, a: &Spool, b: &Spool) -> bool {
        (!self.material || a.material.is_empty() || a.material == b.material)
            && (!self.weight || a.weight.is_empty() || a.weight == b.weight)
            && (!self.fixed || a.needle == 0 || a.needle == b.needle)
    }
    pub fn suggest(
        self,
        slots: &[Spool],
        stock: &[Spool],
        distinct: bool,
    ) -> Result<(Vec<Spool>, Vec<f64>)> {
        ensure!(
            (1..=1000).contains(&slots.len()) && (1..=15).contains(&stock.len()),
            "請先提供色段與 1–15 針位"
        );
        let mut used = [false; 16];
        for t in stock {
            ensure!(
                (1..=15).contains(&t.needle) && !used[t.needle as usize] && t.valid(),
                "針位重複或無效"
            );
            used[t.needle as usize] = true;
        }
        if distinct {
            return solve(slots, stock, self);
        }
        let mut output = vec![];
        for (i, s) in slots.iter().enumerate() {
            let lab = rgb_to_lab(s.rgb);
            let v = stock
                .iter()
                .filter(|t| self.compatible(s, t))
                .map(|t| (t.clone(), delta_e2000(lab, rgb_to_lab(t.rgb))))
                .min_by(|a, b| {
                    a.1.total_cmp(&b.1)
                        .then_with(|| (a.0.needle != s.needle).cmp(&(b.0.needle != s.needle)))
                })
                .with_context(|| format!("第 {} 色段無符合條件的針位，請檢查裝線表", i + 1))?;
            output.push(v);
        }
        Ok(output.into_iter().unzip())
    }
}
pub fn check_rack(slots: &[Spool], stock: &[Spool]) -> Result<()> {
    for (i, v) in slots.iter().enumerate() {
        ensure!(
            v.needle == 0 || stock.contains(v),
            "第 {} 色段保留的針位與針位表不符，請先調整",
            i + 1
        );
    }
    Ok(())
}

/// Solve one assignment for each distinct source RGB. A repeated colour
/// always reuses the same physical needle. DP uses at most 2^15 masks.
pub fn distinct_rack(slots: &[Spool], stock: &[Spool]) -> Result<(Vec<Spool>, Vec<f64>)> {
    RackRules::default().suggest(slots, stock, true)
}
fn solve(slots: &[Spool], stock: &[Spool], rules: RackRules) -> Result<(Vec<Spool>, Vec<f64>)> {
    // Honour explicitly loaded duplicates first. A free segment can reuse a
    // compatible pinned colour without reserving an extra physical needle.
    let mut keys = vec![];
    let mut group = vec![0; slots.len()];
    let pinned = |s: &Spool| rules.fixed && s.needle != 0;
    for fixed in [true, false] {
        for (row, s) in slots.iter().enumerate().filter(|(_, s)| pinned(s) == fixed) {
            let spec = (
                s.rgb,
                rules.material.then_some(&s.material),
                rules.weight.then_some(&s.weight),
            );
            let key = (spec, if fixed { s.needle } else { 0 });
            group[row] = keys
                .iter()
                .position(|&(k, n)| k == spec && (!fixed || n == s.needle))
                .unwrap_or_else(|| {
                    keys.push(key);
                    keys.len() - 1
                });
        }
    }
    ensure!(
        keys.len() <= stock.len(),
        "共 {} 組線色規格，只有 {} 個針位。請增加裝線，或改用逐色最近。",
        keys.len(),
        stock.len()
    );
    let cost: Vec<Vec<_>> = keys
        .iter()
        .enumerate()
        .map(|(i, &((rgb, _, _), _))| {
            stock
                .iter()
                .map(|s| {
                    if slots
                        .iter()
                        .zip(&group)
                        .any(|(a, &g)| g == i && !rules.compatible(a, s))
                    {
                        f64::INFINITY
                    } else {
                        delta_e2000(rgb_to_lab(rgb), rgb_to_lab(s.rgb))
                    }
                })
                .collect()
        })
        .collect();
    let size = 1usize << stock.len();
    let mut dp = vec![f64::INFINITY; size];
    let mut parent = vec![0; size];
    dp[0] = 0.;
    let mut best = 0;
    for mask in 0..size {
        let i = mask.count_ones() as usize;
        if i == keys.len() {
            if best == 0 || dp[mask] < dp[best] {
                best = mask;
            }
        } else if i < keys.len() {
            for (j, &price) in cost[i].iter().enumerate() {
                let next = mask | (1 << j);
                let d = dp[mask] + price;
                if next != mask && d < dp[next] {
                    dp[next] = d;
                    parent[next] = j;
                }
            }
        }
    }
    ensure!(
        best != 0 && dp[best].is_finite(),
        "沒有可行的分針組合。請核對固定針位、材質及粗細，或改用逐色最近。"
    );
    let mut assign = vec![0; keys.len()];
    for slot in assign.iter_mut().rev() {
        *slot = parent[best];
        best ^= 1 << *slot;
    }
    Ok(group
        .into_iter()
        .map(|i| (stock[assign[i]].clone(), cost[i][assign[i]]))
        .unzip())
}

/// One needle that needs another thread before sewing.
#[derive(Clone, Debug, PartialEq)]
pub struct Swap {
    pub needle: u8,
    pub old: Option<Spool>,
    pub new: Spool,
}
/// A rack that can sew the design, and which needle sews each segment.
#[derive(Debug)]
pub struct Rethread {
    pub stock: Vec<Spool>,
    pub swaps: Vec<Swap>,
    pub threads: Vec<Spool>,
    pub delta: Vec<f64>,
}
fn same_thread(a: &Spool, b: &Spool, rules: RackRules) -> bool {
    a.rgb == b.rgb
        && (!rules.material || a.material == b.material)
        && (!rules.weight || a.weight == b.weight)
}
pub(crate) fn rack_requirements(slots: &[Spool], rules: RackRules) -> Result<Vec<&Spool>> {
    ensure!(slots.iter().all(Spool::valid), "繡線或針位無效");
    // Pinned threads first, so an unpinned segment of the same thread joins them.
    let pin = |s: &Spool| if rules.fixed { s.needle as usize } else { 0 };
    let mut wanted: Vec<&Spool> = Vec::new();
    for fixed in [true, false] {
        for s in slots.iter().filter(|s| (pin(s) != 0) == fixed) {
            if !wanted
                .iter()
                .any(|w| same_thread(w, s, rules) && (!fixed || pin(w) == pin(s)))
            {
                ensure!(
                    !fixed || wanted.iter().all(|w| pin(w) != pin(s)),
                    "針 {} 固定給兩種不同繡線，請先調整原針位",
                    s.needle
                );
                wanted.push(s);
            }
        }
    }
    let n = wanted.len();
    ensure!(
        n <= 15,
        "共 {n} 種繡線，超過 15 針。請合併相近線色，或按換色分檔。"
    );
    Ok(wanted)
}
/// Keep as many threaded needles as possible and list the rest to rethread.
/// Each distinct thread gets its own needle. A needle counts as usable when
/// it meets the rules and its colour is within the limit.
pub fn rethread(
    slots: &[Spool],
    stock: &[Spool],
    rules: RackRules,
    limit: f64,
) -> Result<Rethread> {
    ensure!(
        (1..=1000).contains(&slots.len())
            && (1..=15).contains(&stock.len())
            && limit.is_finite()
            && limit >= 0.,
        "請先提供色段與 1–15 針位"
    );
    let mut threaded: [Option<&Spool>; 16] = [None; 16];
    for t in stock {
        ensure!(
            (1..=15).contains(&t.needle) && threaded[t.needle as usize].is_none() && t.valid(),
            "針位重複或無效"
        );
        threaded[t.needle as usize] = Some(t);
    }
    let wanted = rack_requirements(slots, rules)?;
    let n = wanted.len();
    let pin = |s: &Spool| if rules.fixed { s.needle as usize } else { 0 };
    let mut pinned = [false; 16];
    for w in &wanted {
        pinned[pin(w)] = true;
    }
    pinned[0] = false;
    let price = |w: &Spool, needle: usize| -> Option<f64> {
        let t = threaded[needle]?;
        let own = pin(w) == needle || (pin(w) == 0 && !pinned[needle]);
        let d = delta_e2000(rgb_to_lab(w.rgb), rgb_to_lab(t.rgb));
        (own && rules.compatible(w, t) && d <= limit).then_some(d)
    };
    // Every skipped thread costs more than any sum of colour differences.
    const SKIP: f64 = 1e6;
    let full = 1usize << 15;
    let mut cost = vec![f64::INFINITY; full];
    cost[0] = 0.;
    let mut back = Vec::with_capacity(n);
    for w in &wanted {
        let prices: [_; 15] = std::array::from_fn(|i| price(w, i + 1));
        let mut next = vec![f64::INFINITY; full];
        let mut from = vec![0u8; full];
        for mask in (0..full).filter(|&m| cost[m].is_finite()) {
            if cost[mask] + SKIP < next[mask] {
                next[mask] = cost[mask] + SKIP;
                from[mask] = 0;
            }
            for needle in 1..=15 {
                let bit = 1 << (needle - 1);
                if mask & bit == 0
                    && let Some(d) = prices[needle - 1]
                    && cost[mask] + d < next[mask | bit]
                {
                    next[mask | bit] = cost[mask] + d;
                    from[mask | bit] = needle as u8;
                }
            }
        }
        back.push(from);
        cost = next;
    }
    let mut mask = (0..full)
        .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))
        .unwrap();
    let mut place = vec![0; n];
    for i in (0..n).rev() {
        place[i] = back[i][mask] as usize;
        if place[i] != 0 {
            mask ^= 1 << (place[i] - 1);
        }
    }
    // Empty needles before used ones, so the fewest threads are taken off.
    let mut taken = pinned;
    for &p in &place {
        taken[p] = true;
    }
    let mut free: Vec<usize> = (1..=15).filter(|&k| !taken[k]).collect();
    free.sort_by_key(|&k| threaded[k].is_some());
    let mut free = free.into_iter();
    let mut rack: Vec<Spool> = stock.to_vec();
    let mut swaps = Vec::new();
    for (w, spot) in wanted.iter().zip(&mut place) {
        if *spot != 0 {
            continue;
        }
        let needle = match pin(w) {
            0 => free.next().context("沒有可換線的針位，請改用逐色最近")?,
            fixed => fixed,
        };
        *spot = needle;
        let mut new = (*w).clone();
        new.needle = needle as u8;
        if new.code.is_empty() {
            new.code = new.hex().trim_start_matches('#').to_uppercase();
        }
        rack.retain(|t| t.needle as usize != needle);
        rack.push(new.clone());
        swaps.push(Swap {
            needle: needle as u8,
            old: threaded[needle].cloned(),
            new,
        });
    }
    rack.sort_by_key(|t| t.needle);
    swaps.sort_by_key(|s| s.needle);
    let (mut threads, mut delta) = (Vec::new(), Vec::new());
    for s in slots {
        let i = wanted
            .iter()
            .position(|w| same_thread(w, s, rules) && (pin(s) == 0 || pin(w) == pin(s)))
            .context("色段對應有誤")?;
        let t = rack
            .iter()
            .find(|t| t.needle as usize == place[i])
            .context("色段對應有誤")?;
        delta.push(delta_e2000(rgb_to_lab(s.rgb), rgb_to_lab(t.rgb)));
        threads.push(t.clone());
    }
    Ok(Rethread {
        stock: rack,
        swaps,
        threads,
        delta,
    })
}
/// The needle table in the layout that `rack` reads.
pub fn rack_csv(stock: &[Spool]) -> Result<Vec<u8>> {
    let mut w = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer("\u{feff}".as_bytes().to_vec());
    w.write_record(["針位", "品牌", "線號", "色名", "RGB", "材質", "粗細"])?;
    for t in stock {
        w.write_record([
            &t.needle.to_string(),
            &t.brand,
            &t.code,
            &t.name,
            &t.hex(),
            &t.material,
            &t.weight,
        ])?;
    }
    let data = w.into_inner()?;
    rack(&data).context("針位表含無法重新讀入的文字，請檢查線號與色名")?;
    Ok(data)
}

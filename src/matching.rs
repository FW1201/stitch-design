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
        let views: Vec<_> = mask
            .iter()
            .flat_map(|m| std::iter::successors(Some(m.clone()), |m| Some(rotate(m))).take(4))
            .collect();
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
            let mut score: Option<(f32, bool)> = None;
            let mut quarter_turns = 0;
            for (n, m) in views.iter().enumerate() {
                let pair = overlap(m, &candidate);
                if score.is_none_or(|old| pair.0 > old.0) {
                    score = Some(pair);
                    quarter_turns = n;
                }
            }
            let s = stats(&dst.points);
            choices.push(Candidate {
                quarter_turns,
                file: label(&path),
                mask: candidate,
                score,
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
        choices.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.file.cmp(&b.file))
        });
        Ok(Self {
            source: label(&old),
            mask,
            choices,
            skipped,
            old,
            raw,
        })
    }
    pub fn confirm(&self, i: usize) -> Result<Layer> {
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
        Ok(layer)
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
    let slots = p.schedule(&p.layers);
    ensure!(
        (1..=1000).contains(&slots.len()) && (1..=15).contains(&stock.len()),
        "請提供作品與 1–15 針位"
    );
    Ok(slots
        .iter()
        .map(|s| {
            let lab = rgb_to_lab(s.rgb);
            stock
                .iter()
                .map(|t| (t.clone(), delta_e2000(lab, rgb_to_lab(t.rgb))))
                .min_by(|a, b| {
                    a.1.total_cmp(&b.1)
                        .then_with(|| (a.0.needle != s.needle).cmp(&(b.0.needle != s.needle)))
                })
                .unwrap()
        })
        .unzip())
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
    ensure!(
        (1..=1000).contains(&slots.len()) && (1..=15).contains(&stock.len()),
        "請先提供色段與 1–15 針位"
    );
    let mut used = [false; 16];
    for t in stock {
        ensure!(
            (1..=15).contains(&t.needle) && !used[t.needle as usize],
            "針位重複或無效"
        );
        used[t.needle as usize] = true;
    }
    let mut keys = vec![];
    let mut group = Vec::new();
    for s in slots {
        let index = keys
            .iter()
            .position(|&rgb| rgb == s.rgb)
            .unwrap_or_else(|| {
                keys.push(s.rgb);
                keys.len() - 1
            });
        group.push(index);
    }
    ensure!(
        keys.len() <= stock.len(),
        "共 {} 種原色，只有 {} 個針位。請增加裝線，或改用逐色最近。",
        keys.len(),
        stock.len()
    );
    let cost: Vec<Vec<_>> = keys
        .iter()
        .map(|&rgb| {
            stock
                .iter()
                .map(|s| delta_e2000(rgb_to_lab(rgb), rgb_to_lab(s.rgb)))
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

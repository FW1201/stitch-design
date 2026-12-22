//! All inputs are selected explicitly. A manifest can never request another file.
use crate::{artwork::*, dst::*, model::*};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};

fn name(f: &Path) -> Result<&str> {
    f.file_name().and_then(|v| v.to_str()).context("檔名無效")
}
fn stem(f: &Path) -> Result<String> {
    Ok(f.file_stem()
        .and_then(|v| v.to_str())
        .context("無效檔名")?
        .to_ascii_lowercase())
}
fn ext(f: &Path) -> String {
    f.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}
fn safe(v: &str) -> String {
    if v.trim_start().starts_with(['=', '+', '-', '@']) || v.starts_with(['\r', '\n', '\t']) {
        format!("'{v}")
    } else {
        v.into()
    }
}
pub fn archive(files: &[PathBuf]) -> Result<Vec<u8>> {
    paired(files, None)
}
pub fn paired(files: &[PathBuf], csv: Option<&Path>) -> Result<Vec<u8>> {
    let mut pairs = BTreeMap::new();
    let mut chosen = BTreeMap::new();
    if let Some(table) = csv {
        ensure!(fs::metadata(table)?.len() <= 256_000, "配對表超過 256 KB");
        for f in files {
            ensure!(
                chosen.insert(name(f)?, f).is_none(),
                "配對表模式須選取不重複的檔名"
            );
        }
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_path(table)?;
        ensure!(
            reader.headers()?.iter().eq(["原始檔", "DST"]),
            "欄位須為「原始檔,DST」"
        );
        for (i, r) in reader.records().enumerate() {
            let r = r?;
            let a = chosen
                .get(&r[0])
                .with_context(|| format!("第 {} 列未選取該舊檔", i + 2))?;
            let b = chosen
                .get(&r[1])
                .with_context(|| format!("第 {} 列未選取該 DST", i + 2))?;
            ensure!(
                matches!(ext(a).as_str(), "pxp" | "pfd")
                    && ext(b) == "dst"
                    && pairs.insert(*a, *b).is_none(),
                "第 {} 列格式錯誤或重複配對",
                i + 2
            );
        }
        ensure!(!pairs.is_empty(), "配對表沒有資料");
    }
    ensure!(
        !files.is_empty() && files.len() <= 500,
        "請選 1–500 份舊檔與 DST"
    );
    let mut old = vec![];
    let mut dst = BTreeMap::<_, Vec<_>>::new();
    let mut bytes = 0;
    for f in files {
        bytes += fs::metadata(f)?.len();
        ensure!(bytes <= 64_000_000, "本批來源超過 64 MB");
        match ext(f).as_str() {
            "pxp" | "pfd" => old.push(f),
            "dst" => dst.entry(stem(f)?).or_default().push(f),
            _ => anyhow::bail!("只接受 PXP、PFD 與 DST"),
        }
    }
    ensure!(!old.is_empty(), "至少選取一份 PXP 或 PFD");
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    let opts = zip::write::SimpleFileOptions::default();
    let mut log = csv::Writer::from_writer(vec![239, 187, 191]);
    log.write_record([
        "原始檔",
        "原檔 CRC32",
        "來源",
        "DST CRC32",
        "落針",
        "換色",
        "專案",
        "核對狀態",
    ])?;
    let mut size = 0;
    for (i, f) in old.iter().enumerate() {
        let data = fs::read(f)?;
        let mut row = [
            safe(name(f)?),
            format!("{:08X}", crc32fast::hash(&data)),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ];
        let check = (|| -> Result<Vec<u8>> {
            legacy_label(&data)?;
            let candidates = if csv.is_some() {
                std::slice::from_ref(pairs.get(f).context("配對表未列此檔，未自動配對")?)
            } else {
                dst.get(&stem(f)?).map_or(&[][..], Vec::as_slice)
            };
            ensure!(candidates.len() <= 1, "同名 DST 超過一份，請單件核對");
            let mut layer = if let Some(v) = crate::atelier::optional_embedded(&data)? {
                if let Some(file) = candidates.first() {
                    ensure!(fs::read(file)? == v, "內嵌與同名 DST 不一致，未建立專案")
                }
                row[2] = "內嵌 DST".into();
                let mut l = Layer::new(name(f)?, read(&v)?.points);
                l.original = Some(v);
                l
            } else {
                let file = candidates.first().context("缺少唯一內嵌或同名 DST")?;
                row[2] = safe(name(file)?);
                let mut l = handoff(f, file)?;
                l.note = if csv.is_some() {
                    "依指定配對表，請核對圖案。"
                } else {
                    "僅依同名配對，必須人工核對圖案。"
                }
                .into();
                l
            };
            let sha = crc32fast::hash(layer.original.as_ref().unwrap());
            row[3] = format!("{sha:08X}");
            let s = stats(&layer.points);
            row[4] = s.stitches.to_string();
            row[5] = s.changes.to_string();
            layer.note.push_str(&format!(
                "{} · {} · 原檔 CRC32 {} · DST CRC32 {}。未解析原生物件。",
                legacy_label(&data)?,
                row[2],
                row[1],
                row[3]
            ));
            let p = Project {
                layers: vec![layer],
                ..Default::default()
            };
            let bytes = p.package(false)?;
            ensure!(
                size + bytes.len() <= 96_000_000,
                "本批轉入量超限，請分批處理"
            );
            Ok(bytes)
        })();
        match check {
            Ok(b) => {
                let entry = format!("Import{:03}.stitch", i + 1);
                zip.start_file(&entry, opts)?;
                size += b.len();
                zip.write_all(&b)?;
                row[6] = entry;
                row[7] = "待核對圖案、線色與可繡區".into();
            }
            Err(e) => row[7] = format!("略過 · {e}"),
        }
        log.write_record(row)?;
    }
    zip.start_file("Review.csv", opts)?;
    zip.write_all(&log.into_inner()?)?;
    Ok(zip.finish()?.into_inner())
}
pub fn from_table(csv: &Path, files: &[PathBuf]) -> Result<Vec<u8>> {
    ensure!(
        fs::metadata(csv)?.len() <= 256_000 && (1..=1000).contains(&files.len()),
        "配字表或檔案數量超限"
    );
    let mut map = BTreeMap::new();
    for f in files {
        ensure!(
            ext(f) == "dst" && map.insert(name(f)?, f).is_none(),
            "請選檔名唯一的 DST"
        );
    }
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_path(csv)?;
    ensure!(
        reader
            .headers()?
            .iter()
            .eq(["檔名", "字元", "基線mm", "字寬%"]),
        "欄位須為「檔名,字元,基線mm,字寬%」"
    );
    let mut layers = vec![];
    let mut widths = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for (i, entry) in reader.records().enumerate() {
        let record = entry?;
        let n = i + 2;
        let file = map
            .get(&record[0])
            .with_context(|| format!("第 {n} 列未選取相符檔案"))?;
        seen.insert(record[0].to_owned());
        let ch =
            crate::artwork::letter_key(&record[1]).with_context(|| format!("第 {n} 列字元無效"))?;
        let baseline = record[2]
            .parse::<f32>()
            .with_context(|| format!("第 {n} 列基線無效"))?;
        let width = record[3]
            .parse::<f32>()
            .with_context(|| format!("第 {n} 列字寬無效"))?;
        ensure!(
            (-50.0..=50.).contains(&baseline)
                && (25.0..=300.).contains(&width)
                && widths.insert(ch, width).is_none(),
            "第 {n} 列字元重複或超出基線、字寬範圍"
        );
        total += fs::metadata(file)?.len();
        ensure!(total <= 3_500_000 && i < 1000, "字庫過大，請分批轉入");
        let mut layer = crate::artwork::glyph_dst(file, ch)?;
        layer.baseline = baseline;
        layers.push(layer);
    }
    ensure!(
        seen.len() == map.len(),
        "選取的 DST 有未對應字形，請檢查檔名"
    );
    crate::glyph::with_widths(&layers, widths)
}

/// Observed AS98 subset only. This bitmap is a low-resolution reference, never a stitch stream.
pub fn thumbnail(bytes: &[u8], flip: bool) -> Result<Vec<u8>> {
    const END: usize = 5 + 48 * 48 * 3;
    ensure!(
        bytes.starts_with(b"AS98\x1a") && bytes.len() > END,
        "沒有可辨識的 AS98 縮圖"
    );
    let raw = &bytes[5..END];
    ensure!(
        raw.as_chunks::<3>()
            .0
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2])
            && raw.iter().any(|&v| v < 180)
            && raw.iter().any(|&v| v > 240),
        "僅支援已辨識的灰階縮圖，請改配對 DST"
    );
    let mut img = image::RgbImage::from_raw(48, 48, raw.to_vec()).context("縮圖長度錯誤")?;
    if flip {
        image::imageops::flip_vertical_in_place(&mut img);
    }
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)?;
    Ok(buf.into_inner())
}

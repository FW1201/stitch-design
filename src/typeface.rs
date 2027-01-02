//! Finds the typefaces installed on this computer, without loading whole files.
//! A collection (TTC) holds several faces, which are all listed.
use anyhow::{Context as _, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use ttf_parser::{Language, cmap, name, os2};

/// The largest font file that is read.
pub const LIMIT: u64 = 96 * 1024 * 1024;

/// One face of a font file.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub path: PathBuf,
    /// Its place in a collection, otherwise 0.
    pub index: u32,
    /// The English family name, which is the same for all weights.
    pub family: String,
    /// The family name to show, in Chinese when the font has one.
    pub name: String,
    /// The weight or cut, such as 粗體.
    pub style: String,
    pub weight: u16,
    pub italic: bool,
    /// Has the characters of Traditional Chinese.
    pub traditional: bool,
    /// Has Chinese characters of any kind.
    pub chinese: bool,
}
impl Type {
    /// Where the face is, as one path. Collections add `#` and the place of the face.
    pub fn key(&self) -> PathBuf {
        key(&self.path, self.index)
    }
}
pub fn key(path: &Path, index: u32) -> PathBuf {
    if index == 0 {
        return path.to_owned();
    }
    let mut s = path.as_os_str().to_owned();
    s.push(format!("#{index}"));
    s.into()
}
/// The file and the face that a key stands for.
pub fn locate(key: &Path) -> (PathBuf, u32) {
    let found = key.to_str().and_then(|s| {
        let (path, n) = s.rsplit_once('#')?;
        Some((PathBuf::from(path), n.parse().ok()?))
    });
    match found {
        Some(v) if !key.is_file() => v,
        _ => (key.to_owned(), 0),
    }
}

type Tables = BTreeMap<[u8; 4], (u64, u64)>;

fn word(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}
/// Where each face of a font file starts.
fn starts(head: &[u8]) -> Option<Vec<u32>> {
    if !head.starts_with(b"ttcf") {
        return Some(vec![0]);
    }
    let n = word(head, 8)?.min(256) as usize;
    (0..n).map(|i| word(head, 12 + i * 4)).collect()
}
fn tables(records: &[u8]) -> Option<Tables> {
    records
        .as_chunks::<16>()
        .0
        .iter()
        .map(|r| {
            let tag = r[..4].try_into().ok()?;
            Some((tag, (word(r, 8)?.into(), word(r, 12)?.into())))
        })
        .collect()
}
fn part(file: &mut File, at: u64, len: u64) -> Option<Vec<u8>> {
    let mut data = vec![0; usize::try_from(len).ok()?];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut data).ok()?;
    Some(data)
}
/// The best name among the languages of a font.
fn named(table: &name::Table, ids: [u16; 2], english: bool) -> Option<String> {
    let rank = |l: Language| match l {
        Language::Chinese_Taiwan if !english => 0,
        Language::Chinese_HongKongSAR | Language::Chinese_MacaoSAR if !english => 1,
        Language::Chinese_PeoplesRepublicOfChina | Language::Chinese_Singapore if !english => 2,
        Language::English_UnitedStates => 3,
        _ => 4,
    };
    let mut best: Option<(u8, usize, String)> = None;
    for n in table.names {
        let Some(at) = ids.iter().position(|id| *id == n.name_id) else {
            continue;
        };
        // Older Mac fonts keep their Chinese name in the encoding of its day.
        let mac = n.platform_id == ttf_parser::PlatformId::Macintosh;
        let (place, text) = match n.encoding_id {
            2 | 25 if mac && english => continue,
            2 if mac => (0, Some(encoding_rs::BIG5.decode(n.name).0.into_owned())),
            25 if mac => (2, Some(encoding_rs::GBK.decode(n.name).0.into_owned())),
            0 if mac && n.name.is_ascii() => {
                (4, Some(String::from_utf8_lossy(n.name).into_owned()))
            }
            _ => (rank(n.language()), None),
        };
        let order = (place, at);
        if best.as_ref().is_some_and(|b| (b.0, b.1) <= order) {
            continue;
        }
        let text = text.or_else(|| n.to_string());
        if let Some(s) = text.filter(|s| !s.trim().is_empty()) {
            best = Some((order.0, order.1, s.trim().to_owned()));
        }
    }
    best.map(|b| b.2)
}
fn weight_name(weight: u16, italic: bool) -> String {
    let name = match weight {
        0..=149 => "極細",
        150..=249 => "特細",
        250..=349 => "細體",
        350..=449 => "標準",
        450..=549 => "中等",
        550..=649 => "半粗",
        650..=749 => "粗體",
        750..=849 => "特粗",
        _ => "最粗",
    };
    if italic {
        format!("{name}斜體")
    } else {
        name.into()
    }
}
/// The faces in a font file that have outlines. Broken files give none.
pub fn faces(path: &Path) -> Vec<Type> {
    faces_in(path).unwrap_or_default()
}
fn faces_in(path: &Path) -> Option<Vec<Type>> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size > LIMIT {
        return None;
    }
    let head = part(&mut file, 0, size.min(12 + 256 * 4))?;
    let mut out = vec![];
    for (index, at) in starts(&head)?.into_iter().enumerate() {
        out.extend(face_at(&mut file, path, index as u32, at.into(), size));
    }
    Some(out)
}
fn face_at(file: &mut File, path: &Path, index: u32, at: u64, size: u64) -> Option<Type> {
    let top = part(file, at, 12)?;
    let count = u64::from(u16::from_be_bytes([top[4], top[5]]).min(256));
    let tables = tables(&part(file, at + 12, count * 16)?)?;
    // Without one of these there is no shape to fill with stitches, as in a colour emoji font.
    if ![b"glyf", b"CFF ", b"CFF2"]
        .iter()
        .any(|t| tables.contains_key(*t))
    {
        return None;
    }
    let mut table = |tag: &[u8; 4]| {
        let (at, len) = *tables.get(tag)?;
        (at.checked_add(len)? <= size && len <= 24 << 20)
            .then(|| part(file, at, len))
            .flatten()
    };
    let names = table(b"name")?;
    let names = name::Table::parse(&names)?;
    let family = named(&names, [16, 1], true)?;
    // Names with a dot are the system's own interface fonts.
    if family.starts_with('.') {
        return None;
    }
    let map = table(b"cmap")?;
    let map = cmap::Table::parse(&map)?;
    let has = |c: char| {
        map.subtables
            .into_iter()
            .any(|t| t.is_unicode() && t.glyph_index(c.into()).is_some_and(|g| g.0 != 0))
    };
    let info = table(b"OS/2");
    let info = info.as_deref().and_then(os2::Table::parse);
    let own = named(&names, [17, 2], false).unwrap_or_default();
    let low = own.to_lowercase();
    let italic = info.is_some_and(|t| t.style() != os2::Style::Normal)
        || low.contains("italic")
        || low.contains("oblique");
    let weight = info.map_or(400, |t| t.weight().to_number());
    Some(Type {
        path: path.to_owned(),
        index,
        name: named(&names, [16, 1], false).unwrap_or_else(|| family.clone()),
        family,
        style: own,
        weight,
        italic,
        traditional: "國灣體".chars().all(has),
        chinese: has('國') || has('国'),
    })
}

fn scan(dir: &Path, depth: usize, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= 8192 {
            break;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let p = entry.path();
        let end = p.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let font = ["ttf", "otf", "ttc", "otc"]
            .iter()
            .any(|e| end.eq_ignore_ascii_case(e));
        if kind.is_dir() && depth > 0 {
            scan(&p, depth - 1, out);
        } else if font && kind.is_file() {
            out.insert(p);
        }
    }
}
/// The font files of this computer and of its user.
fn files() -> BTreeSet<PathBuf> {
    let mut paths = BTreeSet::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        for dir in ["/System/Library/Fonts", "/Library/Fonts"] {
            scan(Path::new(dir), 2, &mut paths);
        }
        // Fonts that macOS downloads later, among them PingFang, Kaiti and LiSong.
        for entry in fs::read_dir("/System/Library/AssetsV2")
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name();
            if name
                .to_string_lossy()
                .starts_with("com_apple_MobileAsset_Font")
            {
                scan(&entry.path(), 3, &mut paths);
            }
        }
        if let Some(home) = home {
            scan(&home.join("Library/Fonts"), 3, &mut paths);
        }
    } else if cfg!(windows) {
        for (root, sub) in [
            ("WINDIR", "Fonts"),
            ("LOCALAPPDATA", "Microsoft/Windows/Fonts"),
        ] {
            if let Some(base) = std::env::var_os(root) {
                scan(&PathBuf::from(base).join(sub), 2, &mut paths);
            }
        }
    } else {
        scan(Path::new("/usr/share/fonts"), 4, &mut paths);
        if let Some(home) = home {
            scan(&home.join(".local/share/fonts"), 3, &mut paths);
        }
    }
    paths
}
/// All typefaces of this computer, common Chinese ones first, each family together.
pub fn installed() -> Vec<Type> {
    let files: Vec<_> = files().into_iter().collect();
    let share = files.len().div_ceil(4).max(1);
    let list = std::thread::scope(|s| {
        let jobs: Vec<_> = files
            .chunks(share)
            .map(|part| s.spawn(|| part.iter().flat_map(|p| faces(p)).collect::<Vec<_>>()))
            .collect();
        jobs.into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect()
    });
    arrange(list)
}
/// Puts a list of faces in the order to show, with plain names for the weights.
pub fn arrange(mut list: Vec<Type>) -> Vec<Type> {
    const FIRST: [&str; 14] = [
        "pingfang tc",
        "microsoft jhenghei",
        "heiti tc",
        "songti tc",
        "pmingliu",
        "lisong pro",
        "kaiti tc",
        "dfkai-sb",
        "biaukaitc",
        "biaukai",
        "yuanti tc",
        "hannotate tc",
        "hanzipen tc",
        "libian tc",
    ];
    list.sort_by_cached_key(|t| {
        let family = t.family.to_lowercase();
        let rank = FIRST.iter().position(|f| *f == family);
        (
            rank.unwrap_or(FIRST.len()),
            !t.traditional,
            !t.chinese,
            family,
            t.italic,
            t.weight,
            t.key(),
        )
    });
    // The same face may be installed twice.
    list.dedup_by(|b, a| {
        (&a.family, &a.style, a.weight, a.italic) == (&b.family, &b.style, b.weight, b.italic)
    });
    for group in list.chunk_by_mut(|a, b| a.family == b.family) {
        // Plain names of the weight, unless two cuts would share one.
        let plain: Vec<_> = group
            .iter()
            .map(|t| weight_name(t.weight, t.italic))
            .collect();
        for (i, t) in group.iter_mut().enumerate() {
            if t.style.is_empty() || plain.iter().filter(|p| **p == plain[i]).count() == 1 {
                t.style.clone_from(&plain[i]);
            }
        }
    }
    list
}

/// The bytes of a face. A later face of a collection becomes a font of its own.
pub fn load(path: &Path, index: u32) -> Result<Vec<u8>> {
    let m = fs::metadata(path).context("無法讀取，請重新選取字型檔")?;
    ensure!(m.is_file() && m.len() <= LIMIT, "字型須小於 96 MB");
    let data = fs::read(path)?;
    if index == 0 {
        return Ok(data);
    }
    extract(&data, index).context("無法讀取這個字型")
}
fn extract(data: &[u8], index: u32) -> Option<Vec<u8>> {
    let at = *starts(data)?.get(index as usize)? as usize;
    let count = u16::from_be_bytes(data.get(at + 4..at + 6)?.try_into().ok()?) as usize;
    let records = data.get(at + 12..at + 12 + count * 16)?;
    let mut out = data.get(at..at + 12)?.to_vec();
    let mut body = vec![];
    let start = 12 + records.len();
    for r in records.as_chunks::<16>().0 {
        let (from, len) = (word(r, 8)? as usize, word(r, 12)? as usize);
        out.extend_from_slice(&r[..8]);
        out.extend_from_slice(&u32::try_from(start + body.len()).ok()?.to_be_bytes());
        out.extend_from_slice(&r[12..]);
        body.extend_from_slice(data.get(from..from.checked_add(len)?)?);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    out.extend(body);
    Some(out)
}

/// The shapes of a short text in a face, for a picture of it.
pub struct Specimen {
    pub size: [usize; 2],
    /// How much of each pixel is covered.
    pub ink: Vec<u8>,
    /// Characters that the font does not have.
    pub missing: String,
}
struct Pen {
    path: resvg::tiny_skia::PathBuilder,
    x: f32,
    y: f32,
    k: f32,
}
impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x * self.k, self.y - y * self.k);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x * self.k, self.y - y * self.k);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let (ox, oy, k) = (self.x, self.y, self.k);
        self.path
            .quad_to(ox + a * k, oy - b * k, ox + x * k, oy - y * k);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let (ox, oy, k) = (self.x, self.y, self.k);
        self.path.cubic_to(
            ox + a * k,
            oy - b * k,
            ox + c * k,
            oy - d * k,
            ox + x * k,
            oy - y * k,
        );
    }
    fn close(&mut self) {
        self.path.close();
    }
}
/// Draws `text` with letters of `em` pixels, at most `width` pixels wide.
pub fn specimen(data: &[u8], index: u32, text: &str, em: f32, width: u32) -> Result<Specimen> {
    use resvg::tiny_skia as ts;
    let face = ttf_parser::Face::parse(data, index).map_err(|e| anyhow::anyhow!("{e}"))?;
    let k = em / f32::from(face.units_per_em());
    let high = (em * 1.36).ceil() as u32;
    let mut pen = Pen {
        path: ts::PathBuilder::new(),
        x: em * 0.06,
        y: em * 1.04,
        k,
    };
    let mut missing = String::new();
    for c in text.chars() {
        let id = face.glyph_index(c).filter(|g| g.0 != 0);
        let Some(id) = id else {
            if !c.is_whitespace() && !missing.contains(c) {
                missing.push(c);
            }
            continue;
        };
        let step = face.glyph_hor_advance(id).unwrap_or(0);
        if pen.x < width as f32 {
            face.outline_glyph(id, &mut pen);
        }
        pen.x += f32::from(step) * k;
    }
    let wide = (pen.x.ceil() as u32 + 2).clamp(1, width.max(1));
    let mut pix = ts::Pixmap::new(wide, high.max(1)).context("預覽過大")?;
    if let Some(path) = pen.path.finish() {
        let paint = ts::Paint {
            anti_alias: true,
            ..Default::default()
        };
        pix.fill_path(
            &path,
            &paint,
            ts::FillRule::Winding,
            ts::Transform::identity(),
            None,
        );
    }
    Ok(Specimen {
        size: [wide as usize, high as usize],
        ink: pix.pixels().iter().map(|p| p.alpha()).collect(),
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FONT as TC;

    /// Two copies of a font in one collection, the second with its tables shared.
    fn collection() -> Vec<u8> {
        let count = u16::from_be_bytes([TC[4], TC[5]]) as usize;
        let head = 12 + count * 16;
        let mut out = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
        let gap = 20 + head;
        out.extend(20u32.to_be_bytes());
        out.extend(20u32.to_be_bytes());
        let mut top = TC[..head].to_vec();
        for r in top[12..].as_chunks_mut::<16>().0 {
            let at = word(r, 8).unwrap() + (gap - head) as u32;
            r[8..12].copy_from_slice(&at.to_be_bytes());
        }
        out.extend(top);
        out.extend(&TC[head..]);
        out
    }
    #[test]
    fn every_face_of_a_collection_is_listed_and_loads_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Two.ttc");
        fs::write(&path, collection()).unwrap();
        let list = faces(&path);
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|t| t.traditional && t.chinese));
        assert_eq!(list[1].index, 1);
        let key = list[1].key();
        assert!(key.to_str().unwrap().ends_with("Two.ttc#1"));
        assert_eq!(locate(&key), (path.clone(), 1));
        let alone = load(&path, 1).unwrap();
        let face = ttf_parser::Face::parse(&alone, 0).unwrap();
        let first = ttf_parser::Face::parse(TC, 0).unwrap();
        assert_eq!(face.glyph_index('繡'), first.glyph_index('繡'));
        let style = crate::model::Style::default();
        let a = crate::model::lettering("繡", &style, &alone).unwrap();
        let b = crate::model::lettering("繡", &style, TC).unwrap();
        assert_eq!(
            a.points, b.points,
            "the same letter gives the same stitches"
        );
    }
    #[test]
    fn a_hash_in_a_file_name_is_not_a_face() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a#3");
        fs::write(&path, b"x").unwrap();
        assert_eq!(locate(&path), (path.clone(), 0));
    }
    #[test]
    fn font_files_are_found_in_folders_whatever_their_case() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("more")).unwrap();
        for name in ["A.TTF", "more/b.ttc", "extra.exe"] {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        let mut files = BTreeSet::new();
        scan(dir.path(), 2, &mut files);
        assert_eq!(files.len(), 2);
    }
    #[test]
    fn broken_files_give_no_face() {
        let dir = tempfile::tempdir().unwrap();
        for (i, data) in [
            &b""[..],
            b"ttcf",
            b"no font at all",
            &TC[..400],
            &TC[..90],
            b"ttcf\0\x01\0\0\xff\xff\xff\xff\xff\xff\xff\xff",
        ]
        .iter()
        .enumerate()
        {
            let path = dir.path().join(format!("{i}.ttf"));
            fs::write(&path, data).unwrap();
            assert!(faces(&path).is_empty(), "{i}");
            assert!(load(&path, 2).is_err(), "{i}");
        }
    }
    #[test]
    fn a_specimen_tells_what_is_missing() {
        let s = specimen(TC, 0, "繡\u{10FFFF}a", 40., 300).unwrap();
        assert_eq!(s.missing, "\u{10FFFF}");
        assert_eq!(s.ink.len(), s.size[0] * s.size[1]);
        assert!(s.ink.iter().any(|v| *v > 200));
        let long = specimen(TC, 0, &"繡".repeat(60), 40., 300).unwrap();
        assert_eq!(long.size[0], 300);
    }
    #[test]
    fn weights_get_plain_names_unless_two_cuts_share_one() {
        let face = |style: &str, weight, italic| Type {
            path: format!("{style}.ttf").into(),
            index: 0,
            family: "A".into(),
            name: "A".into(),
            style: style.into(),
            weight,
            italic,
            traditional: false,
            chinese: false,
        };
        let list = arrange(vec![
            face("Bold", 700, false),
            face("Regular", 400, false),
            face("Condensed", 400, false),
            face("Italic", 400, true),
        ]);
        let names: Vec<_> = list.iter().map(|t| t.style.as_str()).collect();
        assert_eq!(names, ["Condensed", "Regular", "粗體", "標準斜體"]);
    }
}

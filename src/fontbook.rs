//! Compare real stitch runs without replacing a recipe, font or batch until confirmed.
use super::*;
use anyhow::ensure;
use std::{collections::BTreeSet, fs, path::Path, sync::Arc, thread::JoinHandle, time::Duration};
use stitch_design::model::Style;

const FONT_LIMIT: u64 = 96 * 1024 * 1024;

#[derive(Default, serde::Deserialize, serde::Serialize)]
struct Picks {
    stars: BTreeSet<PathBuf>,
    recent: Vec<PathBuf>,
}
impl Picks {
    fn location() -> Option<PathBuf> {
        Some(recovery::directory()?.parent()?.join("font-picks.json"))
    }
    fn load() -> Self {
        let read = || {
            let path = Self::location()?;
            if fs::metadata(&path).ok()?.len() > 1_000_000 {
                return None;
            }
            serde_json::from_slice(&fs::read(path).ok()?).ok()
        };
        read().unwrap_or_default()
    }
    fn save(&self) -> Result<()> {
        let path = Self::location().context("無法取得字型偏好目錄")?;
        fs::create_dir_all(path.parent().context("偏好資料夾不存在")?)?;
        stitch_design::transfer::store(&path, &serde_json::to_vec(self)?, true)
    }
    fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(15);
    }
}

#[derive(Clone)]
enum Source {
    Builtin,
    Current(Arc<Vec<u8>>),
    File(PathBuf),
}
#[derive(Clone)]
struct Face {
    name: String,
    source: Source,
}
impl Face {
    fn file(path: PathBuf) -> Self {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self {
            name,
            source: Source::File(path),
        }
    }
    fn key(&self) -> PathBuf {
        match &self.source {
            Source::Builtin => PathBuf::from("Noto Sans TC"),
            Source::File(path) => path.clone(),
            Source::Current(_) => PathBuf::from(&self.name),
        }
    }
    fn kind(&self) -> &'static str {
        match &self.source {
            Source::Builtin => "內建",
            Source::Current(v)
                if v.starts_with(b"BX001")
                    || v.starts_with(b"STF1\n")
                    || v.starts_with(b"STF2\n") =>
            {
                "針跡"
            }
            Source::Current(_) => "目前",
            Source::File(p) => match suffix(p).as_str() {
                "bx" | "stitchfont" => "針跡",
                "ttc" => "TTC 1",
                "otf" => "OTF",
                _ => "TTF",
            },
        }
    }
    fn bytes(&self) -> Result<std::borrow::Cow<'_, [u8]>> {
        Ok(match &self.source {
            Source::Builtin => std::borrow::Cow::Borrowed(FONT),
            Source::Current(v) => std::borrow::Cow::Borrowed(v.as_slice()),
            Source::File(file) => {
                let m = fs::metadata(file).context("無法讀取，請重新選取字型檔")?;
                ensure!(m.is_file() && m.len() <= FONT_LIMIT, "字型須小於 96 MB");
                std::borrow::Cow::Owned(fs::read(file)?)
            }
        })
    }
}
fn suffix(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn scan_fonts(dir: &Path, depth: usize, out: &mut BTreeSet<PathBuf>) {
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
        if kind.is_dir() && depth > 0 {
            scan_fonts(&p, depth - 1, out);
        } else if kind.is_file() && matches!(suffix(&p).as_str(), "ttf" | "otf" | "ttc") {
            out.insert(p);
        }
    }
}
fn system_fonts() -> Vec<Face> {
    let mut paths = BTreeSet::new();
    #[cfg(target_os = "macos")]
    {
        for dir in ["/System/Library/Fonts", "/Library/Fonts"] {
            scan_fonts(Path::new(dir), 2, &mut paths);
        }
        if let Some(home) = std::env::var_os("HOME") {
            scan_fonts(&PathBuf::from(home).join("Library/Fonts"), 2, &mut paths);
        }
    }
    #[cfg(windows)]
    {
        for (root, sub) in [
            ("WINDIR", "Fonts"),
            ("LOCALAPPDATA", "Microsoft/Windows/Fonts"),
        ] {
            if let Some(base) = std::env::var_os(root) {
                scan_fonts(&PathBuf::from(base).join(sub), 2, &mut paths);
            }
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    scan_fonts(Path::new("/usr/share/fonts"), 3, &mut paths);
    let mut fonts = paths.into_iter().map(Face::file).collect::<Vec<_>>();
    // Offer common CJK choices first, while still verifying every glyph against the file.
    fonts.sort_by_cached_key(|f| {
        let s = f.name.to_lowercase();
        let rank = [
            "songti",
            "msjh",
            "stheiti medium",
            "mingliu",
            "pingfang",
            "msyh",
            "hiragino sans gb",
            "arial unicode",
            "arial",
        ]
        .iter()
        .position(|x| s == *x)
        .unwrap_or(99);
        (rank, s)
    });
    fonts
}

#[derive(Default)]
struct Sample {
    text: String,
    style: Style,
    original: Option<Layer>,
    rows: Vec<(usize, String)>,
    row: Option<usize>,
}
impl Sample {
    fn from_app(app: &Studio) -> Result<Self> {
        if app.tab == 1 {
            let rows: Vec<_> = app
                .p
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| !r.done)
                .map(|(i, r)| {
                    (
                        i,
                        if app.p.print_id {
                            format!("{} {}", r.name, r.id)
                        } else {
                            r.name.clone()
                        },
                    )
                })
                .collect();
            let preview = app.ctl.preview.as_ref().map(|v| v.0);
            let (i, text) = rows
                .iter()
                .find(|(i, t)| Some(*i) == preview && !t.trim().is_empty())
                .or_else(|| rows.iter().find(|(_, t)| !t.trim().is_empty()))
                .context("請先匯入含姓名的未完成名單")?;
            Ok(Self {
                text: text.clone(),
                style: app.p.rows[*i]
                    .layout
                    .as_ref()
                    .unwrap_or(&app.p.style)
                    .clone(),
                row: Some(*i),
                rows,
                original: None,
            })
        } else {
            ensure!(!app.text.trim().is_empty(), "請先輸入要比較的文字");
            let original = app
                .p
                .layers
                .get(app.chosen)
                .filter(|l| l.recipe.is_some())
                .cloned();
            ensure!(
                !original.as_ref().is_some_and(|l| l.locked),
                "請先解鎖文字物件"
            );
            ensure!(app.selected().len() <= 1, "請先選擇一個文字物件");
            Ok(Self {
                text: app.text.clone(),
                style: app.work.editor.as_ref().unwrap_or(&app.p.style).clone(),
                original,
                ..Default::default()
            })
        }
    }

    fn check_chars(&self, data: &[u8]) -> Result<()> {
        // Coverage is checked against each source directly. System fallback could hide a
        // missing character in a screen font and cannot substitute for a stitch alphabet.
        let absent = |has: &dyn Fn(char) -> bool| -> Result<()> {
            let mut missing = BTreeSet::new();
            let mut affected = Vec::new();
            let mut check = |s: &str| {
                let mut bad = false;
                for c in s.chars().filter(|c| !c.is_whitespace()) {
                    if !has(c) {
                        missing.insert(c);
                        bad = true;
                    }
                }
                bad
            };
            check(&self.text);
            for (i, text) in &self.rows {
                if check(text) {
                    affected.push((i + 1).to_string());
                }
            }
            let detail = if affected.is_empty() {
                String::new()
            } else {
                format!(
                    " · 影響 {} 筆（工單順序 {}）",
                    affected.len(),
                    affected.join("、")
                )
            };
            ensure!(
                missing.is_empty(),
                "缺字「{}」{detail}",
                missing.into_iter().collect::<String>()
            );
            Ok(())
        };
        if data.starts_with(b"BX001") {
            let bx = zigzag_core::formats::bx::BxFont::parse(data, "BX")?;
            absent(&|c| bx.glyphs.contains_key(&c))
        } else if let Some(body) = data
            .strip_prefix(b"STF1\n")
            .or_else(|| data.strip_prefix(b"STF2\n"))
        {
            #[derive(serde::Deserialize)]
            struct Keys {
                letters: std::collections::BTreeMap<char, serde::de::IgnoredAny>,
            }
            let set = serde_json::from_slice::<Keys>(body)?;
            absent(&|c| set.letters.contains_key(&c))
        } else {
            let face =
                ttf_parser::Face::parse(data, 0).map_err(|_| anyhow::anyhow!("無法辨識字型"))?;
            absent(&|c| face.glyph_index(c).is_some())
        }
    }
    fn proof(&self, face: &Face) -> Result<LetterProof> {
        let font = face.bytes()?;
        self.check_chars(&font)?;
        let layer = if let Some(l) = &self.original {
            l.reletter(&self.text, &self.style, &font)?
        } else {
            lettering(&self.text, &self.style, &font)?
        };
        let mut bounds = Rect::NOTHING;
        let mut count = 0usize;
        for p in layer.points.iter().filter(|p| p.op == Kind::Sew) {
            bounds.extend_with(pos2(p.x as f32, -(p.y as f32)));
            count += 1;
        }
        ensure!(count > 0, "這個字型沒有可用落針");
        let note = if layer.note.is_empty() {
            "字寬 100%".to_owned()
        } else {
            layer.note.clone()
        };
        Ok(LetterProof {
            bounds,
            count,
            note,
            layer,
            crc: crc32fast::hash(&font),
        })
    }
}
struct LetterProof {
    layer: Layer,
    count: usize,
    bounds: Rect,
    note: String,
    crc: u32,
}
impl LetterProof {
    fn draw(&self, ui: &mut Ui, scale: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::hover());
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 7, Color32::from_rgb(18, 41, 77));
        let center = r.center() - self.bounds.center().to_vec2() * scale;
        let mut prev = center;
        for p in &self.layer.points {
            let q = center + vec2(p.x as f32, -(p.y as f32)) * scale;
            if p.op == Kind::Sew {
                painter.line_segment(
                    [prev, q],
                    Stroke::new(1.05_f32, Color32::from_rgb(124, 228, 246)),
                );
            }
            prev = q;
        }
    }
}

type Outcome = Result<LetterProof, String>;
struct Choice {
    id: usize,
    preview: Option<Outcome>,
}

#[derive(Default)]
pub(super) struct FontBook {
    pub open: bool,
    picks: Picks,
    filter: usize,
    query: String,
    sample: Arc<Sample>,
    catalog: Vec<Face>,
    slots: Vec<Choice>,
    worker: Option<(usize, JoinHandle<Outcome>)>,
    replace: bool,
    issue: String,
}
impl FontBook {
    // At most one render in flight. Dropping a slot never applies its result elsewhere.
    fn poll(&mut self, ctx: &eg::Context) {
        if self.worker.as_ref().is_some_and(|(_, j)| j.is_finished()) {
            let (id, j) = self.worker.take().unwrap();
            if let Some(slot) = self.slots.iter_mut().find(|s| s.id == id) {
                slot.preview = Some(
                    j.join()
                        .unwrap_or_else(|_| Err("試排失敗，請換用其他字型".into())),
                );
            }
        }
        if self.worker.is_none()
            && let Some(slot) = self.slots.iter_mut().find(|s| s.preview.is_none())
        {
            let sample = self.sample.clone();
            let face = self.catalog[slot.id].clone();
            match std::thread::Builder::new()
                .spawn(move || sample.proof(&face).map_err(|e| format!("{e:#}")))
            {
                Ok(job) => self.worker = Some((slot.id, job)),
                Err(e) => slot.preview = Some(Err(e.to_string())),
            }
        }
        if self.worker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(35));
        }
    }
    fn choose(&mut self, id: usize) {
        self.replace = false;
        self.issue.clear();
        if self.slots.iter().any(|s| s.id == id) {
            self.slots.retain(|s| s.id != id);
            return;
        }
        if self.slots.len() == 3 {
            self.slots.pop();
        }
        self.slots.push(Choice { id, preview: None });
    }
    fn listing(&mut self, ui: &mut Ui) {
        ui.set_width(244.);
        search(ui, &mut self.query, "搜尋字型或檔名");
        if let Some(i) = strip(
            ui,
            Some(self.filter),
            &["全部", "收藏", "最近", "針跡"],
            ui.available_width(),
        ) {
            self.filter = i;
        }
        let q = self.query.trim().to_lowercase();
        let mut ids: Vec<_> = self
            .catalog
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let listed = match self.filter {
                    1 => self.picks.stars.contains(&f.key()),
                    2 => self.picks.recent.contains(&f.key()),
                    3 => f.kind() == "針跡",
                    _ => true,
                };
                let title = match &f.source {
                    Source::File(p) => p.file_name().and_then(|s| s.to_str()).unwrap_or(&f.name),
                    _ => &f.name,
                };
                (listed && (q.is_empty() || title.to_lowercase().contains(&q))).then_some(i)
            })
            .collect();
        if self.filter == 2 {
            ids.sort_by_key(|&i| {
                self.picks
                    .recent
                    .iter()
                    .position(|k| *k == self.catalog[i].key())
            });
        }
        if ids.is_empty() {
            small(ui, "此分類無相符字型");
        }
        let mut clicked = None;
        ScrollArea::vertical()
            .id_salt("font-directory")
            .max_height(324.)
            .auto_shrink([false, false])
            .show_rows(ui, LINE, ids.len(), |ui, range| {
                for j in range {
                    let id = ids[j];
                    let f = &self.catalog[id];
                    if item(
                        ui,
                        None,
                        &f.name,
                        f.kind(),
                        self.slots.iter().any(|s| s.id == id),
                    )
                    .on_hover_text(f.key().display().to_string())
                    .clicked()
                    {
                        clicked = Some(id);
                    }
                }
            });
        if let Some(id) = clicked {
            self.choose(id);
        }
        if tool(ui, "folder", "加入字型檔").clicked()
            && let Some(path) = FileDialog::new()
                .add_filter("字型", &["ttf", "ttc", "otf", "bx", "stitchfont"])
                .pick_file()
        {
            let id = self
                .catalog
                .iter()
                .position(|f| f.key() == path)
                .unwrap_or_else(|| {
                    self.catalog.push(Face::file(path));
                    self.catalog.len() - 1
                });
            if !self.slots.iter().any(|s| s.id == id) {
                self.choose(id);
            }
        }
        small(ui, "TTC 預覽第一款字型");
    }

    fn compare(&mut self, ui: &mut Ui) -> Option<usize> {
        let mut chosen = None;
        let mut remove = None;
        let mut scale = f32::MAX;
        for s in &self.slots {
            if let Some(Ok(p)) = &s.preview {
                scale = scale
                    .min(66. / p.bounds.height().max(1.))
                    .min(342. / p.bounds.width().max(1.));
            }
        }
        let action = if self.sample.row.is_some() {
            "套用未完成列"
        } else if self.sample.original.is_some() {
            "套用這一件"
        } else {
            "加入文字物件"
        };
        let needs_consent = |proof: &LetterProof| {
            self.sample
                .original
                .as_ref()
                .is_some_and(|l| l.modified || l.font_id.is_some_and(|id| id != proof.crc))
        };
        let manual = self
            .slots
            .iter()
            .any(|s| matches!(&s.preview, Some(Ok(proof)) if needs_consent(proof)));
        if manual {
            check(
                ui,
                &mut self.replace,
                "同意更換來源字型並重排這一件（取代手改針跡）",
            );
        }
        if self.slots.is_empty() {
            note(ui, "從左側選取字型，最多比較三款。");
        }
        for slot in &self.slots {
            let face = &self.catalog[slot.id];
            let path = face.key();
            ui.push_id(slot.id, |ui| {
                Frame::new()
                    .fill(look(ui).card)
                    .corner_radius(10)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let width = ui.available_width() - 149.;
                            ui.add_sized(
                                [width, 25.],
                                Label::new(RichText::new(&face.name).strong()).truncate(),
                            )
                            .on_hover_text(path.display().to_string());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("移除").clicked() {
                                    remove = Some(slot.id);
                                }
                                let star = self.picks.stars.contains(&path);
                                if ui
                                    .selectable_label(star, if star { "已收藏" } else { "收藏" })
                                    .clicked()
                                {
                                    if star {
                                        self.picks.stars.remove(&path);
                                    } else {
                                        self.picks.stars.insert(path);
                                    }
                                    if self.picks.save().is_err() {
                                        self.issue = "偏好未能儲存，只在本次有效".into();
                                    }
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(357., 78.),
                                Layout::top_down(Align::Min),
                                |ui| match &slot.preview {
                                    None => {
                                        ui.spinner();
                                        small(ui, "正在計算落針…");
                                    }
                                    Some(Err(e)) => {
                                        ScrollArea::vertical().max_height(78.).show(ui, |ui| {
                                            ui.colored_label(warn(ui), e);
                                        });
                                    }
                                    Some(Ok(proof)) => proof.draw(ui, scale),
                                },
                            );
                            if let Some(Ok(proof)) = &slot.preview {
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(format!(
                                        "{:.1} × {:.1} mm  ·  {} 針",
                                        proof.bounds.width() / 10.,
                                        proof.bounds.height() / 10.,
                                        proof.count
                                    ));
                                    ui.add(
                                        Label::new(
                                            RichText::new(&proof.note).size(13.).color(muted(ui)),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&proof.note);
                                    if ui
                                        .add_enabled(
                                            !needs_consent(proof) || self.replace,
                                            Button::new(action)
                                                .min_size(vec2(ui.available_width(), 32.)),
                                        )
                                        .clicked()
                                    {
                                        chosen = Some(slot.id);
                                    }
                                });
                            }
                        });
                    });
            });
        }
        if let Some(id) = remove {
            self.choose(id);
        }
        chosen
    }
}
impl Studio {
    pub(super) fn font_book_button(&mut self, ui: &mut Ui) {
        pad(ui, |ui| {
            if ui
                .add(
                    Button::image_and_text(svg(ui, "text", 18., accent(ui)), "比較字型與試排")
                        .min_size(vec2(ui.available_width(), 34.)),
                )
                .clicked()
            {
                self.start_font_book();
            }
        });
    }
    pub(super) fn start_font_book(&mut self) {
        let sample = match Sample::from_app(self) {
            Ok(s) => Arc::new(s),
            Err(e) => {
                self.status = Status::hint(e.to_string());
                return;
            }
        };
        let mut book = FontBook {
            open: true,
            picks: Picks::load(),
            sample,
            ..Default::default()
        };
        book.catalog.push(Face {
            name: "Noto Sans TC".into(),
            source: Source::Builtin,
        });
        if self.p.custom
            && let Some(data) = &self.font
        {
            book.catalog.push(Face {
                name: self.font_name.clone(),
                source: Source::Current(Arc::new(data.clone())),
            });
        }
        let system = system_fonts();
        let defaults = book.catalog.len() + system.len();
        book.catalog.extend(system);
        // Only re-open remembered paths through a user's explicit selection.
        for path in book.picks.recent.iter().chain(&book.picks.stars) {
            if path.is_absolute() && !book.catalog.iter().any(|f| f.key() == *path) {
                book.catalog.push(Face::file(path.clone()));
            }
        }
        for id in 0..defaults.min(3) {
            book.choose(id);
        }
        self.work.fonts = book;
    }
    fn commit_font(&mut self, book: &mut FontBook, id: usize) -> Result<()> {
        let face = book.catalog.get(id).context("找不到字型")?;
        let proof = book
            .slots
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.preview.as_ref())
            .and_then(|v| v.as_ref().ok())
            .context("請先完成試排")?;
        let sample = &book.sample;
        let now = Sample::from_app(self)?;
        ensure!(
            now.text == sample.text
                && now.style == sample.style
                && now.original == sample.original
                && now.rows == sample.rows
                && now.row == sample.row,
            "來源已變更，請重新比較"
        );
        let bytes = face.bytes()?;
        ensure!(
            crc32fast::hash(&bytes) == proof.crc,
            "字型內容已變更，請重新比較"
        );
        if sample.row.is_some() {
            self.checkpoint();
            for r in &mut self.p.rows {
                if !r.done && !r.hold {
                    r.issue.clear();
                }
            }
            self.status = Status::done("已更新未完成名單的共用字型，請重新預檢");
        } else {
            if let Some(l) = &sample.original {
                let changed = l.font_id.is_some_and(|id| id != proof.crc);
                ensure!(
                    !(l.modified || changed) || book.replace,
                    "請核對並同意取代原字型及手改針跡"
                );
                self.checkpoint();
                self.p.layers[self.chosen] = proof.layer.clone();
                self.status = Status::done("已重排選取的文字");
            } else {
                self.add(Ok(proof.layer.clone()));
            }
            self.work.draft = false;
            self.ctl.overwrite = false;
        }
        // A single name must never change the shared batch font.
        if sample.row.is_some() || self.p.rows.is_empty() {
            self.p.custom = !matches!(face.source, Source::Builtin);
            self.p.external_font = self.p.custom.then_some(proof.crc);
            self.font = self.p.custom.then(|| bytes.into_owned());
            self.font_name = face.name.clone();
        }
        book.picks.remember(face.key());
        Ok(())
    }
    pub(super) fn font_book_dialog(&mut self, ctx: &eg::Context) {
        if !self.work.fonts.open {
            return;
        }
        let mut book = std::mem::take(&mut self.work.fonts);
        book.poll(ctx);
        let mut close = false;
        let mut apply = None;
        let modal = eg::Modal::new(Id::new("font-compare")).show(ctx, |ui| {
            ui.set_width(906.);
            ui.horizontal(|ui| {
                ui.heading("字型比較");
                small(
                    ui,
                    format!(
                        "{} 款  ·  字高 {:.1} mm  ·  行長上限 {:.1} mm",
                        book.catalog.len(),
                        book.sample.style.height,
                        book.sample.style.width
                    ),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = ui.button("取消").clicked();
                });
            });
            let sample = if let Some(i) = book.sample.row {
                format!(
                    "以第 {} 筆試排「{}」 · 同時檢查 {} 筆未完成名單缺字",
                    i + 1,
                    book.sample.text,
                    book.sample.rows.len()
                )
            } else {
                format!(
                    "同一比例預覽「{}」 · 比較文字本身的落針範圍",
                    book.sample.text
                )
            };
            ui.add(Label::new(RichText::new(&sample).color(accent(ui))).truncate())
                .on_hover_text(sample);
            ui.add_space(4.);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| book.listing(ui));
                ui.add_space(6.);
                ui.vertical(|ui| {
                    ui.set_width(632.);
                    ScrollArea::vertical()
                        .id_salt("font-comparisons")
                        .max_height(472.)
                        .show(ui, |ui| {
                            apply = book.compare(ui);
                        });
                });
            });
            ui.separator();
            if !book.issue.is_empty() {
                caution(ui, &book.issue);
            } else {
                small(
                    ui,
                    "選取最多三款，額滿時替換第三款。收藏與最近使用只在本機記錄字型位置。",
                );
            }
        });
        if let Some(id) = apply {
            match self.commit_font(&mut book, id) {
                Ok(()) => {
                    if book.picks.save().is_err() {
                        self.status = Status::hint("已套用，最近字型未能儲存");
                    }
                    return;
                }
                Err(e) => book.issue = e.to_string(),
            }
        }
        if !close && !modal.should_close() {
            self.work.fonts = book;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn built_in(app: &Studio) -> Result<FontBook> {
        let sample = Sample::from_app(app)?;
        let font = Face {
            name: "Noto Sans TC".into(),
            source: Source::Builtin,
        };
        let proof = sample.proof(&font)?;
        Ok(FontBook {
            sample: Arc::new(sample),
            catalog: vec![font],
            slots: vec![Choice {
                id: 0,
                preview: Some(Ok(proof)),
            }],
            ..Default::default()
        })
    }
    #[test]
    fn comparison_fits_small_window_and_escape_does_not_apply() -> Result<()> {
        let mut app = Studio::new();
        app.add_text();
        app.p.layers[0].modified = true;
        let before = app.p.clone();
        let history_len = app.history.len();
        let mut book = built_in(&app)?;
        for id in 1..=2 {
            let face = book.catalog[0].clone();
            book.slots.push(Choice {
                id,
                preview: Some(Ok(book.sample.proof(&face)?)),
            });
            book.catalog.push(face);
        }
        book.open = true;
        app.work.fonts = book;
        let ctx = eg::Context::default();
        setup(&ctx);
        let screen = Rect::from_min_size(pos2(0., 0.), vec2(1000., 650.));
        for i in 0..4 {
            let mut input = eg::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            if i == 3 {
                input.events.push(eg::Event::Key {
                    key: eg::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: eg::Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |ctx| app.font_book_dialog(ctx));
            if i == 2 {
                let rect = ctx
                    .memory(|m| m.area_rect(Id::new("font-compare")))
                    .unwrap();
                assert!(screen.contains_rect(rect), "{rect:?}");
            }
        }
        assert!(!app.work.fonts.open);
        assert!(app.p == before && app.history.len() == history_len);
        Ok(())
    }
    #[test]
    fn builtin_proof_is_real_and_never_mutates_before_apply() -> Result<()> {
        let mut app = Studio::new();
        let before = app.p.clone();
        let mut book = built_in(&app)?;
        assert!(before == app.p && app.history.is_empty());
        let proof = book.slots[0].preview.as_ref().unwrap().as_ref().unwrap();
        assert!(proof.bounds.is_positive() && proof.count > 100);
        let stitches = proof.layer.points.clone();
        app.commit_font(&mut book, 0)?;
        assert_eq!(app.p.layers[0].points, stitches);
        assert_eq!(app.history.len(), 1);
        Ok(())
    }
    #[test]
    fn no_silent_overwrite_of_edits_or_locked_and_stale_text() -> Result<()> {
        let mut app = Studio::new();
        app.add_text();
        app.p.layers[0].modified = true;
        let before = app.p.clone();
        let mut book = built_in(&app)?;
        assert!(app.commit_font(&mut book, 0).is_err());
        assert!(app.p == before);
        book.replace = true;
        app.text = "改名".into();
        assert!(app.commit_font(&mut book, 0).is_err());
        app.p.layers[0].locked = true;
        assert!(Sample::from_app(&app).is_err());
        Ok(())
    }
    #[test]
    fn external_font_change_is_rejected_and_single_text_keeps_batch_font() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("海.stitchfont");
        let data = stitch_design::glyph::library(&[lettering("海", &Style::default(), FONT)?])?;
        fs::write(&path, &data)?;
        let mut app = Studio::new();
        app.text = "海".into();
        app.p.rows.push(Row {
            name: "山".into(),
            ..Default::default()
        });
        let before = app.p.clone();
        let mut book = built_in(&app)?;
        book.catalog[0] = Face::file(path.clone());
        book.slots[0].preview = Some(Ok(book.sample.proof(&book.catalog[0])?));
        fs::write(&path, b"changed")?;
        assert!(app.commit_font(&mut book, 0).is_err());
        assert!(app.p == before && app.history.is_empty());
        fs::write(&path, &data)?;
        app.commit_font(&mut book, 0)?;
        assert!(!app.p.custom && app.font.is_none() && app.p.rows == before.rows);
        assert_eq!(app.p.layers[0].font_id, Some(crc32fast::hash(&data)));
        book.picks.stars.insert(path.clone());
        book.picks.remember(path.clone());
        let prefs: Picks = serde_json::from_slice(&serde_json::to_vec(&book.picks)?)?;
        assert!(prefs.stars.contains(&path));
        assert_eq!(prefs.recent, [path]);
        Ok(())
    }
    #[test]
    fn unfinished_scope_lists_missing_characters_and_preserves_sent_work() -> Result<()> {
        let mut app = Studio::new();
        app.tab = 1;
        app.p.rows = vec![
            Row {
                name: "林".into(),
                done: true,
                issue: "已送出".into(),
                ..Default::default()
            },
            Row {
                name: "海".into(),
                issue: "待修".into(),
                ..Default::default()
            },
            Row {
                name: "海風".into(),
                ..Default::default()
            },
        ];
        let sample = Sample::from_app(&app)?;
        let one = stitch_design::glyph::library(&[lettering("海", &Style::default(), FONT)?])?;
        let error = sample.check_chars(&one).unwrap_err().to_string();
        assert!(error.contains('風') && !error.contains('林') && error.contains("1 筆"));
        let mut book = built_in(&app)?;
        app.commit_font(&mut book, 0)?;
        assert!(app.p.rows[0].done && app.p.rows[0].issue == "已送出");
        assert_eq!(app.p.rows[1].issue, "");
        Ok(())
    }
    #[test]
    fn file_extensions_are_case_insensitive_and_third_slot_is_replaceable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("A.TTF"), b"bad")?;
        fs::write(dir.path().join("extra.exe"), b"skip")?;
        let mut files = BTreeSet::new();
        scan_fonts(dir.path(), 2, &mut files);
        assert_eq!(files.len(), 1);
        let mut book = FontBook::default();
        for i in 0..4 {
            book.choose(i);
        }
        assert_eq!(
            book.slots.iter().map(|s| s.id).collect::<Vec<_>>(),
            [0, 1, 3]
        );
        let f = Face::file(files.pop_first().unwrap());
        assert!(Sample::default().proof(&f).is_err());
        Ok(())
    }
}

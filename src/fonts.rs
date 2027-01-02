//! The fonts of this computer, chosen on the text page by how they look.
use super::*;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Condvar, LazyLock, Mutex, mpsc};
use std::thread::JoinHandle;
use stitch_design::typeface::{self, Type};

/// Height of one font in the list.
const TALL: f32 = 72.;

static OWN: LazyLock<u32> = LazyLock::new(|| crc32fast::hash(FONT));

/// What is remembered on this computer: only where font files are.
#[derive(Clone, Default, serde::Deserialize, serde::Serialize)]
pub(super) struct Picks {
    pub stars: BTreeSet<PathBuf>,
    pub recent: Vec<PathBuf>,
    /// The font files that were used, by the number a project keeps of its font.
    #[serde(default)]
    known: Vec<(u32, PathBuf)>,
}
impl Picks {
    fn location() -> Option<PathBuf> {
        Some(recovery::directory()?.parent()?.join("font-picks.json"))
    }
    pub(super) fn load() -> Self {
        let read = || {
            let path = Self::location()?;
            if std::fs::metadata(&path).ok()?.len() > 1_000_000 {
                return None;
            }
            serde_json::from_slice(&std::fs::read(path).ok()?).ok()
        };
        read().unwrap_or_default()
    }
    pub(super) fn save(&self) -> Result<()> {
        let path = Self::location().context("無法取得字型偏好目錄")?;
        std::fs::create_dir_all(path.parent().context("偏好資料夾不存在")?)?;
        stitch_design::transfer::store(&path, &serde_json::to_vec(self)?, true)
    }
    pub(super) fn remember(&mut self, path: PathBuf, crc: u32) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path.clone());
        self.recent.truncate(15);
        self.known.retain(|k| k.0 != crc);
        self.known.insert(0, (crc, path));
        self.known.truncate(200);
    }
    fn place(&self, crc: u32) -> Option<&Path> {
        self.known
            .iter()
            .find(|k| k.0 == crc)
            .map(|k| k.1.as_path())
    }
}

/// A font picture that is wanted: which face, which text, and how large.
#[derive(Clone)]
struct Ask {
    key: PathBuf,
    text: Arc<str>,
    em: f32,
    width: u32,
}
pub(super) struct Shot {
    pub(super) picture: Option<TextureHandle>,
    missing: String,
    text: Arc<str>,
    em: f32,
}
type Drawn = (Ask, Option<typeface::Specimen>);
#[derive(Default)]
struct Queue {
    asks: Mutex<(Vec<Ask>, bool)>,
    bell: Condvar,
}
/// Draws font pictures aside, those on screen first.
struct Painter {
    queue: Arc<Queue>,
    done: mpsc::Receiver<Drawn>,
}
impl Painter {
    fn new(ctx: eg::Context) -> Self {
        let queue = Arc::new(Queue::default());
        let (send, done) = mpsc::channel();
        let own = queue.clone();
        std::thread::spawn(move || {
            loop {
                let ask = {
                    let mut asks = own.asks.lock().unwrap();
                    loop {
                        if asks.1 {
                            return;
                        }
                        if !asks.0.is_empty() {
                            break asks.0.remove(0);
                        }
                        asks = own.bell.wait(asks).unwrap();
                    }
                };
                let (path, index) = typeface::locate(&ask.key);
                let shot = std::fs::read(path)
                    .ok()
                    .and_then(|d| typeface::specimen(&d, index, &ask.text, ask.em, ask.width).ok());
                if send.send((ask, shot)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { queue, done }
    }
    /// Replaces what is waiting, so that rows scrolled away are not drawn.
    fn want(&self, asks: Vec<Ask>) {
        self.queue.asks.lock().unwrap().0 = asks;
        self.queue.bell.notify_one();
    }
}
impl Drop for Painter {
    fn drop(&mut self) {
        if let Ok(mut asks) = self.queue.asks.lock() {
            asks.1 = true;
        }
        self.queue.bell.notify_one();
    }
}

#[derive(Default)]
pub(super) struct Fonts {
    pub picks: Picks,
    list: Option<Arc<Vec<Type>>>,
    scan: Option<JoinHandle<Vec<Type>>>,
    painter: Option<Painter>,
    pub(super) shots: HashMap<PathBuf, Shot>,
    query: String,
    /// 中文, 英文 or 用過, once chosen.
    shelf: Option<usize>,
    /// The shelf and font the list last stood at, to bring a new one into view.
    shown: Option<(usize, Option<PathBuf>)>,
    /// The object that was given this font on purpose, so it needs no second question.
    meant: Option<(usize, u32)>,
}
/// The plain weight of a family.
pub(super) fn regular(family: &[Type]) -> &Type {
    family
        .iter()
        .min_by_key(|t| (t.italic, t.weight.abs_diff(400)))
        .expect("a family has a face")
}
pub(super) fn title(t: &Type) -> String {
    format!("{} {}", t.name, t.style)
}
impl Fonts {
    pub(super) fn new() -> Self {
        Self {
            picks: Picks::load(),
            ..Default::default()
        }
    }
    /// The fonts of this computer, waiting for them if needed.
    pub(super) fn all(&mut self) -> Arc<Vec<Type>> {
        if self.list.is_none() {
            let list = match self.scan.take() {
                Some(job) => job.join().unwrap_or_default(),
                None => typeface::installed(),
            };
            self.list = Some(Arc::new(list));
        }
        self.list.clone().unwrap_or_default()
    }
    /// The same list without waiting.
    fn ready(&mut self, ctx: &eg::Context) -> Option<Arc<Vec<Type>>> {
        if self.list.is_none() {
            let later = ctx.clone();
            let job = self.scan.get_or_insert_with(|| {
                std::thread::spawn(move || {
                    let list = typeface::installed();
                    later.request_repaint();
                    list
                })
            });
            if !job.is_finished() {
                ctx.request_repaint_after(std::time::Duration::from_millis(40));
                return None;
            }
            self.all();
        }
        self.list.clone()
    }
    #[cfg(test)]
    pub(super) fn only(&mut self, files: &[&Path]) {
        let list = files.iter().flat_map(|p| typeface::faces(p)).collect();
        self.list = Some(Arc::new(typeface::arrange(list)));
    }
    /// Takes pictures that are done.
    fn collect(&mut self, ctx: &eg::Context) {
        let Some(painter) = &self.painter else {
            return;
        };
        while let Ok((ask, drawn)) = painter.done.try_recv() {
            let (picture, missing) = match drawn {
                Some(s) => {
                    let ink = s.ink.iter().map(|a| Color32::from_white_alpha(*a));
                    let image = ColorImage::new(s.size, ink.collect());
                    let name = ask.key.to_string_lossy().into_owned();
                    let t = ctx.load_texture(name, image, TextureOptions::LINEAR);
                    (Some(t), s.missing)
                }
                None => (None, String::new()),
            };
            if self.shots.len() > 500 {
                self.shots.clear();
            }
            let shot = Shot {
                picture,
                missing,
                text: ask.text,
                em: ask.em,
            };
            self.shots.insert(ask.key, shot);
        }
    }
}

/// One font: its name, and the text written with it.
fn sample(ui: &mut Ui, t: &Type, tail: &str, shot: Option<&Shot>, on: bool) -> Response {
    let l = look(ui);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), TALL), Sense::click());
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, enabled, on, &t.name));
    let face = r.shrink2(vec2(0., 2.));
    if on {
        ui.painter().rect_filled(face, 8, l.soft);
    } else if res.hovered() {
        ui.painter().rect_filled(face, 8, l.field);
    }
    let missing = shot.map_or("", |s| &s.missing);
    let (tail, col) = if missing.is_empty() {
        (tail.to_owned(), l.sub)
    } else {
        (format!("缺 {} 字", missing.chars().count()), warn(ui))
    };
    let (left, right) = (r.left() + 10., r.right() - 10.);
    let tail = words(ui, &tail, 14., col, 90., false);
    let room = right - left - tail.size().x - 10.;
    let y = r.top() + 18.;
    put(ui, pos2(right - tail.size().x, y), tail, col);
    let name = if on { l.key } else { l.sub };
    put(
        ui,
        pos2(left, y),
        words(ui, &t.name, 14., name, room, false),
        name,
    );
    if let Some(p) = shot.and_then(|s| s.picture.as_ref()) {
        let size = p.size_vec2() / ui.ctx().pixels_per_point();
        let at = Rect::from_min_size(pos2(left, r.bottom() - 6. - size.y), size);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        ui.painter_at(face).image(p.id(), at, uv, l.ink);
    }
    ring(ui, &res, face);
    let res = res.on_hover_cursor(CursorIcon::PointingHand);
    if missing.is_empty() {
        res.on_hover_text(&t.name)
    } else {
        res.on_hover_text(format!("{} · 缺字「{missing}」", t.name))
    }
}

impl Studio {
    /// The number of the font in use, as projects and objects keep it.
    pub(super) fn font_mark(&self) -> Option<u32> {
        if self.p.custom {
            self.font.as_ref().and(self.p.external_font)
        } else {
            Some(*OWN)
        }
    }
    /// The chosen text was made with another font than the one in use.
    pub(super) fn font_differs(&self, l: &Layer) -> bool {
        l.font_id.is_some_and(|id| self.font_mark() != Some(id))
    }
    /// The same, unless that font was chosen for this very text just now.
    pub(super) fn font_asks(&self, l: &Layer) -> bool {
        let meant = self
            .font_mark()
            .is_some_and(|crc| self.fonts.meant == Some((self.chosen, crc)));
        self.font_differs(l) && !meant
    }
    pub(super) fn own_font(&mut self) {
        self.p.custom = false;
        self.p.external_font = None;
        self.p.font_label.clear();
        self.font = None;
        self.font_name = "Noto Sans TC".into();
        self.mean_font();
    }
    fn mean_font(&mut self) {
        self.fonts.meant = self.font_mark().map(|crc| (self.chosen, crc));
        let other = self
            .p
            .layers
            .get(self.chosen)
            .is_some_and(|l| l.recipe.is_some() && self.font_differs(l));
        self.work.draft |= other && self.tab != 1;
    }
    /// Uses a font file, or one face of it.
    pub(super) fn use_font(&mut self, key: &Path) -> Result<()> {
        let (path, index) = typeface::locate(key);
        let data = typeface::load(&path, index)?;
        anyhow::ensure!(stitch_design::glyph::validate(&data), "無法讀取字型");
        let crc = crc32fast::hash(&data);
        self.take_font(key, data, crc);
        self.fonts.picks.remember(key.to_owned(), crc);
        // Without the note of it, the font still works for now.
        let _ = self.fonts.picks.save();
        self.mean_font();
        Ok(())
    }
    fn take_font(&mut self, key: &Path, data: Vec<u8>, crc: u32) {
        let listed = self
            .fonts
            .list
            .as_ref()
            .and_then(|l| l.iter().find(|t| t.key() == key));
        self.p.font_label = listed.map(title).unwrap_or_default();
        self.font_name = if let Some(t) = listed {
            title(t)
        } else {
            let (path, _) = typeface::locate(key);
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        };
        self.font = Some(data);
        self.p.external_font = Some(crc);
        self.p.custom = true;
    }
    /// Finds the font of a project again, where it was last or by its name.
    pub(super) fn find_font(&mut self) {
        if !self.p.custom {
            self.font = None;
            self.font_name = "Noto Sans TC".into();
            return;
        }
        self.font = None;
        self.font_name = "請重新指定".into();
        let Some(crc) = self.p.external_font else {
            return;
        };
        let label = self.p.font_label.clone();
        let mut places: Vec<_> = self
            .fonts
            .picks
            .place(crc)
            .map(Path::to_owned)
            .into_iter()
            .collect();
        if !label.is_empty() {
            let all = self.fonts.all();
            places.extend(all.iter().filter(|t| title(t) == label).map(Type::key));
        }
        for key in places {
            let (path, index) = typeface::locate(&key);
            // Only the very same font gives the same stitches.
            if let Ok(data) = typeface::load(&path, index)
                && crc32fast::hash(&data) == crc
            {
                self.take_font(&key, data, crc);
                if self.p.font_label.is_empty() && !label.is_empty() {
                    self.p.font_label.clone_from(&label);
                    self.font_name = label;
                }
                return;
            }
        }
        if !label.is_empty() {
            self.font_name = format!("請重新指定 · {label}");
        }
    }
    /// Where the font is that a text was made with: `None` inside means the built-in one.
    pub(super) fn former_font(&self, l: &Layer) -> Option<Option<PathBuf>> {
        let id = l.font_id?;
        if id == *OWN {
            return Some(None);
        }
        Some(Some(self.fonts.picks.place(id)?.to_owned()))
    }
    pub(super) fn font_back(&mut self, place: Option<&Path>) {
        match place {
            None => self.own_font(),
            Some(key) => {
                if let Err(e) = self.use_font(key) {
                    self.status = Status::fail(e.to_string());
                }
            }
        }
    }
    /// What the pictures are written with, and what missing characters are looked for in.
    fn specimen_text(&self) -> String {
        let text = if self.tab == 1 {
            let rows = self.p.rows.iter().filter(|r| !r.done);
            rows.map(|r| r.name.as_str()).collect::<String>()
        } else {
            self.text.clone()
        };
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.trim().is_empty() {
            return "山海工坊 Abc".into();
        }
        // Later repeats add nothing: the picture has room for the first few.
        let mut seen = BTreeSet::new();
        let first = text.chars().take(12).collect::<String>();
        let rest = text.chars().skip(12);
        seen.extend(first.chars());
        first
            .chars()
            .chain(rest.filter(|c| seen.insert(*c)))
            .collect()
    }
    pub(super) fn font_list(&mut self, ui: &mut Ui) {
        self.fonts.collect(ui.ctx());
        let width = ui.available_width();
        let now = self
            .p
            .external_font
            .filter(|_| self.p.custom)
            .and_then(|crc| self.fonts.picks.place(crc))
            .map(Path::to_owned);
        let mut chosen = None;
        ui.add_space(4.);
        if let (Some(all), Some(_)) = (self.fonts.ready(ui.ctx()), &now) {
            let family = now.as_ref().and_then(|n| {
                all.chunk_by(|a, b| a.family == b.family)
                    .find(|f| f.iter().any(|t| t.key() == *n))
            });
            if let (Some(family), Some(now)) = (family.filter(|f| f.len() > 1), now.as_ref()) {
                let names: Vec<_> = family.iter().map(|t| t.style.as_str()).collect();
                let on = family.iter().position(|t| t.key() == *now);
                if family.len() <= 6 && ui.ctx().content_rect().height() >= 720. {
                    small(ui, "粗細");
                    ui.add_space(4.);
                    if let Some(i) = strip(ui, on, &names, width)
                        && on != Some(i)
                    {
                        chosen = Some(family[i].key());
                    }
                } else {
                    row(ui, "粗細", |ui| {
                        choices("font-weight", 130.)
                            .selected_text(on.map_or("", |i| names[i]))
                            .show_ui(ui, |ui| {
                                for (i, name) in names.iter().enumerate() {
                                    if ui.selectable_label(on == Some(i), *name).clicked() {
                                        chosen = Some(family[i].key());
                                    }
                                }
                            });
                    });
                }
                ui.add_space(8.);
            }
        }
        search(ui, &mut self.fonts.query, "搜尋電腦裡的字型");
        ui.add_space(8.);
        let text: Arc<str> = self.specimen_text().into();
        let chinese = !text.is_ascii();
        let shelf = self.fonts.shelf.unwrap_or(usize::from(!chinese));
        if let Some(i) = strip(ui, Some(shelf), &["中文", "英文", "用過"], width) {
            self.fonts.shelf = Some(i);
            self.fonts.query.clear();
        }
        ui.add_space(6.);
        let rows = if ui.ctx().content_rect().height() < 720. {
            2.5
        } else {
            4.5
        };
        // The list keeps its height, so that nothing below it moves while it fills.
        let tall = TALL * rows;
        let Some(all) = self.fonts.ready(ui.ctx()) else {
            ui.allocate_ui(vec2(width, tall), |ui| {
                ui.set_min_size(vec2(width, tall));
                ui.spinner();
                small(ui, "正在讀取電腦裡的字型…");
            });
            return;
        };
        let query = self.fonts.query.trim().to_lowercase();
        let mut families: Vec<&[Type]> = all
            .chunk_by(|a, b| a.family == b.family)
            .filter(|f| {
                if !query.is_empty() {
                    let hit = |s: &str| s.to_lowercase().contains(&query);
                    return hit(&f[0].name) || hit(&f[0].family);
                }
                match shelf {
                    0 => f.iter().any(|t| t.chinese),
                    1 => !f.iter().any(|t| t.chinese),
                    _ => f.iter().any(|t| {
                        let key = t.key();
                        self.fonts.picks.recent.contains(&key)
                            || self.fonts.picks.stars.contains(&key)
                    }),
                }
            })
            .collect();
        if query.is_empty() && shelf == 2 {
            let recent = &self.fonts.picks.recent;
            families.sort_by_key(|f| {
                let places = f.iter().filter_map(|t| {
                    let key = t.key();
                    recent.iter().position(|r| *r == key)
                });
                places.min().unwrap_or(usize::MAX)
            });
        }
        let em = (26. * ui.ctx().pixels_per_point()).round();
        let wide = (width * ui.ctx().pixels_per_point()) as u32;
        let mut asks = vec![];
        ui.spacing_mut().item_spacing.y = 0.;
        if families.is_empty() {
            ui.allocate_ui(vec2(width, tall), |ui| {
                ui.set_min_size(vec2(width, tall));
                let why = if query.is_empty() && shelf == 2 {
                    "選過的字型會列在這裡"
                } else {
                    "找不到這個字型"
                };
                small(ui, why);
            });
        } else {
            let mut area = ScrollArea::vertical()
                .id_salt(("font-list", shelf, &query))
                .max_height(tall)
                .min_scrolled_height(tall)
                .auto_shrink([false, false]);
            let place = Some((shelf, now.clone()));
            if self.fonts.shown != place {
                let on = |f: &&[Type]| f.iter().any(|t| Some(t.key()) == now);
                if let Some(i) = families.iter().position(on) {
                    area = area.vertical_scroll_offset((i as f32 - 1.).max(0.) * TALL);
                }
                self.fonts.shown = place;
            }
            area.show_rows(ui, TALL, families.len(), |ui, range| {
                for family in &families[range] {
                    let used = now
                        .as_ref()
                        .and_then(|n| family.iter().find(|t| t.key() == *n));
                    let t = used.unwrap_or_else(|| regular(family));
                    let key = t.key();
                    let shot = self.fonts.shots.get(&key);
                    if shot.is_none_or(|s| s.text != text || s.em != em) {
                        asks.push(Ask {
                            key: key.clone(),
                            text: text.clone(),
                            em,
                            width: wide,
                        });
                    }
                    let tail = match family.len() {
                        1 => String::new(),
                        n => format!("{n} 種粗細"),
                    };
                    if sample(ui, t, &tail, shot, used.is_some()).clicked() && used.is_none() {
                        chosen = Some(key);
                    }
                }
            });
        }
        if !asks.is_empty() || self.fonts.painter.is_some() {
            let ctx = ui.ctx();
            self.fonts
                .painter
                .get_or_insert_with(|| Painter::new(ctx.clone()))
                .want(asks);
        }
        if let Some(key) = chosen {
            match self.use_font(&key) {
                Ok(()) => {
                    // The list stays where the click was.
                    self.fonts.shown = Some((shelf, Some(key)));
                    self.status = Status::done(format!("字型改為「{}」", self.font_name));
                }
                Err(e) => self.status = Status::fail(e.to_string()),
            }
        }
        ui.add_space(4.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed(app: &mut Studio) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Mine.otf");
        // Extra bytes at the end make it another font file with the same letters.
        std::fs::write(&path, [FONT, b"own"].concat()).unwrap();
        app.fonts.only(&[&path]);
        (dir, path)
    }
    #[test]
    fn a_project_finds_its_font_again() {
        let mut app = Studio::new();
        let (_dir, path) = installed(&mut app);
        app.use_font(&path).unwrap();
        assert!(app.p.custom && app.font.is_some() && !app.p.font_label.is_empty());
        let (name, crc) = (app.font_name.clone(), app.p.external_font);
        // Opening it again, with the place remembered.
        app.font = None;
        app.find_font();
        assert_eq!((app.font_mark(), &app.font_name), (crc, &name));
        // On another computer only the name leads to it.
        app.fonts.picks = Picks::default();
        app.find_font();
        assert_eq!((app.font_mark(), &app.font_name), (crc, &name));
        // Another font of that name is not taken for it.
        std::fs::write(&path, [FONT, b"other"].concat()).unwrap();
        app.find_font();
        assert!(app.font.is_none() && app.font_mark().is_none());
        assert!(
            app.font_name.starts_with("請重新指定 · "),
            "{}",
            app.font_name
        );
    }
    #[test]
    fn a_font_chosen_for_a_text_needs_no_second_question() {
        let mut app = Studio::new();
        let (_dir, path) = installed(&mut app);
        app.add_text();
        assert!(!app.font_differs(&app.p.layers[0]));
        app.use_font(&path).unwrap();
        let l = app.p.layers[0].clone();
        assert!(app.font_differs(&l) && !app.font_asks(&l) && app.work.draft);
        app.apply_lettering();
        assert_eq!(app.p.layers[0].font_id, app.font_mark());
        // A text made with the earlier font still asks.
        app.own_font();
        app.fonts.meant = None;
        assert!(app.font_asks(&app.p.layers[0]));
    }
    #[test]
    fn a_broken_font_changes_nothing() {
        let mut app = Studio::new();
        let (_dir, path) = installed(&mut app);
        std::fs::write(&path, b"no font").unwrap();
        let before = app.p.clone();
        assert!(app.use_font(&path).is_err());
        assert!(app.p == before && app.font.is_none());
    }
}

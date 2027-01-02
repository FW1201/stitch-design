//! Local file browser. No manifest beside customer artwork, no cached design data on disk.
use super::*;
use anyhow::ensure;
use std::{fs, path::Path, sync::mpsc, time::Duration};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Index {
    pinned: Vec<PathBuf>,
    recent: Vec<PathBuf>,
    persist: bool,
}
impl Index {
    fn location() -> Option<PathBuf> {
        if cfg!(test) || std::env::var_os("STITCH_UI_CHECK").is_some() {
            return None;
        }
        Some(recovery::directory()?.parent()?.join("library.json"))
    }
    fn load() -> Self {
        let get = || {
            let p = Self::location()?;
            if fs::metadata(&p).ok()?.len() > 1_000_000 {
                return None;
            }
            serde_json::from_slice(&fs::read(p).ok()?).ok()
        };
        get().unwrap_or_default()
    }
    fn bytes(&self) -> Result<Vec<u8>> {
        let mut file = serde_json::to_value(self)?;
        if !self.persist {
            file["recent"] = serde_json::json!([]);
        }
        Ok(serde_json::to_vec(&file)?)
    }
    fn store(&self) -> Result<()> {
        if let Some(p) = Self::location() {
            fs::create_dir_all(p.parent().context("找不到作品庫路徑")?)?;
            stitch_design::transfer::store(&p, &self.bytes()?, true)?;
        }
        Ok(())
    }
}

fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn supports(path: &Path) -> bool {
    matches!(ext(path).as_str(), "stitch" | "stitchtemplate" | "dst")
}
fn read_design(path: &Path) -> Result<Project> {
    ensure!(path.is_file(), "檔案已移動或無法讀取");
    ensure!(supports(path), "請選擇作品、範本或 DST");
    if ext(path) == "dst" {
        let mut p = Project {
            layers: vec![Layer::import(path, 50., 2, true)?],
            ..Default::default()
        };
        p.sync_colors();
        Ok(p)
    } else {
        Project::load(path)
    }
}

struct Preview {
    info: String,
    strokes: Vec<Point>,
}
fn preview(path: &Path) -> Result<Preview> {
    let p = read_design(path)?;
    if p.layers.is_empty() {
        return Ok(Preview {
            info: format!("無圖層   ·   名單 {} 筆", p.rows.len()),
            strokes: vec![],
        });
    }
    let v = p.planned(&p.layers).and_then(|v| expand(&v, p.trim))?;
    let stats = stats(&v);
    let (w, h) = stats.size();
    // Preserve each sampled stitch as a pair. Never draw lines across jumps.
    let mut strokes = Vec::new();
    for pair in v.windows(2).step_by(v.len().div_ceil(780).max(1)) {
        if pair[1].op == Kind::Sew {
            strokes.push(Point {
                op: Kind::Jump,
                ..pair[0]
            });
            strokes.push(pair[1]);
        }
    }
    Ok(Preview {
        info: format!(
            "{w:.1} × {h:.1} mm   ·   {} 針   ·   {} 層",
            stats.stitches,
            p.layers.len()
        ),
        strokes,
    })
}
enum Source {
    Files(Vec<PathBuf>),
    Folder(PathBuf),
}
const PAGE: usize = 60;
impl Source {
    fn paths(self) -> Result<Vec<PathBuf>> {
        match self {
            Self::Files(files) => Ok(files),
            Self::Folder(dir) => {
                let mut files = Vec::new();
                for entry in fs::read_dir(&dir)? {
                    let entry = entry?;
                    let path = entry.path();
                    if supports(&path) && entry.file_type()?.is_file() {
                        files.push(path);
                    }
                }
                files.sort();
                Ok(files)
            }
        }
    }
}
enum Update {
    Paths(Result<Vec<PathBuf>>),
    Card(usize, Result<Preview>),
}
struct Scan {
    source: Source,
    query: String,
    page: usize,
    tx: mpsc::Sender<Update>,
}
fn scan(rx: mpsc::Receiver<Scan>) {
    for Scan {
        source,
        query,
        page,
        tx,
    } in rx
    {
        let paths = match source.paths() {
            Ok(mut paths) => {
                paths.retain(|p| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query)
                });
                paths
            }
            Err(e) => {
                let _ = tx.send(Update::Paths(Err(e)));
                continue;
            }
        };
        let visible: Vec<_> = paths.iter().skip(page * PAGE).take(PAGE).cloned().collect();
        if tx.send(Update::Paths(Ok(paths))).is_err() {
            continue;
        }
        for (i, path) in visible.iter().enumerate() {
            if tx.send(Update::Card(i, preview(path))).is_err() {
                break;
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Library {
    pub open: bool,
    pub about: bool,
    pub request: Option<PathBuf>,
    folder: Option<PathBuf>,
    incoming: Vec<PathBuf>,
    index: Index,
    tab: usize,
    query: String,
    cards: Vec<Option<Result<Preview>>>,
    paths: Vec<PathBuf>,
    page: usize,
    error: String,
    /// The folder itself could not be read, so an empty list says nothing about it.
    broken: bool,
    worker: Option<mpsc::Sender<Scan>>,
    inbox: Option<mpsc::Receiver<Update>>,
}
impl Library {
    pub fn new() -> Self {
        Self {
            index: Index::load(),
            ..Default::default()
        }
    }
    fn save(&mut self) {
        if let Err(e) = self.index.store() {
            self.error = format!("作品庫偏好儲存失敗 · {e}");
        }
    }
    pub fn remember(&mut self, path: PathBuf) {
        if !supports(&path) || recovery::is_snapshot(&path) {
            return;
        }
        let recent = &mut self.index.recent;
        recent.retain(|p| p != &path);
        recent.insert(0, path);
        recent.truncate(24);
        if self.index.persist {
            self.save();
        }
    }
    /// The newest works for the empty canvas.
    pub fn latest(&self) -> Vec<PathBuf> {
        let found = self.index.recent.iter().filter(|p| p.is_file());
        found.take(2).cloned().collect()
    }
    pub fn show(&mut self, folder: Option<PathBuf>) {
        self.open = true;
        if let Some(dir) = folder {
            self.folder = Some(dir);
            self.tab = 2;
        }
        self.query.clear();
        self.page = 0;
        self.refresh();
    }
    fn refresh(&mut self) {
        self.paths.clear();
        self.cards.clear();
        self.inbox = None;
        let source = match self.tab {
            0 => Source::Files(self.index.recent.clone()),
            1 => Source::Files(self.index.pinned.clone()),
            2 => {
                self.broken = false;
                if let Some(dir) = self.folder.clone() {
                    Source::Folder(dir)
                } else {
                    return;
                }
            }
            4 => Source::Files(self.incoming.clone()),
            _ => {
                if let Some(dir) = recovery::directory() {
                    if !dir.is_dir() {
                        return;
                    }
                    Source::Folder(dir)
                } else {
                    return;
                }
            }
        };
        let worker = self.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || scan(rx));
            tx
        });
        let (tx, rx) = mpsc::channel();
        if worker
            .send(Scan {
                source,
                query: self.query.trim().to_lowercase(),
                page: self.page,
                tx,
            })
            .is_ok()
        {
            self.inbox = Some(rx);
        } else {
            self.error = "縮圖讀取中斷，請重新整理".into();
            self.worker = None;
        }
    }
    fn poll(&mut self, ctx: &eg::Context) {
        let Some(rx) = &self.inbox else { return };
        loop {
            match rx.try_recv() {
                Ok(Update::Paths(Ok(paths))) => {
                    self.paths = paths;
                    if self.page > 0 && self.page * PAGE >= self.paths.len() {
                        self.page = 0;
                        self.refresh();
                        return;
                    }
                    self.cards = (0..self.paths.len().saturating_sub(self.page * PAGE).min(PAGE))
                        .map(|_| None)
                        .collect();
                }
                Ok(Update::Paths(Err(e))) => {
                    self.error = format!("讀不到資料夾 · {}", plain_error(&e.to_string()));
                    self.broken = true;
                }
                Ok(Update::Card(i, c)) => self.cards[i] = Some(c),
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(45));
                    break;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.inbox = None;
                    break;
                }
            }
        }
    }
    fn body(&mut self, ui: &mut Ui) {
        let mut reload = false;
        ui.horizontal(|ui| {
            for (i, label) in ["最近使用", "收藏", "資料夾", "異常復原"]
                .iter()
                .enumerate()
            {
                reload |= ui.selectable_value(&mut self.tab, i, *label).clicked();
            }
            if !self.incoming.is_empty() {
                reload |= ui.selectable_value(&mut self.tab, 4, "傳入").clicked();
            }
            ui.separator();
            let find = ui.allocate_ui(vec2(200., 32.), |ui| {
                search(ui, &mut self.query, "搜尋檔名")
            });
            reload |= find.inner.changed();
            if ui.button("選擇資料夾…").clicked()
                && let Some(p) = FileDialog::new().pick_folder()
            {
                self.folder = Some(p);
                self.tab = 2;
                self.query.clear();
                reload = true;
            }
            reload |= ui.button("重新整理").clicked();
        });
        ui.horizontal(|ui| match self.tab {
            0 => {
                if ui
                    .checkbox(&mut self.index.persist, "在此裝置保留最近使用紀錄")
                    .changed()
                {
                    self.save()
                }
                if ui.button("清除紀錄").clicked() {
                    self.index.recent.clear();
                    self.save();
                    reload = true;
                }
            }
            1 => note(ui, "收藏只記住本機路徑，移除收藏會保留原始檔案。"),
            2 => {
                ui.add(
                    Label::new(
                        self.folder.as_ref().map_or_else(
                            || "請先選擇資料夾".to_owned(),
                            |p| p.display().to_string(),
                        ),
                    )
                    .truncate(),
                );
            }
            4 => note(ui, "收到多個檔案，請選擇要開啟的作品。"),
            _ => note(ui, "開啟復原副本後請另存，原始快照會保留。"),
        });
        if reload {
            self.page = 0;
            self.refresh();
        }
        if !self.error.is_empty() {
            ui.horizontal(|ui| {
                ui.add(svg(ui, "warn", 16., warn(ui)));
                ui.colored_label(warn(ui), &self.error);
                if ui.button("知道了").clicked() {
                    self.error.clear()
                }
            });
        }
        ui.separator();
        let mut toggle = None;
        let extra = if self.error.is_empty() { 300. } else { 342. };
        let height = (ui.ctx().content_rect().height() - extra).clamp(205., 410.);
        ScrollArea::vertical().id_salt(("works",self.tab,self.page,&self.query)).max_height(height).auto_shrink([false,false]).show(ui,|ui|{
            if self.cards.is_empty(){
                ui.add_space(50.);
                ui.vertical_centered(|ui|{
                    ui.heading(if self.inbox.is_some(){"正在讀取…"}else if self.broken&&self.tab==2{"請重新選擇資料夾"}else{"這裡還沒有符合的作品"});
                    note(ui,"選擇資料夾瀏覽 .stitch、.stitchtemplate 與 .dst，或直接拖放單一作品至工作區。");
                });
            }
            for (i,card) in self.cards.iter().enumerate(){
                let p=&self.paths[self.page*PAGE+i];
                ui.push_id(i,|ui|{
                    ui.horizontal(|ui|{
                        let (rect,_)=ui.allocate_exact_size(vec2(116.,65.),Sense::hover());
                        ui.painter().rect_filled(rect,6.,Color32::from_rgb(20,44,78));
                        let info=match card{
                            Some(Ok(c))=>{layers::thumbnail(ui.painter(),rect.shrink(6.),&c.strokes,Color32::from_rgb(133,222,255));c.info.clone()}
                            Some(Err(e))=>format!("無法預覽 · {}", plain_error(&e.to_string())),
                            None=>"載入縮圖中…".into(),
                        };
                        ui.vertical(|ui|{
                            ui.set_width(425.);
                            ui.add(Label::new(RichText::new(p.file_name().unwrap_or_default().to_string_lossy()).strong()).truncate()).on_hover_text(p.display().to_string());
                            ui.add(Label::new(RichText::new(info).color(muted(ui))).truncate());
                        });
                        if self.tab!=3 && ui.selectable_label(self.index.pinned.contains(p),if self.index.pinned.contains(p){"已收藏"}else{"收藏"}).clicked(){
                            toggle=Some(p.clone())
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if ui.button(if self.tab==3{"復原副本"}else if ext(p)=="dst"{"匯入"}else{"開啟"}).clicked(){self.request=Some(p.clone());}
                        });
                    });
                    ui.separator();
                });
            }
        });
        if let Some(p) = toggle {
            let list = &mut self.index.pinned;
            if list.contains(&p) {
                list.retain(|q| q != &p);
            } else if list.len() < 250 {
                list.insert(0, p);
            } else {
                self.error = "收藏已達 250 件，請先移除部分收藏".into();
            }
            self.save();
            if self.tab == 1 {
                self.refresh()
            }
        }
        ui.horizontal(|ui| {
            note(
                ui,
                format!(
                    "{} 個檔案   ·   DST 匯入為新作品，請核對線色。",
                    self.paths.len()
                ),
            );
            if self.paths.len() > PAGE {
                if ui
                    .add_enabled(self.page > 0, Button::new("上一頁"))
                    .clicked()
                {
                    self.page -= 1;
                    self.refresh();
                }
                ui.label(format!(
                    "{} / {}",
                    self.page + 1,
                    self.paths.len().div_ceil(PAGE)
                ));
                if ui
                    .add_enabled(
                        (self.page + 1) * PAGE < self.paths.len(),
                        Button::new("下一頁"),
                    )
                    .clicked()
                {
                    self.page += 1;
                    self.refresh();
                }
            }
        });
    }
}
impl Studio {
    pub(super) fn library_dialog(&mut self, ctx: &eg::Context) {
        if self.library.about {
            let close = dialog(
                ctx,
                "about",
                "關於 Stitch Design 與隱私",
                "關閉",
                620.,
                |ui| {
                    pad(ui, |ui| {
                        ui.heading(format!(
                            "Stitch Design  {}  ·  試繡版",
                            env!("CARGO_PKG_VERSION")
                        ));
                        ui.label("打版、檢查與輸出都在本機進行。程式沒有帳號或雲端同步。作品、客戶名單與套圖請儲存到您信任的位置。");
                        ui.separator();
                        ui.label("作品庫預設僅在本次啟動記住最近檔案。收藏、字型偏好和您主動保留的最近紀錄會在此裝置存放路徑。可在作品庫清除紀錄或取消收藏。");
                        ui.label("未儲存的變更會定期在本機建立復原副本，可能包含名單。請從「檔案」開啟復原資料夾管理。");
                        ui.separator();
                        ui.label("操作協助可使用「新手引導」或「找功能」。實際上機前請核對繡框、原點、針位及剪線設定，先試繡。");
                        note(
                            ui,
                            "GPL-3.0-only   ·   第三方授權與字型說明收錄於安裝包的 licenses 資料夾。",
                        );
                    });
                },
            );
            if close {
                self.library.about = false
            }
        }
        if !self.library.open {
            return;
        }
        self.library.poll(ctx);
        let close = dialog(ctx, "library", "作品庫", "關閉作品庫", 816., |ui| {
            pad(ui, |ui| self.library.body(ui))
        });
        if close || self.library.request.is_some() {
            self.library.open = false;
            self.library.inbox = None;
            self.library.cards.clear();
            self.library.paths.clear();
            ctx.request_repaint();
        }
    }
    pub(super) fn receive_documents(&mut self, mut files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        files.dedup();
        if files.len() > 1 {
            files.retain(|p| supports(p));
            if files.is_empty() {
                self.status = Status::hint("請選擇作品、範本或 DST");
                return;
            }
            self.library.incoming = files;
            self.library.tab = 4;
            self.library.show(None);
            return;
        }
        let path = files.remove(0);
        if !supports(&path) {
            self.status = Status::hint("請拖放單一作品、範本或 DST");
        } else if self.library.request.is_none() {
            self.library.request = Some(path);
        }
    }
    pub(super) fn open_document(&mut self, path: PathBuf) {
        let loaded = read_design(&path);
        let success = loaded.is_ok();
        self.open_loaded(loaded);
        if !success {
            return;
        }
        if recovery::is_snapshot(&path) {
            self.mark_restored();
            return;
        }
        if ext(&path) == "dst" {
            self.saved = Project::default();
            self.status = Status::done("已匯入 DST · 請核對線色與針位，再另存新作品");
        } else {
            self.work.path = Some(path.clone());
        }
        self.library.remember(path);
    }
}

impl Studio {
    pub(super) fn open_example(&mut self, batch: bool) {
        let data: &[u8] = if batch {
            include_bytes!("../assets/examples/batch.stitch")
        } else {
            include_bytes!("../assets/examples/hills.stitch")
        };
        let project = Project::from_package(data);
        let ok = project.is_ok();
        self.open_loaded(project);
        if !ok {
            return;
        }
        self.saved = Project::default();
        if batch {
            self.switch_page(1, None);
            self.work.proof.gallery = true;
            self.status = Status::hint("練習名單 · 先找出 2 筆待修項目，請勿送至正式機台");
        } else {
            self.chosen = self.p.layers.len().saturating_sub(1);
            self.sync_editor();
            self.status =
                Status::hint("練習作品 · 選取文字比較字型，或按預覽檢查密度與繡線。請另存新檔");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_lesson_to_versioned_file_and_machine_copy() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut a = Studio::new();
        a.open_example(false);
        assert!(a.unsaved());
        assert_eq!(a.p.layers.len(), 2);
        let path = dir.path().join("練習.v1.2.stitch");
        a.save_to(&path, false);
        assert_eq!(a.library.index.recent, vec![path.clone()]);
        let dst = dir.path().join("VIEW.DST");
        let expected = a.p.output("VIEW")?;
        fs::write(&dst, &expected)?;
        assert!(preview(&path)?.info.contains("1355 針"));
        assert!(!preview(&dst)?.strokes.is_empty());
        a.open_document(dst.clone());
        assert!(a.unsaved() && a.work.path.is_none());
        assert_eq!(a.p.layers.len(), 1);
        assert_eq!(fs::read(dst)?, expected);
        a.open_document(path.clone());
        assert_eq!(a.p.output("VIEW")?, expected);
        assert_eq!(a.library.index.recent[0], path);
        assert_eq!(a.library.index.recent.len(), 2);
        assert!(!a.unsaved());
        a.open_example(true);
        assert_eq!(a.p.rows.len(), 30);
        assert_eq!(a.tab, 1);
        assert!(a.work.proof.gallery && a.unsaved());
        assert_eq!(a.p.rows.iter().filter(|r| r.done).count(), 0);
        Ok(())
    }
    #[test]
    fn a_missing_folder_is_explained_and_not_called_empty() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut library = Library {
            tab: 2,
            folder: Some(dir.path().join("已移走")),
            ..Default::default()
        };
        library.refresh();
        let ctx = eg::Context::default();
        let start = std::time::Instant::now();
        while library.inbox.is_some() {
            library.poll(&ctx);
            ensure!(start.elapsed() < Duration::from_secs(10), "逾時");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(library.broken);
        assert!(
            library.error.starts_with("讀不到資料夾 · 找不到"),
            "{}",
            library.error
        );
        library.folder = Some(dir.path().to_owned());
        library.refresh();
        assert!(!library.broken);
        Ok(())
    }
    #[test]
    fn unreadable_and_multiple_files_never_replace_current_design() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut a = Studio::new();
        a.open_example(false);
        let initial = a.p.clone();
        let bad = dir.path().join("同名.stitch");
        let other = dir.path().join("同名.DST");
        fs::write(&bad, "broken")?;
        fs::write(&other, b"")?;
        fs::write(dir.path().join("客戶.csv"), "")?;
        assert_eq!(Source::Folder(dir.path().to_owned()).paths()?.len(), 2);
        a.open_document(bad.clone());
        assert!(a.p == initial && a.unsaved());
        a.receive_documents(vec![bad, other]);
        assert!(a.library.open && a.library.request.is_none());
        assert!(a.p == initial && a.library.index.recent.is_empty());
        Ok(())
    }
    #[test]
    fn drop_then_escape_preserves_unsaved_edits_and_clears_request() -> Result<()> {
        let ctx = eg::Context::default();
        setup(&ctx);
        let mut a = Studio::new();
        a.open_example(false);
        let before = a.p.clone();
        let path = PathBuf::from("assets/examples/batch.stitch");
        let run = |a: &mut Studio, raw| {
            let _ = ctx.run(raw, |ctx| a.top(ctx));
        };
        run(
            &mut a,
            RawInput {
                dropped_files: vec![DroppedFile {
                    path: Some(path.clone()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        assert_eq!(a.work.pending_file, 6);
        assert_eq!(a.library.request, Some(path));
        run(
            &mut a,
            RawInput {
                events: vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::default(),
                }],
                ..Default::default()
            },
        );
        run(&mut a, RawInput::default());
        assert!(a.p == before && a.unsaved());
        assert_eq!(a.work.pending_file, 0);
        assert!(a.library.request.is_none());
        Ok(())
    }
    #[test]
    fn recent_is_opt_in_and_pins_are_independent() -> Result<()> {
        let mut lib = Library::default();
        let pinned = PathBuf::from("範本.stitchtemplate");
        lib.index.pinned.push(pinned.clone());
        for n in 0..40 {
            lib.remember(PathBuf::from(format!("{n}.stitch")));
        }
        assert_eq!(lib.index.recent.len(), 24);
        let disk: Index = serde_json::from_slice(&lib.index.bytes()?)?;
        assert!(disk.recent.is_empty());
        assert_eq!(disk.pinned, vec![pinned]);
        lib.index.persist = true;
        let disk: Index = serde_json::from_slice(&lib.index.bytes()?)?;
        assert_eq!(disk.recent, lib.index.recent);
        Ok(())
    }
    #[test]
    fn scan_query_and_refresh_never_publish_outdated_cards() -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || scan(rx));
        let (stale, drop_me) = mpsc::channel();
        drop(drop_me);
        tx.send(Scan {
            source: Source::Folder("assets/examples".into()),
            query: "".into(),
            page: 0,
            tx: stale,
        })
        .unwrap();
        let (send, recv) = mpsc::channel();
        tx.send(Scan {
            source: Source::Folder("assets/examples".into()),
            query: "hills".into(),
            page: 0,
            tx: send,
        })
        .unwrap();
        drop(tx);
        handle.join().unwrap();
        assert!(matches!(recv.recv()?,Update::Paths(Ok(v)) if v.len()==1));
        assert!(matches!(recv.recv()?,Update::Card(0,Ok(v)) if v.info.contains("1355")));
        assert!(recv.recv().is_err());
        Ok(())
    }
}

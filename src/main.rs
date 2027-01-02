#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(test)]
mod acceptance;
mod aid;
mod assist;
mod board;
mod desk;
mod layers;
mod library;
mod look;
#[cfg(target_os = "macos")]
#[macro_use]
mod mac_open;
#[cfg(target_os = "macos")]
mod mac_menu;
mod movie;
mod navigator;
mod nesting;
mod panel;
mod picker;
mod quote;
mod recovery;
mod shell;
mod sizing;
mod stage;
mod studio;
use look::*;
use shell::*;
mod fontbook;
mod fonts;
#[cfg(test)]
mod picked;
#[cfg(test)]
use picked::FileDialog;
mod proof;
mod render;
mod workshop;
mod workspace;
use anyhow::{Context as _, Result};
use desk::Desk;
use eframe::egui::{self as eg, *};
#[cfg(not(test))]
use rfd::FileDialog;
use std::{path::PathBuf, rc::Rc};
use stitch_design::jobs::{Job, Update};
use stitch_design::{
    batch,
    dst::*,
    model::*,
    transfer::{Folder, Transport, save_new, save_picked, target},
};
use stitch_design::{production::*, sheet};
const CYAN: Color32 = Color32::from_rgb(0, 212, 255);
const ORANGE: Color32 = Color32::from_rgb(255, 119, 65);
const BG: Color32 = Color32::from_rgb(13, 17, 23);
const FG: Color32 = Color32::from_rgb(230, 237, 243);
const MUTED: Color32 = Color32::from_rgb(143, 166, 187);
fn main() -> eframe::Result {
    #[cfg(target_os = "macos")]
    mac_open::install();
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/brand/StitchDesign-256.png"))
            .expect("embedded application icon");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size(
                if std::env::var_os("STITCH_UI_CHECK").is_some()
                    && std::env::var_os("STITCH_COMPACT").is_some()
                {
                    [1000., 650.]
                } else {
                    [1240., 800.]
                },
            )
            .with_min_inner_size([1000., 650.])
            .with_app_id("io.github.fw1201.stitchdesign"),
        ..Default::default()
    };
    eframe::run_native(
        "Stitch Design",
        options,
        Box::new(|cc| {
            setup(&cc.egui_ctx);
            #[cfg(target_os = "macos")]
            {
                mac_open::bind(&cc.egui_ctx);
                mac_menu::install(&cc.egui_ctx);
            }
            let mut app = Studio::new();
            if std::env::var_os("STITCH_UI_CHECK").is_none() {
                app.receive_documents(
                    std::env::args_os()
                        .skip(1)
                        .filter(|a| !a.to_string_lossy().starts_with('-'))
                        .map(PathBuf::from)
                        .collect(),
                );
            }
            Ok(Box::new(app))
        }),
    )
}
// What a menu entry asks for. 1 to 8 are handled by `guard_file`, which saves work first.
const LIBRARY: usize = 20;
const NEST: usize = 21;
const QUOTE: usize = 22;
const ABOUT: usize = 23;
const GUIDE: usize = 24;
const PRINT: usize = 25;
const GROUP: usize = 26;
const UNGROUP: usize = 27;
const ZOOM_IN: usize = 28;
const ZOOM_OUT: usize = 29;
const FIT: usize = 30;
const GRID: usize = 31;
const JUMPS: usize = 32;
const FOCUS: usize = 33;
const FIND: usize = 34;
// Only the menu bar of a Mac asks for these.
#[cfg(target_os = "macos")]
mod bar_only {
    pub const UNDO: usize = 40;
    pub const REDO: usize = 41;
    pub const CUT: usize = 42;
    pub const COPY: usize = 43;
    pub const PASTE: usize = 44;
    pub const ALL: usize = 45;
    pub const CLOSE: usize = 46;
}
#[cfg(target_os = "macos")]
use bar_only::*;
/// Name, key with ⌘ and command. The same list fills the menu bar on a Mac.
const FILE_MENU: [(&str, &str, usize); 10] = [
    ("新建作品", "N", 1),
    ("開啟…", "O", 2),
    ("另存作品…", "S", 3),
    ("另存範本…", "", 4),
    ("", "", 0),
    ("作品庫…", "", LIBRARY),
    ("多件同框…", "", NEST),
    ("估價與工單…", "", QUOTE),
    ("", "", 0),
    ("從復原資料夾開啟副本…", "", 5),
];
const HELP_MENU: [(&str, usize); 4] = [
    ("新手引導", GUIDE),
    ("練習 · 山海弧字", 7),
    ("練習 · 30 筆校稿", 8),
    ("關於與隱私…", ABOUT),
];
#[derive(Default)]
struct Controls {
    filter: usize,
    query: String,
    preview: Option<(usize, Vec<Point>)>,
    /// Threads of the name in `preview`, the same ones its work order lists.
    inks: Vec<Spool>,
    last_tab: usize,
    job: Option<Job>,
    progress: usize,
    picker: Option<(PathBuf, Vec<String>)>,
    trace: Option<(PathBuf, Layer)>,
    shape: usize,
    subpath: usize,
    node: usize,
    dx: f64,
    dy: f64,
    review: bool,
    warning: usize,
    hotspot: Option<usize>,
    automatic: bool,
    overwrite: bool,
    speckle: f64,
    swatch: [u8; 3],
    close: bool,
    allow_close: bool,
    draw_grid: bool,
    light: Option<bool>,
    drag: Option<(usize, usize)>,
    jump_count: usize,
}
/// The message in the status bar and how it should read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Plain,
    Done,
    Hint,
    Fail,
}
struct Status {
    text: String,
    tone: Tone,
}
impl Status {
    fn done(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Done,
        }
    }
    fn hint(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Hint,
        }
    }
    fn fail(text: impl Into<String>) -> Self {
        Self {
            text: plain_error(&text.into()),
            tone: Tone::Fail,
        }
    }
}
/// Replaces the English text of the common file errors. Anything else is left as it is.
fn plain_error(text: &str) -> String {
    let mut text = text.to_owned();
    // The same codes on macOS, Linux and Windows would mean different things.
    let known: &[(i32, &str)] = if cfg!(windows) {
        &[
            (2, "找不到檔案，可能已移動或改名"),
            (3, "找不到資料夾，可能已移動或改名"),
            (5, "沒有讀寫權限，請換一個位置"),
            (112, "磁碟空間不足"),
        ]
    } else {
        &[
            (1, "系統不允許讀寫這個位置，請換一個位置"),
            (2, "找不到檔案或資料夾，可能已移動或改名"),
            (13, "沒有讀寫權限，請換一個位置"),
            (28, "磁碟空間不足"),
            (30, "這個磁碟只能讀取，請換一個位置"),
        ]
    };
    for (code, plain) in known {
        text = text.replace(&std::io::Error::from_raw_os_error(*code).to_string(), plain);
    }
    text
}
#[test]
fn file_errors_read_in_chinese() {
    let missing = std::fs::read("這個檔案不存在.stitch").unwrap_err();
    let shown = Status::fail(format!("操作未完成 · {missing}"));
    assert!(shown.starts_with("操作未完成 · 找不到檔案"), "{}", &*shown);
    assert!(!shown.contains("os error"), "{}", &*shown);
    assert_eq!(&*Status::fail("缺字「龘」"), "缺字「龘」");
}
impl From<String> for Status {
    fn from(text: String) -> Self {
        Self {
            text,
            tone: Tone::Plain,
        }
    }
}
impl From<&str> for Status {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}
impl std::ops::Deref for Status {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}
struct Studio {
    work: workspace::Workspace,
    library: library::Library,
    quote: quote::Quote,
    nest: nesting::Nest,
    nav: navigator::Navigator,
    board: board::Board,
    desk: Desk,
    bench: workshop::Bench,
    clipboard: Vec<Layer>,
    pending: Option<Project>,
    revision: u64,
    ctl: Controls,
    p: Project,
    /// The work as last saved or opened, to tell whether closing loses anything.
    saved: Project,
    recovery: recovery::Backup,
    text: String,
    code: String,
    font: Option<Vec<u8>>,
    font_name: String,
    fonts: fonts::Fonts,
    status: Status,
    chosen: usize,
    point: usize,
    tab: usize,
    confirmed: bool,
    strict: bool,
    jumps: bool,
    zoom: f32,
    pan: Vec2,
    play: bool,
    progress: f32,
    width: f64,
    colors: u32,
    white: bool,
    history: Vec<Project>,
    redo: Vec<Project>,
    trial: Vec<Point>,
    trial_key: Option<(String, stitch_design::model::Style, Option<u32>, usize)>,
    frames: u32,
    export_library: bool,
    flow: Option<studio::Flow>,

    row_view: Option<(usize, Vec<Point>)>,
}
impl Studio {
    fn new() -> Self {
        let p = Project::default();
        let trial = vec![];
        Self {
            saved: p.clone(),
            p,
            recovery: Default::default(),
            work: Default::default(),
            library: library::Library::new(),
            quote: Default::default(),
            nest: Default::default(),
            nav: Default::default(),
            board: Default::default(),
            desk: Desk::default(),
            bench: Default::default(),
            clipboard: vec![],
            pending: None,
            revision: 0,
            ctl: Controls {
                draw_grid: true,
                speckle: 0.5,
                swatch: [54, 171, 149],
                jump_count: 12,
                ..Default::default()
            },
            text: "山海工坊".into(),
            code: "A0000001".into(),
            font: None,
            font_name: "Noto Sans TC".into(),
            fonts: fonts::Fonts::new(),
            status: "試驗版   ·   請先核對繡框、原點及剪線設定，再以廢布試繡。".into(),
            chosen: 0,
            point: 0,
            tab: 0,
            confirmed: false,
            strict: false,
            jumps: false,
            zoom: 1.,
            pan: Vec2::ZERO,
            play: false,
            progress: 1.,
            width: 50.,
            colors: 3,
            white: true,
            history: vec![],
            redo: vec![],
            trial,
            trial_key: None,
            frames: 0,
            export_library: false,
            flow: None,

            row_view: None,
        }
    }
    fn invalidate(&mut self) {
        self.clear_cursor();
        self.work.layers = Default::default();
        self.work.editor = None;
        self.work.delivery = None;
        self.bench.review = None;
        self.bench.comparison = None;
        self.bench.stops.clear();
        self.ctl.preview = None;
        self.row_view = None;
        self.ctl.overwrite = false;
        self.ctl.drag = None;
        self.desk.drawing = false;
        self.desk.line = Line::default();
        self.desk.patch = None;
        self.bench.range_key = None;
        self.bench.drag = None;
        self.bench.nodes = false;
        self.let_go();
        self.pending = None;
        self.revision += 1;
        self.desk.multi.clear();
        self.desk.edit_line = None;
        self.desk.moving.clear();
        self.nav.hand = None;
        self.nav.sizing = Default::default();
        let held =
            self.p.custom && self.font.as_ref().map(|v| crc32fast::hash(v)) == self.p.external_font;
        if !held {
            self.find_font();
        } else if !self.p.font_label.is_empty() {
            self.font_name.clone_from(&self.p.font_label);
        }
    }
    /// Shows another step of the history. The same objects stay selected.
    fn return_to(&mut self, p: Project) {
        let multi = std::mem::take(&mut self.desk.multi);
        let same = p.layers.len() == self.p.layers.len();
        self.p = p;
        self.invalidate();
        if same {
            self.desk.multi = multi;
        }
    }
    fn finish_edits(&mut self, revision: u64, pointer_down: bool) {
        if self.revision == revision
            && !pointer_down
            && let Some(prev) = self.pending.take()
            && prev != self.p
        {
            self.redo.clear();
            self.confirmed = false;
            if self.history.len() >= 40 {
                self.history.remove(0);
            }
            self.history.push(prev);
            self.revision += 1;
        }
        if self.revision != revision {
            self.work.delivery = None;
            self.confirmed = false;
        }
        if self.revision != revision
            && let Some(prev) = self.history.last()
            && (prev.style != self.p.style
                || prev.profile != self.p.profile
                || prev.batch_spool != self.p.batch_spool
                || prev.print_id != self.p.print_id
                || prev.external_font != self.p.external_font
                || prev.layers != self.p.layers
                || prev.trim != self.p.trim
                || prev.hoop != self.p.hoop
                || prev
                    .rows
                    .iter()
                    .map(|r| &r.code)
                    .ne(self.p.rows.iter().map(|r| &r.code)))
        {
            self.ctl.preview = None;
            self.bench.stops.clear();
            self.row_view = None;
            for row in &mut self.p.rows {
                if !row.done && !row.hold {
                    row.issue.clear();
                }
            }
        }
    }
    fn begin_change(&mut self) {
        self.pending = None;
        self.revision += 1;
        self.bench.stops.clear();
        self.ctl.preview = None;
        self.row_view = None;
        self.ctl.drag = None;
        self.confirmed = false;
        self.redo.clear();
    }

    fn start_document(&mut self) {
        // A new or successfully opened document is a history boundary. Otherwise
        // finish_edits compares unrelated designs and clears valid batch checks.
        self.begin_change();
        self.history.clear();
        self.work = Default::default();
        self.quote = Default::default();
        self.nest = Default::default();
    }

    fn checkpoint(&mut self) {
        self.begin_change();
        if self.history.len() >= 40 {
            self.history.remove(0);
        }
        self.history.push(self.p.clone());
    }
    fn font(&self) -> Result<&[u8]> {
        if self.p.custom {
            self.font
                .as_deref()
                .context("此專案使用外部字型，請重新指定")
        } else {
            Ok(TC)
        }
    }
    fn add(&mut self, l: Result<Layer>) {
        match l {
            Err(e) => self.status = Status::fail(format!("無法加入 · {e:#}")),
            Ok(mut l) => {
                self.desk.multi.clear();
                if !self.p.layers.is_empty() && l.source.is_some() && l.recipe.is_none() {
                    l.color = true;
                }
                self.checkpoint();
                self.chosen = self.p.layers.len();
                self.ctl.overwrite = false;
                self.point = 0;
                self.status = Status::done(format!("已加入 {}   {}", l.name, l.note));
                self.desk.design = if l.original.is_some() {
                    3
                } else if l.recipe.is_some() {
                    0
                } else {
                    1
                };
                self.bench.range_key = None;
                self.bench.run = 1;
                self.p.layers.push(l);
                self.nav.files = false;
                self.progress = 1.;
                self.tab = 0;
            }
        }
    }
    fn notify(&mut self, result: Result<()>, msg: &str) {
        self.status = match result {
            Ok(()) => Status::done(msg),
            Err(e) => Status::fail(format!("操作未完成 · {e:#}")),
        }
    }
    fn save(&mut self, template: bool) {
        let suffix = if template { "stitchtemplate" } else { "stitch" };
        if let Some(path) = FileDialog::new()
            .add_filter(if template { "範本" } else { "作品" }, &[suffix])
            .set_file_name(format!("Design.{suffix}"))
            .save_file()
        {
            self.save_to(&path, template)
        }
    }
    fn save_to(&mut self, picked: &std::path::Path, template: bool) {
        let suffix = if template { "stitchtemplate" } else { "stitch" };
        if recovery::is_snapshot(&target(picked, suffix).0) {
            self.status = Status::fail("請在復原資料夾外另存，保留原始快照");
            return;
        }
        let r = self
            .p
            .checked_package(template)
            .and_then(|data| save_picked(picked, suffix, &data));
        if r.is_ok() && !template {
            self.work.restored = false;
            let path = target(picked, suffix).0;
            self.library.remember(path.clone());
            self.work.path = Some(path);
            self.saved = self.p.clone();
            self.recovery.clear();
        }
        self.notify(
            r,
            if template {
                "已另存範本，只包含參數與已標記的共用圖案。"
            } else {
                "已儲存作品"
            },
        )
    }
    fn unsaved(&self) -> bool {
        self.work.restored || self.saved != self.p
    }
    fn open_loaded(&mut self, loaded: Result<Project>) {
        match loaded {
            Ok(p) => {
                self.start_document();
                self.p = p;
                self.desk = Desk {
                    chart: std::mem::take(&mut self.desk.chart),
                    ..Desk::default()
                };
                self.p.sync_colors();
                self.saved = self.p.clone();
                self.recovery.clear();
                self.text.clear();
                self.ctl.query.clear();
                self.ctl.filter = 0;
                self.code = "A0000001".into();
                self.ctl.preview = None;
                self.ctl.trace = None;
                self.ctl.picker = None;
                self.ctl.review = false;
                self.ctl.overwrite = false;
                self.switch_page(0, None);
                self.nav.guide = false;
                self.nav.sizing = Default::default();
                self.pan = Vec2::ZERO;
                self.zoom = 1.;
                self.progress = 1.;
                self.chosen = 0;
                self.confirmed = false;
                self.find_font();
                self.bench = Default::default();
                if let Some(first) = self.p.layers.first() {
                    self.desk.design = if first.original.is_some() && !first.locked {
                        3
                    } else {
                        1
                    };
                }
                self.status = Status::done("已載入專案，另存將升級為第 4 版。請保留原稿。")
            }
            Err(e) => self.status = Status::fail(format!("讀取失敗 · {e}")),
        }
    }
    fn object_clipboard(&mut self, ctx: &eg::Context) {
        // egui-winit consumes command/control C, X and V before emitting Key events.
        // Keep the actual design in memory. Only a label goes to the OS clipboard.
        const LABEL: &str = "Stitch Design · 物件";
        let (copy, cut, paste) = ctx.input(|i| {
            (
                i.events.contains(&Event::Copy),
                i.events.contains(&Event::Cut),
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::Paste(text) if text == LABEL)),
            )
        });
        if (copy || cut) && self.copy_set(cut) {
            ctx.copy_text(LABEL.into());
        }
        if paste {
            self.paste_set();
        }
    }
    /// Commands that open a window or the guide. Returns the ones about files.
    fn open_window(&mut self, command: usize) -> usize {
        match command {
            LIBRARY => self.library.show(None),
            ABOUT => self.library.about = true,
            NEST | QUOTE | GUIDE if self.guard_draft() => {}
            NEST => self.nest.open = true,
            QUOTE => self.quote.open = true,
            GUIDE => {
                self.nav.guide = !self.nav.guide;
                if self.nav.guide {
                    self.switch_page(0, Some(0));
                }
            }
            _ => return command,
        }
        0
    }
    fn top(&mut self, ctx: &eg::Context) {
        let idle = !self.library.open
            && !self.library.about
            && !self.quote.open
            && !self.nest.open
            && self.row_view.is_none()
            && ctx.memory(|m| m.top_modal_layer().is_none())
            && !self.work.fonts.open
            && !self.work.render.open
            && !self.work.ask_draft
            && self.work.pending_file == 0
            && !self.work.machine
            && !self.ctl.close
            && !self.nav.open
            && self.bench.review.is_none()
            && self.bench.comparison.is_none();
        // The modifier may have been released before the next frame is drawn.
        let drafting = self.work.draft;
        let shortcut = |k: Key| {
            if !idle
                || ctx.wants_keyboard_input()
                || (drafting && !matches!(k, Key::S | Key::O | Key::N | Key::L | Key::K | Key::P))
            {
                return None;
            }
            ctx.input(|i| {
                i.events.iter().find_map(|event| match event {
                    Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if *key == k && modifiers.command => Some(*modifiers),
                    _ => None,
                })
            })
        };
        let key = |k| shortcut(k).is_some();
        let asked = std::mem::take(&mut self.nav.asked);
        let asked = if idle { asked } else { 0 };
        if idle
            && !ctx.wants_keyboard_input()
            && self.tab == 0
            && !self.ctl.review
            && ctx.input(|i| i.key_pressed(Key::F6))
            || (asked == FOCUS && self.tab == 0 && !self.ctl.review)
        {
            self.nav.focus = !self.nav.focus;
        }
        if self.tab == 0 && !self.ctl.review && key(Key::A) {
            self.desk.multi = (0..self.p.layers.len()).collect();
        }
        if let Some(modifiers) = shortcut(Key::G)
            && self.tab == 0
            && !self.ctl.review
        {
            self.group(modifiers.shift)
        }
        if matches!(asked, GROUP | UNGROUP) && self.tab == 0 && !self.ctl.review {
            self.group(asked == UNGROUP);
        }
        if (key(Key::P) || asked == PRINT) && !self.guard_draft() {
            self.ctl.review = true;
            self.confirmed = false;
            self.desk.print = true;
        }
        if key(Key::T) {
            self.nav.focus = false;
            self.nav.files = false;
            self.tab = 0;
            self.ctl.review = false;
            self.desk.design = 0
        }
        if idle
            && !self.work.draft
            && self.tab == 0
            && !self.ctl.review
            && !ctx.wants_keyboard_input()
        {
            self.object_clipboard(ctx);
        }
        // ⌘ with plus, minus and zero works on the canvas, as in other drawing programs.
        for (keys, by) in [
            ([Key::Plus, Key::Equals], 1.2),
            ([Key::Minus, Key::Minus], 1. / 1.2),
        ] {
            let item = if by > 1. { ZOOM_IN } else { ZOOM_OUT };
            if key(keys[0]) || key(keys[1]) || asked == item {
                self.zoom_by(by);
            }
        }
        if key(Key::Num0) || asked == FIT {
            self.nav.fit = true;
        }
        match asked {
            GRID => self.ctl.draw_grid = !self.ctl.draw_grid,
            JUMPS => self.jumps = !self.jumps,
            _ => {}
        }
        if idle
            && !self.work.draft
            && self.tab == 0
            && !self.ctl.review
            && !self.bench.nodes
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            self.remove_set();
        }
        if idle
            && !self.work.draft
            && self.tab == 0
            && !self.ctl.review
            && !self.bench.nodes
            && self.bench.aid.tool == aid::Tool::Off
            && !ctx.wants_keyboard_input()
        {
            self.nudge(ctx);
        }
        let mut command = if key(Key::N) {
            1
        } else if key(Key::O) || key(Key::L) {
            2
        } else if key(Key::S) {
            3
        } else if asked <= GUIDE {
            asked
        } else {
            0
        };
        TopBottomPanel::top("bar")
            .frame(bar(ctx, 16, 10))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    ui.add(brand_icon(ui));
                    if !workspace::LayoutPlan::new(ctx.content_rect().width()).compact {
                        ui.label(RichText::new("Stitch Design").size(19.).strong());
                    }
                    ui.add_space(6.);
                    let menu = |ui: &Ui, name: &str| {
                        let face = Button::new((name.to_owned(), svg(ui, "down", 13., muted(ui))))
                            .frame_when_inactive(false)
                            .min_size(vec2(0., 34.));
                        eg::containers::menu::MenuButton::from_button(face)
                    };
                    menu(ui, "檔案").ui(ui, |ui| {
                        ui.set_min_width(210.);
                        for (name, key, act) in FILE_MENU {
                            if name.is_empty() {
                                ui.separator();
                                continue;
                            }
                            let hint = if key.is_empty() {
                                String::new()
                            } else {
                                keys(key)
                            };
                            if ui.add(Button::new(name).shortcut_text(hint)).clicked() {
                                command = act;
                                ui.close();
                            }
                        }
                        ui.separator();
                        self.recovery_controls(ui);
                    });
                    menu(ui, "說明").ui(ui, |ui| {
                        ui.set_min_width(190.);
                        for (name, act) in HELP_MENU {
                            let name = if act == GUIDE && self.nav.guide {
                                "結束引導"
                            } else {
                                name
                            };
                            if ui.button(name).clicked() {
                                command = act;
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui
                        .add_enabled_ui(!self.history.is_empty(), |ui| {
                            symbol(ui, "undo", &format!("復原 · {}", keys("Z")))
                        })
                        .inner
                        .clicked()
                        || (!self.history.is_empty() && shortcut(Key::Z).is_some_and(|m| !m.shift))
                    {
                        if self.guard_draft() {
                            return;
                        }
                        self.redo.push(self.p.clone());
                        let old = self.history.pop().unwrap();
                        self.return_to(old);
                        self.confirmed = false;
                    }
                    if ui
                        .add_enabled_ui(!self.redo.is_empty(), |ui| {
                            symbol(
                                ui,
                                "redo",
                                &format!("重做 · {} 或 {}", keys("Shift + Z"), keys("Y")),
                            )
                        })
                        .inner
                        .clicked()
                        || (!self.redo.is_empty()
                            && (key(Key::Y) || shortcut(Key::Z).is_some_and(|m| m.shift)))
                    {
                        if self.guard_draft() {
                            return;
                        }
                        self.history.push(self.p.clone());
                        let next = self.redo.pop().unwrap();
                        self.return_to(next);
                        self.confirmed = false;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if self.ctl.review {
                            "返回編輯"
                        } else {
                            "輸出"
                        };
                        let icon = if self.ctl.review { "left" } else { "out" };
                        let go = action(ui, icon, label);
                        let go = if self.ctl.review {
                            go
                        } else {
                            go.on_hover_text("先檢查尺寸、繡框與機台檔名，確認後才寫入檔案。")
                        };
                        if go.clicked() && !self.guard_draft() {
                            self.ctl.preview = None;
                            self.ctl.review = !self.ctl.review;
                            self.confirmed = false;
                            self.play = false;
                            self.nav.hand = None;
                        }
                        self.quick_tools(ui, key(Key::K) || asked == FIND);
                        ui.add_space(4.);
                        self.title_line(ui);
                    });
                });
            });
        if idle
            && command == 0
            && !self.library.open
            && !self.nest.open
            && !self.quote.open
            && !self.library.about
        {
            if self.library.request.is_none() {
                let files = ctx.input(|i| {
                    i.raw
                        .dropped_files
                        .iter()
                        .filter_map(|f| f.path.clone())
                        .collect::<Vec<_>>()
                });
                #[cfg(target_os = "macos")]
                let files = files
                    .into_iter()
                    .chain(std::iter::from_fn(mac_open::take))
                    .collect();
                self.receive_documents(files);
            }
            if self.library.request.is_some() {
                command = 6;
            }
        }
        let command = self.open_window(command);
        let resolving_request = command == 6 || self.work.pending_file == 6;
        let command = self.guard_file(ctx, command);
        if command == 6
            && let Some(path) = self.library.request.take()
        {
            self.open_document(path);
        }
        if resolving_request && self.work.pending_file == 0 && command != 6 {
            self.library.request = None;
        }
        if command == 1 {
            self.start_document();
            self.p = Project::default();
            self.saved = self.p.clone();
            self.recovery.clear();
            self.bench = Default::default();
            self.desk = Desk {
                chart: std::mem::take(&mut self.desk.chart),
                ..Desk::default()
            };
            self.ctl.preview = None;
            self.ctl.trace = None;
            self.ctl.picker = None;
            self.ctl.review = false;
            self.ctl.overwrite = false;
            self.ctl.filter = 0;
            self.ctl.query.clear();
            self.progress = 1.;
            self.code = "A0000001".into();
            self.font = None;
            self.font_name = "Noto Sans TC".into();
            self.text.clear();
            self.confirmed = false;
            self.switch_page(0, None);
            self.nav.guide = false;
            self.nav.sizing = Default::default();
            self.pan = Vec2::ZERO;
            self.zoom = 1.;
            self.chosen = 0;
        }
        if matches!(command, 7 | 8) {
            self.open_example(command == 8);
        }
        if command == 5 {
            self.recover_copy();
        }
        if command == 2
            && let Some(path) = FileDialog::new()
                .add_filter(
                    "設計、範本、原稿 ZIP 或配對的 DST",
                    &["stitch", "stitchtemplate", "dst", "zip"],
                )
                .pick_file()
        {
            let loaded = if path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
            {
                stitch_design::transfer::open_pair(&path)
            } else if path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("dst"))
            {
                let Some(source) = FileDialog::new()
                    .set_title("選擇與 DST 配對的 .stitch 原稿")
                    .add_filter("原稿", &["stitch"])
                    .pick_file()
                else {
                    return;
                };
                stitch_design::transfer::source_for(&path, &source)
            } else {
                Project::load(&path)
            };
            let success = loaded.is_ok();
            self.open_loaded(loaded);
            if success {
                if recovery::is_snapshot(&path) {
                    self.mark_restored()
                } else {
                    if path
                        .extension()
                        .is_none_or(|v| !v.eq_ignore_ascii_case("dst"))
                    {
                        self.library.remember(path.clone());
                    }
                    self.work.path = Some(path);
                }
            }
        }
        if command == 3 {
            self.save(false)
        }
        if command == 4 {
            self.save(true)
        }

        self.steps(ctx);
    }
    fn tools(&mut self, ui: &mut Ui) {
        let editing = self.subject().is_some_and(|l| l.recipe.is_some());
        self.sync_editor();
        let before = self.work.editor.clone();
        group(
            ui,
            if editing {
                "編輯文字"
            } else {
                "新增文字 · 尚未加入"
            },
            |ui| self.wording(ui),
        );
        group(ui, "排版", |ui| self.setting(ui));
        group(ui, "針法", |ui| self.sewing(ui));
        if before != self.work.editor {
            self.work.draft = true;
        }
        let bare = self.bare();
        let l = self.p.layers.get(self.chosen).filter(|_| !bare);
        let Some((l, (text, style))) = l.and_then(|l| Some((l, l.recipe.as_ref()?))) else {
            if dock(ui, |ui| primary(ui, "＋  加入文字物件")) {
                self.add_text();
            }
            return;
        };
        let changed_font = self.font_asks(l);
        let consent = if l.modified {
            "我知道手改的針跡會被取代"
        } else {
            "改用目前的字型"
        };
        let former = self.former_font(l).filter(|_| self.font_differs(l));
        let (mut replace, mut add, mut back) = (false, false, false);
        dock(ui, |ui| {
            if changed_font {
                caution(ui, "這段文字原本用另一款字型。");
                back |= former.is_some() && tool(ui, "reset", "用回原本的字型").clicked();
            }
            if l.modified || changed_font {
                check(ui, &mut self.ctl.overwrite, consent);
            }
            replace = primary(ui, "更新這段文字");
            ui.horizontal(|ui| {
                if tool(ui, "reset", "放棄修改").clicked() {
                    self.text = text.clone();
                    self.work.draft = false;
                    self.work.editor = Some(style.clone());
                    back = true;
                }
                add = tool(ui, "plus", "另外新增一份").clicked();
            });
        });
        if let Some(place) = former.filter(|_| back) {
            self.font_back(place.as_deref());
            return;
        }
        if add {
            self.add_text();
            return;
        }
        if replace {
            self.apply_lettering();
        }
    }
    fn apply_lettering(&mut self) {
        let Some(l) = self.subject().filter(|l| l.recipe.is_some()) else {
            self.add_text();
            return;
        };
        let changed_font = self.font_asks(l);
        if l.locked {
            self.status = Status::hint("請先解鎖物件");
            return;
        }
        if (l.modified || changed_font) && !self.ctl.overwrite {
            self.status = Status::hint(if l.modified {
                "請先確認是否取代手改針跡"
            } else {
                "請先勾選「改用目前的字型」"
            });
            return;
        }
        match self.font().and_then(|font| {
            l.reletter(
                &self.text,
                self.work.editor.as_ref().unwrap_or(&self.p.style),
                font,
            )
        }) {
            Ok(v) => {
                self.checkpoint();
                self.p.layers[self.chosen] = v;
                self.work.draft = false;
                self.ctl.overwrite = false;
                self.status = Status::done("已重排選取文字，其餘物件維持不變");
            }
            Err(e) => self.status = Status::fail(e.to_string()),
        }
    }
    fn add_text(&mut self) {
        let before = self.p.layers.len();
        self.add(self.font().and_then(|font| {
            lettering(
                &self.text,
                self.work.editor.as_ref().unwrap_or(&self.p.style),
                font,
            )
        }));
        if self.p.layers.len() > before {
            self.work.draft = false;
        }
    }
    /// Lettering settings as the shared layout of a name list, all in one card.
    fn letters(&mut self, ui: &mut Ui) {
        self.wording(ui);
        head(ui, "排版");
        self.setting(ui);
        head(ui, "針法");
        self.sewing(ui);
    }
    /// What is written and in which font.
    fn wording(&mut self, ui: &mut Ui) {
        if self.tab != 1 {
            let box_ = pad(ui, |ui| {
                area(ui, &mut self.text, "在這裡打字", 2, 20., usize::MAX)
            });
            if std::mem::take(&mut self.nav.typing) {
                box_.request_focus();
            }
            self.work.draft |= box_.changed();
        }
        let font = self.font_name.clone();
        fold(ui, "font", "字型", &font, false, |ui| {
            self.font_list(ui);
            acts(ui, |ui| self.font_tools(ui));
        });
        self.font_book_button(ui);
    }
    /// The style of the open text, or the one all names of a list share.
    fn lettering_style(&mut self) -> &mut stitch_design::model::Style {
        if self.tab == 1 {
            &mut self.p.style
        } else {
            self.work.editor.as_mut().unwrap_or(&mut self.p.style)
        }
    }
    /// Direction, size and place of the letters.
    fn setting(&mut self, ui: &mut Ui) {
        let s = self.lettering_style();
        let flow = if s.vertical {
            1
        } else if s.arc != 0. || !s.path.is_empty() {
            2
        } else {
            0
        };
        let ways = [("h", "橫排"), ("v", "直排"), ("arc", "曲線")];
        if let Some(n) = tiles(ui, Some(flow), &ways, 3) {
            s.vertical = n == 1;
            s.arc = if n == 2 { 90. } else { 0. };
            s.path.clear();
        }
        num(ui, "字高", &mut s.height, 3., 100., 0.1, " mm");
        num(ui, "字距", &mut s.gap, 0., 30., 0.1, " mm");
        num(ui, "行長上限", &mut s.width, 3., 500., 0.5, " mm");
        let shrink = match (s.fit_gap, s.fit_width) {
            (false, false) => "不縮",
            (true, false) => "縮字距",
            (false, true) => "壓縮字寬",
            (true, true) => "縮字距、字寬",
        };
        fold(ui, "smart", "太長時怎麼縮", shrink, false, |ui| {
            switch(ui, &mut s.fit_gap, "優先縮減字距");
            switch(ui, &mut s.fit_width, "允許沿排版方向壓縮");
            num(ui, "最低比例", &mut s.minimum, 30., 100., 1., "%");
        });
        let sides = [
            (0, "first", "靠前"),
            (1, "mid", "置中"),
            (2, "last", "靠後"),
        ];
        let side = sides.get(s.align as usize).map_or("", |v| v.2);
        fold(ui, "path", "對齊與文字路徑", side, false, |ui| {
            pick_tile(ui, &mut s.align, &sides, 3);
            if num(ui, "弧角", &mut s.arc, -270., 270., 1., "°") {
                s.vertical = false
            }
            if text(ui, "SVG 路徑 · mm，優先於弧角", &mut s.path, "").changed() {
                s.vertical = false
            }
            acts(ui, |ui| {
                if ui.button("波浪").clicked() {
                    s.vertical = false;
                    s.path = "M0 15 C25 -12 55 42 80 15".into()
                }
                if ui.button("直線").clicked() {
                    s.arc = 0.;
                    s.path.clear();
                }
            });
            pair(ui, "文字位置", &mut s.x, &mut s.y);
        });
    }
    /// How the letters are sewn, in the order of the stitch page.
    fn sewing(&mut self, ui: &mut Ui) {
        let s = self.lettering_style();
        let fills = [
            (0, "tatami", "填繡"),
            (1, "satin", "包針"),
            (2, "run", "走針"),
        ];
        pick_tile(ui, &mut s.mode, &fills, 3);
        num(ui, "填繡間距", &mut s.spacing, 0.2, 2., 0.01, " mm");
        lean(ui, "走向", &mut s.angle);
        let open = self.subject();
        if self.tab != 1 && open.is_some_and(|l| l.recipe.is_some()) {
            self.ink_row(ui);
        }
        let s = self.lettering_style();
        fold(ui, "fine", "細部設定", "", false, |ui| {
            pace(ui, &mut s.length);
            num(ui, "拉力補償", &mut s.pull, 0., 2., 0.01, " mm");
            switch(ui, &mut s.underlay, "底針");
        });
    }
    fn font_tools(&mut self, ui: &mut Ui) {
        if ui.button("外加字型").clicked()
            && let Some(path) = FileDialog::new()
                .add_filter("字型", &["ttf", "otf", "ttc", "bx", "stitchfont"])
                .pick_file()
            && self.use_font(&path).is_err()
        {
            self.status = Status::fail("無法讀取字型")
        }
        if ui.button("內建").clicked() {
            self.own_font();
        }
        let scan = if self.tab == 1 {
            "檢查整份名單缺字"
        } else {
            "檢查目前文字缺字"
        };
        if ui.button(scan).clicked() {
            let sample = if self.tab == 1 {
                self.p
                    .rows
                    .iter()
                    .map(|r| {
                        if self.p.print_id {
                            format!("{} {}", r.name, r.id)
                        } else {
                            r.name.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                self.text.clone()
            };
            self.bench.coverage = Some(
                self.font()
                    .and_then(|font| stitch_design::glyph::coverage(font, &sample))
                    .unwrap_or_else(|e| e.to_string()),
            );
        }
    }
    fn files(&mut self, ui: &mut Ui) {
        let count = self.p.layers.len();
        let tail = if count > 0 {
            format!("{count} 件")
        } else {
            String::new()
        };
        group_with(ui, "物件清單", &tail, |ui| {
            self.film(ui);
            self.choose(ui);
            self.hidden_note(ui);
        });
        self.chosen = self.chosen.min(self.p.layers.len().saturating_sub(1));
        if let Some(l) = self.p.layers.get(self.chosen) {
            let name = l.name.clone();
            group_with(ui, "選取的物件", &name, |ui| self.layer(ui));
        }
        group(ui, "匯入設定", |ui| {
            fold(ui, "art", "圖像與 SVG 匯入", "", false, |ui| {
                switch(ui, &mut self.bench.flatten, "一般 SVG 也轉圖像描圖");
                note(
                    ui,
                    "SVG 文字以內建字轉輪廓。特效與內嵌 PNG、JPEG 會轉圖描繡。請核對字形與尺寸。",
                );
                num(ui, "寬度", &mut self.width, 5., 400., 1., " mm");
                num(ui, "分色", &mut self.colors, 2, 10, 1., " 色");
                switch(ui, &mut self.white, "移除白色區域");
            });
            self.recovery_ui(ui);
        });
        if dock(ui, |ui| primary(ui, "匯入圖案或舊繡檔")) {
            self.import_art();
        }
        if std::mem::take(&mut self.export_library) {
            match stitch_design::glyph::library(&self.p.layers) {
                Ok(data) => {
                    if let Some(path) = FileDialog::new().set_file_name("My.stitchfont").save_file()
                    {
                        self.notify(
                            save_picked(&path, "stitchfont", &data),
                            "已建立針跡字庫，請由外加字型載入",
                        )
                    }
                }
                Err(e) => self.status = Status::fail(e.to_string()),
            }
        }
    }
    fn import_art(&mut self) {
        let Some(path) = FileDialog::new()
            .add_filter(
                "圖案與針跡",
                &["svg", "png", "jpg", "jpeg", "dst", "pxp", "pfd"],
            )
            .pick_file()
        else {
            return;
        };
        let image = matches!(
            path.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .as_str(),
            "png" | "jpg" | "jpeg"
        );
        let load = (|| -> Result<Layer> {
            anyhow::ensure!(
                std::fs::metadata(&path)?.len() <= 25_000_000,
                "來源檔超過 25 MB"
            );
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut data = None;
            if image {
                data = Some(std::fs::read(&path)?)
            }
            if path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("svg"))
            {
                let svg = std::fs::read_to_string(&path)?;
                if stitch_design::artwork::complex(&svg)? || self.bench.flatten {
                    data = Some(stitch_design::artwork::render(&svg)?);
                }
            }
            if let Some(bytes) = data {
                zigzag_core::trace::Image::decode(&bytes).context("圖像格式不支援")?;
                let mut l = Layer::new(&name, vec![]);
                l.raster = Some(bytes);
                return Ok(l);
            }
            Layer::import(&path, self.width, self.colors, self.white)
        })();
        match load {
            Ok(l) if l.raster.is_some() => self.show_source(path, l),
            other => self.add(other),
        }
    }
    /// The chosen object, inside the card of the caller.
    fn layer(&mut self, ui: &mut Ui) {
        let mut action = 0;
        if self.p.layers[self.chosen].locked {
            note(ui, "位置已鎖定。按畫布上方的鎖頭即可解除。");
        } else {
            self.place(ui, &mut action);
        }
        self.change_layer(action);
    }
    fn place(&mut self, ui: &mut Ui, action: &mut u8) {
        let i = self.chosen;
        let repair = self.tab == 2;
        let l = &mut self.p.layers[i];
        if !repair && l.original.is_none() && l.recipe.is_none() && !l.modified {
            switch(ui, &mut l.reusable, "共用圖案，存入範本");
            if l.reusable {
                alert(ui, "請確認圖案未含個資");
            }
        }
        pair(ui, "位置", &mut l.x, &mut l.y);
        if i > 0
            && switch(ui, &mut l.color, "此物件前換色").changed()
            && l.color
            && let Some(t) = l.inks.first_mut()
        {
            *t = Spool::new(i)
        }
        if !l.note.is_empty() {
            alert(ui, l.note.clone());
        }
        if !repair {
            fold(ui, "own-font", "自建針跡字庫", "", false, |ui| {
                text(
                    ui,
                    "每個物件分別命名為一字，匯出全體字形。",
                    &mut l.name,
                    "",
                );
                num(ui, "基線", &mut l.baseline, -50., 50., 0.1, " mm");
                acts(ui, |ui| {
                    if ui.button("匯出字庫").clicked() {
                        self.status = "準備匯出".into();
                        self.export_library = true;
                    }
                });
            });
        }
        if (self.tab != 2 || i == 0) && l.original.is_none() {
            return;
        }
        acts(ui, |ui| {
            if self.tab == 2 && i > 0 && ui.button("提前").clicked() {
                *action = 1
            }
            if let Some(b) = &l.original
                && ui.button("原始 DST 另存副本").clicked()
                && let Some(path) = FileDialog::new().set_file_name("COPY.DST").save_file()
            {
                self.status = match save_new(&path, b) {
                    Ok(()) => Status::done("已保留原始位元組"),
                    Err(e) => Status::fail(e.to_string()),
                }
            }
        });
    }
    /// The chosen needle point on the stitch page.
    fn needle(&mut self, ui: &mut Ui, action: &mut u8) {
        let i = self.chosen;
        let l = &mut self.p.layers[i];
        if l.points.is_empty() {
            return;
        }
        self.point = self.point.min(l.points.len() - 1);
        let tail = format!("第 {} 件 · 物件內針點", i + 1);
        group_with(ui, "逐針修整", &tail, |ui| {
            pad(ui, |ui| {
                let last = l.points.len() - 1;
                if slide(ui, &mut self.point, 0, last, 1.) {
                    self.ctl.hotspot = None;
                }
            });
            let p = &mut l.points[self.point];
            let kind = match p.op {
                Kind::Sew => "落針",
                Kind::Color => "換色",
                Kind::Trim => "剪線",
                Kind::Jump => "移框",
            };
            if p.op != Kind::Trim {
                let old = *p;
                pair(ui, kind, &mut p.x, &mut p.y);
                if old != *p {
                    l.modified = true;
                    l.reusable = false;
                }
            } else {
                row(ui, kind, |_| ());
            }
            acts(ui, |ui| {
                for (n, name) in [(3, "插針"), (4, "刪針"), (5, "剪線"), (6, "在此針後換色")]
                {
                    if ui.button(name).clicked() {
                        *action = n
                    }
                }
            });
        });
    }
    fn change_layer(&mut self, action: u8) {
        let i = self.chosen;
        if action > 0 {
            self.checkpoint();
            if action >= 3 {
                self.p.layers[i].modified = true;
                self.p.layers[i].reusable = false;
            }
            let v = &mut self.p.layers[i].points;
            match action {
                1 => {
                    let mut order: Vec<_> = (0..self.p.layers.len()).collect();
                    order.swap(i, i - 1);
                    let _ = self.p.move_order(&order);
                    self.chosen -= 1
                }
                2 => {
                    self.p.layers.remove(i);
                    self.desk.multi.clear();
                }
                3 | 5 | 6 => {
                    let mut p = v[self.point];
                    p.op = match action {
                        3 => Kind::Sew,
                        6 => Kind::Color,
                        _ => Kind::Trim,
                    };
                    v.insert(self.point + 1, p);
                    if action == 6 {
                        let k = v[..=self.point]
                            .iter()
                            .filter(|p| p.op == Kind::Color)
                            .count()
                            + 1;
                        let inks = &mut self.p.layers[i].inks;
                        inks.insert(k.min(inks.len()), Spool::new(k));
                    }
                    self.point += 1
                }
                4 => {
                    let k = v[..=self.point]
                        .iter()
                        .filter(|p| p.op == Kind::Color)
                        .count();
                    if v.remove(self.point).op == Kind::Color && k < self.p.layers[i].inks.len() {
                        self.p.layers[i].inks.remove(k);
                    }
                }
                _ => {}
            }
        }
    }
    fn output(&mut self, ui: &mut Ui, points: &Result<Vec<Point>>) {
        // What still has to be done before the files can be written.
        let mut block = None;
        let scope = if self.tab == 1 {
            self.scope()
        } else {
            Default::default()
        };
        if self.tab == 1 {
            group(ui, "批次進度", |ui| {
                let done = self.p.rows.iter().filter(|r| r.done).count();
                row(
                    ui,
                    &format!("已送出 {done} / {} 筆", self.p.rows.len()),
                    |_| (),
                );
                note(ui, "只送出勾選的未完成列，寫入前將重新檢查。");
                if scope.unknown == 0 && scope.block(self.strict).is_none() {
                    note(
                        ui,
                        format!("預計送出 {} 筆，略過 {} 筆", scope.eligible(), scope.bad),
                    );
                }
                if switch(ui, &mut self.strict, "有異常就整批暫停").changed() {
                    self.confirmed = false;
                }
                acts(ui, |ui| {
                    if ui.button("逐件樣張與配線表 ZIP").clicked() {
                        self.desk.print = true;
                    }
                });
            });
            block = scope.block(self.strict);
        } else {
            group_with(ui, "1　檢查結果", "TEMX-C1501 · DST", |ui| {
                block = self.precheck(ui, points);
            });
            group_with(ui, "2　機台檔名", "最多 8 碼", |ui| {
                self.code_ui(ui)
            });
            if self.p.layers.is_empty() {
                block = Some("尚未加入物件，請返回編輯".into());
            }
            if !valid_code(&self.code) {
                block.get_or_insert("請核對機台檔名".into());
            }
        }
        if !self.bench.polygon.trim().is_empty() {
            block.get_or_insert("請先加入或清空禁區草稿".into());
        }
        if !self.bench.polygon.trim().is_empty() {
            alert(ui, "請先加入或清空禁區草稿");
        }
        if self.tab != 1
            && let Ok(v) = points
        {
            self.summary(ui, v)
        }
        group(ui, "更多輸出", |ui| {
            if self.tab != 1 {
                let used = self.bench.stops.contains(&true);
                fold(
                    ui,
                    "formats",
                    "更多格式",
                    "ZIP、分檔、核對",
                    used,
                    |ui| {
                        acts(ui, |ui| {
                            if ui.button("核對現有 DST 副本").clicked()
                                && let Some(file) =
                                    FileDialog::new().add_filter("DST", &["dst"]).pick_file()
                            {
                                self.check_dst(&file);
                            }
                        });
                        let ready = block.is_none() && self.confirmed;
                        if !ready {
                            note(ui, "以下格式需先完成步驟 1 至 3。");
                        }
                        ui.add_enabled_ui(ready, |ui| self.extra_files(ui, points));
                    },
                );
            }
            if acts(ui, |ui| ui.button("估價與工單…").clicked()) {
                self.quote.open = true;
            }
        });
        dock(ui, |ui| {
            if self.tab == 1 {
                if scope.hidden > 0 {
                    caution(ui, scope.summary());
                } else {
                    small(ui, format!("已勾選 {} 筆", scope.selected));
                }
            }
            if block.is_some() {
                self.confirmed = false;
            }
            if block.is_none() {
                small(ui, "3　在機台面板核對後打勾");
            }
            ui.add_enabled_ui(block.is_none(), |ui| {
                check(ui, &mut self.confirmed, "我已核對原點與可繡範圍");
            });
            let why = block
                .as_deref()
                .unwrap_or("請先勾選「我已核對原點與可繡範圍」");
            if let Some(reason) = block.as_deref() {
                caution(ui, reason);
                if self.tab == 1 && scope.unknown > 0 {
                    if ui.button("檢查每一件").clicked() {
                        self.run_batch(false);
                    }
                } else if ui.button("前往修正").clicked() {
                    if !self.bench.polygon.trim().is_empty() {
                        self.work.machine = true;
                    } else if self.tab == 1 || self.p.layers.is_empty() {
                        if self.tab == 1 {
                            self.ctl.filter = if scope.bad > 0 { 2 } else { 0 };
                            self.ctl.query.clear();
                        }
                        self.ctl.review = false;
                    } else if !valid_code(&self.code) {
                        self.work.code_focus = true;
                    } else {
                        self.work.machine = true;
                    }
                }
            }
            let name = if self.tab == 1 {
                if scope.block(self.strict).is_some() {
                    "批次輸出".into()
                } else {
                    format!("輸出 {} 筆 · 略過 {} 筆", scope.eligible(), scope.bad)
                }
            } else {
                format!("輸出 {}.DST", self.code)
            };
            ui.add_enabled_ui(block.is_none() && self.confirmed, |ui| {
                if primary_or(ui, &name, why) {
                    self.export();
                }
            });
        });
    }
    fn export(&mut self) {
        if self.tab == 1 {
            self.run_batch(true)
        } else if let Some(dir) = FileDialog::new().pick_folder() {
            self.export_to(&dir);
        }
    }
    fn export_to(&mut self, dir: &std::path::Path) {
        let result = self
            .p
            .output(&self.code)
            .and_then(|bytes| Folder(dir).deliver(&self.code, &bytes));
        self.work.delivery = result
            .is_ok()
            .then(|| dir.join(format!("{}.DST", self.code)));
        if result.is_err() {
            self.work.code_focus = true;
        }
        self.status = match result {
            Ok(true) => Status::done(format!("{}.DST 已寫入並回讀，請上機走框核對", self.code)),
            Ok(false) => "已有相同檔案，未重複寫入".into(),
            Err(e) => Status::fail(e.to_string()),
        };
    }
    /// Shows size, counts and warnings. Returns why the design cannot be written yet.
    fn precheck(&self, ui: &mut Ui, points: &Result<Vec<Point>>) -> Option<String> {
        let mut block;
        match points {
            Ok(v) => {
                let s = stats(v);
                let (w, h) = s.size();
                let wrong = (s.stitches > 0)
                    .then(|| self.p.profile.check_path(v, self.p.hoop).err())
                    .flatten();
                match (&wrong, s.stitches) {
                    (_, 0) => {}
                    (Some(e), _) => alert(ui, e.to_string()),
                    (None, _) => good(ui, "路徑在設定範圍內"),
                }
                pad(ui, |ui| {
                    ui.label(RichText::new(format!("{w:.1} × {h:.1} mm")).size(20.));
                    Grid::new("checks").spacing([14., 4.]).show(ui, |ui| {
                        for (i, (k, v)) in [
                            ("落針", s.stitches),
                            ("跳針", s.jumps),
                            ("換色", s.changes),
                            ("可能剪線", s.fours),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            small(ui, k);
                            ui.label(v.to_string());
                            if i % 2 == 1 {
                                ui.end_row()
                            }
                        }
                    });
                });
                if s.stitches == 0 {
                    block = Some("請先加入物件".to_string());
                    alert(ui, "請先加入物件");
                } else {
                    block = wrong.map(|e| e.to_string());
                }
                if s.longest >= self.p.trim {
                    let text = format!("最長連跳 {} 次，請核對剪線位置", s.longest);
                    alert(ui, text);
                }
            }
            Err(e) => {
                block = Some(e.to_string());
                alert(ui, e.to_string());
            }
        }
        if self.p.layers.iter().any(|l| l.hidden) {
            alert(ui, "有物件在畫布隱藏，輸出時仍會繡");
        }
        if let Err(e) = self.p.check_schedule(&self.p.layers) {
            alert(ui, e.to_string());
            block.get_or_insert(e.to_string());
        }
        block
    }
    fn code_ui(&mut self, ui: &mut Ui) {
        pad(ui, |ui| {
            let field = limited(ui, &mut self.code, "", ui.available_width(), 8);
            if std::mem::take(&mut self.work.code_focus) {
                field.request_focus();
                field.scroll_to_me(Some(Align::Center));
            }
            if field.changed() {
                self.work.delivery = None;
                self.confirmed = false;
            }
            small(ui, "大寫英文與數字。同名的不同檔案不會被蓋掉。");
            if self.work.delivery.is_some() {
                self.delivery_ui(ui);
            }
        });
    }
    /// Files other than the plain DST.
    fn extra_files(&mut self, ui: &mut Ui, points: &Result<Vec<Point>>) {
        let changes = points.as_ref().map_or(0, |v| stats(v).changes);
        acts(ui, |ui| {
            if ui
                .button("另存 DST 與可編輯原稿 ZIP")
                .on_hover_text("內含設計、原始素材和配線，請留存電腦私人資料夾。")
                .clicked()
            {
                let data = stitch_design::transfer::bundle(&self.p, &self.code);
                self.local_file(&format!("{}.zip", self.code), data)
            }
        });
        if changes > 0 {
            fold(
                ui,
                "stops",
                "按換色分檔與停機步驟",
                "",
                self.bench.stops.contains(&true),
                |ui| self.split_files(ui, changes),
            );
            // The manual's picture of this list; it sits below the fold.
            if std::env::var_os("STITCH_UI_CHECK").is_some()
                && std::env::var("STITCH_SCENE").is_ok_and(|s| s == "STOP12")
            {
                ui.scroll_to_cursor_animation(
                    Some(Align::BOTTOM),
                    eg::style::ScrollAnimation::none(),
                );
            }
        }
        if changes == 2 && stitch_design::sheet::applique_stops(&self.p.layers) == [(1, 1), (2, 2)]
        {
            fold(ui, "patch", "分段貼布 · 三檔", "", false, |ui| {
                note(
                    ui,
                    "限三段依序為定位、固定、包邊的作品。共用原點，各檔獨立回原點，代碼上限 7 碼。",
                );
                acts(ui, |ui| {
                    if ui.button("另存三段 DST ZIP").clicked() {
                        let data = self.p.stages(&self.code);
                        self.local_file("Applique.zip", data)
                    }
                });
            });
        }
    }
    fn split_files(&mut self, ui: &mut Ui, n: usize) {
        note(
            ui,
            "勾選要停機的位置。可另存多份 DST，或維持單檔並另存步驟表。各檔回到同一原點。",
        );
        if self.bench.stops.len() != n {
            self.bench.stops = vec![false; n];
            self.bench.tasks = vec![0; n];
        }
        let hints = stitch_design::sheet::applique_stops(&self.p.layers);
        acts(ui, |ui| {
            if ui.button("每色一檔").clicked() {
                self.bench.stops.fill(true);
            }
            if ui.button("清除").clicked() {
                self.bench.stops.fill(false);
            }
            if !hints.is_empty()
                && ui
                    .button("依貼布段落帶入")
                    .on_hover_text("在定位線與固定線之後停機，並填入對應動作。")
                    .clicked()
            {
                self.bench.stops.fill(false);
                for (k, task) in hints.into_iter().filter(|h| h.0 <= n) {
                    self.bench.stops[k - 1] = true;
                    self.bench.tasks[k - 1] = task;
                }
            }
        });
        ScrollArea::vertical()
            .id_salt("stops")
            .max_height(4. * LINE)
            .show_rows(ui, LINE, n, |ui, range| {
                for i in range {
                    self.stop_row(ui, i);
                }
            });
        let cuts: Vec<_> = self
            .bench
            .stops
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.then_some(i + 1))
            .collect();
        let max = if cuts.len() >= 9 { 6 } else { 7 };
        if cuts.is_empty() {
            note(ui, "勾選分檔位置，例如在第一色段後停機換料。");
        } else if cuts.len() > 98 {
            alert(ui, "單次最多 99 份，請減少分檔位置");
        } else if self.code.len() > max {
            alert(ui, format!("分段需預留序號，代碼最多 {max} 碼"));
            if valid_code(&self.code) {
                let short = format!(
                    "{}{}",
                    &self.code[..1],
                    &self.code[self.code.len() + 1 - max..]
                );
                acts(ui, |ui| {
                    if ui.button(format!("機台檔名改為 {short}")).clicked() {
                        self.code = short;
                        self.confirmed = false;
                    }
                });
            }
        } else {
            let digits = 8 - max;
            let last = cuts.len() + 1;
            note(
                ui,
                format!("{0}{1:0digits$}.DST → {0}{last:0digits$}.DST", self.code, 1),
            );
        }
        let ready = self.confirmed && !cuts.is_empty() && cuts.len() < 99 && self.code.len() <= max;
        acts(ui, |ui| {
            let name = format!("另存 {} 份 DST 與順序表 ZIP", cuts.len() + 1);
            if ui.add_enabled(ready, Button::new(name)).clicked() {
                self.local_file("Stages.zip", self.p.separate(&self.code, &cuts));
            }
            if ui
                .add_enabled(!cuts.is_empty(), Button::new("另存停機步驟表 HTML"))
                .on_hover_text(
                    "單一 DST 也適用。列出停機位置、動作、累計針數與下一針位，供面板設定時核對。",
                )
                .on_disabled_hover_text("請先勾選停機位置")
                .clicked()
            {
                let data = self.stop_sheet(&cuts);
                self.local_file(&format!("{}-steps.html", self.code), data);
            }
        });
    }
    /// One colour change: whether to stop there and what to do.
    fn stop_row(&mut self, ui: &mut Ui, i: usize) {
        let size = vec2(ui.available_width(), LINE);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(size);
            let on = &mut self.bench.stops[i];
            check(ui, on, &format!("第 {} 色段後", i + 1));
            if !*on {
                return;
            }
            let wide = (ui.available_width() - 14.).max(90.);
            let task = &mut self.bench.tasks[i];
            choices(("stop-task", i), wide)
                .selected_text(stitch_design::sheet::TASKS[*task].0)
                .show_ui(ui, |ui| {
                    for (k, (name, _)) in stitch_design::sheet::TASKS.iter().enumerate() {
                        ui.selectable_value(task, k, *name);
                    }
                });
        });
    }
    fn stop_sheet(&self, cuts: &[usize]) -> Result<Vec<u8>> {
        let points = expand(&self.p.planned(&self.p.layers)?, self.p.trim)?;
        let stops: Vec<_> = cuts.iter().map(|&k| (k, self.bench.tasks[k - 1])).collect();
        stitch_design::sheet::steps(
            &points,
            &self.p.schedule(&self.p.layers),
            &self.code,
            self.p.trim,
            &self.p.profile,
            &stops,
        )
    }
    fn canvas(&mut self, ui: &mut Ui, v: &[Point]) {
        self.canvas_with_ink(ui, v, None)
    }
    fn canvas_with_ink(&mut self, ui: &mut Ui, v: &[Point], ink: Option<&[Spool]>) {
        let first = ink
            .and_then(|v| v.first())
            .map(|s| Color32::from_rgb(s.rgb[0], s.rgb[1], s.rgb[2]))
            .unwrap_or_else(|| self.thread_color(0));
        let light = self
            .ctl
            .light
            .unwrap_or((first.r() as u16 * 3 + first.g() as u16 * 6 + first.b() as u16) < 1680);
        let demo = self.tab == 0
            && !self.ctl.review
            && self.p.layers.is_empty()
            && self.row_view.is_none();
        let blank = demo && v.is_empty() && self.text.trim().is_empty();
        // Nothing to contrast with yet, so the canvas follows the rest of the window.
        let light = if blank && self.ctl.light.is_none() {
            !ui.visuals().dark_mode
        } else {
            light
        };
        self.nav.light = light;
        let name = if ink.is_some() && self.tab != 1 {
            "描圖預覽"
        } else if self.row_view.is_some() {
            "名單試排"
        } else if demo && !self.text.trim().is_empty() {
            "預覽 · 尚未加入"
        } else if self.ctl.review {
            "輸出方向"
        } else {
            ""
        };
        let tight = ui.available_width() < 525.;
        // Without room for all playback controls in one line, the track gets its own.
        let stacked = tight && self.tab == 2;
        let below = match (blank, stacked) {
            (true, _) => 0.,
            (_, true) => 98.,
            _ => 62.,
        };
        let drawing = self.tab == 0 && !self.ctl.review && self.row_view.is_none() && ink.is_none();
        let choosing = drawing && !demo && !self.play && !self.p.layers.is_empty();
        let (r, res) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                (ui.available_height() - below).max(150.),
            ),
            Sense::click_and_drag(),
        );
        let held = self.nav.hand.is_none()
            && self.desk.moving.is_empty()
            && !ui.ctx().wants_keyboard_input()
            && ui.input(|i| i.key_down(Key::Space));
        let space =
            (held && (res.hovered() || res.dragged())) || (self.board.hand && self.tab == 0);
        let pan = res.dragged_by(PointerButton::Middle)
            || res.dragged_by(PointerButton::Secondary)
            || (space && res.dragged());
        let moving =
            pan || space || (res.contains_pointer() && ui.input(|i| i.pointer.middle_down()));
        if pan
            || (!(self.tab == 4 && self.desk.drawing && !self.nav.connections)
                && (self.tab != 0 || self.ctl.review || self.row_view.is_some())
                && res.dragged()
                && self.ctl.drag.is_none()
                && (!res.drag_started() || self.tab != 2))
        {
            self.pan += res.drag_delta()
        }
        let room = stage::clear(r, choosing);
        if let Some(cursor) = res.hover_pos() {
            if space {
                ui.ctx().set_cursor_icon(if pan {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                });
            }
            let line = ui.input(|i| {
                i.events.iter().rev().find_map(|e| match e {
                    Event::MouseWheel { unit, .. } => Some(*unit != MouseWheelUnit::Point),
                    _ => None,
                })
            });
            self.nav.wheel = line.unwrap_or(self.nav.wheel);
            let (by, shift) = ui.input(|i| {
                workspace::gesture(i.zoom_delta(), i.smooth_scroll_delta, self.nav.wheel)
            });
            if by != 1. {
                (self.pan, self.zoom) = zoom_at(self.pan, self.zoom, by, cursor - room.center());
            }
            self.pan += shift;
        }
        let old = self.nav.seen;
        let [w, h] = self.p.hoop;
        let base = (room.width() / w.max(1.)).min(room.height() / h.max(1.));
        let frame = self.p.profile.clone();
        let offset = vec2(
            frame.frame_center[0] as f32,
            -(frame.frame_center[1] as f32),
        ) / 10.;
        if std::mem::take(&mut self.nav.fit) {
            let hoop = Rect::from_center_size((offset * base).to_pos2(), vec2(w, h) * base);
            self.show_all(room.size(), base, hoop, v);
        }
        if old != (self.pan, self.zoom) {
            self.hold_view();
            self.nav.seen = (self.pan, self.zoom);
        }
        let painter = ui.painter_at(r);
        let mid = room.center() + self.pan;
        let k = base * self.zoom;
        self.board.view = (mid, k);
        let area = Rect::from_center_size(mid + offset * k, vec2(w * k, h * k));
        let paper = tone(!light);
        // One cloth without an edge. The hoop only shows what the machine can reach.
        painter.rect_filled(r, 12, fabric(light));
        let step = self.surface(&painter, r, mid, k, light);
        painter.rect_stroke(
            area,
            5.,
            Stroke::new(1.5_f32, Color32::from_rgb(75, 128, 154)),
            StrokeKind::Inside,
        );
        // The status bar tells this, so that it never lies on the design.
        self.board.note = format!("繡框 {w} × {h} mm");
        if self.ctl.draw_grid {
            self.board.note += &format!("　每格 {step} mm");
        }
        if !name.is_empty() {
            let at = r.left_top() + vec2(30., 28.);
            let font = FontId::proportional(14.);
            painter.text(at, Align2::LEFT_TOP, name, font, paper.ink);
        }
        let safe = area.shrink(frame.inset * k);
        if safe.is_positive() && (frame.oval || frame.inset > 0.) {
            let pen = Stroke::new(1.6_f32, ORANGE);
            if frame.oval {
                painter.add(eg::epaint::EllipseShape::stroke(
                    safe.center(),
                    safe.size() * 0.5,
                    pen,
                ));
            } else {
                painter.rect_stroke(safe, 0., pen, StrokeKind::Inside);
            }
        }
        for (i, poly) in frame.zones.iter().enumerate() {
            let vertices: Vec<_> = poly
                .iter()
                .map(|&[x, y]| mid + vec2(x as f32, -(y as f32)) * k / 10.)
                .collect();
            if let Some(&first) = vertices.first() {
                painter.add(Shape::closed_line(vertices, Stroke::new(2_f32, ORANGE)));
                painter.text(
                    first,
                    Align2::LEFT_BOTTOM,
                    format!("禁區 {}", i + 1),
                    FontId::proportional(13.),
                    ORANGE,
                );
            }
        }
        painter.circle_stroke(mid, 3., Stroke::new(1_f32, CYAN));
        if self.tab == 2
            && !self.ctl.review
            && self.row_view.is_none()
            && !demo
            && !self.play
            && !self.ctl.automatic
            && !moving
        {
            self.drag_needle(&res, &painter, mid, k);
        }
        if demo {
            let key = (
                self.text.clone(),
                self.p.style.clone(),
                self.p.external_font,
                self.p.trim,
            );
            if self.trial_key.as_ref() != Some(&key) {
                self.trial.clear();
                if !self.text.trim().is_empty() {
                    let draft = self
                        .font()
                        .and_then(|font| lettering(&self.text, &self.p.style, font))
                        .and_then(|l| route(&[l], &self.p.profile))
                        .and_then(|p| expand(&p, self.p.trim));
                    match draft {
                        Ok(points) => {
                            self.trial = points;
                            self.status =
                                "文字試排 · 按「加入文字物件」後即可調整尺寸與方向".into();
                        }
                        Err(e) => self.status = Status::fail(format!("試排未完成 · {e:#}")),
                    }
                } else {
                    self.status = "輸入文字或從「物件」匯入圖案".into();
                }
                self.trial_key = Some(key);
            }
        }
        let demo_points = if demo { Some(self.trial.clone()) } else { None };
        let v = demo_points.as_deref().unwrap_or(v);

        let mut prev = mid;
        let mut col = 0;
        let n = (self.progress * v.len() as f32).round() as usize;
        let mask = if self.tab == 0
            && !self.ctl.review
            && self.row_view.is_none()
            && self.p.layers.iter().any(|l| l.hidden)
        {
            self.p.view_mask()
        } else {
            vec![]
        };
        for (ordinal, p) in v.iter().take(n).enumerate() {
            let q = mid + vec2(p.x as f32, -(p.y as f32)) * k / 10.;
            if mask.get(ordinal) == Some(&false) {
                prev = q;
                if p.op == Kind::Color {
                    col += 1
                };
                continue;
            }
            match p.op {
                Kind::Sew => {
                    let c = if let Some(s) = ink.and_then(|v| v.get(col)) {
                        Color32::from_rgb(s.rgb[0], s.rgb[1], s.rgb[2])
                    } else if !self.ctl.review
                        && self.tab == 3
                        && self.desk.isolate
                        && self.desk.slot != col
                    {
                        Color32::from_rgb(56, 69, 80)
                    } else {
                        self.thread_color(col)
                    };
                    painter.line_segment([prev, q], Stroke::new((k * 0.19).clamp(0.85, 3.), c));
                }
                Kind::Jump if self.jumps => {
                    painter.add(Shape::dashed_line(
                        &[prev, q],
                        Stroke::new(1.0_f32, ORANGE),
                        4.,
                        4.,
                    ));
                    if prev == q {
                        painter.circle_stroke(q, 3., Stroke::new(1.0_f32, ORANGE));
                    }
                }
                Kind::Color => {
                    col += 1;
                    painter.circle_filled(q, 3., ORANGE);
                }
                _ => {}
            }
            prev = q;
        }
        if self.tab == 0
            && self.desk.design == 3
            && !self.ctl.review
            && self.row_view.is_none()
            && ink.is_none()
            && !self.play
            && self.progress >= 1.
            && let Some((id, _, _)) = self.bench.range_key
            && id == self.chosen
            && let Some(l) = self.p.layers.get(id).filter(|l| !l.hidden)
            && let Some(points) = l
                .points
                .get(self.bench.bounds[0].saturating_sub(1)..self.bench.bounds[1])
            && (2..=10000).contains(&points.len())
        {
            let xy = |p: &Point| mid + vec2((p.x + l.x) as f32, -((p.y + l.y) as f32)) * k / 10.;
            painter.add(Shape::line(
                points.iter().map(xy).collect(),
                Stroke::new(
                    1.5_f32,
                    if light {
                        Color32::from_rgb(5, 65, 120)
                    } else {
                        CYAN
                    },
                ),
            ));
            for (p, c) in [
                (points.first().unwrap(), CYAN),
                (points.last().unwrap(), ORANGE),
            ] {
                painter.circle(xy(p), 5., c, Stroke::new(1.5_f32, BG));
            }
        }
        let aiding = self.aiding() && ink.is_none();
        if aiding && !moving {
            self.aid_canvas(&res, &painter, mid, k);
        }
        if self.tab == 0
            && !aiding
            && !self.ctl.review
            && self.row_view.is_none()
            && !self.bench.nodes
            && ink.is_none()
            && !moving
            && !self.work.draft
            && !self.handles(&res, &painter, mid, k)
        {
            self.select_canvas(&res, &painter, mid, k);
        }
        if matches!(self.tab, 3 | 4)
            && !self.desk.drawing
            && !self.ctl.review
            && self.row_view.is_none()
            && ink.is_none()
            && !self.p.layers.is_empty()
            && !moving
        {
            self.point_out(&res, &painter, mid, k);
        }
        if matches!(self.tab, 0 | 4) && !self.ctl.review && self.row_view.is_none() && ink.is_none()
        {
            self.numbers(&painter, mid, k);
        }
        let strays = if drawing && !demo {
            self.strays()
        } else {
            vec![]
        };
        self.mark_strays(&painter, mid, k, &strays);
        // A draft only holds back changes to the objects, not moving around.
        if !moving && self.tab == 0 && self.work.draft {
            if res.clicked() {
                self.guard_draft();
            } else if res.dragged() {
                self.pan += res.drag_delta();
            }
        }
        if !moving
            && self.bench.nodes
            && self.tab == 0
            && !self.ctl.review
            && self.row_view.is_none()
        {
            self.path_canvas(&res, &painter, mid, k);
        }
        if let Some(id) = self.ctl.hotspot
            && self.tab == 2
            && let Some(pt) = v.get(id)
        {
            let pos = mid + vec2(pt.x as f32, -pt.y as f32) * k / 10.;
            painter.circle_stroke(pos, 9., Stroke::new(2.0_f32, ORANGE));
        }
        if !moving && self.tab == 4 && !self.ctl.review && self.row_view.is_none() {
            self.draw_line(&res, &painter, mid, k, v);
        }
        if let (Some(a), Some(b)) = (
            v.iter().find(|p| p.op == Kind::Sew),
            v.iter().rev().find(|p| p.op == Kind::Sew),
        ) && self.tab == 4
            && !self.ctl.review
        {
            for (p, name, c, offset) in [(a, "入", CYAN, -15.), (b, "出", ORANGE, 15.)] {
                let loc = mid + vec2(p.x as f32, -p.y as f32) * k / 10.;
                painter.circle_stroke(loc, 5., Stroke::new(2_f32, c));
                painter.text(
                    loc + vec2(0., offset),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(14.),
                    c,
                );
            }
        }
        if n < v.len() {
            painter.circle_filled(prev, 4., FG);
        }
        if self.ctl.draw_grid && !blank {
            self.rulers(&painter, r, mid, k, light);
        }
        let strip =
            |y: f32| Rect::from_min_size(pos2(r.left() + 8., y), vec2(r.width() - 16., 42.));
        if choosing {
            self.select_tools(ui, strip(r.top() + 26.));
        }
        let hoop = Rect::from_center_size((offset * base).to_pos2(), vec2(w, h) * base);
        let lost = !blank && self.lost(r.translate(-mid.to_vec2()), base, hoop, v);
        let picked = choosing && !self.selected().is_empty();
        let second = strip(r.top() + if picked { 73. } else { 26. });
        let low = strip(r.bottom() - 97.);
        if self.aiding() {
            self.aid_bar(ui, second);
        } else if lost {
            self.way_home(ui, low);
        } else {
            self.stray_note(ui, low, &strays);
        }
        if choosing && !self.aiding() && !self.work.draft && !self.bench.nodes {
            self.size_card(ui, second);
        }
        let preview = !demo && !self.ctl.review && self.row_view.is_none() && ink.is_none();
        self.view_tools(ui, strip(r.bottom() - 50.), light, preview && !v.is_empty());
        if blank {
            self.starts(ui, r);
            return;
        }
        let mut bands = vec![];
        let mut start = 0;
        for (i, p) in v.iter().enumerate() {
            if p.op == Kind::Color || i + 1 == v.len() {
                let col = ink
                    .and_then(|v| v.get(bands.len()))
                    .map(|s| Color32::from_rgb(s.rgb[0], s.rgb[1], s.rgb[2]))
                    .unwrap_or_else(|| self.thread_color(bands.len()));
                bands.push((start, i + 1, col));
                start = i + 1;
            }
        }
        let mut moved = false;
        let count = format!("{n} / {}", v.len());
        player(ui, |ui| {
            ui.horizontal(|ui| {
                if tool(
                    ui,
                    if self.play { "pause" } else { "play" },
                    if self.play { "暫停" } else { "播放" },
                )
                .clicked()
                {
                    if self.play {
                        self.pause_at_cursor(v.len());
                    } else {
                        self.clear_cursor();
                        self.play = true;
                    }
                    if self.play && self.progress >= 1. {
                        self.progress = 0.
                    }
                }
                if self.tab == 2 {
                    let speed = DragValue::new(&mut self.desk.speed)
                        .range(1..=3000)
                        .suffix(" 針/秒");
                    field(ui, speed, 92.);
                    check(ui, &mut self.desk.pause, "換色停");
                }
                if !stacked {
                    let width = (ui.available_width() - 118.).max(50.);
                    moved = track(ui, &mut self.progress, &bands, width).changed();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(count);
                });
            });
            if stacked {
                let width = ui.available_width();
                moved = track(ui, &mut self.progress, &bands, width).changed();
            }
        });
        if moved {
            self.play = false;
            if self.tab == 2 && !self.ctl.review && !v.is_empty() {
                let pos = (self.progress * v.len() as f32).round() as usize;
                if pos > 0 {
                    self.locate(pos - 1, v.len());
                } else {
                    self.clear_cursor();
                }
            }
        }
        if self.play {
            let rate = if self.tab == 2 {
                self.desk.speed as f32 / v.len().max(1) as f32
            } else {
                0.1
            };
            self.progress = (self.progress + ui.input(|i| i.stable_dt) * rate).min(1.);
            if self.tab == 2
                && self.desk.pause
                && let Some(i) = v
                    .iter()
                    .take((self.progress * v.len() as f32).round() as usize)
                    .skip(n)
                    .position(|p| p.op == Kind::Color)
            {
                self.progress = (n + i + 1) as f32 / v.len() as f32;
                self.pause_at_cursor(v.len());
                return;
            }
            if self.progress >= 1. {
                self.pause_at_cursor(v.len());
            }
            ui.ctx().request_repaint()
        }
    }
}
impl Studio {
    fn status_bar(&self, ctx: &eg::Context) {
        TopBottomPanel::bottom("status")
            .exact_height(36.)
            .frame(bar(ctx, 16, 0))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    small(ui, concat!(env!("CARGO_PKG_VERSION"), " 試繡版"));
                    ui.separator();
                    let l = look(ui);
                    let (icon, col) = match self.status.tone {
                        Tone::Plain => ("", l.ink),
                        Tone::Done => ("check", l.key),
                        Tone::Hint => ("warn", l.warn),
                        Tone::Fail => ("x", l.err),
                    };
                    if !icon.is_empty() {
                        ui.add(svg(ui, icon, 16., col));
                    }
                    let right = Layout::right_to_left(Align::Center);
                    ui.with_layout(right, |ui| {
                        small(ui, &self.board.note);
                        let left = Layout::left_to_right(Align::Center);
                        ui.with_layout(left, |ui| {
                            let text = RichText::new(&*self.status).color(col);
                            ui.add(Label::new(text).truncate().show_tooltip_when_elided(false))
                                .on_hover_text(&*self.status);
                        });
                    });
                });
            });
    }
}
/// Zooms by `by` while the point at `d` from the canvas centre stays in place.
fn zoom_at(pan: Vec2, zoom: f32, by: f32, d: Vec2) -> (Vec2, f32) {
    let next = (zoom * by).clamp(workspace::ZOOM[0], workspace::ZOOM[1]);
    (d - (d - pan) * (next / zoom), next)
}
#[test]
fn zoom_keeps_the_point_under_the_cursor() {
    let d = vec2(120., -80.);
    let (mut pan, mut zoom) = (vec2(14., 9.), 1.);
    let mark = (d - pan) / zoom;
    for by in [1.1; 60].into_iter().chain([0.9; 160]) {
        (pan, zoom) = zoom_at(pan, zoom, by, d);
        assert!(((d - pan) / zoom - mark).length() < 0.01, "{pan} {zoom}");
    }
    assert_eq!(zoom, workspace::ZOOM[0]);
    assert_eq!(zoom_at(pan, zoom, 0.5, d), (pan, zoom));
}
#[test]
fn status_keeps_message_and_tone() {
    let mut app = Studio::new();
    app.notify(Ok(()), "已另存新檔");
    assert_eq!((&*app.status, app.status.tone), ("已另存新檔", Tone::Done));
    app.notify(Err(anyhow::anyhow!("唯讀")), "");
    assert_eq!(&*app.status, "操作未完成 · 唯讀");
    assert_eq!(app.status.tone, Tone::Fail);
}
#[test]
fn closing_asks_only_about_unsaved_work() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("校服v1.2.stitch");
    let mut app = Studio::new();
    assert!(!app.unsaved());
    app.text = "山".into();
    app.add_text();
    app.p.sync_colors();
    assert!(app.unsaved());
    app.save_to(&path, true);
    assert!(app.unsaved(), "a template does not hold the work");
    app.save_to(&path, false);
    assert!(!app.unsaved(), "{}", &*app.status);
    app.p.layers[0].x += 10;
    assert!(app.unsaved());
    // Same confirmed name again, as after answering "replace" in the dialog.
    app.save_to(&path, false);
    assert_eq!(app.status.tone, Tone::Done);
    assert!(Project::load(&path).unwrap() == app.p);
    app.p.sync_colors();
    assert!(!app.unsaved());
}
#[test]
fn empty_edits_and_failed_saves_remain_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("版本1.2.stitch");
    let mut app = Studio::new();
    app.p.hoop[0] += 1.;
    assert!(app.unsaved());
    app.save_to(&path, false);
    assert!(!app.unsaved());
    let old = std::fs::read(&path).unwrap();
    app.p.trim = 0;
    app.save_to(&path, false);
    assert!(app.unsaved());
    assert_eq!(std::fs::read(&path).unwrap(), old);
    app.p = app.saved.clone();
    app.p.rows.push(Row::default());
    app.save_to(&path, false);
    assert!(!app.unsaved());
    app.p.rows.clear();
    assert!(app.unsaved());
    app.add_text();
    app.p.sync_colors();
    app.save_to(&path, false);
    assert!(!app.unsaved());
    app.p.layers.clear();
    app.p.sync_colors();
    assert!(app.unsaved());
    app.p = app.saved.clone();
    assert!(!app.unsaved());
}
#[test]
fn checks_keep_undo_and_deliveries_clear_it() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("usb");
    std::fs::create_dir(&out).unwrap();
    let mut app = Studio::new();
    app.checkpoint();
    app.p.rows = vec![Row {
        code: "A01".into(),
        name: "山".into(),
        selected: true,
        ..Default::default()
    }];
    app.redo.push(app.p.clone());
    let ctx = eg::Context::default();
    setup(&ctx);
    let run = |app: &mut Studio, output| {
        app.ctl.job = Some(Job::start(app.p.clone(), None, true, output));
        for _ in 0..1000 {
            let _ = ctx.run(Default::default(), |ctx| {
                app.busy(ctx);
            });
            if app.ctl.job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("job did not finish");
    };
    run(&mut app, None);
    assert_eq!(
        (app.history.len(), app.redo.len()),
        (1, 1),
        "{}",
        &*app.status
    );
    run(&mut app, Some((out, dir.path().join("progress.stitch"))));
    assert!(app.p.rows[0].done, "{}", &*app.status);
    assert!(app.history.is_empty() && app.redo.is_empty());
}
impl eframe::App for Studio {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.recovery.clear();
    }
    #[cfg(target_os = "macos")]
    fn raw_input_hook(&mut self, ctx: &eg::Context, raw: &mut RawInput) {
        #[cfg(debug_assertions)]
        if self.frames == 2
            && std::env::var_os("STITCH_UI_CHECK").is_some()
            && let Ok(names) = std::env::var("STITCH_MENU")
        {
            names.split(',').for_each(mac_menu::check);
        }
        self.menu_input(ctx, raw);
    }
    fn update(&mut self, ctx: &eg::Context, _: &mut eframe::Frame) {
        self.frame(ctx);
    }
}
impl Studio {
    /// Everything one frame does. Tests call it without a window.
    fn frame(&mut self, ctx: &eg::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.ctl.allow_close
            && (self.ctl.job.is_some() || self.unsaved() || self.work.draft)
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.ctl.close = true;
        }
        if self.ctl.close && self.ctl.job.is_none() {
            window(ctx, "關閉目前專案")
                .resizable(false)
                .default_width(340.)
                .show(ctx, |ui| {
                    heading_bar(ui, "關閉目前專案", "");
                    inset(ui, |ui| {
                        ui.label(if self.work.draft {
                            "文字未套用，請先繼續編輯並加入或套用文字。"
                        } else {
                            "請先另存要保留的變更。"
                        });
                        ui.add_space(4.);
                        if !self.work.draft && primary(ui, "另存並繼續編輯") {
                            self.save(false);
                            self.ctl.close = false;
                        }
                        ui.horizontal(|ui| {
                            if ui.button("繼續編輯").clicked() {
                                self.ctl.close = false
                            }
                            if ui.button("直接關閉").clicked() {
                                self.ctl.allow_close = true;
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                        });
                    });
                });
        }
        if self.frames == 0 {
            self.screenshot_fixture();
            if std::env::var_os("STITCH_UI_CHECK").is_some() {
                match std::env::var("STITCH_VIEW").as_deref() {
                    Ok("library") => self.library.show(Some("work/Studio15".into())),
                    Ok("nest") => {
                        self.p.hoop = [180., 100.];
                        self.nest.open = true;
                    }
                    Ok("quote") => self.quote.open = true,
                    Ok("empty") => {
                        self.p = Project::default();
                        self.text.clear();
                    }
                    Ok("stray") => {
                        self.p.layers[0].x = -900;
                        self.ctl.draw_grid = true;
                        self.nav.fit = true;
                    }
                    Ok("size") => {
                        self.nav.files = false;
                        self.desk.design = 1;
                    }
                    Ok("stitch") => {
                        self.nav.files = false;
                        self.desk.design = 2;
                    }
                    Ok("gallery") => self.work.proof.gallery = true,
                    Ok("fonts") => {
                        self.sync_editor();
                        self.start_font_book();
                    }
                    Ok(mode @ ("heat" | "thread")) => {
                        self.work.render.open = true;
                        self.work.render.mode = if mode == "heat" { 1 } else { 2 };
                    }
                    _ => {}
                }
            }
        }
        if self.busy(ctx) {
            return;
        }
        if self.desk.speed == 0 {
            self.desk.speed = 120;
        }
        self.p.sync_colors();
        // Tests must not leave snapshots in the real recovery folder.
        if std::env::var_os("STITCH_UI_CHECK").is_none() && !cfg!(test) {
            self.recovery.tick(ctx, &self.p, &self.saved);
        }
        if (self.desk.edit_line.is_some() || self.desk.patch.is_some()) && self.tab != 4 {
            self.desk.patch = None;
            self.desk.drawing = false;
            self.desk.edit_line = None;
        }
        self.chosen = self.chosen.min(self.p.layers.len().saturating_sub(1));
        let recording = ctx.input(|i| i.pointer.any_down() || !i.events.is_empty());
        if recording && self.pending.is_none() {
            self.pending = Some(self.p.clone());
        }
        let revision = self.revision;
        self.theme(ctx);
        self.top(ctx);
        self.theme(ctx);
        self.autosave(ctx);
        if self.tab != 0 || self.ctl.review || self.nav.files || self.desk.design != 1 {
            self.bench.nodes = false;
            self.bench.drag = None
        }
        if self.tab != self.ctl.last_tab {
            self.ctl.last_tab = self.tab;
            self.progress = 1.;
            self.nav.hand = None;
            self.jumps = self.tab == 4;
            self.confirmed = false;
            self.clear_cursor();
            self.ctl.drag = None;
            self.play = false;
        }
        self.status_bar(ctx);
        self.workspace(ctx);
        self.draft_dialog(ctx);
        self.library_dialog(ctx);
        self.quote_dialog(ctx);
        self.nest_dialog(ctx);
        if self.library.request.is_some() && self.work.pending_file == 0 {
            ctx.request_repaint();
        }
        self.font_book_dialog(ctx);
        self.render_dialog(ctx);
        self.desk_dialogs(ctx);
        self.finder(ctx);
        self.review_edits(ctx);
        self.compare_ui(ctx);
        if let Some(report) = &self.bench.coverage {
            let mut open = true;
            window(ctx, "字型檢查結果")
                .default_width(420.)
                .show(ctx, |ui| {
                    open = !heading_bar(ui, "字型檢查結果", "關閉");
                    inset(ui, |ui| {
                        ScrollArea::vertical().max_height(350.).show(ui, |ui| {
                            card(ui, |ui| pad(ui, |ui| ui.label(report)));
                        });
                        small(ui, "依按下檢查時的資料統計。實際針距與排版請另做檢查。");
                        if ui.button("複製結果").clicked() {
                            ctx.copy_text(report.clone());
                        }
                    });
                });
            if !open {
                self.bench.coverage = None
            }
        }
        self.finish_edits(revision, ctx.input(|i| i.pointer.any_down()));
        if let Some((i, data)) = self.row_view.take() {
            let mut open = true;
            let line = self
                .p
                .rows
                .get(i)
                .map(|r| r.line)
                .filter(|n| *n > 0)
                .unwrap_or(i + 2);
            let title = format!("第 {line} 列 · 試排預覽");
            window(ctx, title.as_str())
                .default_size(vec2(720., 530.))
                .show(ctx, |ui| {
                    open = !heading_bar(ui, &title, "關閉預覽");
                    let full = ui.available_rect_before_wrap();
                    backdrop(ui, full, true);
                    let inner = full.shrink(12.);
                    let mut view = ui.new_child(UiBuilder::new().id_salt("view").max_rect(inner));
                    self.row_view = Some((i, vec![]));
                    let inks = self.ctl.inks.clone();
                    self.canvas_with_ink(&mut view, &data, Some(&inks));
                    ui.allocate_rect(full, Sense::hover());
                });
            self.row_view = open.then_some((i, data));
        }
        self.frames += 1;
        if let Some(path) = std::env::var_os("STITCH_UI_CHECK") {
            if self.frames
                == if std::env::var_os("STITCH_VIEW").is_some() {
                    60
                } else {
                    18
                }
            {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            let mut captured = false;
            ctx.input(|i| {
                for e in &i.events {
                    if let Event::Screenshot { image, .. } = e {
                        let pixels: Vec<_> =
                            image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        if let Ok(file) = std::fs::File::create_new(&path) {
                            let _ = image::write_buffer_with_format(
                                &mut std::io::BufWriter::new(file),
                                &pixels,
                                image.width() as u32,
                                image.height() as u32,
                                image::ColorType::Rgba8,
                                image::ImageFormat::Png,
                            );
                        }
                        captured = true;
                    }
                }
            });
            if captured || self.frames > 100 {
                self.ctl.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
            ctx.request_repaint();
        }
    }
}

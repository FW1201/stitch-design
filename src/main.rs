#![cfg_attr(windows, windows_subsystem = "windows")]
mod assist;
mod desk;
mod look;
mod navigator;
mod panel;
mod picker;
mod shell;
mod sizing;
mod studio;
use look::*;
use shell::*;
mod workshop;
use anyhow::{Context as _, Result};
use desk::Desk;
use eframe::egui::{self as eg, *};
use rfd::FileDialog;
use std::path::PathBuf;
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
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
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
            Ok(Box::new(Studio::new()))
        }),
    )
}
#[derive(Default)]
struct Controls {
    filter: usize,
    query: String,
    preview: Option<(usize, Vec<Point>)>,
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
            text: text.into(),
            tone: Tone::Fail,
        }
    }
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
    nav: navigator::Navigator,
    desk: Desk,
    bench: workshop::Bench,
    clipboard: Vec<Layer>,
    pending: Option<Project>,
    revision: u64,
    ctl: Controls,
    p: Project,
    /// The work as last saved or opened, to tell whether closing loses anything.
    saved: Option<Project>,
    text: String,
    code: String,
    font: Option<Vec<u8>>,
    font_name: String,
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
            p,
            saved: None,
            nav: Default::default(),
            desk: Desk::default(),
            bench: Default::default(),
            clipboard: vec![],
            pending: None,
            revision: 0,
            ctl: Controls {
                draw_grid: false,
                speckle: 0.5,
                swatch: [54, 171, 149],
                jump_count: 12,
                ..Default::default()
            },
            text: "山海工坊".into(),
            code: "A0000001".into(),
            font: None,
            font_name: "Noto Sans TC".into(),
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
        self.pending = None;
        self.revision += 1;
        self.desk.multi.clear();
        self.desk.edit_line = None;
        self.desk.moving.clear();
        self.nav.hand = None;
        self.nav.sizing = Default::default();
        if self.p.custom && self.font.as_ref().map(|v| crc32fast::hash(v)) != self.p.external_font {
            self.font = None;
            self.font_name = "請重新指定".into()
        }
        if !self.p.custom {
            self.font = None;
            self.font_name = "Noto Sans TC".into()
        }
    }
    fn checkpoint(&mut self) {
        self.pending = None;
        self.revision += 1;
        self.bench.stops.clear();
        if self.history.len() >= 40 {
            self.history.remove(0);
        }
        self.ctl.preview = None;
        self.row_view = None;
        self.ctl.drag = None;
        self.history.push(self.p.clone());
        self.confirmed = false;
        self.redo.clear();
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
        let r = self
            .p
            .package(template)
            .and_then(|data| save_picked(picked, suffix, &data));
        if r.is_ok() && !template {
            self.saved = Some(self.p.clone());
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
        (!self.p.layers.is_empty() || !self.p.rows.is_empty())
            && self.saved.as_ref() != Some(&self.p)
    }
    fn top(&mut self, ctx: &eg::Context) {
        let idle = self.bench.review.is_none() && self.bench.comparison.is_none();
        let key = |k: Key| {
            idle && !ctx.wants_keyboard_input()
                && ctx.input(|i| i.modifiers.command && i.key_pressed(k))
        };
        if !ctx.wants_keyboard_input()
            && self.tab == 0
            && !self.ctl.review
            && ctx.input(|i| i.key_pressed(Key::F6))
        {
            self.nav.focus = !self.nav.focus;
        }
        if self.tab == 0 && !self.ctl.review && key(Key::A) {
            self.desk.multi = (0..self.p.layers.len()).collect();
        }
        if key(Key::G) && self.tab == 0 && !self.ctl.review {
            self.group(ctx.input(|i| i.modifiers.shift))
        }
        if key(Key::P) {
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
        if self.tab == 0 && !self.ctl.review {
            if key(Key::C) || key(Key::X) {
                self.copy_set(key(Key::X))
            }
            if key(Key::V) {
                self.paste_set()
            }
        }
        let mut command = if key(Key::N) {
            1
        } else if key(Key::O) || key(Key::L) {
            2
        } else if key(Key::S) {
            3
        } else {
            0
        };
        TopBottomPanel::top("bar")
            .frame(bar(ctx, 16, 10))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(svg(ui, "logo", 28., accent(ui)));
                    ui.label(RichText::new("Stitch Design").size(19.).strong());
                    ui.add_space(6.);
                    let menu = Button::new(("檔案", svg(ui, "down", 13., muted(ui))))
                        .frame_when_inactive(false)
                        .min_size(vec2(0., 34.));
                    eg::containers::menu::MenuButton::from_button(menu).ui(ui, |ui| {
                        ui.set_min_width(190.);
                        for (i, (name, key)) in [
                            ("新建作品", "N"),
                            ("開啟專案", "O"),
                            ("另存作品", "S"),
                            ("另存範本", ""),
                        ]
                        .iter()
                        .enumerate()
                        {
                            let shortcut = if key.is_empty() {
                                String::new()
                            } else {
                                keys(key)
                            };
                            if ui.add(Button::new(*name).shortcut_text(shortcut)).clicked() {
                                command = i + 1;
                                ui.close();
                            }
                        }
                        ui.separator();
                        self.recovery_controls(ui);
                    });
                    if symbol(ui, "folder", &format!("開啟專案 · {}", keys("O"))).clicked() {
                        command = 2;
                    }
                    if symbol(ui, "save", &format!("另存作品 · {}", keys("S"))).clicked() {
                        command = 3;
                    }
                    ui.separator();
                    if ui
                        .add_enabled_ui(!self.history.is_empty(), |ui| {
                            symbol(ui, "undo", &format!("復原 · {}", keys("Z")))
                        })
                        .inner
                        .clicked()
                        || (!self.history.is_empty() && key(Key::Z))
                    {
                        self.redo.push(self.p.clone());
                        self.p = self.history.pop().unwrap();
                        self.invalidate();
                        self.confirmed = false;
                    }
                    if ui
                        .add_enabled_ui(!self.redo.is_empty(), |ui| {
                            symbol(ui, "redo", &format!("重做 · {}", keys("Y")))
                        })
                        .inner
                        .clicked()
                        || (!self.redo.is_empty() && key(Key::Y))
                    {
                        self.history.push(self.p.clone());
                        self.p = self.redo.pop().unwrap();
                        self.invalidate();
                        self.confirmed = false;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if self.ctl.review {
                            "返回編輯"
                        } else if self.tab == 1 {
                            "批次檢查與輸出"
                        } else {
                            "檢查與輸出"
                        };
                        let icon = if self.ctl.review { "left" } else { "out" };
                        if action(ui, icon, label).clicked() {
                            self.ctl.preview = None;
                            self.ctl.review = !self.ctl.review;
                            self.confirmed = false;
                            self.play = false;
                            self.nav.hand = None;
                        }
                        self.quick_tools(ui, key(Key::K));
                        if tool(
                            ui,
                            "guide",
                            if self.nav.guide {
                                "結束引導"
                            } else {
                                "新手引導"
                            },
                        )
                        .clicked()
                        {
                            self.nav.guide = !self.nav.guide;
                            if self.nav.guide {
                                self.switch_page(0, Some(0));
                            }
                        }
                    });
                });
            });
        if command == 1 {
            self.checkpoint();
            self.p = Project::default();
            self.saved = None;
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
            match loaded {
                Ok(p) => {
                    self.checkpoint();
                    self.p = p;
                    self.desk = Desk {
                        chart: std::mem::take(&mut self.desk.chart),
                        ..Desk::default()
                    };
                    self.p.sync_colors();
                    self.saved = Some(self.p.clone());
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
                    self.font = None;
                    self.font_name = if self.p.custom {
                        "請重新指定"
                    } else {
                        "Noto Sans TC"
                    }
                    .into();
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
        if command == 3 {
            self.save(false)
        }
        if command == 4 {
            self.save(true)
        }

        self.steps(ctx);
    }
    fn tools(&mut self, ui: &mut Ui) {
        group(ui, "文字屬性", |ui| self.letters(ui));
        self.shortcuts(ui);
        let l = self.p.layers.get(self.chosen);
        let Some((l, (text, style))) = l.and_then(|l| Some((l, l.recipe.as_ref()?))) else {
            if dock(ui, |ui| primary(ui, "＋  加入文字物件")) {
                self.add_text();
            }
            return;
        };
        let changed_font = l
            .font_id
            .is_some_and(|id| self.font().map_or(true, |f| crc32fast::hash(f) != id));
        let (mut replace, mut add) = (false, false);
        dock(ui, |ui| {
            if changed_font {
                caution(ui, "來源字型不同，請重新確認。");
            }
            if l.modified || changed_font {
                check(ui, &mut self.ctl.overwrite, "同意重排並取代手改針跡");
            }
            replace = primary(ui, "套用至選取文字");
            ui.horizontal(|ui| {
                if tool(ui, "reset", "取回原設定").clicked() {
                    self.text = text.clone();
                    self.p.style = style.clone()
                }
                add = tool(ui, "plus", "另加文字").clicked();
            });
        });
        if add {
            self.add_text();
            return;
        }
        if replace && l.locked {
            self.status = Status::hint("請先解鎖物件")
        } else if replace {
            if (l.modified || changed_font) && !self.ctl.overwrite {
                self.status = Status::hint("請確認是否取代手改針跡")
            } else {
                match self
                    .font()
                    .and_then(|font| l.reletter(&self.text, &self.p.style, font))
                {
                    Ok(v) => {
                        self.checkpoint();
                        self.p.layers[self.chosen] = v;
                        self.ctl.overwrite = false;
                        self.status = Status::done("已重排選取文字，其餘物件維持不變")
                    }
                    Err(e) => self.status = Status::fail(e.to_string()),
                }
            }
        }
    }
    fn add_text(&mut self) {
        self.add(
            self.font()
                .and_then(|font| lettering(&self.text, &self.p.style, font)),
        )
    }
    /// Lettering settings, used for one text and as the shared layout of a name list.
    fn letters(&mut self, ui: &mut Ui) {
        if self.tab != 1 {
            pad(ui, |ui| area(ui, &mut self.text, "", 2, 20., usize::MAX));
        }
        let font = self.font_name.clone();
        fold(ui, "font", "字型", &font, false, |ui| {
            acts(ui, |ui| self.font_tools(ui));
        });
        let s = &mut self.p.style;
        num(ui, "字高", &mut s.height, 3., 100., 0.1, " mm");
        num(ui, "字距", &mut s.gap, 0., 30., 0.1, " mm");
        num(ui, "行長上限", &mut s.width, 3., 500., 0.5, " mm");
        let flow = if s.vertical {
            1
        } else if s.arc != 0. || !s.path.is_empty() {
            2
        } else {
            0
        };
        if let Some(n) = segs(ui, Some(flow), &["橫排", "直排", "曲線"]) {
            s.vertical = n == 1;
            s.arc = if n == 2 { 90. } else { 0. };
            s.path.clear();
        }
        pick(ui, &mut s.mode, &[(0, "填繡"), (1, "緞面"), (2, "走針")]);
        let sides = [(0, "靠前"), (1, "置中"), (2, "靠後")];
        let side = sides.get(s.align as usize).map_or("", |v| v.1);
        fold(ui, "path", "對齊與文字路徑", side, false, |ui| {
            pick(ui, &mut s.align, &sides);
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
        });
        fold(ui, "smart", "智慧排版與針法", "", false, |ui| {
            switch(ui, &mut s.fit_gap, "優先縮減字距");
            switch(ui, &mut s.fit_width, "允許沿排版方向壓縮");
            num(ui, "最低比例", &mut s.minimum, 30., 100., 1., "%");
            num(ui, "填繡間距", &mut s.spacing, 0.2, 2., 0.01, " mm");
            num(ui, "方向", &mut s.angle, -180, 180, 1., "°");
            num(ui, "拉力補償", &mut s.pull, 0., 2., 0.01, " mm");
            row(ui, "針距", |ui| {
                if s.length == 0. {
                    if ui.button("自動 · 改手動").clicked() {
                        s.length = 2.5
                    }
                } else {
                    entry(ui, &mut s.length, 0.5, 10., 0.1, " mm");
                    if ui.button("自動").clicked() {
                        s.length = 0.
                    }
                }
            });
            switch(ui, &mut s.underlay, "底針");
            pair(ui, "文字位置 · 0.1 mm", &mut s.x, &mut s.y);
        });
    }
    fn font_tools(&mut self, ui: &mut Ui) {
        if ui.button("外加字型").clicked()
            && let Some(path) = FileDialog::new()
                .add_filter("字型", &["ttf", "otf", "ttc", "bx", "stitchfont"])
                .pick_file()
        {
            if let Ok(data) = std::fs::read(&path)
                && stitch_design::glyph::validate(&data)
            {
                self.p.external_font = Some(crc32fast::hash(&data));
                self.font = Some(data);
                self.font_name = path.file_name().unwrap().to_string_lossy().into_owned();
                self.p.custom = true;
            } else {
                self.status = Status::fail("無法讀取字型")
            }
        }
        if ui.button("內建").clicked() {
            self.p.custom = false;
            self.p.external_font = None;
            self.font = None;
            self.font_name = "Noto Sans TC".into()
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
        group(ui, "匯入素材", |ui| {
            let open = acts(ui, |ui| {
                tool(ui, "folder", "匯入圖案或舊繡檔")
                    .on_hover_text("SVG、PNG、JPEG、DST，或含完整 DST 的 PXP、PFD")
                    .clicked()
            });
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
            if open {
                self.import_art();
            }
            self.recovery_ui(ui);
        });
        let count = self.p.layers.len();
        let tail = if count > 0 {
            format!("{count} 件")
        } else {
            String::new()
        };
        group_with(ui, "花樣底片", &tail, |ui| {
            self.film(ui);
            self.choose(ui);
        });
        self.chosen = self.chosen.min(self.p.layers.len().saturating_sub(1));
        if let Some(l) = self.p.layers.get(self.chosen) {
            let name = l.name.clone();
            group_with(ui, "選取的物件", &name, |ui| {
                self.layer_controls(ui);
                self.layer(ui);
            });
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
            note(ui, "幾何已鎖定，請至圖文打版解鎖。");
        } else {
            self.place(ui, &mut action);
        }
        self.change_layer(action);
    }
    fn place(&mut self, ui: &mut Ui, action: &mut u8) {
        let i = self.chosen;
        let l = &mut self.p.layers[i];
        if l.original.is_none() && l.recipe.is_none() && !l.modified {
            switch(ui, &mut l.reusable, "共用圖案，存入範本");
            if l.reusable {
                alert(ui, "請確認圖案未含個資");
            }
        }
        pair(ui, "位移 · 0.1 mm", &mut l.x, &mut l.y);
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
        acts(ui, |ui| {
            if self.tab == 2 && i > 0 && ui.button("提前").clicked() {
                *action = 1
            }
            if ui.button("移除物件").clicked() {
                *action = 2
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
                ui.spacing_mut().slider_width = (ui.available_width() - 74.).max(60.);
                if ui
                    .add(Slider::new(&mut self.point, 0..=l.points.len() - 1))
                    .changed()
                {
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
        if self.tab == 1 {
            group(ui, "批次進度", |ui| {
                let done = self.p.rows.iter().filter(|r| r.done).count();
                row(
                    ui,
                    &format!("已送出 {done} / {} 筆", self.p.rows.len()),
                    |_| (),
                );
                note(ui, "只處理勾選的未送出項目。每次輸出前重新預檢。");
                if switch(ui, &mut self.strict, "有異常就整批暫停").changed() {
                    self.confirmed = false;
                }
                acts(ui, |ui| {
                    if ui.button("逐件樣張與配線表 ZIP").clicked() {
                        self.desk.print = true;
                    }
                });
            });
            if !self.p.rows.iter().any(|r| r.selected && !r.done) {
                block = Some("請先勾選未送出的工單".to_string());
            }
        } else {
            group_with(ui, "輸出預檢", "Tajima TEMX-C1501 · DST", |ui| {
                block = self.precheck(ui, points);
            });
            group(ui, "機台代碼 · 最多 8 碼", |ui| self.code_ui(ui));
            if !valid_code(&self.code) {
                block.get_or_insert("請核對機台代碼".into());
            }
        }
        if !self.bench.polygon.trim().is_empty() {
            block.get_or_insert("請先加入或清空禁區草稿".into());
        }
        group(ui, "輸出確認", |ui| {
            if !self.bench.polygon.trim().is_empty() {
                alert(ui, "請先加入或清空禁區草稿");
            }
            if self.tab != 1 {
                ui.add_enabled_ui(block.is_none() && self.confirmed, |ui| {
                    self.extra_files(ui, points)
                });
            }
            note(ui, "同名異檔不覆寫。請核對面板後再操作。");
        });
        if self.tab != 1
            && let Ok(v) = points
        {
            self.summary(ui, v)
        }
        dock(ui, |ui| {
            check(ui, &mut self.confirmed, "已核對原點與可繡範圍");
            let why = block
                .as_deref()
                .unwrap_or("請先勾選「已核對原點與可繡範圍」");
            let name = if self.tab == 1 {
                "批次輸出至資料夾"
            } else {
                "匯出試繡 DST"
            };
            ui.add_enabled_ui(block.is_none() && self.confirmed, |ui| {
                if primary_or(ui, name, why) {
                    self.export();
                }
            });
        });
    }
    fn export(&mut self) {
        if self.tab == 1 {
            self.run_batch(true)
        } else if let Some(dir) = FileDialog::new().pick_folder() {
            let result = self
                .p
                .output(&self.code)
                .and_then(|bytes| Folder(&dir).deliver(&self.code, &bytes));
            self.status = match result {
                Ok(true) => Status::done(format!("{}.DST 已寫入並回讀，請上機走框核對", self.code)),
                Ok(false) => "已有相同檔案，未重複寫入".into(),
                Err(e) => Status::fail(e.to_string()),
            };
        }
    }
    /// Shows size, counts and warnings. Returns why the design cannot be written yet.
    fn precheck(&self, ui: &mut Ui, points: &Result<Vec<Point>>) -> Option<String> {
        let mut block = None;
        match points {
            Ok(v) => {
                let s = stats(v);
                let (w, h) = s.size();
                pad(ui, |ui| {
                    ui.label(RichText::new(format!("{w:.1} × {h:.1} mm")).size(20.));
                    Grid::new("checks").spacing([14., 4.]).show(ui, |ui| {
                        for (i, (k, v)) in [
                            ("落針", s.stitches),
                            ("跳針", s.jumps),
                            ("換色", s.changes),
                            ("最長連跳", s.longest),
                            ("四連零跳", s.fours),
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
                } else if let Err(e) = self.p.profile.check_path(v, self.p.hoop) {
                    block = Some(e.to_string());
                }
                match &block {
                    Some(e) => alert(ui, e),
                    None => good(ui, "路徑在設定範圍內"),
                }
                if s.longest >= self.p.trim {
                    alert(ui, "請核對連跳剪線位置");
                }
            }
            Err(e) => {
                block = Some(e.to_string());
                alert(ui, e.to_string());
            }
        }
        if self.p.layers.iter().any(|l| l.hidden) {
            alert(ui, "含打版時隱藏的物件，請核對預覽");
        }
        if let Err(e) = self.p.check_schedule(&self.p.layers) {
            alert(ui, e.to_string());
            block.get_or_insert(e.to_string());
        }
        block
    }
    fn code_ui(&mut self, ui: &mut Ui) {
        pad(ui, |ui| {
            if limited(ui, &mut self.code, "", ui.available_width(), 8).changed() {
                self.confirmed = false;
            }
            if ui.button("核對現有 DST 副本").clicked()
                && let Some(file) = FileDialog::new().add_filter("DST", &["dst"]).pick_file()
            {
                let check = (|| -> Result<String> {
                    anyhow::ensure!(std::fs::metadata(&file)?.len() <= 3_000_516, "檔案過大");
                    stitch_design::transfer::verify_copy(&self.p, &self.code, &std::fs::read(file)?)
                })();
                self.status = match check {
                    Ok(t) => Status::done(format!("檔案相符 · {t}")),
                    Err(e) => Status::fail(e.to_string()),
                };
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
        if changes == 2 {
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
                    if ui.button(format!("機台代碼改為 {short}")).clicked() {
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
        let name = if ink.is_some() {
            "描圖預覽"
        } else if self.row_view.is_some() {
            "名單試排"
        } else if demo {
            "範例預覽 · 尚未加入作品"
        } else {
            ""
        };
        let tight = ui.available_width() < 440.;
        // Without room for all playback controls in one line, the track gets its own.
        let stacked = tight && self.tab == 2;
        floating(ui, |ui| {
            ui.spacing_mut().item_spacing.x = if tight { 5. } else { 10. };
            if !name.is_empty() {
                ui.strong(name);
                ui.separator();
            }
            check(ui, &mut self.jumps, "移框");
            check(ui, &mut self.ctl.draw_grid, "格線");
            for (pale, label) in [(false, "深底"), (true, "淺底")] {
                let tip = format!("{label} · 切換預覽布色，右鍵恢復自動");
                let res = chip(ui, fabric(pale), light == pale, label, 26.).on_hover_text(tip);
                if res.clicked() {
                    self.ctl.light = Some(pale);
                }
                if res.secondary_clicked() {
                    self.ctl.light = None;
                }
            }
            ui.spacing_mut().item_spacing.x = 2.;
            if symbol(ui, "minus", "縮小預覽").clicked() {
                (self.pan, self.zoom) = zoom_at(self.pan, self.zoom, 1. / 1.2, Vec2::ZERO);
            }
            let zoom = Label::new(format!("{:.0}%", self.zoom * 100.));
            ui.add_sized([46., 30.], zoom);
            if symbol(ui, "plus", "放大預覽").clicked() {
                (self.pan, self.zoom) = zoom_at(self.pan, self.zoom, 1.2, Vec2::ZERO);
            }
            if symbol(ui, "fit", "還原預覽").clicked() {
                self.pan = Vec2::ZERO;
                self.zoom = 1.;
            }
        });
        let (r, res) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                (ui.available_height() - if stacked { 94. } else { 58. }).max(150.),
            ),
            Sense::click_and_drag(),
        );
        if !(self.tab == 4 && self.desk.drawing && !self.nav.connections)
            && (self.tab != 0 || self.ctl.review || self.row_view.is_some())
            && res.dragged()
            && self.ctl.drag.is_none()
            && (!res.drag_started() || self.tab != 2)
        {
            self.pan += res.drag_delta()
        }
        if let Some(cursor) = res.hover_pos() {
            let by = ui.input(|i| (i.smooth_scroll_delta.y * 0.003).exp());
            if by != 1. {
                (self.pan, self.zoom) = zoom_at(self.pan, self.zoom, by, cursor - r.center());
            }
        }
        let painter = ui.painter_at(r);
        let mid = r.center() + self.pan;
        let [w, h] = self.p.hoop;
        let k = ((r.width() - 56.) / w.max(1.)).min((r.height() - 76.) / h.max(1.)) * self.zoom;
        let frame = &self.p.profile;
        let center = mid
            + vec2(
                frame.frame_center[0] as f32,
                -(frame.frame_center[1] as f32),
            ) * k
                / 10.;
        let area = Rect::from_center_size(center, vec2(w * k, h * k));
        painter.rect_filled(area, 5., fabric(light));
        if self.ctl.draw_grid {
            for i in -100..=100 {
                let d = i as f32 * 10. * k;
                let pen = Stroke::new(
                    0.6_f32,
                    if light {
                        Color32::from_rgba_unmultiplied(93, 89, 79, if i == 0 { 65 } else { 28 })
                    } else if i == 0 {
                        Color32::from_rgb(66, 93, 110)
                    } else {
                        Color32::from_rgb(37, 55, 72)
                    },
                );
                if d.abs() < area.width() * 0.5 {
                    painter.vline(mid.x + d, area.y_range(), pen);
                }
                if d.abs() < area.height() * 0.5 {
                    painter.hline(area.x_range(), mid.y + d, pen);
                }
            }
        }
        painter.rect_stroke(
            area,
            5.,
            Stroke::new(1.3_f32, Color32::from_rgb(75, 128, 154)),
            StrokeKind::Inside,
        );
        // Zoomed in, the name would be cut off at the edge of the canvas.
        let named = area.top() - 28. >= painter.clip_rect().top()
            && area.left() >= painter.clip_rect().left();
        let caption = if named {
            muted(ui)
        } else {
            Color32::TRANSPARENT
        };
        painter.text(
            area.left_top() - vec2(0., 9.),
            Align2::LEFT_BOTTOM,
            format!(
                "繡框　{w} × {h} mm{}",
                if self.ctl.draw_grid {
                    "　/　10 mm 格線"
                } else {
                    ""
                }
            ),
            FontId::proportional(14.),
            caption,
        );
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
        if self.tab == 0
            && !self.ctl.review
            && self.row_view.is_none()
            && !self.bench.nodes
            && ink.is_none()
            && !self.handles(&res, &painter, mid, k)
        {
            self.select_canvas(&res, &painter, mid, k);
        }
        if self.bench.nodes && self.tab == 0 && !self.ctl.review && self.row_view.is_none() {
            self.path_canvas(&res, &painter, mid, k);
        }
        if let Some(id) = self.ctl.hotspot
            && self.tab == 2
            && let Some(pt) = v.get(id)
        {
            let pos = mid + vec2(pt.x as f32, -pt.y as f32) * k / 10.;
            painter.circle_stroke(pos, 9., Stroke::new(2.0_f32, ORANGE));
        }
        if self.tab == 4 && !self.ctl.review && self.row_view.is_none() {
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
                    let text = RichText::new(&*self.status).color(col);
                    ui.add(Label::new(text).truncate().show_tooltip_when_elided(false))
                        .on_hover_text(&*self.status);
                });
            });
    }
}
/// Zooms by `by` while the point at `d` from the canvas centre stays in place.
fn zoom_at(pan: Vec2, zoom: f32, by: f32, d: Vec2) -> (Vec2, f32) {
    let next = (zoom * by).clamp(0.2, 20.);
    (d - (d - pan) * (next / zoom), next)
}
#[test]
fn zoom_keeps_the_point_under_the_cursor() {
    let d = vec2(120., -80.);
    let (mut pan, mut zoom) = (vec2(14., 9.), 1.);
    let mark = (d - pan) / zoom;
    for by in [1.1; 60].into_iter().chain([0.9; 120]) {
        (pan, zoom) = zoom_at(pan, zoom, by, d);
        assert!(((d - pan) / zoom - mark).length() < 0.01, "{pan} {zoom}");
    }
    assert_eq!(zoom, 0.2);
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
    fn update(&mut self, ctx: &eg::Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.ctl.allow_close
            && (self.ctl.job.is_some() || self.unsaved())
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
                        ui.label("請先另存要保留的變更。");
                        ui.add_space(4.);
                        if primary(ui, "另存並繼續編輯") {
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
        }
        if self.busy(ctx) {
            return;
        }
        if self.desk.speed == 0 {
            self.desk.speed = 120;
        }
        self.p.sync_colors();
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
                        small(ui, "依按下檢查時的資料統計。實際針距與排版請另做預檢。");
                        if ui.button("複製結果").clicked() {
                            ctx.copy_text(report.clone());
                        }
                    });
                });
            if !open {
                self.bench.coverage = None
            }
        }
        if self.revision == revision
            && !ctx.input(|i| i.pointer.any_down())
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
        if self.revision != revision
            && let Some(prev) = self.history.last()
            && (prev.style != self.p.style
                || prev.profile != self.p.profile
                || prev.batch_spool != self.p.batch_spool
                || prev.print_id != self.p.print_id
                || prev.external_font != self.p.external_font
                || prev.layers != self.p.layers
                || prev.trim != self.p.trim
                || prev.hoop != self.p.hoop)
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
                    let mut inks = self.p.schedule(&self.p.layers);
                    if let Some(row) = self.p.rows.get(i)
                        && let Ok(Some(t)) = self.p.name_thread(row)
                    {
                        inks.push(t);
                    }
                    self.canvas_with_ink(&mut view, &data, Some(&inks));
                    ui.allocate_rect(full, Sense::hover());
                });
            self.row_view = open.then_some((i, data));
        }
        self.frames += 1;
        if let Some(path) = std::env::var_os("STITCH_UI_CHECK") {
            if self.frames == 18 {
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

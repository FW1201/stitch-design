//! Geometry is measured in egui points, independent of display scale.
pub(super) const TOOLS: f32 = 76.;
pub(super) const INSPECTOR: f32 = 336.;
/// The same panel in a small window, where the canvas needs the room.
pub(super) const SLIM: f32 = 318.;
pub(super) const OUTPUT: f32 = 312.;
pub(super) const MACHINE: f32 = 296.;
pub(super) const PINNED: f32 = 216.;
/// Smallest and largest zoom of the canvas. 1 shows the whole hoop.
pub(super) const ZOOM: [f32; 2] = [0.05, 40.];

#[derive(Clone, Copy)]
pub(super) struct LayoutPlan {
    pub compact: bool,
    pub can_pin: bool,
}

impl LayoutPlan {
    pub fn new(width: f32) -> Self {
        Self {
            compact: width < 1152.,
            can_pin: width >= 1440.,
        }
    }
}

#[test]
fn breakpoints_use_logical_width() {
    for scale in [1., 1.25, 1.5, 2.] {
        let width = 1000. * scale / scale;
        assert!(LayoutPlan::new(width).compact);
        assert_eq!(width - OUTPUT, 688.);
    }
    assert!(LayoutPlan::new(1151.9).compact);
    assert!(!LayoutPlan::new(1152.).compact);
    assert_eq!(1240. - TOOLS - INSPECTOR, 828.);
    assert_eq!(1240. - MACHINE - OUTPUT, 632.);
    assert!(!LayoutPlan::new(1439.).can_pin);
    assert!(LayoutPlan::new(1440.).can_pin);
    assert_eq!(1440. - TOOLS - PINNED - INSPECTOR, 812.);
}

use super::*;

#[derive(Default)]
pub(super) struct Workspace {
    pub layers: layers::Layers,
    pub proof: proof::Proof,
    pub fonts: fontbook::FontBook,
    pub render: render::Render,
    pub path: Option<PathBuf>,
    pub machine: bool,
    pub code_focus: bool,
    pub pinned: bool,
    pub pending_file: usize,
    pub draft: bool,
    pub restored: bool,
    pub ask_draft: bool,
    pub editor: Option<stitch_design::model::Style>,
    pub return_at: Option<(usize, usize)>,
    pub delivery: Option<PathBuf>,
    pub inspect_slot: Option<usize>,
}

fn short_name(name: &str, limit: usize) -> String {
    let count = name.chars().count();
    if count <= limit {
        return name.to_owned();
    }
    let tail = (limit / 2).max(7).min(limit - 2);
    format!(
        "{}…{}",
        name.chars().take(limit - tail - 1).collect::<String>(),
        name.chars().skip(count - tail).collect::<String>()
    )
}

impl Studio {
    pub(super) fn title_line(&self, ui: &mut Ui) {
        let name = self
            .work
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|v| v.to_string_lossy())
            .unwrap_or(
                if self.work.restored {
                    "復原副本"
                } else {
                    "未命名"
                }
                .into(),
            );
        let dirty = self.unsaved();
        let label = if self.work.draft {
            "文字未套用"
        } else if dirty {
            "有變更"
        } else if self.work.path.is_some() {
            "已儲存"
        } else {
            "新作品"
        };
        let room = ui.available_width();
        let col = if dirty || self.work.draft {
            accent(ui)
        } else {
            muted(ui)
        };
        ui.add(Label::new(RichText::new(label).size(13.).strong().color(col)).extend());
        let chars = ((room - 86.) / 15.).clamp(10., 30.) as usize;
        ui.add(Label::new(RichText::new(short_name(&name, chars)).size(14.).strong()).truncate())
            .on_hover_text(
                self.work
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "尚未另存作品".into()),
            );
    }

    pub(super) fn selection_summary(&self, ui: &mut Ui) {
        let Some(l) = self.p.layers.get(self.chosen) else {
            return;
        };
        let ids = self.selected();
        let locked = ids.iter().filter(|&&i| self.p.layers[i].locked).count();
        let kind = if l.recipe.is_some() {
            "文字"
        } else if l.original.is_some() {
            "DST"
        } else if l.source.is_some() {
            "圖案"
        } else {
            "走線"
        };
        let label = if ids.len() > 1 {
            let shut = if locked > 0 {
                format!("　鎖定 {locked} 件")
            } else {
                String::new()
            };
            format!("選取 {} 件{shut}", ids.len())
        } else {
            format!(
                "{} {kind}　{}{}",
                if locked > 0 { "鎖定" } else { "選取" },
                l.name,
                if l.hidden { " · 隱藏" } else { "" }
            )
        };
        ui.add(Label::new(RichText::new(&label).color(accent(ui)).strong()).truncate())
            .on_hover_text(&label);
        if l.original.is_some() && l.recipe.is_none() {
            small(ui, "只有針點，可到「重建 DST」轉成圖形");
        }
    }

    pub(super) fn machine_summary(&mut self, ui: &mut Ui) {
        let [w, h] = self.p.hoop;
        let kind = if self.p.profile.oval {
            "橢圓框"
        } else {
            "矩形框"
        };
        let n = self.p.profile.zones.len();
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{kind}  {w} × {h} mm"));
            small(ui, format!("禁區 {n} 處"));
            if ui.button("機台設定").clicked() {
                self.work.machine = true;
            }
        });
        ui.add_space(6.);
    }

    pub(super) fn machine_dialog(&mut self, ctx: &eg::Context) {
        if !self.work.machine {
            return;
        }
        if !self.ctl.review {
            self.work.machine = false;
            return;
        }
        let modal = eg::Modal::new(Id::new("machine-dialog"))
            .frame(sheet(ctx).inner_margin(0))
            .show(ctx, |ui| {
                ui.set_width(360.);
                let close = heading_bar(ui, "機台設定", "完成");
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 150.).max(180.))
                    .show(ui, |ui| inset(ui, |ui| self.machine(ui)));
                close
            });
        if modal.inner || modal.should_close() {
            self.work.machine = false;
        }
    }

    pub(super) fn guard_file(&mut self, ctx: &eg::Context, command: usize) -> usize {
        if command != 0 && self.guard_draft() {
            return 0;
        }
        if matches!(command, 1 | 2 | 5..=8) && (self.unsaved() || self.work.draft) {
            self.work.pending_file = command;
        }
        let pending = self.work.pending_file;
        if pending == 0 {
            return command;
        }
        let mut answer = 0;
        let modal = eg::Modal::new(Id::new("file-guard"))
            .frame(sheet(ctx))
            .show(ctx, |ui| {
                ui.set_width(380.);
                ui.spacing_mut().item_spacing.y = 12.;
                ui.heading("保留目前的變更？");
                ui.label("請先另存作品，或選擇捨棄變更再繼續。");
                if self.work.draft {
                    caution(ui, "文字尚未套用，請先回到文字工具加入或套用。");
                }
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        answer = 1;
                    }
                    if ui.button("捨棄並繼續").clicked() {
                        answer = 2;
                    }
                    if !self.work.draft && ui.button("先另存").clicked() {
                        answer = 3;
                    }
                });
            });
        if answer != 0 || modal.should_close() {
            self.work.pending_file = 0;
        }
        if answer == 3 {
            self.save(false);
        }
        if answer == 2 || (answer == 3 && !self.unsaved()) {
            pending
        } else {
            0
        }
    }
}

#[test]
fn title_keeps_extension_and_filename() {
    assert_eq!(short_name("春日.stitch", 12), "春日.stitch");
    assert_eq!(
        short_name("春日設計圖案長檔名第二版.stitch", 10),
        "春日….stitch"
    );
}

pub(super) fn problem(r: &Row) -> bool {
    !r.done && (r.hold || r.issue.starts_with("異常") || r.issue.starts_with("未送出"))
}
pub(super) fn passed(r: &Row) -> bool {
    !r.done && !problem(r) && !r.issue.is_empty()
}
#[derive(Default, Debug, PartialEq)]
pub(super) struct Scope {
    pub selected: usize,
    pub hidden: usize,
    pub bad: usize,
    pub unknown: usize,
}
impl Scope {
    pub fn eligible(&self) -> usize {
        self.selected - self.bad - self.unknown
    }
    pub fn block(&self, strict: bool) -> Option<String> {
        if self.selected == 0 {
            Some("請先勾選未送出的工單".into())
        } else if self.unknown > 0 {
            Some(format!("還有 {} 筆待檢查", self.unknown))
        } else if self.bad > 0 && (strict || self.eligible() == 0) {
            Some(format!("暫停整批 · 先修正 {} 筆", self.bad))
        } else {
            None
        }
    }
    pub fn summary(&self) -> String {
        format!("已勾選 {} 筆　隱藏仍勾選 {} 筆", self.selected, self.hidden)
    }
}
impl Studio {
    pub(super) fn row_visible(&self, r: &Row) -> bool {
        let q = &self.ctl.query;
        (r.name.contains(q) || r.id.contains(q) || r.code.contains(q))
            && match self.ctl.filter {
                1 => passed(r),
                2 => problem(r),
                3 => r.done,
                _ => true,
            }
    }
    pub(super) fn scope(&self) -> Scope {
        let mut s = Scope::default();
        for r in self.p.rows.iter().filter(|r| r.selected && !r.done) {
            s.selected += 1;
            s.hidden += usize::from(!self.row_visible(r));
            if problem(r) {
                s.bad += 1;
            } else if !passed(r) {
                s.unknown += 1;
            }
        }
        s
    }
}

#[test]
fn filtered_work_order_does_not_silently_change_delivery() {
    let mut app = Studio::new();
    app.p.rows = (0..30)
        .map(|i| Row {
            code: format!("B{i:07}"),
            name: if i < 2 { String::new() } else { "山".into() },
            selected: true,
            ..Default::default()
        })
        .collect();
    assert_eq!(app.scope().unknown, 30);
    assert_eq!(app.p.batch(FONT, true, None).unwrap(), (28, 2));
    app.ctl.filter = 2;
    let s = app.scope();
    assert_eq!((s.selected, s.hidden, s.bad, s.eligible()), (30, 28, 2, 28));
    assert!(s.block(true).is_some());
    assert!(s.block(false).is_none());
    let mut sink = stitch_design::transfer::Simulator::default();
    assert_eq!(app.p.batch(FONT, true, Some(&mut sink)).unwrap(), (0, 2));
    assert!(sink.0.is_empty());
    assert_eq!(app.p.batch(FONT, false, Some(&mut sink)).unwrap(), (28, 2));
    assert_eq!(app.scope().selected, 2);
    app.ctl.query = "B0000001".into();
    assert_eq!(app.scope().hidden, 1);
    assert_eq!(app.p.batch(FONT, false, Some(&mut sink)).unwrap(), (0, 2));
    assert_eq!(sink.0.len(), 28);
}

impl Studio {
    pub(super) fn mark_restored(&mut self) {
        self.work.restored = true;
        self.status = Status::done(format!(
            "已載入復原副本 · {} 件物件 · {} 筆名單，請另存新檔",
            self.p.layers.len(),
            self.p.rows.len()
        ));
    }
    pub(super) fn recover_copy(&mut self) {
        let Some(dir) = recovery::directory().filter(|p| p.is_dir()) else {
            self.status = Status::hint("尚未找到復原資料夾");
            return;
        };
        if let Some(path) = FileDialog::new()
            .set_title("選擇復原快照，將以副本載入")
            .set_directory(dir)
            .add_filter("作品快照", &["stitch"])
            .pick_file()
        {
            let loaded = Project::load(&path);
            let success = loaded.is_ok();
            self.open_loaded(loaded);
            if success {
                self.mark_restored();
            }
        }
    }
}

#[test]
fn recovered_project_needs_separate_save() {
    let mut app = Studio::new();
    app.open_loaded(Ok(Project::default()));
    app.mark_restored();
    assert!(app.unsaved() && app.work.path.is_none());
    let dir = recovery::directory().unwrap();
    let path = dir.join("snapshot.stitch");
    assert!(recovery::is_snapshot(&path));
    app.save_to(&path, false);
    assert!(app.unsaved());
    app.open_loaded(Ok(Project::default()));
    assert!(!app.unsaved());
}

/// What a wheel or trackpad movement does to the canvas: zoom factor and shift.
/// Two fingers move the surface, a mouse wheel and a pinch zoom at the pointer.
pub(super) fn gesture(pinch: f32, scroll: Vec2, wheel: bool) -> (f32, Vec2) {
    if pinch != 1. {
        (pinch, Vec2::ZERO)
    } else if wheel {
        (magnification(1., scroll.y), vec2(scroll.x, 0.))
    } else {
        (1., scroll)
    }
}
// Some drivers send both a zoom factor and a scroll delta for one gesture.
pub(super) fn magnification(pinch: f32, scroll: f32) -> f32 {
    if pinch != 1. {
        pinch
    } else {
        (scroll * 0.003).exp()
    }
}
impl Studio {
    pub(super) fn guard_draft(&mut self) -> bool {
        if self.work.draft {
            self.work.ask_draft = true;
        }
        self.work.draft
    }
    pub(super) fn sync_editor(&mut self) {
        if self.work.draft {
            return;
        }
        let open = self.subject().and_then(|l| l.recipe.clone());
        if let Some((t, s)) = open {
            self.text = t;
            self.work.editor = Some(s);
        } else {
            self.work.editor = None;
        }
    }
    pub(super) fn draft_dialog(&mut self, ctx: &eg::Context) {
        if !self.work.ask_draft {
            return;
        }
        let mut choice = 0;
        let modal = eg::Modal::new(Id::new("letter-guard"))
            .frame(sheet(ctx))
            .show(ctx, |ui| {
                ui.set_width(390.);
                ui.spacing_mut().item_spacing.y = 12.;
                ui.heading("文字尚未套用");
                ui.label("請先處理這份草稿，再繼續剛才的操作。");
                ui.horizontal(|ui| {
                    if ui.button("繼續編輯").clicked() {
                        choice = 1;
                    }
                    if ui.button("捨棄草稿").clicked() {
                        choice = 2;
                    }
                    let editing = self.subject().is_some_and(|l| l.recipe.is_some());
                    if primary(
                        ui,
                        if editing {
                            "更新這段文字"
                        } else {
                            "加入文字物件"
                        },
                    ) {
                        choice = 3;
                    }
                });
            });
        if choice != 0 || modal.should_close() {
            self.work.ask_draft = false;
            self.nav.focus = false;
            self.nav.files = false;
            self.desk.design = 0;
            if choice == 2 {
                self.work.draft = false;
                self.ctl.overwrite = false;
                self.text.clear();
                self.sync_editor();
            } else if choice == 3 {
                self.apply_lettering();
            }
        }
    }
}
#[test]
fn editing_draft_preserves_selection_until_committed() {
    let mut app = Studio::new();
    app.add_text();
    app.p.style.height += 1.;
    let saved = app.p.clone();
    let history = app.history.len();
    app.switch_page(0, Some(0));
    assert!(app.p == saved);
    app.text = "春日".into();
    app.work.draft = true;
    app.switch_page(3, None);
    assert!(app.work.ask_draft && app.tab == 0);
    assert!(app.p == saved && app.history.len() == history);
    app.apply_lettering();
    assert!(!app.work.draft);
    assert_eq!(app.p.layers[0].recipe.as_ref().unwrap().0, "春日");
    assert_eq!(app.history.len(), history + 1);
}
#[test]
fn pinch_and_scroll_do_not_multiply() {
    assert_eq!(magnification(1.2, 30.), 1.2);
    assert!(magnification(1., 30.) > 1.);
    assert_eq!(magnification(1., 0.), 1.);
    assert_eq!(gesture(1.2, vec2(5., 30.), true), (1.2, Vec2::ZERO));
    assert_eq!(gesture(1., vec2(5., 30.), false), (1., vec2(5., 30.)));
    assert!(gesture(1., vec2(0., 30.), true).0 > 1.);
}

impl Studio {
    pub(super) fn inspect_color(&mut self, points: &[Point], slot: usize) {
        let mut color = 0;
        let at = points.iter().position(|p| {
            if p.op == Kind::Color {
                color += 1;
            }
            color == slot && p.op == Kind::Sew
        });
        if let Some(at) = at {
            self.locate(at, points.len());
            self.desk.slot = slot;
        } else {
            self.status = Status::hint("目前色段沒有對應落針");
        }
    }
    pub(super) fn check_dst(&mut self, file: &std::path::Path) {
        let check = (|| -> Result<String> {
            anyhow::ensure!(std::fs::metadata(file)?.len() <= 3_000_516, "檔案過大");
            stitch_design::transfer::verify_copy(&self.p, &self.code, &std::fs::read(file)?)
        })();
        self.status = match check {
            Ok(t) => Status::done(format!("檔案相符 · {t}")),
            Err(e) => Status::fail(e.to_string()),
        };
    }
    pub(super) fn delivery_ui(&mut self, ui: &mut Ui) {
        let Some(file) = self.work.delivery.clone() else {
            return;
        };
        let Some(folder) = file.parent() else {
            return;
        };
        let label = folder.display().to_string();
        ui.add(Label::new(&label).truncate()).on_hover_text(&label);
        ui.horizontal(|ui| {
            if ui.button("檢視資料夾").clicked() {
                let program = if cfg!(windows) {
                    "explorer.exe"
                } else {
                    "/usr/bin/open"
                };
                if !folder.is_dir()
                    || std::process::Command::new(program)
                        .arg(folder)
                        .spawn()
                        .is_err()
                {
                    self.status = Status::fail("無法開啟目的地，請檢查磁碟連線");
                }
            }
            if ui.button("核對副本").clicked() {
                self.check_dst(&file);
            }
        });
    }
}

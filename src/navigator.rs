use super::*;
use std::sync::LazyLock;

struct Entry {
    id: u16,
    group: &'static str,
    flow: &'static str,
    area: &'static str,
    title: &'static str,
    route: &'static str,
    kind: &'static str,
    state: &'static str,
    detail: &'static str,
}
static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let groups: Vec<[&str; 9]> =
        serde_json::from_str(include_str!("../docs/ui-next/groups.json")).unwrap();
    let mut entries = Vec::new();
    for row in include_str!("../docs/功能清單.md").lines() {
        let cells: Vec<_> = row.split('|').map(str::trim).collect();
        let Some(id) = cells.get(1).and_then(|s| s.parse::<u16>().ok()) else {
            continue;
        };
        let group = groups
            .iter()
            .find(|g| {
                g[3].split_whitespace().any(|s| {
                    let (a, b) = s.split_once('-').unwrap_or((s, s));
                    (a.parse::<u16>().unwrap()..=b.parse::<u16>().unwrap()).contains(&id)
                })
            })
            .unwrap();
        entries.push(Entry {
            id,
            group: group[0],
            flow: group[1],
            area: group[2],
            kind: group[4],
            title: cells[2],
            route: cells[3],
            detail: cells[4],
            state: cells[5],
        });
    }
    entries.sort_by_key(|e| (e.group, e.id));
    entries
});

#[derive(Default)]
pub(super) struct Navigator {
    pub open: bool,
    pub focus: bool,
    pub query: String,
    request: bool,
    pub guide: bool,
    pub files: bool,
    /// Show the hoop and all objects at the next frame.
    pub fit: bool,
    /// Shift and zoom at the last check that something is still in view.
    pub seen: (Vec2, f32),
    /// The last scroll came from a mouse wheel, not from a trackpad.
    pub wheel: bool,
    /// A command from the menu bar of a Mac, valid for one frame.
    pub asked: usize,
    /// The cloth on the canvas is a light one.
    pub light: bool,
    /// Put the cursor into the text box at the next frame.
    pub typing: bool,
    pub theme: Option<usize>,
    pub hand: Option<sizing::Handle>,
    pub sizing: sizing::Sizing,
    pub records: bool,
    pub connections: bool,
}
/// Names the interface used before 0.19, so that an old habit still finds the feature.
const RENAMED: [(&str, &str); 8] = [
    ("切線", "剪線"),
    ("緞面", "包針"),
    ("預檢", "檢查"),
    ("檢查單件", "輸出"),
    ("花樣底片", "物件清單"),
    ("機器設定", "機台設定"),
    ("機台代碼", "機台檔名"),
    ("固定位置", "固定點"),
];
/// Features that match every word, the ones named after it first.
fn search_entries(query: &str) -> Vec<&'static Entry> {
    let mut query = query.trim().to_lowercase();
    for (old, new) in RENAMED {
        query = query.replace(old, new);
    }
    let terms: Vec<_> = query.split_whitespace().collect();
    let mut hits = Vec::new();
    for e in ENTRIES.iter() {
        let title = e.title.to_lowercase();
        let route = e.route.to_lowercase();
        let rest = format!("{} {} {} {}", e.flow, e.area, e.state, e.detail).to_lowercase();
        let id = format!("{:03}", e.id);
        let rank = terms.iter().try_fold(0, |sum, t| {
            Some(
                sum + if id == *t || title == *t {
                    0
                } else if title.starts_with(t) {
                    1
                } else if title.contains(t) {
                    2
                } else if route.contains(t) {
                    3
                } else if rest.contains(t) || id.contains(t) {
                    4
                } else {
                    return None;
                },
            )
        });
        if let Some(rank) = rank {
            hits.push((rank, e));
        }
    }
    hits.sort_by_key(|h| h.0);
    hits.into_iter().map(|h| h.1).collect()
}
impl Studio {
    pub(super) fn quick_tools(&mut self, ui: &mut Ui, key: bool) {
        let nav = &mut self.nav;
        let find = Button::image_and_text(svg(ui, "find", 18., ink(ui)), "找功能")
            .shortcut_text(keys("K").replace(" + ", " "))
            .fill(look(ui).field)
            .min_size(vec2(148., 36.));
        if ui
            .add(find)
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("搜尋功能、狀態、位置 · Ctrl / ⌘ K")
            .clicked()
            || key
        {
            if self.work.draft {
                self.work.ask_draft = true;
                return;
            }
            nav.open = true;
            nav.request = true;
            nav.query.clear();
        }
        if workspace::LayoutPlan::new(ui.ctx().content_rect().width()).can_pin
            && self.tab == 0
            && !self.ctl.review
            && symbol(
                ui,
                "list",
                if self.work.pinned {
                    "收合物件清單"
                } else {
                    "釘選物件清單"
                },
            )
            .clicked()
        {
            self.work.pinned = !self.work.pinned;
            nav.files = false;
            nav.focus = false;
        }
        if !self.ctl.review
            && self.tab == 0
            && symbol(
                ui,
                if nav.focus { "panel" } else { "focus" },
                if nav.focus {
                    "展開工具 · F6"
                } else {
                    "專注畫布 · F6"
                },
            )
            .clicked()
        {
            nav.focus = !nav.focus;
        }
    }
    pub(super) fn finder(&mut self, ctx: &eg::Context) {
        if !self.nav.open {
            return;
        }
        let mut open = true;
        let mut picked = None;
        window(ctx, "找功能")
            .default_size(vec2(560., (ctx.content_rect().height() - 90.).min(660.)))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                open = !heading_bar(ui, "找功能", "關閉 · Esc");
                inset(ui, |ui| {
                    let tip = "輸入名稱、編號、操作位置或狀態";
                    let response = search(ui, &mut self.nav.query, tip);
                    if std::mem::take(&mut self.nav.request) {
                        response.request_focus()
                    }
                    let q = self.nav.query.trim();
                    let hits = search_entries(q);
                    small(
                        ui,
                        format!("{} 項 · 點選前往相關工作區，停留可看使用條件", hits.len()),
                    );
                    let mut scroll = ScrollArea::vertical();
                    if response.changed() {
                        scroll = scroll.vertical_scroll_offset(0.)
                    }
                    scroll.show(ui, |ui| {
                        card(ui, |ui| {
                            let mut draw = |ui: &mut Ui, e: &'static Entry| {
                                let name = format!("{:03}   {}", e.id, e.title);
                                // Nearly every feature is ready, so only the exceptions say so.
                                let state = if e.state == "可用" { "" } else { e.state };
                                if hit(ui, &name, state, e.route)
                                    .on_hover_text(e.detail)
                                    .clicked()
                                {
                                    picked = Some(e)
                                }
                            };
                            if !q.is_empty() {
                                if hits.is_empty() {
                                    note(ui, "沒有符合的功能，請換關鍵字或清空搜尋。");
                                }
                                for e in hits {
                                    draw(ui, e)
                                }
                                return;
                            }
                            for section in hits.chunk_by(|a, b| a.group == b.group) {
                                let first = section[0];
                                let name = format!("{}　/　{}", first.flow, first.area);
                                let count = section.len().to_string();
                                fold(ui, first.id, &name, &count, false, |ui| {
                                    for e in section {
                                        draw(ui, e)
                                    }
                                });
                            }
                        });
                    });
                });
            });
        self.nav.open = open && !ctx.input(|i| i.key_pressed(Key::Escape));
        if let Some(e) = picked {
            self.nav.open = false;
            if self.tab == 4
                && (self.desk.patch.is_some() || self.desk.edit_line.is_some())
                && !matches!(e.kind, "line" | "info")
            {
                self.status =
                    Status::hint(format!("先完成或取消目前的走線替換，再前往「{}」", e.title));
                return;
            }
            if e.kind != "info" {
                self.nav.focus = false;
                self.nav.guide = false;
                self.nav.files = matches!(e.id,10..=14 | 27 | 32..=33 | 38 | 109 | 114 | 120);
                self.nav.records = matches!(e.id, 67 | 68);
                self.nav.connections = matches!(e.id, 61..=66);
                self.nav.hand = None;
                self.ctl.review = e.kind == "review";
                self.tab = match e.kind {
                    _ if e.id == 9 => 2,
                    "thread" => 3,
                    "line" => 4,
                    "edit" => 2,
                    "batch" => 1,
                    // Fonts can be compared for one text or for the whole name list.
                    _ if e.id == 119 && self.tab == 1 && !self.p.rows.is_empty() => 1,
                    "review" if self.tab == 1 && matches!(e.id, 91..=97 | 106 | 107) => 1,
                    _ => 0,
                };
                self.desk.design = match e.kind {
                    "text" => 0,
                    "stitch" => 2,
                    "rebuild" if e.id == 37 => 3,
                    _ => 1,
                };
                self.confirmed = false;
                self.ctl.preview = None;
                self.desk.isolate = false;
                self.desk.print = false;
                self.play = false;
            }
            self.status = format!(
                "{} · {} · {}",
                e.title,
                e.state,
                if e.kind == "info" { e.detail } else { e.route }
            )
            .into();
            self.launch(e.id);
        }
    }
    /// Features with their own window open directly from the finder.
    fn launch(&mut self, id: u16) {
        match id {
            117 => self.library.show(None),
            118 => self.work.proof.gallery = true,
            119 => {
                if self.tab == 0 {
                    self.sync_editor();
                }
                self.start_font_book();
            }
            121..=124 => {
                self.work.render.open = true;
                self.work.render.mode = match id {
                    121 => 1,
                    123 => 3,
                    _ => 2,
                };
            }
            125 => self.quote.open = true,
            126 => self.nest.open = true,
            127 => self.library.about = true,
            _ => {}
        }
    }
}
#[test]
fn covers_every_feature() {
    assert_eq!(ENTRIES.len(), 128);
    let mut ids = ENTRIES.iter().map(|e| e.id).collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, (1..=128).collect::<Vec<_>>());
    for e in ENTRIES.iter() {
        assert!(!e.title.is_empty() && !e.route.is_empty() && !e.state.is_empty());
    }
}
#[test]
fn search_puts_the_named_feature_first_and_knows_old_names() {
    let first = |q: &str| search_entries(q).first().map(|e| e.id);
    assert_eq!(first("針位"), Some(43));
    assert_eq!(first("113"), Some(113));
    for (old, new) in RENAMED {
        let ids = |q| search_entries(q).iter().map(|e| e.id).collect::<Vec<_>>();
        assert!(!ids(old).is_empty(), "{old}");
        assert_eq!(ids(old), ids(new));
    }
    assert!(search_entries("沒有這個功能").is_empty());
    assert_eq!(search_entries("").len(), 128);
}

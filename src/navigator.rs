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
    pub theme: Option<usize>,
    pub hand: Option<sizing::Handle>,
    pub sizing: sizing::Sizing,
    pub records: bool,
    pub connections: bool,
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
                "layers",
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
                if nav.focus { "panel" } else { "fit" },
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
                    let q = self.nav.query.trim().to_lowercase();
                    let terms: Vec<_> = q.split_whitespace().collect();
                    let hits: Vec<_> = ENTRIES
                        .iter()
                        .filter(|e| {
                            let text = format!(
                                "{:03} {} {} {} {} {} {}",
                                e.id, e.flow, e.area, e.title, e.route, e.state, e.detail
                            )
                            .to_lowercase();
                            terms.iter().all(|t| text.contains(t))
                        })
                        .collect();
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
                                if hit(ui, &name, e.state, e.route)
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

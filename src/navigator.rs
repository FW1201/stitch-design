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
            nav.open = true;
            nav.request = true;
            nav.query.clear();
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
        eg::Window::new("找功能")
            .open(&mut open)
            .collapsible(false)
            .default_width(560.)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let response = ui.add(
                    TextEdit::singleline(&mut self.nav.query)
                        .hint_text("輸入名稱、編號、操作位置或狀態")
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut self.nav.request) {
                    response.request_focus()
                }
                let q = self.nav.query.trim().to_lowercase();
                let hits: Vec<_> = ENTRIES
                    .iter()
                    .filter(|e| {
                        format!(
                            "{:03} {} {} {} {} {} {}",
                            e.id, e.flow, e.area, e.title, e.route, e.state, e.detail
                        )
                        .to_lowercase()
                        .contains(&q)
                    })
                    .collect();
                ui.label(format!(
                    "{} 項 · 點選前往相關工作區，停留可看使用條件",
                    hits.len()
                ));
                let mut scroll = ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() * 0.55).min(450.));
                if response.changed() {
                    scroll = scroll.vertical_scroll_offset(0.)
                }
                scroll.show(ui, |ui| {
                    let mut draw = |ui: &mut Ui, e: &'static Entry| {
                        ui.push_id(e.id, |ui| {
                            if ui
                                .selectable_label(
                                    false,
                                    format!("{:03}   {}    ·    {}", e.id, e.title, e.state),
                                )
                                .on_hover_text(e.detail)
                                .clicked()
                            {
                                picked = Some(e)
                            }
                            ui.small(e.route);
                            ui.separator();
                        });
                    };
                    if q.is_empty() {
                        for section in hits.chunk_by(|a, b| a.group == b.group) {
                            let first = section[0];
                            ui.collapsing(
                                format!("{}　/　{}　({})", first.flow, first.area, section.len()),
                                |ui| {
                                    for e in section {
                                        draw(ui, e)
                                    }
                                },
                            );
                        }
                    } else {
                        if hits.is_empty() {
                            ui.label("沒有符合的功能，請換關鍵字或清空搜尋。");
                        }
                        for e in hits {
                            draw(ui, e)
                        }
                    }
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
                self.nav.files = matches!(e.id,10..=14|27|32..=33|38|109|114);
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
        }
    }
}
#[test]
fn covers_every_feature() {
    assert_eq!(ENTRIES.len(), 116);
    let mut ids = ENTRIES.iter().map(|e| e.id).collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, (1..=116).collect::<Vec<_>>());
    for e in ENTRIES.iter() {
        assert!(!e.title.is_empty() && !e.route.is_empty() && !e.state.is_empty());
    }
}

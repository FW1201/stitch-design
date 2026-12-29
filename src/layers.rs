//! Object list operations share one ordering path with buttons and keyboard menus.
use super::*;

#[derive(Default)]
pub(super) struct Layers {
    rename: Option<(usize, String)>,
    folded: std::collections::BTreeSet<u32>,
}

struct Drag(usize);

pub(super) fn thumbnail(p: &Painter, rect: Rect, pts: &[Point], color: Color32) {
    if pts.is_empty() {
        return;
    }
    let mut bounds = Rect::NOTHING;
    for a in pts {
        if a.op == Kind::Sew {
            bounds.extend_with(pos2(a.x as f32, -(a.y as f32)));
        }
    }
    if !bounds.is_finite() {
        return;
    }
    let scale =
        (rect.width() / bounds.width().max(1.)).min(rect.height() / bounds.height().max(1.));
    let map =
        |v: &Point| rect.center() + (pos2(v.x as f32, -(v.y as f32)) - bounds.center()) * scale;
    let painter = p.with_clip_rect(rect.intersect(p.clip_rect()));
    for pair in pts.windows(2).step_by((pts.len() / 1000).max(1)) {
        if pair[1].op == Kind::Sew {
            painter.line_segment([map(&pair[0]), map(&pair[1])], Stroke::new(1_f32, color));
        }
    }
}

fn cell(
    ui: &mut Ui,
    i: usize,
    l: &Layer,
    col: Color32,
    selected: bool,
    collapsed: usize,
) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::click_and_drag());
    let theme = look(ui);
    res.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            &l.name,
        )
    });
    if ui.is_rect_visible(r) {
        let face = r.shrink2(vec2(0., 1.));
        let back = if selected {
            theme.soft
        } else if res.hovered() {
            theme.field
        } else {
            theme.card
        };
        ui.painter().rect_filled(face, 7, back);
        if selected || res.has_focus() {
            ui.painter()
                .rect_stroke(face, 7, Stroke::new(1.4_f32, theme.key), StrokeKind::Inside);
        }
        let chip = Rect::from_center_size(r.left_center() + vec2(25., 0.), vec2(36., 36.));
        ui.painter().rect_filled(
            chip,
            5,
            if col.r() as u32 + 2 * col.g() as u32 + col.b() as u32 > 540 {
                BG
            } else {
                Color32::from_rgb(241, 246, 254)
            },
        );
        thumbnail(ui.painter(), chip.shrink(3.), &l.points, col);
        let name = format!("{:02}  {}", i + 1, l.name);
        let kind = if l.recipe.is_some() {
            "文字"
        } else if l.original.is_some() {
            "DST"
        } else if l.source.is_some() {
            "圖案"
        } else {
            "走線"
        };
        let n = l.points.iter().filter(|a| a.op == Kind::Sew).count();
        let sub = if collapsed > 1 {
            format!("群組 · 共 {collapsed} 件")
        } else if l.hidden {
            "隱藏 · 仍會輸出".into()
        } else {
            format!(
                "{}{}{} · {} 針",
                if l.locked { "鎖定 " } else { "" },
                if l.group > 0 { "組 " } else { "" },
                kind,
                n
            )
        };
        for (label, y, size, c) in [
            (&name, -10., 14., theme.ink),
            (
                &sub,
                10.,
                12.5,
                if l.hidden { theme.warn } else { theme.sub },
            ),
        ] {
            let g = look::words(ui, label, size, c, (r.width() - 56.).max(8.), false);
            look::put(ui, r.left_center() + vec2(50., y), g, c);
        }
    }
    res.on_hover_cursor(CursorIcon::Grab)
        .on_hover_text(format!("{} · 拖曳排序，右鍵管理物件", l.name))
}
impl Studio {
    fn choose_row(&mut self, i: usize, extend: bool) {
        if extend {
            if self.desk.multi.is_empty() {
                self.desk.multi.push(self.chosen);
            }
            if !self.desk.multi.contains(&i) {
                self.desk.multi.push(i);
            }
        } else {
            self.desk.multi.clear();
        }
        self.bench.nodes = false;
        self.bench.drag = None;
        self.chosen = i;
        self.bench.range_key = None;
        self.bench.run = 1;
        self.point = 0;
        self.ctl.overwrite = false;
        self.desk.slot = self.slot_of(i);
        if self.tab == 0 {
            self.sync_editor();
            self.desk.design = if self.p.layers[i].recipe.is_some() && self.selected().len() == 1 {
                0
            } else {
                1
            };
        }
    }

    /// The gap one place earlier or later. A neighboring group counts as one place.
    fn step(&self, i: usize, later: bool) -> usize {
        let l = &self.p.layers;
        let same = |a: usize, b: usize| l[a].group != 0 && l[a].group == l[b].group;
        if later {
            let mut gap = (i + 2).min(l.len());
            while gap < l.len() && same(gap - 1, gap) {
                gap += 1;
            }
            gap
        } else {
            let mut gap = i.saturating_sub(1);
            while gap > 0 && same(gap - 1, gap) {
                gap -= 1;
            }
            gap
        }
    }

    /// 'before' is a gap in the original ordering, including the last gap.
    fn reorder(&mut self, from: usize, before: usize) {
        let n = self.p.layers.len();
        if from >= n || before > n || self.guard_draft() {
            return;
        }
        let mut moving = self.selected();
        if !moving.contains(&from) {
            let group = self.p.layers[from].group;
            moving = (0..n)
                .filter(|&i| i == from || (group != 0 && self.p.layers[i].group == group))
                .collect();
        }
        let mut order: Vec<_> = (0..n)
            .filter(|i| moving.binary_search(i).is_err())
            .collect();
        let at = order.partition_point(|&i| i < before);
        if at > 0 && at < order.len() {
            let g = self.p.layers[order[at - 1]].group;
            if g != 0 && self.p.layers[order[at]].group == g {
                self.status = Status::hint("請移至群組前後，或先解除群組");
                return;
            }
        }
        order.splice(at..at, moving.iter().copied());
        if order.iter().copied().eq(0..n) {
            return;
        }
        if order
            .iter()
            .enumerate()
            .any(|(a, &b)| a != b && self.p.layers[b].locked)
            || moving.iter().any(|&i| self.p.layers[i].locked)
        {
            self.status = Status::hint("無法改變鎖定物件的順序");
            return;
        }
        let mut next = self.p.clone();
        if let Err(e) = next.move_order(&order) {
            self.status = Status::fail(e.to_string());
            return;
        }
        self.checkpoint();
        self.p = next;
        self.invalidate();
        self.work.layers.rename = None;
        self.choose_row(order.iter().position(|i| *i == from).unwrap(), false);
        if moving.len() > 1 {
            self.desk.multi = (at..at + moving.len()).collect();
            self.desk.design = 1;
        }
        self.status = match self.flow(false).as_ref() {
            Ok(v) => {
                let info = sheet::inspect(v, self.p.trim, &self.p.profile);
                Status::done(format!(
                    "已調整針序 · 換色 {} 次 · 移框 {:.1} mm · 請重新核對",
                    stats(v).changes,
                    info.sections.iter().map(|s| s.travel).sum::<f64>()
                ))
            }
            Err(e) => Status::hint(format!("已調整順序 · 請核對 {e}")),
        };
    }

    pub(super) fn film(&mut self, ui: &mut Ui) {
        if self.p.layers.is_empty() {
            note(ui, "新增文字或匯入圖案後，按這裡的物件編輯。");
            return;
        }
        let selected = self.selected();
        let mut pick = None;
        let mut dropped = None;
        let mut toggle = None;
        let mut counts = std::collections::BTreeMap::new();
        for l in &self.p.layers {
            if l.group != 0 {
                *counts.entry(l.group).or_insert(0usize) += 1;
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut slot = 0;
        for (i, l) in self.p.layers.iter().enumerate() {
            if l.points.is_empty() {
                continue;
            }
            if i != 0 && l.color {
                slot += 1;
            }
            let col = self.thread_color(slot);
            slot += l.parts().saturating_sub(1);
            let folded = l.group != 0 && self.work.layers.folded.contains(&l.group);
            if folded && !seen.insert(l.group) {
                continue;
            }
            let res = cell(
                ui,
                i,
                l,
                col,
                selected.contains(&i),
                if folded { counts[&l.group] } else { 0 },
            );
            if res.clicked() {
                pick = Some(i);
            }
            if res.double_clicked() {
                self.work.layers.rename = Some((i, l.name.clone()));
            }
            res.dnd_set_drag_payload(Drag(i));
            if res.dnd_hover_payload::<Drag>().is_some() {
                let after = ui.input(|s| {
                    s.pointer
                        .hover_pos()
                        .is_some_and(|p| p.y > res.rect.center().y)
                });
                let end = if folded {
                    self.p
                        .layers
                        .iter()
                        .rposition(|v| v.group == l.group)
                        .unwrap_or(i)
                } else {
                    i
                };
                ui.painter().hline(
                    res.rect.x_range(),
                    if after {
                        res.rect.bottom()
                    } else {
                        res.rect.top()
                    },
                    Stroke::new(2_f32, accent(ui)),
                );
                if let Some(source) = res.dnd_release_payload::<Drag>() {
                    dropped = Some((source.0, if after { end + 1 } else { i }));
                }
            }
            res.context_menu(|ui| {
                if ui.button("重新命名").clicked() {
                    self.work.layers.rename = Some((i, l.name.clone()));
                    ui.close();
                }
                if ui
                    .button(if l.locked {
                        "解除鎖定"
                    } else {
                        "鎖定物件"
                    })
                    .clicked()
                {
                    toggle = Some((i, true));
                    ui.close();
                }
                if ui
                    .button(if l.hidden {
                        "顯示於畫布"
                    } else {
                        "僅在畫布隱藏 · 仍輸出"
                    })
                    .clicked()
                {
                    toggle = Some((i, false));
                    ui.close();
                }
                if l.group != 0
                    && ui
                        .button(if folded {
                            "展開群組"
                        } else {
                            "收合群組"
                        })
                        .clicked()
                {
                    if folded {
                        self.work.layers.folded.remove(&l.group);
                    } else {
                        self.work.layers.folded.insert(l.group);
                    }
                    ui.close();
                }
                ui.separator();
                for (text, to) in [("移到最前", 0), ("移到最後", self.p.layers.len())] {
                    if ui.button(text).clicked() {
                        dropped = Some((i, to));
                        ui.close();
                    }
                }
            });
        }
        if let Some(i) = pick {
            self.choose_row(i, ui.input(|s| s.modifiers.shift));
        }
        if let Some((i, lock)) = toggle {
            self.checkpoint();
            let l = &mut self.p.layers[i];
            if lock {
                l.locked = !l.locked;
            } else {
                l.hidden = !l.hidden;
            }
        }
        if let Some((i, mut name)) = self.work.layers.rename.take()
            && i < self.p.layers.len()
        {
            small(ui, format!("重新命名第 {} 件", i + 1));
            limited(ui, &mut name, "物件名稱", ui.available_width(), 48);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!name.trim().is_empty(), Button::new("確定"))
                    .clicked()
                {
                    self.checkpoint();
                    self.p.layers[i].name = name.trim().to_owned();
                } else if !ui.button("取消").clicked() {
                    self.work.layers.rename = Some((i, name));
                }
            });
        }
        acts(ui, |ui| {
            if ui
                .button("複製")
                .on_hover_text("複製選取物件並偏移 1 mm")
                .clicked()
                && self.copy_set(false)
            {
                self.paste_set();
            }
            let ids = self.selected();
            if ui.button("往前").clicked()
                && let Some(&first) = ids.first()
            {
                dropped = Some((first, self.step(first, false)));
            }
            if ui.button("往後").clicked()
                && let Some(&last) = ids.last()
            {
                dropped = Some((last, self.step(last, true)));
            }
        });
        if let Some((from, to)) = dropped {
            self.reorder(from, to);
        }
    }
}

#[test]
fn move_group_and_undo_preserve_links_colors_and_locks() {
    let mut a = Studio::new();
    for t in ["山", "海", "星", "月"] {
        a.text = t.into();
        a.add_text();
    }
    a.p.sync_colors();
    a.p.layers[0].group = 1;
    a.p.layers[1].group = 1;
    a.p.layers[2].locked = true;
    a.chosen = 0;
    let orig = a.p.clone();
    let n = a.history.len();
    a.reorder(0, 4);
    assert!(orig == a.p && n == a.history.len());
    a.p.layers[2].locked = false;
    let before = a.p.clone();
    a.reorder(0, 4);
    assert_eq!(a.selected(), vec![2, 3]);
    assert_eq!(a.p.layers[2].name, before.layers[0].name);
    assert_eq!(a.history.len(), n + 1);
    assert!(a.history.last().unwrap() == &before);
}

#[test]
fn single_steps_pass_a_whole_group() {
    let mut a = Studio::new();
    for t in ["山", "海", "星", "月"] {
        a.text = t.into();
        a.add_text();
    }
    a.p.sync_colors();
    a.p.layers[1].group = 1;
    a.p.layers[2].group = 1;
    let names = |a: &Studio| {
        a.p.layers
            .iter()
            .map(|l| l.name.clone())
            .collect::<Vec<_>>()
    };
    let start = names(&a);
    a.chosen = 3;
    a.reorder(3, a.step(3, false));
    assert_eq!(names(&a), [0, 3, 1, 2].map(|i| start[i].clone()));
    assert_eq!(a.chosen, 1);
    a.reorder(1, a.step(1, true));
    assert_eq!(names(&a), start);
    // Ordinary neighbors still move by one, and both ends stay put.
    a.p.layers[1].group = 0;
    a.p.layers[2].group = 0;
    a.chosen = 0;
    a.reorder(0, a.step(0, false));
    assert_eq!(names(&a), start);
    a.reorder(0, a.step(0, true));
    assert_eq!(names(&a), [1, 0, 2, 3].map(|i| start[i].clone()));
}

//! The proof sheet is a read-only view of the selected roster, not an imposition
//! on a shared hoop. Rendering and editing never submit a work order.
use super::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock, Weak, mpsc},
};

#[derive(Default)]
pub(super) struct Proof {
    pub gallery: bool,
    pub(super) active: Option<usize>,
    pub(super) reveal: bool,
    pub(super) queue: Option<Queue>,
    adjustment: Option<Adjustment>,
}

struct Tile {
    row: Row,
    image: OnceLock<Result<(TextureHandle, String), String>>,
}

pub(super) struct Queue {
    base: Arc<Project>,
    custom: Option<Arc<Vec<u8>>>,
    font_ready: bool,
    tx: mpsc::SyncSender<Task>,
    visible: BTreeMap<usize, Arc<Tile>>,
}

struct Task {
    base: Weak<Project>,
    font: Option<Arc<Vec<u8>>>,
    tile: Weak<Tile>,
}

impl Queue {
    fn current(&self, p: &Project, ready: bool) -> bool {
        let b = &self.base;
        self.font_ready == ready
            && b.style == p.style
            && b.profile == p.profile
            && b.hoop == p.hoop
            && b.trim == p.trim
            && b.print_id == p.print_id
            && b.batch_spool == p.batch_spool
            && b.custom == p.custom
            && b.external_font == p.external_font
            && b.threads == p.threads
            && b.layers == p.layers
    }

    // No roster in the shared snapshot. Weak requests let the worker skip cards
    // scrolled out of view. A bounded queue prevents memory growth on large lists.
    fn start(p: &Project, font: Option<&[u8]>, ctx: &eg::Context) -> Result<Self> {
        let base = Self::snapshot(p);
        let (tx, rx) = mpsc::sync_channel::<Task>(64);
        let ctx = ctx.clone();
        let font_ready = font.is_some();
        let custom = font.filter(|_| p.custom).map(|b| Arc::new(b.to_vec()));
        std::thread::Builder::new()
            .name("proof".into())
            .spawn(move || {
                for request in rx {
                    let (Some(tile), Some(b)) = (request.tile.upgrade(), request.base.upgrade())
                    else {
                        continue;
                    };
                    let result = if font_ready {
                        thumbnail(
                            &b,
                            &tile.row,
                            request.font.as_ref().map_or(TC, |f| f.as_slice()),
                        )
                        .map(|(image, description)| {
                            (
                                ctx.load_texture("proof", image, TextureOptions::LINEAR),
                                description,
                            )
                        })
                        .map_err(|err| err.to_string())
                    } else {
                        Err("請重新指定原始字型".to_owned())
                    };
                    let _ = tile.image.set(result);
                    ctx.request_repaint();
                }
            })?;
        Ok(Self {
            base,
            custom,
            font_ready,
            tx,
            visible: Default::default(),
        })
    }

    fn snapshot(p: &Project) -> Arc<Project> {
        Arc::new(Project {
            style: p.style.clone(),
            profile: p.profile.clone(),
            hoop: p.hoop,
            trim: p.trim,
            print_id: p.print_id,
            batch_spool: p.batch_spool.clone(),
            custom: p.custom,
            external_font: p.external_font,
            threads: p.threads.clone(),
            layers: p.layers.clone(),
            ..Default::default()
        })
    }

    // Keep a single worker when the operator rapidly changes a shared setting.
    // In-flight results belong to the old Tile and can never replace a new one.
    fn refresh(&mut self, p: &Project, font: Option<&[u8]>) {
        if !self.current(p, font.is_some()) {
            self.visible.clear();
            if self.base.custom != p.custom || self.base.external_font != p.external_font {
                self.custom = font.filter(|_| p.custom).map(|f| Arc::new(f.to_vec()));
            }
            self.base = Self::snapshot(p);
        }
    }

    fn fetch(&mut self, i: usize, row: &Row) -> Option<&Tile> {
        if !self.visible.get(&i).is_some_and(|t| same_art(&t.row, row)) {
            let tile = Arc::new(Tile {
                row: row.clone(),
                image: OnceLock::new(),
            });
            self.tx
                .try_send(Task {
                    tile: Arc::downgrade(&tile),
                    base: Arc::downgrade(&self.base),
                    font: self.custom.clone(),
                })
                .ok()?;
            self.visible.insert(i, tile);
        }
        self.visible.get(&i).map(AsRef::as_ref)
    }
}

fn same_art(a: &Row, b: &Row) -> bool {
    a.code == b.code
        && a.id == b.id
        && a.name == b.name
        && a.layout == b.layout
        && a.hold == b.hold
        && a.name_rgb == b.name_rgb
}

fn thumbnail(p: &Project, r: &Row, font: &[u8]) -> Result<(ColorImage, String)> {
    let design = p.individual_design(r, font)?;
    let data = read(&design.output(&r.code)?)?;
    let s = stats(&data.points);
    let (w, h) = s.size();
    let mut description = format!("{w:.1} × {h:.1} mm · {} 針", s.stitches);
    if let Some(note) = design.layers.last().and_then(|l| {
        l.note
            .split(" · ")
            .find(|n| n.starts_with("縮至") || n.starts_with("字距"))
    }) {
        description.push_str(&format!(" · {note}"));
    }
    // Same physical scale and origin for every tile, including tiny motifs.
    let [width, height] = [504, 168];
    let k = (width as f32 / p.hoop[0]).min(height as f32 / p.hoop[1]) * 0.094;
    let mut image = ColorImage::filled([width, height], Color32::from_rgb(16, 37, 69));
    let [cx, cy] = p.profile.frame_center;
    let at = |x, y| {
        vec2(
            width as f32 / 2. + (x - cx) as f32 * k,
            height as f32 / 2. - (y - cy) as f32 * k,
        )
    };
    let mut prev = at(0, 0);
    let mut index = 0;
    for q in &data.points {
        let end = at(q.x, q.y);
        if q.op == Kind::Color {
            index += 1;
        }
        if q.op == Kind::Sew {
            let rgb = design.threads.get(index).map_or([255; 3], |t| t.0);
            let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            let steps = (end - prev).abs().max_elem().ceil().clamp(1., 512.) as usize;
            for step in 0..=steps {
                let pt = prev + (end - prev) * (step as f32 / steps as f32);
                let (x, y) = (pt.x.round() as i32, pt.y.round() as i32);
                if x >= 0 && y >= 0 && x + 1 < width as i32 && y + 1 < height as i32 {
                    let offset = y as usize * width + x as usize;
                    image.pixels[offset] = color;
                    image.pixels[offset + 1] = color;
                    image.pixels[offset + width] = color;
                }
            }
        }
        prev = end;
    }
    Ok((image, description))
}

fn number(i: usize, r: &Row) -> usize {
    if r.line == 0 { i + 2 } else { r.line }
}

fn next_issue(rows: &[Row], visible: &[usize], active: Option<usize>) -> Option<usize> {
    let start = active
        .and_then(|i| visible.iter().position(|&j| i == j))
        .map_or(0, |k| k + 1);
    visible[start..]
        .iter()
        .chain(&visible[..start])
        .find(|&&i| workspace::problem(&rows[i]))
        .copied()
}

const CARD_H: f32 = 184.;
fn tile_ui(
    ui: &mut Ui,
    queue: &mut Queue,
    i: usize,
    r: &mut Row,
    active: bool,
    width: f32,
) -> bool {
    let l = look(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, CARD_H), Sense::hover());
    let edge = if active {
        Stroke::new(2_f32, l.key)
    } else {
        Stroke::new(1_f32, l.line)
    };
    ui.painter().rect(
        rect,
        10,
        if active { l.soft } else { l.card },
        edge,
        StrokeKind::Inside,
    );
    let mut body = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(12., 9.)))
            .layout(Layout::top_down(Align::Min)),
    );
    let ui = &mut body;
    ui.spacing_mut().item_spacing = vec2(6., 4.);
    ui.horizontal(|ui| {
        let label = format!("第 {} 列", number(i, r));
        if r.done {
            small(ui, label);
        } else {
            check(ui, &mut r.selected, &label);
        }
        ui.add_sized(
            vec2((ui.available_width() - 65.).max(12.), 24.),
            Label::new(RichText::new(&r.name).strong()).truncate(),
        )
        .on_hover_text(format!("{}　{}", r.name, r.id));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (status, fg) = if r.done {
                ("已完成", l.sub)
            } else if workspace::problem(r) {
                ("待修正", l.warn)
            } else if workspace::passed(r) {
                ("通過", l.key)
            } else {
                ("待檢查", l.sub)
            };
            ui.colored_label(fg, status).on_hover_text(&r.issue);
        });
    });
    let (face, res) = ui.allocate_exact_size(vec2(ui.available_width(), 84.), Sense::click());
    let paint = ui.painter_at(face);
    paint.rect_filled(face, 6, Color32::from_rgb(16, 37, 69));
    let tile = queue.fetch(i, r);
    if tile.is_none() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(80));
    }
    let info = match tile.and_then(|t| t.image.get()) {
        Some(Ok((texture, desc))) => {
            let w = face.width().min(face.height() * 3.);
            let dest = Rect::from_center_size(face.center(), vec2(w, w / 3.));
            paint.image(
                texture.id(),
                dest,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            desc.as_str()
        }
        Some(Err(reason)) => {
            paint.text(
                face.center(),
                Align2::CENTER_CENTER,
                "請核對欄位或排版",
                FontId::proportional(15.),
                l.soft,
            );
            reason.as_str()
        }
        None => {
            paint.text(
                face.center(),
                Align2::CENTER_CENTER,
                "正在試排…",
                FontId::proportional(14.),
                l.soft,
            );
            ""
        }
    };
    if res.hovered() || res.has_focus() {
        paint.rect_stroke(face, 6, Stroke::new(2_f32, l.key), StrokeKind::Inside);
    }
    let title = format!("{}　{}", r.code, r.id);
    ui.add(Label::new(RichText::new(&title).color(l.ink).size(14.).strong()).truncate())
        .on_hover_text(&title);
    ui.add(
        Label::new(
            RichText::new(info)
                .size(14.)
                .color(if workspace::problem(r) { l.warn } else { l.sub }),
        )
        .truncate(),
    )
    .on_hover_text(info);
    res.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            true,
            active,
            format!("試排第 {} 列", number(i, r)),
        )
    });
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("查看這一件，保留勾選範圍")
        .clicked()
}

#[derive(Default)]
struct Adjustment {
    height: bool,
    width: bool,
    color: bool,
    h: f32,
    w: f32,
    rgb: String,
}

impl Adjustment {
    fn apply(&self, p: &mut Project, indices: &[usize]) -> usize {
        let mut changed = 0;
        for &i in indices {
            let r = &mut p.rows[i];
            if r.done || !r.selected {
                continue;
            }
            let before = r.clone();
            if self.height || self.width {
                let layout = r.layout.get_or_insert_with(|| p.style.clone());
                if self.height {
                    layout.height = self.h;
                }
                if self.width {
                    layout.width = self.w;
                }
            }
            if self.color {
                r.name_rgb = self.rgb.trim().to_owned();
            }
            if *r != before {
                if !r.hold {
                    r.issue.clear();
                }
                changed += 1;
            }
        }
        changed
    }
}

impl Studio {
    pub(super) fn proof_toolbar(&mut self, ui: &mut Ui, indices: &[usize]) {
        let scope = self.scope();
        let state = &mut self.work.proof;
        let visible = indices
            .iter()
            .filter(|&&i| self.p.rows[i].selected && !self.p.rows[i].done)
            .count();
        ui.horizontal_wrapped(|ui| {
            if scope.hidden > 0 {
                caution(ui, scope.summary());
            } else {
                small(ui, format!("已勾選 {} 筆", scope.selected));
            }
            if visible > 0
                && ui
                    .button(format!("調整這 {visible} 筆…"))
                    .on_hover_text("字高、行長與線色。只改目前看得到、已勾選且未送出的")
                    .clicked()
            {
                state.adjustment = Some(Adjustment {
                    h: self.p.style.height,
                    w: self.p.style.width,
                    ..Default::default()
                });
            }
            if self.p.rows.iter().any(workspace::passed)
                && ui
                    .button("只勾選通過的")
                    .on_hover_text("從全部名單勾選檢查通過且未完成的，輸出時會再檢查一次")
                    .clicked()
            {
                for r in self.p.rows.iter_mut().filter(|r| !r.done) {
                    r.selected = workspace::passed(r);
                }
            }
            let target = next_issue(&self.p.rows, indices, state.active);
            if target.is_some() && ui.button("下一筆待修").clicked() {
                state.active = target;
                state.reveal = true;
                self.ctl.preview = None;
            }
        });
        if let Some(mut edit) = state.adjustment.take() {
            let mut apply = false;
            let mut cancel = false;
            let modal = eg::Modal::new(Id::new("batch-layout"))
                .frame(sheet(ui.ctx()))
                .show(ui.ctx(), |ui| {
                    ui.set_width(350.);
                    ui.spacing_mut().item_spacing.y = 12.;
                    ui.heading(format!("調整 {visible} 筆"));
                    ui.label(format!(
                        "只改目前看得到的 {visible} 筆，其他列與已送出的不變。"
                    ));
                    ui.horizontal(|ui| {
                        check(ui, &mut edit.height, "字高");
                        ui.add_enabled(
                            edit.height,
                            DragValue::new(&mut edit.h)
                                .range(3.0..=100.)
                                .speed(0.1)
                                .suffix(" mm"),
                        );
                    });
                    ui.horizontal(|ui| {
                        check(ui, &mut edit.width, "行長上限");
                        ui.add_enabled(
                            edit.width,
                            DragValue::new(&mut edit.w)
                                .range(3.0..=500.)
                                .speed(0.1)
                                .suffix(" mm"),
                        );
                    });
                    ui.horizontal(|ui| {
                        check(ui, &mut edit.color, "姓名線色");
                        ui.add_enabled_ui(edit.color, |ui| {
                            line(ui, &mut edit.rgb, "#106659，留空沿用", 185.)
                        });
                    });
                    let valid = !edit.color
                        || self
                            .p
                            .name_thread(&Row {
                                name_rgb: edit.rgb.clone(),
                                ..Default::default()
                            })
                            .is_ok();
                    if !valid {
                        caution(ui, "請輸入六碼 RGB，有圖案時請開啟「姓名前換色」。");
                    }
                    ui.horizontal(|ui| {
                        cancel = ui.button("取消").clicked();
                        apply = ui
                            .add_enabled(
                                valid && visible > 0 && (edit.height || edit.width || edit.color),
                                Button::new("套用調整"),
                            )
                            .clicked();
                    });
                });
            if apply {
                self.checkpoint();
                let n = edit.apply(&mut self.p, indices);
                self.status = Status::hint(format!("已調整 {n} 筆，請重新檢查"));
            } else if !cancel && !modal.should_close() {
                state.adjustment = Some(edit);
            }
        }
    }

    pub(super) fn proof_gallery(&mut self, ui: &mut Ui, indices: &[usize]) -> Option<usize> {
        if indices.is_empty() {
            self.work.proof.queue = None;
            note(ui, "尚無可校稿的工單，請匯入名單或更改篩選。");
            return None;
        }
        let font = if self.p.custom {
            self.font.as_deref()
        } else {
            Some(TC)
        };
        if !self
            .work
            .proof
            .queue
            .as_ref()
            .is_some_and(|q| q.font_ready == font.is_some())
        {
            match Queue::start(&self.p, font, ui.ctx()) {
                Ok(queue) => self.work.proof.queue = Some(queue),
                Err(_) => {
                    caution(ui, "無法啟動校稿預覽，請切回表格試排。");
                    return None;
                }
            }
        }
        let state = &mut self.work.proof;
        let queue = state.queue.as_mut()?;
        queue.refresh(&self.p, font);
        let mut clicked = None;
        let cols = (ui.available_width() / 273.).floor().clamp(1., 4.) as usize;
        let mut area = ScrollArea::vertical()
            .id_salt(("proof-grid", self.ctl.filter))
            .auto_shrink([false, true]);
        if std::mem::take(&mut state.reveal)
            && let Some(i) = indices.iter().position(|i| Some(*i) == state.active)
        {
            area = area
                .vertical_scroll_offset((i / cols) as f32 * (CARD_H + ui.spacing().item_spacing.y));
        }
        area.show_rows(ui, CARD_H, indices.len().div_ceil(cols), |ui, range| {
            let cards = &indices[range.start * cols..(range.end * cols).min(indices.len())];
            queue.visible.retain(|i, _| cards.binary_search(i).is_ok());
            let width = ((ui.available_width() - 12. * (cols - 1) as f32) / cols as f32).floor();
            for chunk in cards.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.;
                    for &i in chunk {
                        ui.push_id(i, |ui| {
                            if tile_ui(
                                ui,
                                queue,
                                i,
                                &mut self.p.rows[i],
                                state.active == Some(i),
                                width,
                            ) {
                                clicked = Some(i);
                            }
                        });
                    }
                });
            }
        });
        clicked
    }
}

impl Studio {
    pub(super) fn proof_inspector(&mut self, ui: &mut Ui) {
        let Some(i) = self
            .work
            .proof
            .active
            .or_else(|| self.ctl.preview.as_ref().map(|v| v.0))
        else {
            note(ui, "按縮圖可核對單件或修正欄位。勾選框只控制送出範圍。");
            return;
        };
        let hidden = self.p.rows.get(i).is_some_and(|r| !self.row_visible(r));
        let Some(r) = self.p.rows.get_mut(i) else {
            return;
        };
        let mut changed = false;
        let mut save = false;
        let label = format!("第 {} 列", number(i, r));
        group(ui, &label, |ui| {
            if hidden {
                caution(ui, "此列不在目前的篩選範圍內。");
            }
            if !r.issue.is_empty() && workspace::problem(r) {
                caution(ui, &r.issue);
            }
            if !r.done {
                for (label, text) in [
                    ("姓名", &mut r.name),
                    ("編號", &mut r.id),
                    ("代碼", &mut r.code),
                ] {
                    row(ui, label, |ui| {
                        changed |= line(ui, text, "", 148.).changed();
                    });
                }
                if r.hold && acts(ui, |ui| ui.button("確認欄位與前導零").clicked()) {
                    r.hold = false;
                    changed = true;
                }
                let mut custom = r.layout.is_some();
                if switch(ui, &mut custom, "個別排版").changed() {
                    r.layout = custom.then(|| self.p.style.clone());
                    changed = true;
                }
                row(ui, "姓名線色", |ui| {
                    changed |= line(ui, &mut r.name_rgb, "沿用共用線色", 148.)
                        .on_hover_text("可填 #106659。有圖案時需開啟「姓名前換色」。")
                        .changed();
                });
                if let Some(style) = &mut r.layout {
                    changed |= num(ui, "字高", &mut style.height, 3., 100., 0.1, " mm");
                    changed |= num(ui, "行長上限", &mut style.width, 3., 500., 0.1, " mm");
                }
            } else {
                note(ui, "此列已完成。縮圖依目前設定試排，請另存副本再精修。");
            }
            save = acts(ui, |ui| {
                ui.add_enabled(!r.hold && valid_code(&r.code), Button::new("另存單件作品…"))
                    .on_hover_text("以目前設定建立可編輯副本，僅保留本件圖層。")
                    .clicked()
            });
        });
        if changed {
            if !r.hold {
                r.issue.clear();
            }
            self.confirmed = false;
            self.ctl.preview = None;
        }
        if save {
            let code = r.code.clone();
            if let Some(path) = FileDialog::new()
                .set_file_name(format!("{code}.stitch"))
                .add_filter("作品", &["stitch"])
                .save_file()
            {
                let output = target(&path, "stitch").0;
                if recovery::is_snapshot(&output) || output.exists() {
                    self.status = Status::fail("請選擇新檔，保留原工單及復原檔");
                    return;
                }
                let result = self
                    .font()
                    .and_then(|font| self.p.individual_design(&self.p.rows[i], font))
                    .and_then(|p| p.checked_package(false))
                    .and_then(|data| save_new(&output, &data));
                self.notify(result, "已另存單件作品，原工單及送出狀態不變");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order() -> Row {
        Row {
            selected: true,
            name: "小山".into(),
            id: "0001".into(),
            code: "AA01".into(),
            name_rgb: "1568D4".into(),
            issue: "通過".into(),
            ..Default::default()
        }
    }

    #[test]
    fn trial_preview_uses_the_threads_of_the_work_order() -> Result<()> {
        for change in [true, false] {
            for (shared, own) in [(false, ""), (true, ""), (true, "1568D4")] {
                if !change && !own.is_empty() {
                    continue;
                }
                let mut a = Studio::new();
                a.p.layers = vec![lettering("山", &a.p.style, FONT)?];
                a.p.profile.batch_change = change;
                a.p.batch_spool = shared.then(|| stitch_design::production::Spool::new(6));
                a.p.rows = vec![Row {
                    name_rgb: own.into(),
                    ..order()
                }];
                a.p.sync_colors();
                let file = a.p.individual_design(&a.p.rows[0], FONT)?;
                let want: Vec<_> = file.threads.iter().map(|t| t.0).collect();
                let got: Vec<_> = a.row_inks(0).iter().map(|s| s.rgb).collect();
                assert_eq!(got, want, "{change} {shared} {own}");
                assert_eq!(got.len(), 1 + usize::from(change));
            }
        }
        Ok(())
    }

    #[test]
    fn preview_and_individual_file_use_the_same_stitches_without_the_roster() -> Result<()> {
        let mut p = Project {
            print_id: true,
            rows: vec![
                order(),
                Row {
                    code: "AA02".into(),
                    name: "不應包含".into(),
                    ..order()
                },
            ],
            ..Default::default()
        };
        p.rows[0].layout = Some(stitch_design::model::Style {
            height: 9.,
            ..Default::default()
        });
        let before = p.clone();
        let row = &p.rows[0];
        let bytes = p.compose(row, FONT)?.0;
        let (thumb, caption) = thumbnail(&p, row, FONT)?;
        assert!(caption.contains("針"));
        assert!(thumb.pixels.contains(&Color32::from_rgb(0x15, 0x68, 0xd4)));
        let copy = p.individual_design(row, FONT)?;
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("個別.stitch");
        save_new(&file, &copy.checked_package(false)?)?;
        let reopened = Project::load(&file)?;
        assert!(reopened.rows.is_empty());
        assert_eq!(reopened.layers[0].recipe.as_ref().unwrap().0, "小山 0001");
        assert_eq!(reopened.output(&row.code)?, bytes);
        assert!(p == before);
        Ok(())
    }

    #[test]
    fn adjustments_skip_hidden_done_and_unselected_and_preserve_holds() {
        let mut app = Studio::new();
        app.p.rows = vec![order(); 5];
        app.p.rows[1].done = true;
        app.p.rows[2].selected = false;
        app.p.rows[3].hold = true;
        app.p.rows[3].issue = "確認前導零".into();
        let before = app.p.clone();
        let edit = Adjustment {
            height: true,
            h: 8.,
            ..Default::default()
        };
        app.checkpoint();
        assert_eq!(edit.apply(&mut app.p, &[0, 1, 2, 3]), 2);
        assert!(app.p.rows[0].issue.is_empty());
        assert_eq!(app.p.rows[0].layout.as_ref().unwrap().height, 8.);
        for i in [1, 2, 4] {
            assert!(app.p.rows[i] == before.rows[i]);
        }
        assert!(app.p.rows[3].hold);
        assert_eq!(app.p.rows[3].issue, "確認前導零");
        assert!(app.history.pop().unwrap() == before);
    }

    #[test]
    fn next_problem_wraps_within_visible_rows() {
        let mut rows = vec![order(); 6];
        for i in [0, 1, 3, 4, 5] {
            rows[i].issue = "異常 · 缺字".into();
        }
        rows[4].done = true;
        assert_eq!(next_issue(&rows, &[0, 2, 3, 4], None), Some(0));
        assert_eq!(next_issue(&rows, &[0, 2, 3, 4], Some(0)), Some(3));
        assert_eq!(next_issue(&rows, &[0, 2, 3, 4], Some(3)), Some(0));
        assert_eq!(next_issue(&rows, &[2, 4], None), None);
    }

    #[test]
    fn queued_images_never_replace_revised_art() -> Result<()> {
        let mut p = Project::default();
        let ctx = eg::Context::default();
        let mut queue = Queue::start(&p, Some(FONT), &ctx)?;
        let mut row = order();
        queue.fetch(0, &row).unwrap();
        let first = queue.visible[&0].clone();
        row.selected = false;
        queue.fetch(0, &row).unwrap();
        assert!(Arc::ptr_eq(&first, &queue.visible[&0]));
        row.name.clear();
        queue.fetch(0, &row).unwrap();
        assert!(!Arc::ptr_eq(&first, &queue.visible[&0]));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while queue.visible[&0].image.get().is_none() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(queue.visible[&0].image.get().unwrap().is_err());
        p.hoop[0] += 1.;
        queue.refresh(&p, Some(FONT));
        assert!(queue.visible.is_empty());
        assert_eq!(queue.base.hoop, p.hoop);
        Ok(())
    }
}

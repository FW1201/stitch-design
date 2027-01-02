use super::*;
use std::rc::Rc;
use stitch_design::edit::{Edit, warnings};
/// The stitches of the whole design as last computed, next to all they depend on.
pub(super) struct Flow {
    layers: Vec<Layer>,
    profile: Profile,
    trim: usize,
    planned: bool,
    points: Rc<Result<Vec<Point>>>,
}
/// Height of a name in the batch table.
const BATCH_ROW: f32 = 42.;
impl Studio {
    /// The stitches in sewing order, as the machine gets them when `planned`.
    /// They are computed again only after something they depend on has changed.
    pub(super) fn flow(&mut self, planned: bool) -> Rc<Result<Vec<Point>>> {
        let p = &self.p;
        if let Some(f) = &self.flow
            && f.planned == planned
            && f.trim == p.trim
            && f.profile == p.profile
            && f.layers == p.layers
        {
            return f.points.clone();
        }
        let path = if planned {
            p.planned(&p.layers)
        } else {
            route(&p.layers, &p.profile)
        };
        let points = Rc::new(path.and_then(|v| expand(&v, p.trim)));
        self.flow = Some(Flow {
            layers: p.layers.clone(),
            profile: p.profile.clone(),
            trim: p.trim,
            planned,
            points: points.clone(),
        });
        points
    }
    pub(super) fn workspace(&mut self, ctx: &eg::Context) {
        self.sidebar(ctx);
        self.theme(ctx);
        let review = self.ctl.review;
        let focus = self.nav.focus && self.tab == 0 && !review;
        let l = tone(ctx.style().visuals.dark_mode);
        let frame = || Frame::new().fill(l.panel);
        let plan = workspace::LayoutPlan::new(ctx.content_rect().width());
        let compact_review = review && plan.compact;
        if !review && !focus && self.tab == 0 && self.work.pinned && plan.can_pin && !self.nav.files
        {
            SidePanel::left("pinned")
                .exact_width(workspace::PINNED)
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| {
                    body(ui, "pinned-list", |ui| {
                        ui.heading("物件清單");
                        ui.add_enabled_ui(!self.work.draft, |ui| self.film(ui));
                    });
                });
        }
        if !compact_review && review {
            SidePanel::left("navigator")
                .exact_width(workspace::MACHINE)
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| {
                    body(ui, ("nav", self.tab), |ui| self.machine(ui));
                });
        }
        self.p.sync_colors();
        let points = self.flow(review);
        if let Some(slot) = self.work.inspect_slot.take()
            && self.tab == 2
            && !review
            && let Ok(v) = &*points
        {
            self.inspect_color(v, slot);
        }
        if !focus {
            SidePanel::right("properties")
                .exact_width(if review {
                    workspace::OUTPUT
                } else if self.tab == 1 {
                    (ctx.content_rect().width() * 0.33).clamp(308., 420.)
                } else if plan.compact {
                    workspace::SLIM
                } else {
                    workspace::INSPECTOR
                })
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| {
                    let salt = (
                        "inspect",
                        self.tab,
                        self.ctl.review,
                        self.nav.files,
                        self.desk.design,
                        self.nav.records,
                        self.nav.connections,
                    );
                    body(ui, salt, |ui| self.page(ui, &points));
                });
        }
        if self.tab == 2 && !review {
            TopBottomPanel::bottom("sequence")
                .frame(bar(ctx, 16, 10))
                .show(ctx, |ui| {
                    self.timeline(ui, points.as_deref().unwrap_or_default());
                });
        }
        if !focus && self.tab == 3 && !review {
            TopBottomPanel::bottom("rail")
                .frame(bar(ctx, 16, 10))
                .show(ctx, |ui| self.rail(ui, &points));
        }
        CentralPanel::default()
            .frame(Frame::new().fill(l.stage).inner_margin(16))
            .show(ctx, |ui| {
                if compact_review {
                    self.machine_summary(ui);
                }
                if self.tab == 1 && review {
                    self.batch_review(ui)
                } else if self.tab == 1 {
                    self.table(ui)
                } else {
                    if let Err(e) = &*points {
                        ui.colored_label(warn(ui), e.to_string());
                    }
                    self.canvas(ui, points.as_deref().unwrap_or_default());
                }
            });
        self.machine_dialog(ctx);
        self.preview_dialogs(ctx)
    }
    fn page(&mut self, ui: &mut Ui, points: &Result<Vec<Point>>) {
        if self.ctl.review {
            self.output(ui, points);
            return;
        }
        match self.tab {
            0 if self.nav.files => self.files(ui),
            0 => {
                // A new text is not about the chosen object.
                if self.bare() && self.desk.design != 0 {
                    card(ui, |ui| {
                        note(ui, "點一下物件，或在空白處拖曳框選。\n這裡會顯示它的設定。")
                    });
                    return;
                }
                let l = self.subject();
                if self.desk.design != 0 || l.is_some_and(|l| l.recipe.is_some()) {
                    self.selection_summary(ui);
                }
                let repair = self.p.layers.get(self.chosen).is_some_and(|l| {
                    l.source.is_none() && (l.original.is_some() || l.modified) && !l.locked
                });
                if self.desk.design == 0 {
                    self.tools(ui);
                    return;
                }
                if repair {
                    // Bare stitches have no settings to sew by, only ways to rebuild them.
                    if self.desk.design == 2 {
                        self.desk.design = 3;
                    }
                    let pages = [(1, "尺寸與方向"), (3, "重建 DST")];
                    card(ui, |ui| pick(ui, &mut self.desk.design, &pages));
                } else if self.desk.design == 3 {
                    self.desk.design = 1;
                }
                if self.desk.design == 1 {
                    self.properties(ui);
                } else {
                    self.workshop(ui);
                }
            }
            1 => self.batch_panel(ui),
            3 => self.color_list(ui),
            4 => {
                if let Some((at, layer)) = self.work.return_at
                    && ui.button("返回逐針定位").clicked()
                {
                    self.work.return_at = None;
                    self.switch_page(2, None);
                    self.ctl.last_tab = 2;
                    self.jumps = false;
                    self.ctl.drag = None;
                    if let Ok(v) = points
                        && at < v.len()
                        && self.p.source_at(at).is_none()
                        && self.p.link_at(at) == Some(layer)
                    {
                        self.locate(at, v.len());
                    } else {
                        self.clear_cursor();
                        self.status = Status::hint("針序已變更，請重新定位");
                    }
                    return;
                }
                let pages = [(false, "手畫走線"), (true, "物件間接線")];
                card(ui, |ui| pick(ui, &mut self.nav.connections, &pages));
                if self.nav.connections {
                    self.route_list(ui)
                } else {
                    self.line_editor(ui)
                }
            }
            _ => {
                let pages = [(false, "定位與修整"), (true, "指令清單")];
                card(ui, |ui| pick(ui, &mut self.nav.records, &pages));
                if self.nav.records {
                    self.records(ui)
                } else {
                    self.inspect(ui, points.as_deref().unwrap_or_default())
                }
            }
        }
    }
    fn preview_dialogs(&mut self, ctx: &eg::Context) {
        if let Some((path, pages)) = self.ctl.picker.take() {
            let mut open = true;
            let mut pick = None;
            window(ctx, "選擇名單工作表")
                .default_width(340.)
                .show(ctx, |ui| {
                    open = !heading_bar(ui, "選擇名單工作表", "取消");
                    inset(ui, |ui| {
                        ScrollArea::vertical().max_height(420.).show(ui, |ui| {
                            card(ui, |ui| {
                                for (i, name) in pages.iter().enumerate() {
                                    if item(ui, None, name, "", false).clicked() {
                                        pick = Some(i)
                                    }
                                }
                            });
                        });
                    });
                });
            if let Some(i) = pick {
                self.import_page(&path, i)
            } else if open {
                self.ctl.picker = Some((path, pages))
            }
        }
        if let Some((path, mut layer)) = self.ctl.trace.take() {
            let mut open = true;
            let mut add = false;
            window(ctx, "描圖確認")
                .default_size(vec2(820., 540.))
                .min_size(vec2(620., 400.))
                .show(ctx, |ui| {
                    open = !heading_bar(ui, "描圖確認", "取消描圖");
                    // The picture on the left and its settings on the right, as in the main window.
                    let full = ui.available_rect_before_wrap();
                    let (view, side) = full.split_left_right_at_x(full.right() - 292.);
                    backdrop(ui, view, false);
                    let mut right = ui.new_child(UiBuilder::new().id_salt("side").max_rect(side));
                    add = self.trace_side(&mut right, &mut layer);
                    if self.bench.preview_error.is_empty()
                        && self.bench.tracing.is_none()
                        && let Ok(v) = expand(&layer.points, self.p.trim)
                    {
                        let inner = view.shrink(12.);
                        let mut left =
                            ui.new_child(UiBuilder::new().id_salt("view").max_rect(inner));
                        self.row_view = Some((0, vec![]));
                        self.canvas_with_ink(&mut left, &v, Some(&layer.inks));
                        self.row_view = None;
                    }
                    ui.allocate_rect(full, Sense::hover());
                });
            if add {
                self.add(Ok(layer))
            } else if open {
                self.ctl.trace = Some((path, layer))
            }
            if add || !open {
                self.bench.tracing = None;
                self.bench.thumbnail = None;
            }
        }
    }
    /// Settings of the picture being traced. Returns true to add the preview to the design.
    fn trace_side(&mut self, ui: &mut Ui, layer: &mut Layer) -> bool {
        let ctx = ui.ctx().clone();
        if self.bench.thumbnail.is_none()
            && let Ok(img) =
                zigzag_core::trace::Image::decode(layer.raster.as_deref().unwrap_or_default())
        {
            let (w, h) = img.size();
            let color = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.rgba());
            self.bench.thumbnail = Some(ctx.load_texture("原圖", color, TextureOptions::LINEAR));
        }
        let mut add = false;
        side(ui, "trace", |ui| {
            card(ui, |ui| {
                if let Some(t) = &self.bench.thumbnail {
                    let target = t.size_vec2() * (96. / t.size_vec2().max_elem());
                    let trim = self.bench.image_mode.trim.map(|i| i as f32 / 100.);
                    pad(ui, |ui| {
                        let r = ui.image((t.id(), target)).rect;
                        let [l, t, rgt, b] = trim;
                        if l + rgt < 1. && t + b < 1. {
                            ui.painter().rect_stroke(
                                Rect::from_min_max(
                                    r.lerp_inside(vec2(l, t)),
                                    r.lerp_inside(vec2(1. - rgt, 1. - b)),
                                ),
                                0.,
                                Stroke::new(1.5_f32, CYAN),
                                StrokeKind::Inside,
                            );
                        }
                    });
                }
                self.photo_tools(ui);
            });
            let opt = self.image_options();
            let key = (self.bench.image_mode.clone(), opt);
            let stale = self.bench.preview_options.as_ref() != Some(&key);
            dock(ui, |ui| {
                if let Some(rx) = &self.bench.tracing {
                    match rx.try_recv() {
                        Ok(Ok(l)) => {
                            *layer = l;
                            self.bench.preview_error.clear();
                            self.bench.tracing = None;
                        }
                        Ok(Err(msg)) => {
                            self.bench.preview_error = msg;
                            self.bench.tracing = None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("正在重算…");
                            });
                            ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        }
                        Err(_) => {
                            self.bench.preview_error = "描圖中斷，請降低細節再試".into();
                            self.bench.tracing = None;
                        }
                    }
                }
                let idle = self.bench.tracing.is_none();
                if idle && self.bench.preview_error.is_empty() {
                    let s = stats(&layer.points);
                    let text = format!("{} 色段　{} 針　{}", s.changes + 1, s.stitches, layer.note);
                    small(ui, text);
                }
                let ready = idle
                    && !stale
                    && self.bench.preview_error.is_empty()
                    && !layer.points.is_empty();
                if !ready && stale {
                    caution(ui, "參數已改，請重新描圖");
                }
                if !self.bench.preview_error.is_empty() {
                    caution(ui, &self.bench.preview_error);
                }
                ui.add_enabled_ui(ready, |ui| {
                    add = primary_or(ui, "加入目前預覽", "請先等候描圖完成，或按重新描圖");
                });
                let again = idle && tool(ui, "reset", "重新描圖").clicked();
                if idle && (again || self.bench.preview_options.is_none()) {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let name = layer.name.clone();
                    let bytes = layer.raster.clone().unwrap_or_default();
                    let (mode, opts) = key.clone();
                    let wake = ctx.clone();
                    self.bench.tracing = Some(rx);
                    self.bench.preview_error.clear();
                    self.bench.preview_options = Some(key.clone());
                    std::thread::spawn(move || {
                        let result = mode
                            .convert(&name, &bytes, &opts)
                            .map_err(|e| e.to_string());
                        let _ = tx.send(result);
                        wake.request_repaint();
                    });
                    ctx.request_repaint();
                }
            });
        });
        add
    }
    pub(super) fn nodes(&mut self, ui: &mut Ui) {
        self.load_method();
        let Some(l) = self.p.layers.get(self.chosen) else {
            return;
        };
        if l.source.is_none() {
            return;
        }
        if l.raster.is_some() && acts(ui, |ui| ui.button("用原圖重新描圖並新增").clicked())
        {
            self.show_source(PathBuf::new(), l.clone());
            return;
        }
        let mut edit = None;
        let mut restyle = false;
        fold(ui, "nodes", "用座標改節點", "", false, |ui| {
            note(ui, "編號由 1 開始。位移以毫米計，Y 正值向上。");
            for (text, value) in [
                ("輪廓", &mut self.ctl.subpath),
                ("節點", &mut self.ctl.node),
            ] {
                let mut n = *value + 1;
                if num(ui, text, &mut n, 1, 100000, 0.2, "") {
                    *value = n - 1
                }
            }
            let c = &mut self.ctl;
            row(ui, "位移", |ui| {
                val(ui, &mut c.dy, -500., 500., 0.1, " Y");
                val(ui, &mut c.dx, -500., 500., 0.1, " X");
            });
            acts(ui, |ui| {
                if ui.button("移動").clicked() {
                    edit = Some(Edit::Shift(c.dx, c.dy))
                }
                if ui.button("插入中點").clicked() {
                    edit = Some(Edit::Split)
                }
                if ui.button("刪節點").clicked() {
                    edit = Some(Edit::Delete)
                }
                if ui.button("設入柄").clicked() {
                    edit = Some(Edit::Incoming(c.dx, c.dy))
                }
                if ui.button("設出柄").clicked() {
                    edit = Some(Edit::Outgoing(c.dx, c.dy))
                }
            });
            acts(ui, |ui| {
                hue(ui, &mut c.swatch);
                restyle = ui.button("換成此線色").clicked();
            });
        });
        if restyle || edit.is_some() {
            if (l.modified || l.recipe.is_some()) && !self.ctl.overwrite {
                self.status = Status::hint("請確認取代此物件的手改針跡及文字設定");
                return;
            }
            let result = if restyle {
                l.method(self.ctl.shape)
                    .and_then(|m| l.digitize(self.ctl.shape, &m.ops, &m.style, self.ctl.swatch))
            } else {
                l.edited(
                    self.ctl.shape,
                    self.ctl.subpath,
                    self.ctl.node,
                    edit.unwrap(),
                )
            };
            match result {
                Ok(next) => {
                    self.checkpoint();
                    self.p.replace(self.chosen, next);
                    self.ctl.overwrite = false;
                    self.status = Status::done("已重算選定物件，其他物件保留")
                }
                Err(e) => self.status = Status::fail(format!("節點編輯失敗 · {e:#}")),
            }
        }
    }
    pub(super) fn thread_color(&self, i: usize) -> Color32 {
        if self.tab == 1
            && i == self.p.threads.len()
            && let Some(s) = &self.p.batch_spool
        {
            let [r, g, b] = s.rgb;
            return Color32::from_rgb(r, g, b);
        }
        let [r, g, b] = self.p.threads.get(i).map(|e| e.0).unwrap_or(
            // The colour a new section gets once it is added.
            Spool::new(i).rgb,
        );
        Color32::from_rgb(r, g, b)
    }
    /// The thread of every section in one work order, as proofs and job sheets show it.
    pub(super) fn row_inks(&self, i: usize) -> Vec<Spool> {
        let row = self.p.rows.get(i);
        row.and_then(|r| self.p.row_threads(r, self.font().ok()?).ok())
            .unwrap_or_default()
    }
    fn timeline(&mut self, ui: &mut Ui, v: &[Point]) {
        ui.horizontal(|ui| {
            ui.label("色段時間軸");
            small(ui, "點色段跳至起點　·　畫布可拖曳落針");
        });
        if v.is_empty() {
            ui.label("請先加入文字或圖案");
            return;
        }
        let mut start = vec![0];
        start.extend(
            v.iter()
                .enumerate()
                .filter(|(_, p)| p.op == Kind::Color)
                .map(|(i, _)| i + 1),
        );
        start.push(v.len());
        let width = (ui.available_width() - start.len() as f32 * 8.).max(80.);
        ScrollArea::horizontal().id_salt("time").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, s) in start.windows(2).enumerate() {
                    let n = s[1] - s[0];
                    let w = (width * n as f32 / v.len() as f32).max(95.);
                    let c = self.thread_color(i);
                    let ink = on_thread(c);
                    let block = ui.add_sized(
                        [w, 34.],
                        Button::new(
                            RichText::new(format!("{:02}   ·   {n}", i + 1))
                                .color(ink)
                                .strong(),
                        )
                        .fill(c),
                    );
                    let cursor = self.progress * v.len() as f32;
                    if n > 0 && cursor >= s[0] as f32 && cursor <= s[1] as f32 {
                        let x = block.rect.left()
                            + block.rect.width() * (cursor - s[0] as f32) / n as f32;
                        ui.painter()
                            .vline(x, block.rect.y_range(), Stroke::new(2_f32, ink));
                    }
                    if block.clicked() {
                        self.locate(s[0], v.len())
                    }
                }
            });
        });
    }
    pub(super) fn clear_cursor(&mut self) {
        self.ctl.automatic = false;
        self.ctl.hotspot = None;
        self.bench.link = None;
    }
    pub(super) fn pause_at_cursor(&mut self, total: usize) {
        self.play = false;
        let current = (self.progress * total as f32).round() as usize;
        if self.tab == 2 && !self.ctl.review && current > 0 {
            self.locate(current - 1, total);
        }
    }
    pub(super) fn locate(&mut self, at: usize, total: usize) {
        self.play = false;
        self.ctl.automatic = false;
        self.ctl.hotspot = Some(at);
        self.bench.link = None;
        if let Some((layer, point)) = self.p.source_at(at) {
            self.desk.multi.clear();
            self.desk.slot = self.slot_of(layer);
            self.chosen = layer;
            self.point = point;
            self.ctl.overwrite = false;
        } else {
            self.ctl.automatic = true;
            self.bench.link = self.p.link_at(at);
            if let Some(i) = self.bench.link {
                self.chosen = i;
                self.status = format!("自動接線 → 第 {} 件 · 可直接開啟走線設計", i + 1).into()
            } else {
                self.status = "結尾自動回原點".into()
            }
        }
        self.progress = ((at + 1) as f32 / total.max(1) as f32).min(1.);
    }
    fn inspect(&mut self, ui: &mut Ui, v: &[Point]) {
        let mut action = 0;
        let open = self.p.layers.get(self.chosen).is_some_and(|l| !l.locked);
        if v.is_empty() {
            group(ui, "逐針定位", |ui| {
                note(ui, "請加入圖案或修正無效的針點")
            });
            if open {
                self.needle(ui, &mut action);
                group(ui, "來源", |ui| self.placing(ui, &mut action));
            } else if !self.p.layers.is_empty() {
                card(ui, |ui| {
                    note(ui, "位置已鎖定，請到「物件」關閉「鎖定形狀」。")
                });
            }
            self.change_layer(action);
            return;
        }
        self.cursor_ui(ui, v);
        let edit = open && !self.play && !self.ctl.automatic;
        if edit {
            self.needle(ui, &mut action);
        }
        self.issues_ui(ui, v);
        group(ui, "來源", |ui| {
            if self.play {
                note(ui, "暫停後即可編輯目前針點。");
            } else if self.ctl.automatic {
                if let Some(i) = self.bench.link {
                    note(ui, "自動接線，請到走線設定修改。");
                    if acts(ui, |ui| {
                        ui.button(format!("編輯第 {} 件接線", i + 1)).clicked()
                    }) {
                        self.work.return_at = self.ctl.hotspot.map(|at| (at, i));
                        self.chosen = i;
                        self.tab = 4;
                        self.nav.connections = true;
                        self.clear_cursor();
                    }
                } else {
                    note(ui, "自動回原點，請移到前一針或選取來源物件。");
                }
            } else if !open {
                note(ui, "位置已鎖定，請到「物件」關閉「鎖定形狀」。");
            }
            fold(ui, "sources", "編輯來源物件", "", false, |ui| {
                for (i, l) in self.p.layers.iter().enumerate() {
                    let name = format!("{:02}　{}", i + 1, l.name);
                    if item(ui, None, &name, "", self.chosen == i).clicked() {
                        self.chosen = i;
                        self.point = 0;
                        self.ctl.automatic = false;
                        self.ctl.hotspot = None;
                        self.bench.link = None;
                        self.ctl.overwrite = false
                    }
                }
            });
            if edit && action == 0 {
                self.placing(ui, &mut action);
            }
        });
        self.change_layer(action);
    }
    fn placing(&mut self, ui: &mut Ui, action: &mut u8) {
        fold(ui, "placing", "物件位置與管理", "", false, |ui| {
            self.place(ui, action)
        });
    }
    fn cursor_ui(&mut self, ui: &mut Ui, v: &[Point]) {
        group(ui, "逐針定位", |ui| {
            let cur = (self.progress * v.len() as f32).round() as usize;
            pad(ui, |ui| {
                let place = format!("{cur} / {}", v.len());
                ui.label(RichText::new(place).size(22.).color(look(ui).warn));
                ui.horizontal(|ui| {
                    if tool(ui, "prev", "前一針").clicked() {
                        self.locate(cur.saturating_sub(2), v.len())
                    }
                    if tool(ui, "next", "後一針").clicked() {
                        self.locate(cur.min(v.len() - 1), v.len())
                    }
                });
            });
        });
    }
    /// Short stitches, long jumps and dense spots, one after the other.
    fn issues_ui(&mut self, ui: &mut Ui, v: &[Point]) {
        let issues = warnings(v, self.p.trim, self.ctl.jump_count);
        group_with(ui, "定位提示", &format!("{} 處", issues.len()), |ui| {
            if !issues.is_empty() {
                self.ctl.warning = self.ctl.warning.min(issues.len() - 1);
                let warn = &issues[self.ctl.warning];
                pad(ui, |ui| {
                    let name = format!("#{}　{}", warn.record, warn.reason);
                    if tool(ui, "warn", &name).clicked() {
                        self.locate(warn.record - 1, v.len())
                    }
                    small(
                        ui,
                        format!(
                            "X {:.1}　Y {:.1} mm",
                            warn.pos.0 as f32 / 10.,
                            warn.pos.1 as f32 / 10.
                        ),
                    );
                    ui.horizontal(|ui| {
                        let mut to = None;
                        if ui.button("上一處").clicked() {
                            to = Some(self.ctl.warning.checked_sub(1).unwrap_or(issues.len() - 1));
                        }
                        if ui.button("下一處").clicked() {
                            to = Some((self.ctl.warning + 1) % issues.len());
                        }
                        if let Some(n) = to {
                            self.ctl.warning = n;
                            self.locate(issues[n].record - 1, v.len());
                        }
                    });
                });
            }
            let limit = &mut self.ctl.jump_count;
            num(ui, "密度提示", limit, 2, 100, 0.2, " 針/mm²");
        });
    }
    pub(super) fn drag_needle(&mut self, r: &Response, paint: &Painter, mid: Pos2, k: f32) {
        let Some(l) = self.p.layers.get(self.chosen) else {
            return;
        };
        if l.locked {
            return;
        }
        let pos = |p: &Point| mid + vec2((p.x + l.x) as f32, -((p.y + l.y) as f32)) * k / 10.;
        if let Some(p) = l.points.get(self.point) {
            paint.circle_stroke(pos(p), 6., Stroke::new(2.0_f32, FG));
        }
        if r.drag_started() || r.clicked() {
            let Some(q) = r.interact_pointer_pos() else {
                return;
            };
            let q = q - r.drag_delta();
            if let Some((i, _)) = l
                .points
                .iter()
                .enumerate()
                .filter(|(_, p)| p.op == Kind::Sew)
                .map(|(i, p)| (i, pos(p).distance(q)))
                .filter(|(_, d)| *d < 10.)
                .min_by(|a, b| a.1.total_cmp(&b.1))
            {
                self.point = i;
                self.ctl.hotspot = None;
                if r.drag_started() {
                    self.ctl.drag = Some((self.chosen, i));
                }
            }
        }
        if r.dragged()
            && let Some((a, i)) = self.ctl.drag
            && let Some(q) = r.interact_pointer_pos()
        {
            let Some(l) = self.p.layers.get_mut(a) else {
                return;
            };
            let Some(p) = l.points.get_mut(i) else { return };
            p.x = (((q.x - mid.x) * 10. / k).round() as i32 - l.x).clamp(-9999, 9999);
            p.y = (((mid.y - q.y) * 10. / k).round() as i32 - l.y).clamp(-9999, 9999);
            l.modified = true;
            l.reusable = false;
        }
        if r.drag_stopped() {
            self.ctl.drag = None
        }
    }
    pub(super) fn run_batch(&mut self, send: bool) {
        if self.p.custom && self.font.is_none() {
            self.status = Status::hint("請先指定外加字型");
            return;
        }
        let output = if send {
            let Some(dir) = FileDialog::new().set_title("選擇 DST 目的地").pick_folder()
            else {
                return;
            };
            let Some(path) = FileDialog::new()
                .set_title("在電腦另存可恢復的進度檔")
                .set_file_name("Batch-progress.stitch")
                .save_file()
            else {
                return;
            };
            Some((dir, target(&path, "stitch").0))
        } else {
            None
        };
        self.ctl.preview = None;
        self.ctl.progress = 0;
        self.bench.proof = false;
        self.ctl.job = Some(Job::start(
            self.p.clone(),
            if self.p.custom {
                self.font.clone()
            } else {
                None
            },
            self.strict,
            output,
        ));
        self.status = "正在檢查名單".into();
    }
    pub(super) fn busy(&mut self, ctx: &eg::Context) -> bool {
        let Some(job) = &self.ctl.job else {
            return false;
        };
        loop {
            match job.rx.try_recv() {
                Ok(Update::Progress(i, done)) => {
                    self.ctl.progress = i;
                    self.status = if self.bench.proof {
                        "產生樣張"
                    } else if done {
                        "寫入及回讀"
                    } else {
                        "逐件檢查"
                    }
                    .into();
                }
                Ok(Update::Finished(p, t)) => {
                    // Undoing past a delivery would mark sent rows as unsent.
                    // Checks and proofs deliver nothing, so their undo steps stay.
                    let sent = p.rows.len() != self.p.rows.len()
                        || p.rows
                            .iter()
                            .zip(&self.p.rows)
                            .any(|(a, b)| a.done != b.done);
                    self.p = *p;
                    self.pending = None;
                    self.status = t.into();
                    self.confirmed = false;
                    if self.status.starts_with("批次停止") {
                        let done = self.p.rows.iter().filter(|r| r.done).count();
                        let s = self.scope();
                        self.status = Status::fail(format!(
                            "{} · 已完成 {done}，待送 {}（含異常 {}）",
                            self.status.text, s.selected, s.bad
                        ));
                    }
                    self.status.tone = if self.status.starts_with("批次停止") {
                        Tone::Fail
                    } else if self.status.contains("異常") && !self.status.contains("異常 0 筆")
                    {
                        Tone::Hint
                    } else {
                        Tone::Done
                    };
                    self.bench.proof = false;
                    self.ctl.job = None;
                    self.ctl.review = false;
                    if sent {
                        self.history.clear();
                        self.redo.clear();
                    }
                    return false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.ctl.job = None;
                    self.status = Status::fail("批次意外中止，請開啟進度檔");
                    return false;
                }
            }
        }
        let back = Frame::new().fill(tone(false).panel);
        CentralPanel::default().frame(back).show(ctx, |ui| {
            let side = ((ui.available_width() - 460.) / 2.).max(0.);
            ui.add_space(125.);
            ui.horizontal_top(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(460.);
                    group(ui, "批次工單", |ui| {
                        pad(ui, |ui| {
                            ui.label(format!(
                                "{}　{} / {}",
                                self.status.text,
                                self.ctl.progress,
                                self.p.rows.len()
                            ));
                            ui.add(ProgressBar::new(
                                self.ctl.progress as f32 / self.p.rows.len().max(1) as f32,
                            ));
                            if ui.button("完成目前這筆後停止").clicked() {
                                job.stop()
                            }
                        });
                    });
                });
            });
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(80));
        true
    }
    pub(super) fn import_names(&mut self) {
        let Some(p) = FileDialog::new()
            .add_filter("名單", &["csv", "xlsx"])
            .pick_file()
        else {
            return;
        };
        match batch::sheets(&p) {
            Ok(v) if v.len() > 1 => self.ctl.picker = Some((p, v)),
            Ok(_) => self.import_page(&p, 0),
            Err(e) => self.status = Status::fail(e.to_string()),
        }
    }
    fn import_page(&mut self, path: &std::path::Path, page: usize) {
        match batch::import_sheet(path, page) {
            Ok(rows) => {
                self.checkpoint();
                self.p.rows = rows;
                self.work.proof = Default::default();
                self.confirmed = false;
                self.ctl.filter = 0;
                self.ctl.query.clear();
                self.ctl.preview = None;
                self.status = Status::done("已讀取名單，請先核對欄位與前導零")
            }
            Err(e) => self.status = Status::fail(format!("{e:#}")),
        }
    }
    fn batch_panel(&mut self, ui: &mut Ui) {
        if self.work.proof.active.is_some() || self.work.proof.gallery {
            self.proof_inspector(ui);
        }
        self.row_preview(ui);
        group(ui, "名單來源", |ui| {
            if acts(ui, |ui| tool(ui, "folder", "匯入 CSV 或 Excel").clicked()) {
                self.import_names();
            }
            switch(ui, &mut self.p.print_id, "姓名後加編號");
        });
        group(ui, "每一件的樣子", |ui| {
            fold(ui, "shared", "共用排版與字型", "", false, |ui| {
                note(ui, "共用圖案會繡在每一件，請勿留下範例姓名。");
                self.letters(ui)
            });
            self.batch_colors(ui);
        });
        group(ui, "檢查與報告", |ui| {
            switch(ui, &mut self.strict, "有異常就整批暫停");
            fold(ui, "report", "樣張與報告", "", false, |ui| {
                if tool(ui, "thread", "整批換線與停機表").clicked() {
                    self.bench.order = Some(OrderDialog::new(&self.bench));
                }
                acts(ui, |ui| self.report_files(ui))
            });
        });
        if dock(ui, |ui| primary(ui, "檢查每一件")) {
            self.run_batch(false)
        }
    }
    fn report_files(&mut self, ui: &mut Ui) {
        if ui
            .button("逐件樣張與配線表 ZIP")
            .on_hover_text("包含全部勾選列與姓名，請保存在私人資料夾。")
            .clicked()
        {
            self.desk.print = true;
        }
        if ui.button("另存本機檢查表").clicked()
            && let Some(p) = FileDialog::new().set_file_name("Report.csv").save_file()
        {
            let saved = batch::report_data(&self.p.rows).and_then(|v| save_picked(&p, "csv", &v));
            self.notify(saved, "已儲存，請妥善保管個資")
        }
    }
    /// The name that was tried last, drawn at hoop size.
    fn row_preview(&mut self, ui: &mut Ui) {
        let Some((i, v)) = self.ctl.preview.take() else {
            return;
        };
        let Some(r) = self.p.rows.get(i) else { return };
        let name = format!("{}　{}", r.code, r.name);
        group_with(ui, "試排預覽", &name, |ui| {
            pad(ui, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 156.), Sense::hover());
                let paint = ui.painter_at(rect);
                paint.rect_filled(rect, 8., BG);
                let scale =
                    (rect.width() / self.p.hoop[0]).min(rect.height() / self.p.hoop[1]) * 0.09;
                let mut last = rect.center();
                let mut col = 0;
                for p in &v {
                    let q = rect.center() + vec2(p.x as f32, -(p.y as f32)) * scale;
                    if p.op == Kind::Sew {
                        let color = self.ctl.inks.get(col).map_or_else(
                            || self.thread_color(col),
                            |t| Color32::from_rgb(t.rgb[0], t.rgb[1], t.rgb[2]),
                        );
                        paint.line_segment([last, q], Stroke::new(0.9_f32, color));
                    }
                    if p.op == Kind::Color {
                        col += 1
                    }
                    last = q
                }
                let s = stats(&v);
                let (w, h) = s.size();
                ui.label(format!("{w:.1} × {h:.1} mm　·　{} 針", s.stitches));
                if tool(ui, "eye", "放大預覽").clicked() {
                    self.row_view = Some((i, v.clone()))
                }
            });
        });
        self.ctl.preview = Some((i, v));
    }
    fn table(&mut self, ui: &mut Ui) {
        use workspace::{passed as ok, problem as bad};
        let count = |f: &dyn Fn(&Row) -> bool| self.p.rows.iter().filter(|r| f(r)).count();
        let counts = [
            self.p.rows.len(),
            count(&ok),
            count(&bad),
            count(&|r| r.done),
        ];

        let names: Vec<_> = ["全部", "通過", "待修正", "已完成"]
            .iter()
            .zip(counts)
            .map(|(t, n)| format!("{t} {n}"))
            .collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        ui.horizontal(|ui| {
            if let Some(i) = strip(ui, Some(self.ctl.filter), &names, f32::INFINITY) {
                self.ctl.filter = i;
            }
            let wide = (ui.available_width() - 122.).clamp(84., 230.);
            line(ui, &mut self.ctl.query, "搜尋", wide).on_hover_text("搜尋姓名、編號或代碼");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let room = self.p.rows.len() < 10_000;
                let add = ui.add_enabled_ui(room, |ui| symbol(ui, "plus", "新增一列"));
                if add.inner.clicked() {
                    self.checkpoint();
                    self.p.rows.push(Row {
                        code: format!("A{:07}", self.p.rows.len() + 1),
                        selected: true,
                        ..Default::default()
                    });
                    self.ctl.filter = 0;
                    self.ctl.query.clear();
                }
                let state = &mut self.work.proof;
                if toggle(ui, "eye", state.gallery, "縮圖校稿").clicked() {
                    state.gallery = true;
                    state.reveal = true;
                }
                if toggle(ui, "batch", !state.gallery, "表格").clicked() {
                    state.gallery = false;
                    state.queue = None;
                }
            });
        });
        let indices: Vec<_> = self
            .p
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| self.row_visible(r))
            .map(|(i, _)| i)
            .collect();
        if !self.p.rows.is_empty() {
            self.proof_toolbar(ui, &indices);
        }
        let mut preview = None;
        if self.work.proof.gallery {
            preview = self.proof_gallery(ui, &indices);
        } else {
            card(ui, |ui| {
                // Text boxes share the room that the other columns leave.
                let wide = ((ui.available_width() - 270.) / 3.).clamp(78., 190.);
                ui.spacing_mut().item_spacing.x = 8.;
                ui.horizontal(|ui| {
                    ui.allocate_ui(vec2(64., 32.), |ui| {
                        ui.set_min_width(64.);
                        let open = |i: &&usize| !self.p.rows[**i].done;
                        let some = indices.iter().any(|i| open(&i));
                        let mut all = some
                            && indices
                                .iter()
                                .filter(open)
                                .all(|i| self.p.rows[*i].selected);
                        let hit = ui
                            .add_enabled_ui(some, |ui| check(ui, &mut all, "列"))
                            .inner
                            .on_hover_text("勾選或取消目前顯示的每一列");
                        if hit.changed() {
                            for &i in &indices {
                                let r = &mut self.p.rows[i];
                                r.selected = if r.done { r.selected } else { all };
                            }
                        }
                    });
                    for (k, w) in [
                        ("代碼", wide),
                        ("姓名", wide),
                        ("編號", wide),
                        ("結果", 126.),
                    ] {
                        let (r, _) = ui.allocate_exact_size(vec2(w, 32.), Sense::hover());
                        let font = FontId::proportional(14.);
                        let (at, col) = (r.left_center(), muted(ui));
                        ui.painter().text(at, Align2::LEFT_CENTER, k, font, col);
                    }
                });
                if indices.is_empty() {
                    pad(ui, |ui| {
                        ui.add_space(20.);
                        ui.heading(if self.p.rows.is_empty() {
                            "匯入名單或新增一列"
                        } else {
                            "沒有符合的資料"
                        });
                        small(ui, "名單需有「姓名」，可加「編號」「代碼」「姓名線色」。");
                        ui.add_space(20.);
                    });
                }
                let mut list = ScrollArea::vertical()
                    .id_salt(("order", self.ctl.filter))
                    .auto_shrink([false, true]);
                let state = &mut self.work.proof;
                if std::mem::take(&mut state.reveal)
                    && let Some(n) = indices.iter().position(|i| Some(*i) == state.active)
                {
                    let tall = BATCH_ROW + ui.spacing().item_spacing.y;
                    list = list.vertical_scroll_offset((n as f32 - 2.).max(0.) * tall);
                }
                list.show_rows(ui, BATCH_ROW, indices.len(), |ui, range| {
                    for i in &indices[range] {
                        ui.push_id(i, |ui| {
                            if self.batch_row(ui, *i, wide, bad(&self.p.rows[*i])) {
                                preview = Some(*i);
                            }
                        });
                    }
                });
            });
        }
        if let Some(i) = preview {
            self.work.proof.active = Some(i);
            let r = &self.p.rows[i];
            match self
                .font()
                .and_then(|font| self.p.compose(r, font))
                .and_then(|(b, _)| read(&b))
            {
                Ok(d) => {
                    self.ctl.inks = self.row_inks(i);
                    self.ctl.preview = Some((i, d.points))
                }
                Err(e) => {
                    self.ctl.preview = None;
                    self.status = Status::fail(e.to_string());
                    if !self.p.rows[i].done && !self.work.proof.gallery {
                        self.p.rows[i].issue = format!("異常 · {e}")
                    }
                }
            }
        }
    }
    /// One name on one line. Its layout, colour and the full message are in the right panel.
    fn batch_row(&mut self, ui: &mut Ui, i: usize, wide: f32, bad: bool) -> bool {
        let l = look(ui);
        let size = vec2(ui.available_width(), BATCH_ROW);
        let (area, row) = ui.allocate_exact_size(size, Sense::click());
        let pen = Stroke::new(1_f32, l.line);
        ui.painter().hline(area.x_range(), area.top(), pen);
        if self.work.proof.active == Some(i) {
            let face = area.shrink2(vec2(0., 1.)).expand2(vec2(6., 0.));
            ui.painter().rect_filled(face, 8, l.soft);
        }
        let r = &mut self.p.rows[i];
        let mut preview = false;
        let mut touched = false;
        let mut active = row.clicked();
        let builder = UiBuilder::new()
            .max_rect(area.shrink2(vec2(0., 4.)))
            .layout(Layout::left_to_right(Align::Center));
        let ui = &mut ui.new_child(builder);
        ui.spacing_mut().item_spacing = vec2(8., 0.);
        let cell = Layout::left_to_right(Align::Center);
        ui.allocate_ui_with_layout(vec2(64., 30.), cell, |ui| {
            ui.set_min_width(64.);
            if r.done {
                ui.colored_label(l.key, "完成");
            } else {
                let number = if r.line > 0 { r.line } else { i + 2 };
                check(ui, &mut r.selected, &number.to_string());
            }
        });
        for text in [&mut r.code, &mut r.name, &mut r.id] {
            ui.add_enabled_ui(!r.done, |ui| {
                let field = line(ui, text, "", wide);
                touched |= field.changed();
                active |= field.gained_focus();
            });
        }
        ui.allocate_ui_with_layout(vec2(126., 30.), cell, |ui| {
            ui.set_min_width(126.);
            ui.spacing_mut().item_spacing.x = 5.;
            if r.hold {
                if ui
                    .button("確認欄位")
                    .on_hover_text(format!("{}。核對無誤後按下放行。", r.issue))
                    .clicked()
                {
                    r.hold = false;
                    r.issue.clear();
                }
                return;
            }
            let (icon, text, col) = if r.issue.is_empty() {
                (None, "待檢查", l.sub)
            } else if bad {
                (Some("warn"), r.issue.as_str(), l.warn)
            } else {
                (Some("check"), r.issue.as_str(), l.key)
            };
            if let Some(icon) = icon {
                ui.add(svg(ui, icon, 16., col));
            }
            let own = if r.layout.is_some() { " · 個別" } else { "" };
            let text = text.trim_start_matches("異常 · ");
            // A passed line shows its size. The stitch count is in the hint.
            let text = text
                .split_once(" mm")
                .filter(|_| !bad)
                .map_or(text, |t| t.0);
            let text = text.to_owned() + own;
            let label = Label::new(RichText::new(text).color(col)).truncate();
            active |= ui
                .add(label.sense(Sense::click()))
                .on_hover_text(if r.issue.is_empty() {
                    "按「檢查每一件」試排"
                } else {
                    &r.issue
                })
                .clicked();
        });
        preview |= symbol(ui, "eye", "試排這一件").clicked();
        if active {
            self.work.proof.active = Some(i);
            if self.ctl.preview.as_ref().is_some_and(|p| p.0 != i) {
                self.ctl.preview = None;
            }
        }
        if touched {
            r.issue.clear();
            self.ctl.preview = None;
        }
        preview
    }
    pub(super) fn screenshot_fixture(&mut self) {
        if std::env::var_os("STITCH_UI_CHECK").is_none() {
            return;
        }
        let Ok(scene) = std::env::var("STITCH_SCENE") else {
            return;
        };
        if let Ok(p) = Project::load(std::path::Path::new(if scene == "TURN15" {
            "work/Studio15/窄框箭頭.stitch"
        } else if matches!(scene.as_str(), "LOAD15" | "STOP15") {
            "work/Studio15/沿用已裝線.stitch"
        } else if scene == "BAND14" {
            "work/Studio14/跨物件筆畫.stitch"
        } else if scene == "BATCH14" {
            "work/Studio14/逐件配線.stitch"
        } else if scene == "FINE13" {
            "work/Studio13/01 方向標籤.stitch"
        } else if scene == "CLEAR13" {
            "work/Studio13/03 相鄰筆畫.stitch"
        } else if matches!(scene.as_str(), "SPLIT13" | "QUAD13") {
            "work/Studio13/05 彎角筆畫.stitch"
        } else if matches!(scene.as_str(), "RACK13" | "STOP13") {
            "work/Studio13/06 貼布工單.stitch"
        } else if scene == "ANGLE12" {
            "work/Studio12/01 長條標籤.stitch"
        } else if matches!(scene.as_str(), "WIDE12" | "SPLIT12" | "PHOTO12") {
            "work/Studio12/03 窄筆畫包針.stitch"
        } else if scene == "SWAP12" {
            "work/Studio12/06 五色換線.stitch"
        } else if scene == "STOP12" {
            "work/Studio12/07 貼布停機.stitch"
        } else if matches!(scene.as_str(), "RAMP11" | "PHOTO11" | "FONT11") {
            "work/Studio11/03 雙段包針.stitch"
        } else if scene == "FRAME11" {
            "work/Studio11/01 直式標籤.stitch"
        } else if scene == "NEST11" {
            "work/Studio11/05 巢狀輪廓.stitch"
        } else if scene == "RACK11" {
            "work/Studio11/07 同色異線.stitch"
        } else if matches!(scene.as_str(), "MULTI10" | "MATCH10" | "FIT10") {
            "work/Studio10/03 混合填繡.stitch"
        } else if scene == "HOLE10" {
            "work/Studio10/01 雙孔名牌.stitch"
        } else if scene == "RACK10" {
            "work/Studio10/06 相近線色.stitch"
        } else if matches!(scene.as_str(), "FILL9" | "MATCH9" | "PIVOT9") {
            "work/Studio09/01 往返填繡.stitch"
        } else if scene == "PATCH9" {
            "work/Studio09/03 閉合名牌.stitch"
        } else if scene == "RACK9" {
            "work/Studio09/05 三色山線.stitch"
        } else if matches!(scene.as_str(), "D" | "COL") {
            "work/Studio06/包針間距.stitch"
        } else if scene == "G" {
            "work/Studio06/向量文字.stitch"
        } else if scene == "F" {
            "work/Studio05/轉角比較.stitch"
        } else if scene == "X" {
            "work/Studio05/禁區攔截.stitch"
        } else if scene == "I" {
            "work/Studio05/山景明暗.stitch"
        } else if scene == "C" {
            "work/批次練習.stitch"
        } else if matches!(scene.as_str(), "T" | "O" | "P" | "V" | "B" | "BRAND") {
            "work/Studio03/三色走線練習.stitch"
        } else {
            "work/山海弧字.stitch"
        })) {
            self.nav.open = scene == "K" || scene == "L";
            if scene == "K" {
                self.nav.query = "針位".into();
            }
            self.nav.focus = scene == "Z";
            self.nav.guide = scene == "B";
            self.nav.files = scene == "J";
            self.nav.records = scene == "H";
            if scene == "S" {
                self.desk.design = 1;
            }
            self.p = p;
            self.p.sync_colors();
            self.ctl.review = matches!(scene.as_str(), "O" | "X" | "STOP12");
            if scene == "I" {
                let l = self.p.layers[0].clone();
                self.width = 60.;
                self.white = false;
                self.show_source(PathBuf::new(), l);
                self.bench.image_mode.mode = 4;
                self.bench.preview_options =
                    Some((self.bench.image_mode.clone(), self.image_options()));
            }
            if scene == "G" {
                self.desk.design = 1;
            }
            if scene == "D" {
                self.desk.design = 3;
                self.bench.density = true;
                self.bench.spacing = 1.2;
            }
            if scene == "F" {
                self.desk.design = 1;
            }
            self.desk.slot = 1;
            if scene == "T" {
                self.desk.chart = (0..5).map(Spool::new).collect();
            }
            self.desk.drawing = scene == "R";
            self.desk.line.smooth = true;
            self.desk.line.mode = 3;
            self.desk.line.corner = 2;
            self.desk.line.step = 0.8;
            if self.desk.drawing {
                self.desk.line.knots = vec![[-340, -185], [-140, -222], [140, -222], [340, -185]];
            }
            self.chosen = self.p.layers.len().saturating_sub(1);
            if scene == "B" {
                self.chosen = 1;
                self.desk.design = 1;
            }
            if scene == "P" || scene == "V" {
                self.chosen = 0;
                self.desk.design = if scene == "P" { 2 } else { 1 };
                self.bench.ops.mode = 9;
                self.bench.nodes = scene == "V";
                self.ctl.swatch = [88, 216, 188];
                self.zoom = 1.24;
            }
            if scene == "O" {
                self.p.profile.oval = true;
                self.p.profile.zones.push(vec![
                    [340, 30],
                    [400, 30],
                    [400, 115],
                    [350, 115],
                    [340, 80],
                ]);
                self.p.profile.inset = 2.;
                self.p.profile.fabric_mm = 0.4;
                self.p.profile.waste = 10.;
            }

            self.tab = match scene.as_str() {
                "C" | "RACK13" | "STOP13" | "BATCH14" | "LOAD15" | "STOP15" => 1,
                "T" | "BRAND" | "RACK9" | "RACK10" | "RACK11" | "SWAP12" => 3,
                "R" => 4,
                "E" | "H" => 2,
                _ => 0,
            };
            match scene.as_str() {
                "TURN15" => {
                    self.desk.design = 1;
                    self.bench.review = Some(assist::Review::angles(self.p.refine_tenths(
                        &[0],
                        [77., 25.],
                        12.,
                        4,
                        true,
                        true,
                        false,
                    )));
                }
                "LOAD15" | "STOP15" => {
                    let mut d = OrderDialog::new(&self.bench);
                    d.opts.split = true;
                    d.opts.rules.fixed = true;
                    d.opts.stock = Some(
                        stitch_design::matching::rack(
                            &std::fs::read("work/Studio15/Loaded.csv").unwrap(),
                        )
                        .unwrap(),
                    );
                    d.opts.stops = sheet::applique_stops(&self.p.layers);
                    d.pack = Some(self.p.work_order(FONT, true, &d.opts, |_| Ok(())).unwrap());
                    if scene == "STOP15" {
                        d.reviewed = vec![true, true, false, false];
                        d.current = 2;
                    }
                    self.bench.order = Some(d);
                }
                "FINE13" => {
                    self.desk.design = 1;
                    self.bench.review = Some(assist::Review::angles(self.p.search_angles(
                        &[0],
                        [80., 60.],
                        30.,
                        4,
                        true,
                        true,
                        false,
                        Some(7),
                    )));
                }
                "CLEAR13" | "BAND14" => {
                    self.chosen = 0;
                    self.desk.design = 3;
                    self.bench.review = Some(assist::Review::clearance_demo(&self.p));
                }
                "SPLIT13" => {
                    self.desk.design = 3;
                    self.bench.review = Some(assist::Review::split_demo(&self.p.layers[0]));
                }
                "QUAD13" => {
                    use stitch_design::matching::*;
                    let root = std::path::Path::new("work/Studio13");
                    self.nav.files = true;
                    self.bench.comparison = Some(picker::Picker::with_photo(
                        Comparison::scan(
                            root.join("示範檔頭.PXP"),
                            vec![root.join("QUAD13.DST"), root.join("FINE13.DST")],
                        )
                        .unwrap(),
                        Photo::open(root.join("斜拍字卡.png")).unwrap(),
                        PhotoOptions {
                            quad: Some([[0.25, 0.1], [0.75, 0.1], [0.9, 0.9], [0.1, 0.9]]),
                            aspect: 1.5,
                            ..Default::default()
                        },
                    ));
                }
                "RACK13" | "STOP13" | "BATCH14" => {
                    let mut d = OrderDialog::new(&self.bench);
                    d.opts.stops = sheet::applique_stops(&self.p.layers);
                    if scene == "RACK13" || scene == "BATCH14" {
                        d.opts.split = scene == "BATCH14";
                        d.opts.rules.fixed = d.opts.split;
                        d.opts.stock = Some(
                            stitch_design::matching::rack(
                                stitch_design::matching::THREAD_SAMPLE.as_bytes(),
                            )
                            .unwrap(),
                        );
                        d.pack = Some(self.p.work_order(FONT, true, &d.opts, |_| Ok(())).unwrap());
                    }
                    self.bench.order = Some(d);
                }
                "ANGLE12" => {
                    self.desk.design = 1;
                    let v = self.p.fit_angles(&[0], [80., 80.], 0., 4, true, true, true);
                    self.bench.review = Some(assist::Review::angles(v));
                }
                "WIDE12" => {
                    self.desk.design = 3;
                    self.bench.review = Some(assist::Review::width_demo(&self.p.layers[0]));
                }
                "SPLIT12" => {
                    self.desk.design = 3;
                    self.bench.review = Some(assist::Review::split_demo(&self.p.layers[0]));
                }
                "PHOTO12" => {
                    use stitch_design::matching::*;
                    self.nav.files = true;
                    let root = std::path::Path::new("work/Studio12");
                    let files = ["FRAME12.DST", "STROKE.DST"].map(|s| root.join(s)).to_vec();
                    self.bench.comparison = Some(picker::Picker::with_photo(
                        Comparison::scan(root.join("示範檔頭.PXP"), files).unwrap(),
                        Photo::open(root.join("傾斜翻拍.png")).unwrap(),
                        PhotoOptions {
                            turn: 9.,
                            crop: [0.15, 0.24, 0.85, 0.96],
                            ..Default::default()
                        },
                    ));
                }
                "SWAP12" => {
                    let raw = std::fs::read("work/Studio12/Needles.csv").unwrap();
                    self.bench.review = Some(assist::Review::rethread_demo(
                        stitch_design::matching::rack(&raw).unwrap(),
                        &self.p.schedule(&self.p.layers),
                        8.,
                    ));
                }
                "STOP12" => {
                    self.confirmed = true;
                    self.bench.stops = vec![true; 2];
                    self.bench.tasks = vec![1, 2];
                }
                "FRAME11" => {
                    self.desk.design = 1;
                    self.bench.review = Some(assist::Review::fit(self.p.fit_frame(
                        &[0],
                        [60., 30.],
                        0.,
                        4,
                        true,
                        true,
                    )));
                }
                "RAMP11" => {
                    self.desk.design = 3;
                    self.bench.review = Some(assist::Review::gradient_demo(&self.p.layers[0]));
                }
                "NEST11" => {
                    self.desk.design = 1;
                    self.desk.multi = (0..4).collect();
                    self.bench.nested = true;
                    self.bench.review = Some(assist::Review::applique(
                        self.bench
                            .applique
                            .make_contours(&self.p, &[0, 1, 2, 3], true),
                    ));
                }
                "PHOTO11" => {
                    self.nav.files = true;
                    let root = std::path::Path::new("work/Studio11");
                    let files = ["BANDS.DST", "INSERT.DST"].map(|s| root.join(s)).to_vec();
                    let mut cmp =
                        stitch_design::matching::Comparison::scan(root.join("示範檔頭.PXP"), files)
                            .unwrap();
                    cmp.use_photo(root.join("原稿輪廓.png"), false, 150)
                        .unwrap();
                    self.bench.comparison = Some(picker::Picker::fixture(cmp));
                }
                "FONT11" => {
                    self.nav.files = true;
                    let root = std::path::Path::new("work/Studio11");
                    self.bench.merge = Some((
                        stitch_design::glyph::FontMerge::open(
                            &root.join("主字庫.stitchfont"),
                            &root.join("補充字庫.stitchfont"),
                        )
                        .unwrap(),
                        0,
                    ));
                }
                "RACK11" => {
                    use stitch_design::matching::*;
                    let stock = rack(&std::fs::read("work/Studio11/Needles.csv").unwrap()).unwrap();
                    self.bench.review = Some(assist::Review::rack(
                        rack_match(&self.p, &stock).unwrap(),
                        stock,
                    ));
                }
                "HOLE10" => {
                    self.desk.design = 1;
                    self.desk.multi = (0..3).collect();
                    self.bench.review = Some(assist::Review::applique(
                        self.bench.applique.make_set(&self.p, &[0, 1, 2]),
                    ));
                }
                "MULTI10" => {
                    self.desk.design = 3;
                    self.bench.review = Some(assist::Review::fills(&self.p.layers[0]));
                }
                "FIT10" => {
                    self.desk.design = 1;
                    self.bench.review = Some(assist::Review::fit(
                        self.p
                            .fit_sewn(&[0], [46., 22.], 12., 4, true, true)
                            .map(|(p, z)| {
                                (
                                    p,
                                    format!("可用 46.0 × 22.0 mm · 等比 {:.1}% · 12.0°", 100. * z),
                                )
                            }),
                    ));
                }
                "MATCH10" => {
                    self.nav.files = true;
                    let root = std::path::Path::new("work/Studio10");
                    let files = ["DUO.DST", "HOLE10.DST"].map(|f| root.join(f)).to_vec();
                    self.bench.comparison = Some(picker::Picker::fixture(
                        stitch_design::matching::Comparison::scan(root.join("側放縮圖.PFD"), files)
                            .unwrap(),
                    ));
                }
                "DST19" => {
                    let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 90 60' width='90mm' height='60mm'><path fill='#2f7f86' d='M30 4Q58 28 30 56Q2 28 30 4Z'/><circle cx='30' cy='28' r='8' fill='#e0a020'/><path fill='#c0503c' d='M62 8H86V13H62ZM62 44C68 34 80 34 86 46L82 48C78 40 70 40 66 48Z'/><path fill='none' stroke='#303a48' stroke-width='.3' d='M60 30L66 22L72 30L78 22L84 30'/></svg>";
                    let full = Layer::svg("圖", svg.into()).unwrap();
                    let data = encode(&full.points, "SAMPLE", 4).unwrap();
                    let mut l = Layer::new("SAMPLE.DST", read(&data).unwrap().points);
                    l.inks = full.inks.clone();
                    l.original = Some(data);
                    self.p.layers = vec![l];
                    self.chosen = 0;
                    self.p.sync_colors();
                    self.desk.design = 3;
                }
                "PATCH9" => {
                    self.desk.design = 1;
                    self.bench.review = Some(assist::Review::applique(
                        self.bench.applique.make(&self.p, 0),
                    ));
                }
                "RACK9" | "RACK10" => {
                    use stitch_design::matching::*;
                    let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
                    self.bench.review = Some(assist::Review::rack(
                        rack_match(&self.p, &stock).unwrap(),
                        stock,
                    ));
                }
                "PIVOT9" => {
                    self.desk.design = 1;
                    self.bench.pivot = 0;
                }
                "FILL9" => {
                    self.desk.design = 3;
                    let l = &self.p.layers[0];
                    let r = l.runs_for_edit()[0].clone();
                    let next = stitch_design::fabric::Rows::detect(&l.points[r.clone()])
                        .unwrap()
                        .rebuild(0.4, 2., true)
                        .unwrap();
                    self.bench.review = Some(assist::Review::fill(
                        self.p
                            .checked_patch(0, l.patch(r, &next).unwrap())
                            .map(|p| (p, "17 → 21 列 · 實際 0.40 mm · 起訖固定".into())),
                    ));
                }
                "MATCH9" => {
                    self.nav.files = true;
                    let root = std::path::Path::new("work/Studio09");
                    let files = ["GRID.DST", "PEAKS.DST", "EDGE.DST"]
                        .map(|s| root.join(s))
                        .to_vec();
                    self.bench.comparison = Some(picker::Picker::fixture(
                        stitch_design::matching::Comparison::scan(root.join("示範縮圖.PFD"), files)
                            .unwrap(),
                    ));
                }
                "BRAND" => {
                    self.bench.review = Some(assist::Review::color(self.p.match_brand(0).unwrap()))
                }
                "COL" => {
                    self.desk.design = 3;
                    self.bench.review = Some(assist::Review::columns(&self.p.layers[self.chosen]));
                }
                "SIZE" => {
                    self.desk.design = 1;
                    let mut next = self.p.clone();
                    next.reshape(&[self.chosen], [1.2, 1.2], 15., true, true)
                        .unwrap();
                    self.bench.review = Some(assist::Review::change("尺寸與針數試算", Ok(next)));
                }
                "AIM19" | "BEND19" | "ENDS19" | "CUT19" | "TEXT19" => {
                    let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 90 60' width='90mm' height='60mm'><path fill='#c0503c' d='M28 4C10 4 2 18 2 30S12 56 28 56 50 44 50 30 44 4 28 4Z'/><path fill='#2f7f86' d='M58 8H88V52H58Z'/></svg>";
                    self.p.layers = vec![Layer::svg("葉片", svg.into()).unwrap()];
                    self.chosen = 0;
                    if scene == "TEXT19" {
                        self.p.layers = vec![lettering("山海", &self.p.style, TC).unwrap()];
                    }
                    self.p.sync_colors();
                    if scene == "BEND19" {
                        let line = [[-430., 120.], [-160., -140.], [100., 120.]]
                            .map(|[x, y]| zigzag_core::geom::P::new(x, y));
                        let l = self.p.layers[0].steer(0, false, &line).unwrap();
                        self.p.replace(0, l);
                    }
                    self.desk.design = 2;
                    self.take(match scene.as_str() {
                        "ENDS19" => aid::Tool::Ends,
                        "CUT19" | "TEXT19" => aid::Tool::Cut,
                        _ => aid::Tool::Aim,
                    });
                }
                "SAM" => {
                    self.nav.files = true;
                    let style = stitch_design::model::Style::default();
                    let mut first = lettering("山", &style, TC).unwrap();
                    let second = lettering("海", &style, TC).unwrap();
                    let last = *first.points.last().unwrap();
                    first.points.push(Point::new(last.x, last.y, Kind::Color));
                    first.points.extend(second.points.into_iter().map(|mut p| {
                        p.x += 200;
                        p
                    }));
                    first.source = None;
                    first.recipe = None;
                    self.bench.review = Some(assist::Review::sampler(&first));
                    self.chosen = 0;
                    self.p.layers = vec![first];
                    self.p.sync_colors();
                }
                _ => {}
            }
            if self.tab == 2 {
                self.ctl.last_tab = 2;
                self.progress = 0.65;
                if let Ok(v) =
                    route(&self.p.layers, &self.p.profile).and_then(|v| expand(&v, self.p.trim))
                {
                    self.pause_at_cursor(v.len());
                }
            }
            if self.tab == 1
                && let Some(r) = self.p.rows.first()
                && let Ok((b, _)) = self.p.compose(r, TC)
            {
                self.ctl.inks = self.row_inks(0);
                self.ctl.preview = Some((0, read(&b).unwrap().points));
            }
        }
    }
}

#[test]
fn playback_and_source_cursor() {
    let mut app = Studio::new();
    app.tab = 2;
    app.p.layers = vec![Layer::new(
        "測試",
        vec![
            Point::new(5, 0, Kind::Jump),
            Point::new(5, 0, Kind::Sew),
            Point::new(15, 0, Kind::Sew),
        ],
    )];
    let v = expand(&route(&app.p.layers, &app.p.profile).unwrap(), app.p.trim).unwrap();
    let i = (0..v.len())
        .find(|&i| app.p.source_at(i) == Some((0, 2)))
        .unwrap();
    app.progress = (i + 1) as f32 / v.len() as f32;
    app.play = true;
    app.pause_at_cursor(v.len());
    assert!(!app.play && !app.ctl.automatic);
    assert_eq!(app.point, 2);
    app.progress = 1.;
    app.pause_at_cursor(v.len());
    assert!(app.ctl.automatic);
    app.locate(i, v.len());
    assert!(!app.ctl.automatic);
}

#[test]
fn flow_follows_every_edit() {
    use stitch_design::production::Link;
    type Change = fn(&mut Studio);
    let changes: [(&str, Change); 14] = [
        ("start", |_| {}),
        ("move a stitch", |a| a.p.layers[0].points[1].x += 7),
        ("move an object", |a| a.p.layers[1].x -= 45),
        ("add a stitch", |a| {
            a.p.layers[0].points.push(Point::new(3, 3, Kind::Sew))
        }),
        ("reorder", |a| a.p.move_order(&[1, 0]).unwrap()),
        ("change colour", |a| a.p.layers[1].color = true),
        ("link", |a| a.p.layers[1].link = Link::Jump),
        ("thread", |a| a.p.layers[0].inks[0].needle = 5),
        ("turn", |a| a.p.profile.angle = 1),
        ("mirror", |a| a.p.profile.mirror_x = true),
        ("offset", |a| a.p.profile.offset = [12, -8]),
        ("trim", |a| a.p.trim = 6),
        ("break it", |a| a.p.layers[0].x = 20000),
        ("remove", |a| drop(a.p.layers.remove(0))),
    ];
    let square = |k: i32| {
        let at = [(0, 0), (k, 0), (k, k), (0, k)];
        at.map(|(x, y)| Point::new(x, y, Kind::Sew)).to_vec()
    };
    let text = |v: &Result<Vec<Point>>| match v {
        Ok(v) => format!("{v:?}"),
        Err(e) => format!("{e:#}"),
    };
    // One mode at a time, as switching between them always computes anew.
    for planned in [false, true] {
        let mut app = Studio::new();
        app.p.layers = vec![Layer::new("甲", square(40)), Layer::new("乙", square(25))];
        app.p.layers[1].x = 300;
        app.p.sync_colors();
        for (name, change) in changes {
            change(&mut app);
            let direct = if planned {
                app.p.planned(&app.p.layers)
            } else {
                route(&app.p.layers, &app.p.profile)
            }
            .and_then(|v| expand(&v, app.p.trim));
            let kept = app.flow(planned);
            assert_eq!(text(&kept), text(&direct), "{name}, planned {planned}");
            assert!(Rc::ptr_eq(&kept, &app.flow(planned)), "{name} runs twice");
        }
        let direct = route(&app.p.layers, &app.p.profile).and_then(|v| expand(&v, app.p.trim));
        assert_eq!(text(&app.flow(false)), text(&direct));
    }
}

#[derive(Default)]
pub(super) struct OrderDialog {
    reviewed: Vec<bool>,
    current: usize,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) opts: batch::OrderOptions,
    waiting: Option<std::sync::mpsc::Receiver<Result<batch::OrderPack>>>,
    pack: Option<batch::OrderPack>,
    err: String,
}
impl OrderDialog {
    pub(super) fn new(b: &workshop::Bench) -> Self {
        let stops = b
            .stops
            .iter()
            .zip(&b.tasks)
            .enumerate()
            .filter_map(|(i, (&s, &t))| s.then_some((i + 1, t)))
            .collect();
        Self {
            opts: batch::OrderOptions {
                limit: 8.,
                stops,
                ..Default::default()
            },
            ..Default::default()
        }
    }
}
impl Studio {
    pub(super) fn order_dialog(&mut self, ctx: &eg::Context) -> bool {
        use std::sync::mpsc::{TryRecvError, channel};
        use stitch_design::matching::rack;
        let Some(mut d) = self.bench.order.take() else {
            return false;
        };
        if let Some(rx) = &d.waiting {
            match rx.try_recv() {
                Ok(result) => {
                    d.waiting = None;
                    match result {
                        Ok(p) => d.pack = Some(p),
                        Err(e) => d.err = format!("{e:#}"),
                    }
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80))
                }
                Err(_) => {
                    d.waiting = None;
                    d.err = "產生工單中斷".into();
                }
            }
        }
        let mut save = false;
        let close = dialog(
            ctx,
            "batch-rack",
            "整批換線與停機表",
            "取消並返回",
            560.,
            |ui| {
                if d.waiting.is_some() {
                    ui.spinner();
                    note(ui, "正在核對勾選列與產生工單…");
                    return;
                }
                if d.pack.is_some() && ui.button("返回調整配線與步驟").clicked() {
                    d.pack = None;
                    d.reviewed.clear();
                    d.current = 0;
                    d.err.clear();
                }
                let opts = &mut d.opts;
                if d.pack.is_none() {
                    let mut changed = false;
                    card(ui, |ui| {
                        head(
                            ui,
                            &format!(
                                "勾選 {} 筆 · {}",
                                self.p.rows.iter().filter(|r| r.selected).count(),
                                if self.strict {
                                    "異常整批暫停"
                                } else {
                                    "略過異常"
                                }
                            ),
                        );
                        acts(ui, |ui| {
                            if ui.button("讀取機台針位 CSV").clicked()
                                && let Some(path) =
                                    FileDialog::new().add_filter("CSV", &["csv"]).pick_file()
                            {
                                let load = || -> Result<_> {
                                    anyhow::ensure!(
                                        std::fs::metadata(&path)?.len() <= 64000,
                                        "針位表過大"
                                    );
                                    rack(&std::fs::read(path)?)
                                };
                                d.pack = None;
                                match load() {
                                    Ok(v) => {
                                        opts.stock = Some(v);
                                        changed = true;
                                    }
                                    Err(e) => {
                                        opts.stock = None;
                                        d.err = e.to_string();
                                    }
                                }
                            }
                            if opts.stock.is_some() && ui.button("移除針位表").clicked() {
                                opts.stock = None;
                                changed = true;
                            }
                        });
                        if let Some(stock) = &opts.stock {
                            small(ui, format!("已裝 {} 支 · 每批最多 15 針", stock.len()));
                            changed |=
                                switch(ui, &mut opts.split, "針位不足或衝突時自動分批").changed();
                            if opts.split {
                                changed |=
                                    check(ui, &mut opts.keep_order, "維持名單順序").changed();
                                if !opts.keep_order {
                                    small(
                                        ui,
                                        "比較名單順序、同色集中、已裝線優先。先比裝換支數，再比批數。",
                                    );
                                }
                            }
                            changed |= num(ui, "色差上限", &mut opts.limit, 0., 100., 0.5, "");
                            acts(ui, |ui| {
                                changed |= check(ui, &mut opts.rules.material, "同材質").changed();
                                changed |= check(ui, &mut opts.rules.weight, "同粗細").changed();
                                changed |= check(ui, &mut opts.rules.fixed, "固定原針位").changed();
                            });
                        } else {
                            note(ui, "未讀取針位表時，沿用作品線色與針位。");
                        }
                    });
                    card(ui, |ui| {
                        head(ui, "每件停機位置");
                        acts(ui, |ui| {
                            if ui.button("依貼布段落帶入").clicked() {
                                opts.stops = sheet::applique_stops(&self.p.layers);
                                changed = true;
                            }
                            if ui.button("清空步驟").clicked() {
                                opts.stops.clear();
                                changed = true;
                            }
                        });
                        let n = self
                            .p
                            .schedule(&self.p.layers)
                            .len()
                            .saturating_sub(usize::from(!self.p.profile.batch_change));
                        if n == 0 {
                            note(ui, "沒有可停機的換色點。");
                        }
                        ScrollArea::vertical()
                            .id_salt("batchStops")
                            .max_height(3.5 * LINE)
                            .show_rows(ui, LINE, n, |ui, rows| {
                                for k in rows {
                                    ui.horizontal(|ui| {
                                        let i = k + 1;
                                        let mut on = opts.stops.iter().any(|s| s.0 == i);
                                        if check(ui, &mut on, &format!("第 {i} 色段後")).changed()
                                        {
                                            opts.stops.retain(|s| s.0 != i);
                                            if on {
                                                opts.stops.push((i, 0));
                                                opts.stops.sort_unstable();
                                            }
                                            changed = true;
                                        }
                                        if let Some((_, action)) =
                                            opts.stops.iter_mut().find(|s| s.0 == i)
                                        {
                                            ComboBox::from_id_salt(("task", i))
                                                .selected_text(sheet::TASKS[*action].0)
                                                .show_ui(ui, |ui| {
                                                    for (j, t) in sheet::TASKS.iter().enumerate() {
                                                        changed |= ui
                                                            .selectable_value(action, j, t.0)
                                                            .changed();
                                                    }
                                                });
                                        }
                                    });
                                }
                            });
                        note(ui, "勾選後每件附步驟表。DST 只記錄換色，停機請在面板設定。");
                    });
                    if changed {
                        d.pack = None;
                        d.current = 0;
                        d.err.clear();
                    }
                }
                if let Some(p) = &d.pack {
                    card(ui, |ui| {
                        head(
                            ui,
                            &format!(
                                "工單 {} 件 · 略過 {} 件 · 步驟表 {} 份",
                                p.count,
                                p.skipped,
                                if opts.stops.is_empty() { 0 } else { p.count }
                            ),
                        );
                        if let Some((base, batches)) = p.original_cost {
                            let total: usize = p.rounds.iter().map(|r| r.rack.swaps.len()).sum();
                            note(
                                ui,
                                format!(
                                    "{} · {} 批裝換 {total} 支 · 原順序 {batches} 批裝換 {base} 支",
                                    p.arrangement,
                                    p.rounds.len()
                                ),
                            );
                            small(
                                ui,
                                if opts.stops.is_empty() {
                                    "按批號裝線，順序見 Setup/Batches.csv。"
                                } else {
                                    "裝線順序見 Setup/Batches.csv，停機順序見 StopSchedule.csv。"
                                },
                            );
                        }
                        if !p.skipped_rows.is_empty() {
                            ScrollArea::vertical()
                                .id_salt("failedOrders")
                                .max_height(2. * LINE)
                                .show(ui, |ui| {
                                    for reason in &p.skipped_rows {
                                        caution(ui, reason);
                                    }
                                });
                        }
                        if !opts.stops.is_empty() || !p.rounds.is_empty() {
                            d.reviewed.resize(p.previews.len(), false);
                            let row_height = LINE + ui.spacing().item_spacing.y;
                            let mut offset = None;
                            ui.horizontal(|ui| {
                                let done = d.reviewed.iter().filter(|&&x| x).count();
                                ui.label(format!("已核對 {done} / {}", p.count));
                                ui.add(
                                    ProgressBar::new(done as f32 / p.count as f32)
                                        .desired_width(112.)
                                        .desired_height(7.),
                                );
                                if ui
                                    .add_enabled(done < p.count, Button::new("下一件未核對"))
                                    .clicked()
                                {
                                    let next = (1..=p.count)
                                        .map(|n| (d.current + n) % p.count)
                                        .find(|&i| !d.reviewed[i])
                                        .unwrap();
                                    d.current = next;
                                    offset = Some(next as f32 * row_height);
                                }
                            });
                            let mut list = ScrollArea::vertical()
                                .id_salt("jobList")
                                .max_height(4. * row_height);
                            if let Some(y) = offset {
                                list = list.vertical_scroll_offset(y);
                            }
                            list.show_rows(ui, LINE, p.previews.len(), |ui, rows| {
                                for i in rows {
                                    let job = &p.previews[i];
                                    let label = format!(
                                        "{}　名單第 {} 列{}",
                                        job.code,
                                        job.line,
                                        if d.reviewed[i] { " · 已核對" } else { "" }
                                    );
                                    let batch = job
                                        .round
                                        .map_or(String::new(), |n| format!("第 {n} 批 · "));
                                    if item(
                                        ui,
                                        None,
                                        &label,
                                        &format!("{batch}{} 針", job.stitches),
                                        d.current == i,
                                    )
                                    .clicked()
                                    {
                                        d.current = i;
                                    }
                                }
                            });
                            let job = &p.previews[d.current];
                            if !job.stops.is_empty() {
                                if p.original_cost.is_none() {
                                    small(
                                        ui,
                                        "整批停機順序見 StopSchedule.csv，累計針數逐件重算。",
                                    );
                                }
                                head(
                                    ui,
                                    &format!("{} · 面板停機 {} 次", job.code, job.stops.len()),
                                );
                                ScrollArea::vertical()
                                    .id_salt(("jobStops", d.current))
                                    .max_height(3. * LINE)
                                    .show(ui, |ui| {
                                        for stop in &job.stops {
                                            let next = if stop.needle == 0 {
                                                "未指定針位".into()
                                            } else {
                                                format!("針 {}", stop.needle)
                                            };
                                            ui.label(format!(
                                                "第 {} 色段後 · {} · 累計 {} 針 · 接續 {next} {}",
                                                stop.after,
                                                sheet::TASKS[stop.task].0,
                                                stop.cumulative,
                                                stop.rgb
                                            ));
                                        }
                                    });
                            }
                        }
                        let round = p.previews[d.current]
                            .round
                            .and_then(|k| p.rounds.get(k - 1));
                        if let Some(plan) = p.plan.as_ref().or_else(|| round.map(|r| &r.rack)) {
                            note(
                                ui,
                                if let Some(r) = round {
                                    format!(
                                        "第 {} 批 · {} 件 · 開批前裝換 {} 支",
                                        p.previews[d.current].round.unwrap(),
                                        r.rows.len(),
                                        plan.swaps.len()
                                    )
                                } else {
                                    format!("整批最少裝換 {} 支 · 含空針位裝線", plan.swaps.len())
                                },
                            );
                            ScrollArea::vertical()
                                .id_salt(("batchSwaps", p.previews[d.current].round))
                                .max_height(3. * LINE)
                                .show(ui, |ui| {
                                    for s in &plan.swaps {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(format!("針 {:02}", s.needle));
                                            let chip = |ui: &mut Ui, t: &Spool| {
                                                let [r, g, b] = t.rgb;
                                                let (rect, _) = ui.allocate_exact_size(
                                                    vec2(16., 16.),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect(
                                                    rect,
                                                    4,
                                                    Color32::from_rgb(r, g, b),
                                                    Stroke::new(1_f32, look(ui).off),
                                                    StrokeKind::Inside,
                                                );
                                                ui.label(t.hex()).on_hover_text(format!(
                                                    "{} {} {}",
                                                    t.brand, t.code, t.name
                                                ));
                                            };
                                            if let Some(old) = &s.old {
                                                chip(ui, old);
                                            } else {
                                                ui.label("空位");
                                            }
                                            ui.label("→");
                                            chip(ui, &s.new);
                                            small(
                                                ui,
                                                format!(
                                                    "{} {} {}",
                                                    s.new.name, s.new.material, s.new.weight
                                                ),
                                            );
                                        });
                                    }
                                });
                        }
                    });
                }
                if !d.err.is_empty() {
                    caution(ui, &d.err);
                }
                dock(ui, |ui| {
                    if let Some(p) = &d.pack {
                        if !d.reviewed.is_empty() {
                            let job = &p.previews[d.current];
                            check(
                                ui,
                                &mut d.reviewed[d.current],
                                &format!("{} 已核對 · 僅本次試算", job.code),
                            )
                            .on_hover_text(
                                "返回調整或關閉會清除勾選。這不會標記送出，也不控制機台。",
                            );
                        }
                        save = primary(ui, "另存工單 ZIP");
                    } else if primary(ui, "試算整批工單") {
                        if self.p.custom && self.font.is_none() {
                            d.err = "請先指定外加字型".into();
                            return;
                        }
                        let p = self.p.clone();
                        let font = if p.custom { self.font.clone() } else { None };
                        let strict = self.strict;
                        let settings = opts.clone();
                        let cancel = d.cancel.clone();
                        let (tx, rx) = channel();
                        d.waiting = Some(rx);
                        d.err.clear();
                        std::thread::spawn(move || {
                            let _ = tx.send(p.work_order(
                                font.as_deref().unwrap_or(FONT),
                                strict,
                                &settings,
                                |_| {
                                    anyhow::ensure!(
                                        !cancel.load(std::sync::atomic::Ordering::Relaxed),
                                        "已取消試算"
                                    );
                                    Ok(())
                                },
                            ));
                        });
                    }
                    small(ui, "請在面板設定停機。工單含姓名，請存至私人資料夾。");
                });
            },
        );
        if save
            && let Some(pack) = &d.pack
            && let Some(path) = FileDialog::new().set_file_name("Orders.zip").save_file()
        {
            match save_picked(&path, "zip", &pack.zip) {
                Ok(()) => {
                    self.status = "已另存整批工單".into();
                    return true;
                }
                Err(e) => d.err = e.to_string(),
            }
        }
        if close {
            d.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        } else {
            self.bench.order = Some(d);
        }
        true
    }
}

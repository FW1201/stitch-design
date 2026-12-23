use super::*;
use stitch_design::edit::{Edit, warnings};
impl Studio {
    pub(super) fn workspace(&mut self, ctx: &eg::Context) {
        self.sidebar(ctx);
        self.theme(ctx);
        let review = self.ctl.review;
        let focus = self.nav.focus && self.tab == 0 && !review;
        let surface = ctx.style().visuals.panel_fill;
        let frame = || frame(surface);
        if review || self.tab == 3 {
            SidePanel::left("navigator")
                .exact_width(if review { 286. } else { 322. })
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .id_salt(("nav", self.tab, review))
                        .show(ui, |ui| {
                            if review {
                                self.machine(ui)
                            } else {
                                self.color_list(ui)
                            }
                        });
                });
        }
        self.p.sync_colors();
        let points = if review {
            self.p.planned(&self.p.layers)
        } else {
            route(&self.p.layers, &self.p.profile)
        }
        .and_then(|p| expand(&p, self.p.trim));
        if !focus && (review || self.tab != 3) {
            SidePanel::right("properties")
                .exact_width(if review {
                    302.
                } else if self.tab == 1 {
                    (ctx.content_rect().width() * 0.33).clamp(308., 420.)
                } else {
                    318.
                })
                .resizable(false)
                .frame(frame())
                .show(ctx, |ui| {
                    ScrollArea::vertical()
                        .id_salt((
                            "inspect",
                            self.tab,
                            self.ctl.review,
                            self.nav.files,
                            self.desk.design,
                            self.nav.records,
                        ))
                        .show(ui, |ui| {
                            if self.ctl.review {
                                self.output(ui, &points);
                            } else {
                                match self.tab {
                                    0 => {
                                        if self.nav.files {
                                            self.files(ui);
                                            return;
                                        }
                                        let repair =
                                            self.p.layers.get(self.chosen).is_some_and(|l| {
                                                l.source.is_none()
                                                    && (l.original.is_some() || l.modified)
                                                    && !l.locked
                                            });
                                        if repair {
                                            ui.horizontal(|ui| {
                                                ui.selectable_value(
                                                    &mut self.desk.design,
                                                    1,
                                                    "尺寸與方向",
                                                );
                                                ui.selectable_value(
                                                    &mut self.desk.design,
                                                    3,
                                                    "重建 DST",
                                                );
                                            });
                                        } else if self.desk.design == 3 {
                                            self.desk.design = 1;
                                        }
                                        if self.desk.design == 0 {
                                            self.tools(ui)
                                        } else {
                                            if self.desk.design == 1 {
                                                self.properties(ui);
                                            }
                                            if self.desk.design == 1 {
                                                ui.collapsing(
                                                    "輪廓、節點與特殊工法",
                                                    |ui| self.workshop(ui),
                                                );
                                            } else {
                                                self.workshop(ui);
                                            }
                                            if self.desk.design == 1
                                                && self
                                                    .p
                                                    .layers
                                                    .get(self.chosen)
                                                    .is_some_and(|l| !l.locked)
                                            {
                                                self.nodes(ui);
                                            }
                                        }
                                    }
                                    1 => self.batch_panel(ui),
                                    4 => {
                                        ui.horizontal(|ui| {
                                            ui.selectable_value(
                                                &mut self.nav.connections,
                                                false,
                                                "手畫走線",
                                            );
                                            ui.selectable_value(
                                                &mut self.nav.connections,
                                                true,
                                                "物件間接線",
                                            );
                                        });
                                        if self.nav.connections {
                                            self.route_list(ui)
                                        } else {
                                            self.line_editor(ui)
                                        }
                                    }
                                    _ => {
                                        ui.horizontal(|ui| {
                                            ui.selectable_value(
                                                &mut self.nav.records,
                                                false,
                                                "定位與修整",
                                            );
                                            ui.selectable_value(
                                                &mut self.nav.records,
                                                true,
                                                "指令清單",
                                            );
                                        });
                                        if self.nav.records {
                                            self.records(ui)
                                        } else {
                                            self.inspect(ui, points.as_deref().unwrap_or_default())
                                        }
                                    }
                                }
                            }
                        });
                });
        }
        if self.tab == 2 && !review {
            TopBottomPanel::bottom("sequence")
                .frame(frame())
                .show(ctx, |ui| {
                    self.timeline(ui, points.as_deref().unwrap_or_default());
                });
        }
        if !focus && self.tab == 3 && !review {
            TopBottomPanel::bottom("rail")
                .frame(frame())
                .show(ctx, |ui| self.rail(ui, &points));
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(if self.tab == 1 && !review {
                        Color32::from_rgb(240, 246, 249)
                    } else if self.tab == 2 && !review {
                        BG
                    } else if self.tab == 3 && !review {
                        Color32::from_rgb(245, 244, 250)
                    } else {
                        Color32::from_rgb(239, 244, 242)
                    })
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                if self.tab == 1 && review {
                    self.batch_review(ui)
                } else if self.tab == 1 {
                    self.table(ui)
                } else {
                    if let Err(e) = &points {
                        ui.colored_label(warn(ui), e.to_string());
                    }
                    self.canvas(ui, points.as_deref().unwrap_or_default());
                }
            });
        self.preview_dialogs(ctx)
    }
    fn preview_dialogs(&mut self, ctx: &eg::Context) {
        if let Some((path, pages)) = self.ctl.picker.take() {
            let mut open = true;
            let mut pick = None;
            eg::Window::new("選擇名單工作表")
                .open(&mut open)
                .show(ctx, |ui| {
                    for (i, name) in pages.iter().enumerate() {
                        if ui.button(name).clicked() {
                            pick = Some(i)
                        }
                    }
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
            eg::Window::new("描圖確認")
                .default_size(vec2(640., 560.))
                .open(&mut open)
                .show(ctx, |ui| {
                    if self.bench.thumbnail.is_none()
                        && let Ok(img) = zigzag_core::trace::Image::decode(
                            layer.raster.as_deref().unwrap_or_default(),
                        )
                    {
                        let (w, h) = img.size();
                        let color = ColorImage::from_rgba_unmultiplied(
                            [w as usize, h as usize],
                            img.rgba(),
                        );
                        self.bench.thumbnail =
                            Some(ctx.load_texture("原圖", color, TextureOptions::LINEAR));
                    }
                    ui.horizontal(|ui| {
                        if let Some(t) = &self.bench.thumbnail {
                            let target = t.size_vec2() * (86. / t.size_vec2().max_elem());
                            let r = ui.image((t.id(), target)).rect;
                            let [l, t, rgt, b] =
                                self.bench.image_mode.trim.map(|i| i as f32 / 100.);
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
                        }
                        ui.vertical(|ui| {
                            self.photo_tools(ui);
                        });
                    });
                    let opt = self.image_options();
                    let key = (self.bench.image_mode.clone(), opt);
                    let stale = self.bench.preview_options.as_ref() != Some(&key);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(rx) = &self.bench.tracing {
                            match rx.try_recv() {
                                Ok(Ok(l)) => {
                                    layer = l;
                                    self.bench.preview_error.clear();
                                    self.bench.tracing = None;
                                }
                                Ok(Err(msg)) => {
                                    self.bench.preview_error = msg;
                                    self.bench.tracing = None;
                                }
                                Err(std::sync::mpsc::TryRecvError::Empty) => {
                                    ui.spinner();
                                    ui.label("正在重算…");
                                    ctx.request_repaint_after(std::time::Duration::from_millis(
                                        100,
                                    ));
                                }
                                Err(_) => {
                                    self.bench.preview_error = "描圖中斷，請降低細節再試".into();
                                    self.bench.tracing = None;
                                }
                            }
                        }
                        if self.bench.tracing.is_none()
                            && (ui.button("重新描圖").clicked()
                                || self.bench.preview_options.is_none())
                        {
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
                        let ready = self.bench.tracing.is_none()
                            && self.bench.preview_options.as_ref() == Some(&key)
                            && self.bench.preview_error.is_empty()
                            && !layer.points.is_empty();
                        add = ui.add_enabled(ready, Button::new("加入目前預覽")).clicked();
                        if !ready && stale {
                            ui.colored_label(warn(ui), "參數已改，請重新描圖");
                        }
                        if !self.bench.preview_error.is_empty() {
                            ui.colored_label(warn(ui), &self.bench.preview_error);
                        }
                    });
                    if !self.bench.preview_error.is_empty() || self.bench.tracing.is_some() {
                        return;
                    }
                    let s = stats(&layer.points);
                    ui.label(format!(
                        "{} 色段　{} 針　{}",
                        s.changes + 1,
                        s.stitches,
                        layer.note
                    ));
                    if let Ok(v) = expand(&layer.points, self.p.trim) {
                        self.row_view = Some((0, vec![]));
                        self.canvas_with_ink(ui, &v, Some(&layer.inks));
                        self.row_view = None;
                    }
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
    fn nodes(&mut self, ui: &mut Ui) {
        let Some(l) = self.p.layers.get(self.chosen) else {
            return;
        };
        if l.source.is_none() {
            return;
        }
        if l.raster.is_some() && ui.button("用原圖重新描圖並新增").clicked() {
            self.show_source(PathBuf::new(), l.clone());
            return;
        }
        let mut edit = None;
        let mut restyle = false;
        ui.collapsing("向量節點與控制柄", |ui| {
            ui.small("編號由 1 開始。位移以毫米計，Y 正值向上。");
            for (text, value) in [
                ("圖形", &mut self.ctl.shape),
                ("輪廓", &mut self.ctl.subpath),
                ("節點", &mut self.ctl.node),
            ] {
                ui.horizontal(|ui| {
                    ui.label(text);
                    let mut n = *value + 1;
                    if val(ui, &mut n, 1, 100000, 0.2, "") {
                        *value = n - 1
                    }
                });
            }
            let c = &mut self.ctl;
            ui.horizontal(|ui| {
                val(ui, &mut c.dx, -500., 500., 0.1, " X");
                val(ui, &mut c.dy, -500., 500., 0.1, " Y");
            });
            ui.horizontal_wrapped(|ui| {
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
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut c.swatch);
                restyle = ui.button("套用上方針法及此線色").clicked();
            });
            if l.modified || l.recipe.is_some() {
                ui.checkbox(&mut c.overwrite, "轉輪廓重算，取代文字與手改針跡");
            }
        });
        if restyle || edit.is_some() {
            if (l.modified || l.recipe.is_some()) && !self.ctl.overwrite {
                self.status = "請確認取代此物件的手改針跡及文字設定".into();
                return;
            }
            let result = if restyle {
                l.redigitize(self.ctl.shape, &self.p.style, self.ctl.swatch)
            } else {
                l.edited(
                    self.ctl.shape,
                    self.ctl.subpath,
                    self.ctl.node,
                    edit.unwrap(),
                )
            };
            match result {
                Ok(mut next) => {
                    if restyle && next.parts() == 1 {
                        let mut s = Spool::new(0);
                        s.rgb = self.ctl.swatch;
                        s.name = "自訂".into();
                        next.inks = vec![s];
                        next.color = self.chosen > 0;
                    }
                    self.checkpoint();
                    self.p.layers[self.chosen] = next;
                    self.ctl.overwrite = false;
                    self.status = "已重算選定物件，其他物件保留".into()
                }
                Err(e) => self.status = format!("節點編輯失敗 · {e:#}"),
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
            [
                [103, 220, 205],
                [255, 165, 103],
                [155, 184, 255],
                [227, 157, 253],
                [239, 240, 214],
            ][i % 5],
        );
        Color32::from_rgb(r, g, b)
    }
    fn timeline(&mut self, ui: &mut Ui, v: &[Point]) {
        ui.horizontal(|ui| {
            ui.strong("色段時間軸");
            ui.small("點色段跳至起點　·　畫布可拖曳落針");
        });
        if v.is_empty() {
            ui.label("請先在圖文打版加入物件");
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
                    let ink = if c.r() as f32 * 0.3 + c.g() as f32 * 0.6 + c.b() as f32 * 0.1 > 145.
                    {
                        BG
                    } else {
                        Color32::WHITE
                    };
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
            self.chosen = layer;
            self.point = point;
            self.ctl.overwrite = false;
        } else {
            self.ctl.automatic = true;
            self.bench.link = self.p.link_at(at);
            if let Some(i) = self.bench.link {
                self.chosen = i;
                self.status = format!("自動接線 → 第 {} 件 · 可直接開啟走線設計", i + 1)
            } else {
                self.status = "結尾自動回原點".into()
            }
        }
        self.progress = ((at + 1) as f32 / total.max(1) as f32).min(1.);
    }
    fn inspect(&mut self, ui: &mut Ui, v: &[Point]) {
        title(ui, "逐針定位");
        if v.is_empty() {
            ui.label("請加入圖案或修正無效的針點");
            self.layer(ui);
            return;
        }
        let cur = (self.progress * v.len() as f32).round() as usize;
        ui.label(
            RichText::new(format!("{cur} / {}", v.len()))
                .size(23.)
                .color(ORANGE),
        );
        ui.horizontal(|ui| {
            if tool(ui, "prev", "前一針").clicked() {
                self.locate(cur.saturating_sub(2), v.len())
            }
            if tool(ui, "next", "後一針").clicked() {
                self.locate(cur.min(v.len() - 1), v.len())
            }
        });
        ui.horizontal(|ui| {
            ui.label("密度提示");
            val(ui, &mut self.ctl.jump_count, 2, 100, 0.2, " 針/mm²");
        });
        let issues = warnings(v, self.p.trim, self.ctl.jump_count);
        ui.strong(format!("定位提示　{} 處", issues.len()));
        if !issues.is_empty() {
            self.ctl.warning = self.ctl.warning.min(issues.len() - 1);
            ui.horizontal(|ui| {
                if ui.button("上一處").clicked() {
                    self.ctl.warning = self.ctl.warning.checked_sub(1).unwrap_or(issues.len() - 1);
                    self.locate(issues[self.ctl.warning].record - 1, v.len());
                }
                if ui.button("下一處").clicked() {
                    self.ctl.warning = (self.ctl.warning + 1) % issues.len();
                    self.locate(issues[self.ctl.warning].record - 1, v.len());
                }
            });
            let warn = &issues[self.ctl.warning];
            if ui
                .button(format!("#{}　{}", warn.record, warn.reason))
                .clicked()
            {
                self.locate(warn.record - 1, v.len())
            }
            ui.small(format!(
                "X {:.1}　Y {:.1} mm",
                warn.pos.0 as f32 / 10.,
                warn.pos.1 as f32 / 10.
            ));
        }
        ui.separator();
        ui.collapsing("編輯來源物件", |ui| {
            for (i, l) in self.p.layers.iter().enumerate() {
                if ui.selectable_value(&mut self.chosen, i, &l.name).clicked() {
                    self.point = 0;
                    self.ctl.automatic = false;
                    self.ctl.hotspot = None;
                    self.bench.link = None;
                    self.ctl.overwrite = false
                }
            }
        });
        if self.play {
            ui.small("暫停後即可編輯目前針點。");
        } else if self.ctl.automatic {
            if let Some(i) = self.bench.link {
                ui.label("自動接線，請到走線設定修改。");
                if ui.button(format!("編輯第 {} 件接線", i + 1)).clicked() {
                    self.chosen = i;
                    self.tab = 4;
                    self.nav.connections = true;
                    self.clear_cursor();
                }
            } else {
                ui.label("自動回原點，請移到前一針或選取來源物件。");
            }
        } else {
            self.layer(ui);
        }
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
                    self.checkpoint();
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
            self.status = "請先指定外加字型".into();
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
            Some((dir, path.with_extension("stitch")))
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
        self.status = "正在預檢名單".into();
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
                    self.p = *p;
                    self.status = t;
                    self.bench.proof = false;
                    self.ctl.job = None;
                    self.ctl.review = false;
                    self.history.clear();
                    self.redo.clear();
                    return false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.ctl.job = None;
                    self.status = "批次意外中止，請開啟進度檔".into();
                    return false;
                }
            }
        }
        CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.set_max_width(460.);
                ui.add_space(125.);
                title(ui, "批次工單");
                ui.label(format!(
                    "{}　{} / {}",
                    self.status,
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
        ctx.request_repaint_after(std::time::Duration::from_millis(80));
        true
    }
    fn import_page(&mut self, path: &std::path::Path, page: usize) {
        match batch::import_sheet(path, page) {
            Ok(rows) => {
                self.checkpoint();
                self.p.rows = rows;
                self.confirmed = false;
                self.ctl.filter = 0;
                self.ctl.query.clear();
                self.ctl.preview = None;
                self.status = "已讀取名單，請先核對欄位與前導零".into()
            }
            Err(e) => self.status = format!("{e:#}"),
        }
    }
    fn batch_panel(&mut self, ui: &mut Ui) {
        title(ui, "工單設定");
        if tool(ui, "folder", "匯入 CSV 或 Excel").clicked()
            && let Some(p) = FileDialog::new()
                .add_filter("名單", &["csv", "xlsx"])
                .pick_file()
        {
            match batch::sheets(&p) {
                Ok(v) if v.len() > 1 => self.ctl.picker = Some((p, v)),
                Ok(_) => self.import_page(&p, 0),
                Err(e) => self.status = e.to_string(),
            }
        }
        ui.checkbox(&mut self.p.print_id, "姓名後加編號");
        self.batch_colors(ui);
        ui.checkbox(&mut self.strict, "有異常就整批暫停");
        if primary(ui, "逐件預檢") {
            self.run_batch(false)
        }
        ui.collapsing("樣張與報告", |ui| {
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
                self.notify(
                    batch::report(&self.p.rows, &p.with_extension("csv")),
                    "已儲存，請妥善保管個資",
                )
            }
        });
        if let Some((i, v)) = self.ctl.preview.take()
            && let Some(r) = self.p.rows.get(i)
        {
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong(format!("{}　{}", r.code, r.name));
            });
            let (w, h) = stats(&v).size();
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 156.), Sense::hover());
            let paint = ui.painter_at(rect);
            paint.rect_filled(rect, 5., BG);
            let scale = (rect.width() / self.p.hoop[0]).min(rect.height() / self.p.hoop[1]) * 0.09;
            let mut last = rect.center();
            let mut col = 0;
            for p in &v {
                let q = rect.center() + vec2(p.x as f32, -(p.y as f32)) * scale;
                if p.op == Kind::Sew {
                    paint.line_segment([last, q], Stroke::new(0.9_f32, self.thread_color(col)));
                }
                if p.op == Kind::Color {
                    col += 1
                }
                last = q
            }
            ui.label(format!("{w:.1} × {h:.1} mm　·　{} 針", stats(&v).stitches));
            if ui.button("放大預覽").clicked() {
                self.row_view = Some((i, v.clone()))
            }
            self.ctl.preview = Some((i, v));
        }
        ui.separator();
        ui.collapsing("共用排版與字型", |ui| self.tools(ui));
        ui.small("共用圖案保留，請勿將範例姓名留在工作台。個別排版可在表格中設定。");
    }
    fn table(&mut self, ui: &mut Ui) {
        ui.visuals_mut().override_text_color = Some(Color32::from_rgb(22, 48, 67));
        ui.visuals_mut().selection.bg_fill = Color32::from_rgb(215, 231, 255);
        ui.visuals_mut().extreme_bg_color = Color32::WHITE;
        let bad = |r: &Row| r.hold || r.issue.starts_with("異常") || r.issue.starts_with("未送出");
        let ok = |r: &Row| !bad(r) && !r.done && !r.issue.is_empty();
        let counts = [
            self.p.rows.len(),
            self.p.rows.iter().filter(|r| ok(r)).count(),
            self.p.rows.iter().filter(|r| bad(r)).count(),
            self.p.rows.iter().filter(|r| r.done).count(),
        ];
        ui.horizontal(|ui| {
            ui.heading("批次工單");
            ui.label("搜尋");
            ui.add(
                TextEdit::singleline(&mut self.ctl.query)
                    .hint_text("姓名、學號、代碼")
                    .desired_width(160.),
            );
            if ui
                .add_enabled(self.p.rows.len() < 10_000, Button::new("新增一列"))
                .clicked()
            {
                self.checkpoint();
                self.p.rows.push(Row {
                    code: format!("A{:07}", self.p.rows.len() + 1),
                    selected: true,
                    ..Default::default()
                });
                self.ctl.filter = 0;
                self.ctl.query.clear();
            }
        });
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            for (i, t) in ["全部", "通過", "待修正", "已完成"].iter().enumerate() {
                ui.selectable_value(&mut self.ctl.filter, i, format!("{t}   {}", counts[i]));
            }
        });
        let indices: Vec<_> = self
            .p
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                let q = &self.ctl.query;
                (r.name.contains(q) || r.code.contains(q) || r.id.contains(q))
                    && match self.ctl.filter {
                        1 => ok(r),
                        2 => bad(r),
                        3 => r.done,
                        _ => true,
                    }
            })
            .map(|(i, _)| i)
            .collect();
        ui.horizontal_wrapped(|ui| {
            for (txt, sel) in [("勾選顯示列", true), ("取消顯示列", false)] {
                if ui.button(txt).clicked() {
                    for i in &indices {
                        if !self.p.rows[*i].done {
                            self.p.rows[*i].selected = sel
                        }
                    }
                }
            }
            if ui
                .button("只選通過列")
                .on_hover_text("從全表勾選最近預檢通過且未完成的列，輸出時會重新檢查")
                .clicked()
            {
                for r in &mut self.p.rows {
                    if !r.done {
                        r.selected = ok(r);
                    }
                }
            }
            ui.label(format!(
                "待送 {} 筆（含隱藏列）",
                self.p.rows.iter().filter(|r| r.selected && !r.done).count()
            ));
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.add_space(6.);
            for (k, w) in [
                ("列", 56.),
                ("機台代碼", 108.),
                ("姓名", 108.),
                ("編號", 108.),
                ("試排與欄位核對", 150.),
            ] {
                ui.add_sized(
                    [w, 22.],
                    Label::new(RichText::new(k).strong()).halign(Align::Min),
                );
            }
        });
        if indices.is_empty() {
            ui.add_space(38.);
            ui.heading(if self.p.rows.is_empty() {
                "匯入名單或新增一列"
            } else {
                "沒有符合的資料"
            });
            ui.label("表格第一列使用「姓名」「編號」「代碼」，後兩項可省略。");
        }
        let mut preview = None;
        ScrollArea::vertical()
            .id_salt(("order", self.ctl.filter))
            .show_rows(ui, 82., indices.len(), |ui, range| {
                for pos in range {
                    let i = indices[pos];
                    let r = &mut self.p.rows[i];
                    ui.push_id(i, |ui| {
                        Frame::new()
                            .fill(if self.ctl.preview.as_ref().is_some_and(|a| a.0 == i) {
                                Color32::from_rgb(222, 235, 254)
                            } else {
                                Color32::WHITE
                            })
                            .inner_margin(6)
                            .corner_radius(5)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let line = if r.line > 0 { r.line } else { i + 2 };
                                    if r.done {
                                        ui.add_sized([56., 28.], Label::new("完成"));
                                    } else {
                                        ui.add_sized(
                                            [56., 28.],
                                            Checkbox::new(&mut r.selected, line.to_string()),
                                        );
                                    }
                                    for field in [&mut r.code, &mut r.name, &mut r.id] {
                                        if ui
                                            .add_enabled(
                                                !r.done,
                                                TextEdit::singleline(field).desired_width(100.),
                                            )
                                            .changed()
                                        {
                                            r.issue.clear();
                                            self.ctl.preview = None;
                                        }
                                    }
                                    if ui.button("試排").clicked() {
                                        preview = Some(i)
                                    }
                                    if r.hold && ui.button("確認欄位").clicked() {
                                        r.hold = false;
                                        r.issue.clear()
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if !r.done {
                                        let mut custom = r.layout.is_some();
                                        if ui.checkbox(&mut custom, "個別").changed() {
                                            r.layout = custom.then(|| self.p.style.clone());
                                            self.ctl.preview = None;
                                            r.issue.clear();
                                        }
                                        if let Some(s) = &mut r.layout {
                                            let a = val(ui, &mut s.height, 3., 100., 0.1, " mm 高");
                                            let b = val(ui, &mut s.width, 3., 500., 0.1, " mm 長");
                                            if a || b {
                                                r.issue.clear();
                                                self.ctl.preview = None;
                                            }
                                        }
                                    }
                                    let color = if bad(r) {
                                        Color32::from_rgb(161, 59, 20)
                                    } else {
                                        Color32::from_rgb(0, 99, 88)
                                    };
                                    ui.add(
                                        Label::new(
                                            RichText::new(if r.issue.is_empty() {
                                                "待預檢"
                                            } else {
                                                &r.issue
                                            })
                                            .color(color),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&r.issue);
                                });
                            });
                    });
                }
            });
        if let Some(i) = preview {
            let r = &self.p.rows[i];
            match self
                .font()
                .and_then(|font| self.p.compose(r, font))
                .and_then(|(b, _)| read(&b))
            {
                Ok(d) => self.ctl.preview = Some((i, d.points)),
                Err(e) => {
                    self.ctl.preview = None;
                    self.status = e.to_string();
                    if !self.p.rows[i].done {
                        self.p.rows[i].issue = format!("異常 · {e}")
                    }
                }
            }
        }
    }
    pub(super) fn screenshot_fixture(&mut self) {
        if std::env::var_os("STITCH_UI_CHECK").is_none() {
            return;
        }
        let Ok(scene) = std::env::var("STITCH_SCENE") else {
            return;
        };
        if let Ok(p) = Project::load(std::path::Path::new(
            if matches!(scene.as_str(), "RAMP11" | "PHOTO11" | "FONT11") {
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
            },
        )) {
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
            self.ctl.review = scene == "O" || scene == "X";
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
                "C" => 1,
                "T" | "BRAND" | "RACK9" | "RACK10" | "RACK11" => 3,
                "R" => 4,
                "E" | "H" => 2,
                _ => 0,
            };
            match scene.as_str() {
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
                "SAM" => {
                    self.nav.files = true;
                    let style = stitch_design::model::Style::default();
                    let mut first = lettering("山", &style, FONT).unwrap();
                    let second = lettering("海", &style, FONT).unwrap();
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
                && let Ok((b, _)) = self.p.compose(r, FONT)
            {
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

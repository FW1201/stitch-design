//! Shared desktop navigation. Keep panel and guide state outside the project.
use super::*;
pub(super) const GREEN: Color32 = Color32::from_rgb(9, 103, 83);
pub(super) const INK: Color32 = Color32::from_rgb(26, 48, 47);
pub(super) const SUB: Color32 = Color32::from_rgb(76, 99, 98);
pub(super) const MINT: Color32 = Color32::from_rgb(216, 240, 232);

pub(super) fn svg(ui: &Ui, name: &str, size: f32, col: Color32) -> eg::Image<'static> {
    let id = Id::new(("svg", name));
    let handle=ui.ctx().data(|d|d.get_temp::<TextureHandle>(id)).unwrap_or_else(||{
        let path=match name{
            "logo"=>"M3 19 16 3a3 3 0 0 1 4 4L3 19Zm13-11 2-2M2 22c5-5 9-2 14-3 5-1 5-6 2-7",
            "text"=>"M4 7V4h16v3M12 4v16m-4 0h8",
            "thread"=>"M5 4h14M5 20h14M7 4v16M17 4v16M7 10l10-4M7 14l10-4M7 18l10-4m0 2q6-1 5 5",
            "layers"=>"m2 8 10-5 10 5-10 5L2 8Zm0 4 10 5 10-5M2 16l10 5 10-5",
            "play"=>"M6 4v16l13-8Z",
            "pause"=>"M8 4v16M16 4v16",
            "line"=>"M3 16v5h5v-5H3Zm13-13h5v5h-5zM5 16V9h11M19 9v8h-8",
            "batch"=>"M3 4h18v16H3zM3 9h18M3 14h18M9 4v16",
            "find"=>"M17 10a7 7 0 1 1-14 0a7 7 0 1 1 14 0Zm-2 5 6 6",
            "out"=>"M12 16V3m-5 5 5-5 5 5M4 14v6h16v-6",
            "check"=>"m4 12 5 5L20 6",
            "arrow"=>"M4 12h16m-7-7 7 7-7 7",
            "x"=>"M5 5l14 14M5 19 19 5",
            "minus"=>"M5 12h14",
            "plus"=>"M5 12h14M12 5v14",
            "fit"=>"M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6",
            "grid"=>"M3 3h18v18H3zM3 9h18M3 15h18M9 3v18M15 3v18",
            "down"=>"m6 9 6 6 6-6",
            "prev"=>"M5 5v14m14-14L8 12l11 7z",
            "next"=>"M19 5v14M5 5l11 7-11 7z",
            "undo"=>"M3 11h11c7 0 7 9 0 9H9M9 5l-6 6 6 6",
            "list"=>"M9 6h12M9 12h12M9 18h12M3 6h1m-1 6h1m-1 6h1",
            "menu"=>"M3 4h7v7H3zm11 0h7v7h-7zM3 15h7v6H3zm11 0h7v6h-7z",
            "left"=>"m15 5-7 7 7 7",
            "right"=>"m9 5 7 7-7 7",
            "panel"=>"M3 4h18v16H3zM14 4v16",
            "edit"=>"M3 17 16 4l4 4L7 21H3zm10-10 4 4",
            "warn"=>"M12 3 2 21h20ZM12 9v5m0 3v.1",
            "reset"=>"M3 11a9 9 0 1 1 2 7M3 4v7h7",
            "pin"=>"M5 20 18 3q5-1 3 4L5 20zm12-12 1-1",
            "redo"=>"M21 11H10c-7 0-7 9 0 9h5m0-15 6 6-6 6",
            "save"=>"M4 3h12l5 5v13H4zM8 3v6h8V4M8 21v-7h9v7",
            "guide"=>"M2 5q6-2 10 1 4-3 10-1v15q-6-2-10 1-4-3-10-1zM12 6v14",
            "size"=>"M3 4h18v16H3zM6 7h5m-5 0v4m12 6h-5m5 0v-4M6 7l12 10",
            "rotl"=>"M4 10a8 8 0 1 1 2 8M4 4v6h6",
            "rotr"=>"M20 10a8 8 0 1 0-2 8M20 4v6h-6",
            "mx"=>"M12 2v20M3 18h6V6zM21 18h-6V6z",
            "my"=>"M2 12h20M6 3v6h12zM6 21v-6h12z",
            "lock"=>"M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3M12 15v2",
            "unlock"=>"M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0M12 15v2",
            "center"=>"M2 12h20M12 2v20M19 12a7 7 0 1 1-14 0 7 7 0 0 1 14 0",
            "folder"=>"M3 6h7l2 2h9v12H3ZM3 6V4h6l2 2",
            "needle"=>"M18 3 4 18l3 2L21 6q0-4-3-3ZM7 20 3 22M16 8l2-2",
            _=>unreachable!("missing icon {name}")
        };
        let src=format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path d="{path}" fill="none" stroke="white" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/></svg>"##);
        let tree=resvg::usvg::Tree::from_str(&src,&Default::default()).unwrap();
        let mut pix=resvg::tiny_skia::Pixmap::new(72,72).unwrap();
        resvg::render(&tree,resvg::tiny_skia::Transform::from_scale(3.,3.),&mut pix.as_mut());
        let t=ui.ctx().load_texture(name,ColorImage::from_rgba_premultiplied([72,72],pix.data()),TextureOptions::LINEAR);
        ui.ctx().data_mut(|d|d.insert_temp(id,t.clone()));
        t
    });
    eg::Image::new((handle.id(), Vec2::splat(size))).tint(col)
}
pub(super) fn ink(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { FG } else { INK }
}
pub(super) fn accent(ui: &Ui) -> Color32 {
    ui.visuals().hyperlink_color
}
pub(super) fn muted(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { MUTED } else { SUB }
}
pub(super) fn warn(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        ORANGE
    } else {
        Color32::from_rgb(154, 62, 23)
    }
}
pub(super) fn tool(ui: &mut Ui, name: &str, label: &str) -> Response {
    ui.add(Button::image_and_text(svg(ui, name, 18., ink(ui)), label))
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn symbol(ui: &mut Ui, name: &str, label: &str) -> Response {
    ui.add_sized(
        [34., 34.],
        Button::image(svg(ui, name, 19., ink(ui))).frame(false),
    )
    .on_hover_text(label)
    .on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn frame(ui_bg: Color32) -> Frame {
    Frame::new()
        .fill(ui_bg)
        .inner_margin(Margin::symmetric(18, 16))
}
impl Studio {
    pub(super) fn theme(&mut self, ctx: &eg::Context) {
        let mode = if self.ctl.review { 5 } else { self.tab };
        if self.nav.theme == Some(mode) {
            return;
        }
        self.nav.theme = Some(mode);
        let dark = mode == 2;
        let mut v = if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let (key, soft) = match mode {
            1 => (
                Color32::from_rgb(38, 85, 173),
                Color32::from_rgb(223, 234, 252),
            ),
            2 => (
                Color32::from_rgb(130, 229, 197),
                Color32::from_rgb(47, 77, 78),
            ),
            3 => (
                Color32::from_rgb(83, 65, 158),
                Color32::from_rgb(234, 230, 251),
            ),
            _ => (GREEN, MINT),
        };
        let bg = if dark {
            Color32::from_rgb(32, 40, 52)
        } else {
            Color32::WHITE
        };
        let edge = if dark {
            Color32::from_rgb(57, 71, 88)
        } else {
            Color32::from_rgb(218, 228, 225)
        };
        v.window_fill = bg;
        v.panel_fill = bg;
        v.hyperlink_color = key;
        v.extreme_bg_color = if dark {
            BG
        } else {
            Color32::from_rgb(247, 249, 249)
        };
        v.override_text_color = Some(if dark { FG } else { INK });
        v.selection.bg_fill = soft;
        v.selection.stroke = Stroke::new(1_f32, key);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, edge);
        v.widgets.inactive.bg_stroke = Stroke::new(1_f32, edge);
        v.widgets.inactive.bg_fill = bg;
        v.widgets.inactive.weak_bg_fill = if dark {
            Color32::from_rgb(45, 56, 72)
        } else {
            Color32::from_rgb(240, 244, 244)
        };
        for w in [&mut v.widgets.hovered, &mut v.widgets.active] {
            w.bg_fill = soft;
            w.weak_bg_fill = soft;
            w.bg_stroke = Stroke::new(1_f32, key);
        }
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.active,
            &mut v.widgets.hovered,
        ] {
            w.corner_radius = 7.into();
        }
        ctx.set_visuals(v);
    }
    pub(super) fn switch_page(&mut self, tab: usize, design: Option<usize>) {
        if tab == 3 && self.tab != 3 {
            self.desk.slot = self.slot_of(self.chosen);
        }
        if tab == 4 && self.tab != 4 {
            self.nav.connections = self.nav.guide;
        }
        if tab == 0
            && design == Some(0)
            && self.text.is_empty()
            && let Some((t, style)) = self
                .p
                .layers
                .get(self.chosen)
                .and_then(|l| l.recipe.as_ref())
        {
            self.text = t.clone();
            self.p.style = style.clone();
        }
        self.ctl.preview = None;
        self.ctl.review = false;
        self.nav.focus = false;
        self.nav.files = false;
        self.nav.hand = None;
        self.confirmed = false;
        self.tab = tab;
        self.desk.isolate = false;
        self.desk.print = false;
        self.play = false;
        if let Some(page) = design {
            self.desk.design = page;
        }
    }
    pub(super) fn sidebar(&mut self, ctx: &eg::Context) {
        if self.ctl.review || self.nav.focus && self.tab == 0 {
            return;
        }
        SidePanel::left("tools")
            .exact_width(76.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(7),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                let h = ((ui.available_height() - 54.) / 8.).clamp(50., 70.);
                for (i, (name, label, hint)) in [
                    ("text", "文字", "文字打版與排版"),
                    ("layers", "物件", "匯入素材、舊檔與物件清單"),
                    ("size", "尺寸", "尺寸、方向、對齊與輪廓"),
                    ("pin", "針法", "填繡與向量針法"),
                    ("thread", "配線", "繡線配色與針位"),
                    ("line", "走線", "手畫走線與接線"),
                    ("play", "逐針", "指令、播放與逐針修整"),
                    ("batch", "批次", "名單、逐列試排與輸出"),
                ]
                .iter()
                .enumerate()
                {
                    if i == 4 {
                        ui.separator();
                    }
                    let tab = [0, 0, 0, 0, 3, 4, 2, 1][i];
                    let selected = self.tab == tab
                        && (tab != 0
                            || if self.nav.files {
                                i == 1
                            } else {
                                [0, 2, 3, 2][self.desk.design.min(3)] == i
                            });
                    let (r, res) = ui.allocate_exact_size(vec2(62., h), Sense::click());
                    let fg = if selected { accent(ui) } else { muted(ui) };
                    if selected || res.hovered() {
                        ui.painter()
                            .rect_filled(r, 9., ui.visuals().selection.bg_fill);
                    }
                    svg(ui, name, 23., fg).paint_at(
                        ui,
                        Rect::from_center_size(r.center() - vec2(0., 10.), Vec2::splat(23.)),
                    );
                    ui.painter().text(
                        r.center() + vec2(0., 13.),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(14.),
                        fg,
                    );
                    res.widget_info(|| {
                        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, *label)
                    });
                    if res.has_focus() {
                        ui.painter().rect_stroke(
                            r,
                            9.,
                            Stroke::new(1_f32, accent(ui)),
                            StrokeKind::Inside,
                        );
                    }
                    if res
                        .on_hover_text(*hint)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        if tab == 1 {
                            self.nav.guide = false;
                        }
                        self.switch_page(
                            tab,
                            match i {
                                0 => Some(0),
                                2 => Some(1),
                                3 => Some(2),
                                _ => None,
                            },
                        );
                        self.nav.files = i == 1;
                    }
                }
            });
    }
    pub(super) fn steps(&mut self, ctx: &eg::Context) {
        if !self.nav.guide {
            return;
        }
        let step = if self.ctl.review {
            4
        } else {
            match self.tab {
                3 => 1,
                4 => 2,
                2 => 3,
                _ => 0,
            }
        };
        let mut go = None;
        TopBottomPanel::top("guide")
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, key) in ["繡字與尺寸", "分配繡線", "安排走線", "預覽針序", "核對輸出"]
                        .iter()
                        .enumerate()
                    {
                        if ui
                            .selectable_label(step == i, format!("{}　{key}", i + 1))
                            .clicked()
                        {
                            go = Some(i);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if step < 4 && tool(ui, "arrow", "下一步").clicked() {
                            go = Some(step + 1);
                        }
                        if step > 0 && ui.button("上一步").clicked() {
                            go = Some(step - 1);
                        }
                    });
                });
                ui.small(
                    [
                        "輸入繡字並加入作品，或從「物件」匯入圖案。拖動角點調整大小。",
                        "按換色順序指定線號與針位。DST 僅記錄換色。",
                        "檢查物件間的接線、剪線和起訖方向。",
                        "播放針序，查看換色與密度提示。",
                        "核對實際繡框、方向與原點，再匯出試繡檔。",
                    ][step],
                );
            });
        if let Some(next) = go {
            if next > 0 && self.p.layers.is_empty() {
                self.status = "請先加入文字或匯入圖案，範例預覽不會輸出。".into();
            } else if next == 4 {
                self.ctl.review = true;
                self.confirmed = false;
                self.play = false;
            } else {
                self.switch_page([0, 3, 4, 2][next], None);
            }
        }
    }
}

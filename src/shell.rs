//! Shared desktop navigation. Keep panel and guide state outside the project.
use super::*;
pub(super) fn brand_icon(ui: &Ui) -> eg::Image<'static> {
    let id = Id::new("stitch-design-icon");
    let texture = ui
        .ctx()
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let icon = eframe::icon_data::from_png_bytes(include_bytes!(
                "../assets/brand/StitchDesign-256.png"
            ))
            .expect("embedded application icon");
            let image = ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            let texture = ui
                .ctx()
                .load_texture("Stitch Design", image, TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    eg::Image::new((texture.id(), Vec2::splat(28.)))
}
pub(super) fn svg(ui: &Ui, name: &str, size: f32, col: Color32) -> eg::Image<'static> {
    let id = Id::new(("svg", name));
    let handle=ui.ctx().data(|d|d.get_temp::<TextureHandle>(id)).unwrap_or_else(||{
        let path=match name{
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
            "all"=>"M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6M9 9h6v6H9z",
            "focus"=>"M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7",
            "eye"=>"M2 12q10-14 20 0q-10 14-20 0M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0",
            "step"=>"M2 18h4M10 18h4M18 18h4M12 3v10m-4-4 4 4 4-4",
            "calc"=>"M5 3h14v18H5zM8 7h8v3H8zM8 14h.1M12 14h.1M16 14h.1M8 17.5h.1M12 17.5h.1M16 17.5h.1",
            "merge"=>"M4 4c0 8 8 6 8 16M20 4c0 8-8 6-8 16m-4-4 4 4 4-4",
            "needle"=>"M18 3 4 18l3 2L21 6q0-4-3-3ZM7 20 3 22M16 8l2-2",
            "grid"=>"M3 3h18v18H3zM3 9h18M3 15h18M9 3v18M15 3v18",
            "hand"=>"M7 13V6q0-1.500 1.500-1.500T10 6v5V4.500Q10 3 11.500 3T13 4.500V11V5.500Q13 4 14.500 4T16 5.500V12V8q0-1.500 1.500-1.500T19 8v6q0 7-6.500 7-4 0-6-4l-3-5q1-2 3.500 1z",
            "hop"=>"M3 19h.1M21 19h.1M4 15q8-13 15-2m.5-6v6h-6",
            "cloth"=>"M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M12 3v18M12 8h7.5M12 12h9M12 16h7.5",
            "hide"=>"M2 12q10-14 20 0q-10 14-20 0M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0M4 3l16 18",
            "copy"=>"M8 8h12v12H8zM16 8V4H4v12h4",
            "fore"=>"M4 20h16M4 16h16M12 12V3m-4 4 4-4 4 4",
            "back"=>"M4 4h16M4 8h16M12 12v9m-4-4 4 4 4-4",
            "trash"=>"M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6",
            "group"=>"M4 4h10v10H4zM10 10h10v10H10z",
            "ungroup"=>"M3 3h8v8H3zM13 13h8v8h-8zM15 9l5-5M4 20l5-5",
            "chosen"=>"M3 7V3h4M17 3h4v4M21 17v4h-4M7 21H3v-4M7 12l3.5 3.5L17 9",
            "more"=>"M5 12h.1M12 12h.1M19 12h.1",
            "help"=>"M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M9 9.5q.5-3 3-3t3 2.7q0 1.8-3 3.3v1.500M12 17.5v.1",
            "al"=>"M4 2v20M8 6h12v4H8zM8 14h7v4H8z",
            "ar"=>"M20 2v20M4 6h12v4H4zM9 14h7v4H9z",
            "at"=>"M2 4h20M6 8v12h4V8zM14 8v7h4V8z",
            "ab"=>"M2 20h20M6 4v12h4V4zM14 9v7h4V9z",
            "ach"=>"M12 2v20M5 6h14v4H5zM8 14h8v4H8z",
            "acv"=>"M2 12h20M6 5v14h4V5zM14 8v8h4V8z",
            "h"=>"M2 9h5v6H2zM9.5 9h5v6h-5zM17 9h5v6h-5z",
            "v"=>"M9 2h6v5H9zM9 9.5h6v5H9zM9 17h6v5H9z",
            "arc"=>"M2 18Q12 4 22 18M6 9 4 6M12 7V3M18 9l2-3",
            "first"=>"M3 3v18M7 7h14M7 12h9M7 17h12",
            "mid"=>"M5 7h14M8 12h8M6 17h12",
            "last"=>"M21 3v18M3 7h14M8 12h9M5 17h12",
            "rect"=>"M3 5h18v12H3zM10 17v4h4v-4",
            "oval"=>"M21 11a9 6.5 0 1 1-18 0a9 6.5 0 1 1 18 0M10 17.5V21h4v-3.5",
            "tatami"=>"M3 5h7M13 5h8M3 10h3M9 10h6M18 10h3M3 15h7M13 15h8M3 20h3M9 20h6M18 20h3",
            "satin"=>"M3 19 6 5l3 14L12 5l3 14L18 5l3 14",
            "run"=>"M2 12h4M10 12h4M18 12h4",
            "spiral"=>"M12 12a1.5 1.5 0 0 1 3 0a4 4 0 0 1-7 2a6 6 0 0 1 10-7a8 8 0 0 1-4 14",
            "contour"=>"M12 2l10 10-10 10L2 12zM12 8l4 4-4 4-4-4z",
            "blanket"=>"M3 19h18M5 19V6M10 19V6M15 19V6M20 19V6",
            "cross"=>"M4 4l6 6M10 4l-6 6M14 4l6 6M20 4l-6 6M4 14l6 6M10 14l-6 6M14 14l6 6M20 14l-6 6",
            "maze"=>"M3 20V4h5v12h4V4h5v12h4V4",
            "flower"=>"M12 12q-5-8 0-9q5 1 0 9q8-5 9 0q-1 5-9 0q5 8 0 9q-5-1 0-9q-8 5-9 0q1-5 9 0",
            "fade"=>"M3 4h18M3 8h18M3 12h11M3 16h6M3 20h2M18 12h3M13 16h8M9 20h12",
            "patch"=>"M4 4h16v16H4zM8 8h8v8H8zM4 8h4M8 4v4M16 4v4M16 8h4M4 16h4M8 16v4M16 16v4M16 16h4",
            "foam"=>"M2 19h20M4 19q0-13 8-13t8 13M8 19V8M12 19V6M16 19V8",
            "three"=>"M3 8h18M3 12h18M3 16h18",
            "both"=>"M3 9h18l-4-4M21 15H3l4 4",
            "slant"=>"M3 18 7 6v12l4-12v12l4-12v12l4-12v12",
            "auto"=>"M5 20 12 4l7 16M8 14h8",
            "tip"=>"M3 20 12 4l9 16M8 20l4-8 4 8",
            "miter"=>"M4 20V4h16M4 4l8 8M12 20v-8h8",
            "aim"=>"M7.5 16.5l9-9M7.500 18.500a2.500 2.500 0 1 1-5 0a2.500 2.500 0 1 1 5 0M21.500 5.500a2.500 2.500 0 1 1-5 0a2.500 2.500 0 1 1 5 0M2.500 10.500l8-8M13.500 21.500l8-8",
            "ends"=>"M5 3v18M5 4h9l-2.500 3.500L14 11H5M18.500 14.500a3.500 3.500 0 1 1 0 7a3.500 3.500 0 1 1 0-7",
            "cut"=>"M20 4 8.500 15.500M20 20 8.500 8.500M9 6a3 3 0 1 1-6 0a3 3 0 1 1 6 0M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0",
            "bevel"=>"M4 20v-9l7-7h9M12 20v-5l3-3h5",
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
pub(super) fn tool(ui: &mut Ui, name: &str, label: &str) -> Response {
    ui.add(Button::image_and_text(svg(ui, name, 18., ink(ui)), label))
        .on_hover_cursor(CursorIcon::PointingHand)
}
pub(super) fn symbol(ui: &mut Ui, name: &str, label: &str) -> Response {
    toggle(ui, name, false, label)
}
/// A picture button that stays lit while its setting is on.
pub(super) fn toggle(ui: &mut Ui, name: &str, on: bool, label: &str) -> Response {
    let col = if on { accent(ui) } else { ink(ui) };
    let button = Button::image(svg(ui, name, 19., col))
        .frame_when_inactive(on)
        .selected(on)
        .min_size(vec2(34., 34.));
    let res = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding = vec2(7., 7.);
            ui.add(button)
        })
        .inner;
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, res.enabled(), label));
    if res.has_focus() {
        ui.painter().rect_stroke(
            res.rect,
            7,
            Stroke::new(1.5_f32, accent(ui)),
            StrokeKind::Inside,
        );
    }
    res.on_hover_text(label)
        .on_disabled_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand)
}
/// The name of a shortcut on this system.
pub(super) fn keys(key: &str) -> String {
    let command = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl"
    };
    format!("{command} + {key}")
}
/// A bar along an edge of the window: top bar, status bar, guide, timeline.
pub(super) fn bar(ctx: &eg::Context, x: i8, y: i8) -> Frame {
    Frame::new()
        .fill(ctx.style().visuals.panel_fill)
        .inner_margin(Margin::symmetric(x, y))
}
impl Studio {
    pub(super) fn theme(&mut self, ctx: &eg::Context) {
        let mode = if self.ctl.review { 5 } else { self.tab };
        if self.nav.theme == Some(mode) {
            return;
        }
        self.nav.theme = Some(mode);
        ctx.set_visuals(visuals(mode == 2));
    }
    pub(super) fn switch_page(&mut self, tab: usize, design: Option<usize>) {
        if self.guard_draft() {
            return;
        }
        self.work.inspect_slot = (self.tab == 3 && tab == 2).then_some(self.desk.slot);
        self.work.return_at = None;
        if tab == 3 && self.tab != 3 {
            self.desk.slot = self.slot_of(self.chosen);
        }
        if tab == 4 && self.tab != 4 {
            self.nav.connections = self.nav.guide;
        }
        if tab == 0 && design == Some(0) {
            self.sync_editor();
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
            .exact_width(workspace::TOOLS)
            .resizable(false)
            .frame(bar(ctx, 7, 8))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                let h = ((ui.available_height() - 86.) / 8.).clamp(50., 70.);
                for (i, (name, label, hint)) in [
                    ("text", "文字", "文字打版與排版"),
                    ("layers", "物件", "物件清單、匯入圖案與舊檔"),
                    ("size", "尺寸", "尺寸、方向與輪廓"),
                    ("pin", "針法", "填繡、包針、間距與走向"),
                    ("thread", "配線", "繡線配色與針位"),
                    ("line", "走線", "手畫走線與接線"),
                    ("step", "逐針", "指令、播放與逐針修整"),
                    ("batch", "批次", "名單、逐列試排與輸出"),
                ]
                .iter()
                .enumerate()
                {
                    // What to sew, how it looks, in which order, and for how many.
                    if matches!(i, 2 | 5 | 7) {
                        ui.separator();
                    }
                    let tab = [0, 0, 0, 0, 3, 4, 2, 1][i];
                    let selected = self.tab == tab
                        && (tab != 0
                            || if self.nav.files {
                                i == 1
                            } else {
                                [0, 2, 3, 3][self.desk.design.min(3)] == i
                            });
                    let (r, res) = ui.allocate_exact_size(vec2(62., h), Sense::click());
                    let fg = if selected { accent(ui) } else { muted(ui) };
                    let l = look(ui);
                    let t = ui.ctx().animate_bool(res.id, res.hovered());
                    let back = if selected { l.soft } else { l.card };
                    let over = if selected { l.soft } else { l.field };
                    ui.painter().rect_filled(r, 8, back.lerp_to_gamma(over, t));
                    if selected {
                        ui.painter().rect_filled(
                            Rect::from_center_size(
                                pos2(r.left() + 2., r.center().y),
                                vec2(3., 24.),
                            ),
                            2,
                            l.key,
                        );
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
                            8,
                            Stroke::new(1.5_f32, accent(ui)),
                            StrokeKind::Inside,
                        );
                    }
                    if res
                        .on_hover_text(*hint)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        if self.guard_draft() {
                            continue;
                        }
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
            .frame(bar(ctx, 16, 8))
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
                small(
                    ui,
                    [
                        "輸入繡字並加入作品，或從「物件」匯入圖案。拖動角點調整大小。",
                        "按換色順序指定線號與針位。DST 僅記錄換色。",
                        "檢查物件間的接線、剪線和起訖方向。",
                        "播放針序，查看換色與密度提示。",
                        "核對實際繡框、方向與原點，再輸出試繡檔。",
                    ][step],
                );
            });
        if let Some(next) = go
            && !self.guard_draft()
        {
            if next > 0 && self.p.layers.is_empty() {
                self.status = Status::hint("請先加入文字或匯入圖案，範例預覽不會輸出。");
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

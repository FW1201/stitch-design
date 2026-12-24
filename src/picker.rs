use super::*;
use std::sync::mpsc::{Receiver, TryRecvError};
use stitch_design::matching::{Comparison, Photo, PhotoOptions, WHOLE};

pub(super) struct Picker {
    rx: Receiver<Result<Comparison>>,
    data: Option<Comparison>,
    index: usize,
    photo: Option<Photo>,
    options: PhotoOptions,
    applied: Option<PhotoOptions>,
    previous: Option<PhotoOptions>,
    /// The picture as drawn, for one set of options.
    shown: Option<(TextureHandle, PhotoOptions)>,
    corner: Option<Pos2>,
    handle: Option<usize>,
    active: usize,
    preview: bool,
    dirty: bool,
    err: String,
    agreed: bool,
}
impl Picker {
    fn new(rx: Receiver<Result<Comparison>>) -> Self {
        Self {
            rx,
            data: None,
            index: 0,
            photo: None,
            options: Default::default(),
            applied: None,
            previous: None,
            shown: None,
            corner: None,
            handle: None,
            active: 0,
            preview: false,
            dirty: false,
            err: String::new(),
            agreed: false,
        }
    }
    pub(super) fn fixture(data: Comparison) -> Self {
        Self {
            data: Some(data),
            ..Self::new(std::sync::mpsc::channel().1)
        }
    }
    pub(super) fn with_photo(mut data: Comparison, photo: Photo, options: PhotoOptions) -> Self {
        data.apply_photo(&photo, &options).unwrap();
        Self {
            photo: Some(photo),
            options,
            applied: Some(options),
            ..Self::fixture(data)
        }
    }
    pub(super) fn start(old: PathBuf, files: Vec<PathBuf>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Comparison::scan(old, files));
        });
        Self::new(rx)
    }
    /// Settings for the reference picture. Applies them where that is asked for.
    fn photo_rows(&mut self, ui: &mut Ui) {
        let Some(data) = &mut self.data else { return };
        if self.photo.is_none() {
            note(ui, "選取 PNG 或 JPEG，拖曳框選圖樣，避開工具列和雜物。");
        }
        let mut refresh = false;
        let mut fresh = false;
        let o = &mut self.options;
        let mut changed = false;
        if self.photo.is_some() {
            let mut quad = o.quad.is_some();
            if switch(ui, &mut quad, "四角拉正").changed() {
                let [x, y, u, v] = o.crop;
                o.quad = quad.then_some([[x, y], [u, y], [u, v], [x, v]]);
                o.crop = WHOLE;
                self.active = 0;
                self.handle = None;
                self.corner = None;
                self.preview = false;
                self.shown = None;
                refresh = true;
            }
            refresh |= frame_photo(
                ui,
                self.photo.as_ref(),
                o,
                &mut self.shown,
                &mut self.corner,
                &mut self.handle,
                &mut self.active,
                self.preview,
            );
            if quad {
                small(ui, "拖曳編號點或用方向鍵微調。寬高比填 0 自動估算。");
                if !self.preview
                    && let Some(q) = &mut o.quad
                {
                    if let Some(k) = strip(
                        ui,
                        Some(self.active),
                        &["1 左上", "2 右上", "3 右下", "4 左下"],
                        ui.available_width(),
                    ) {
                        self.active = k;
                    }
                    let pt = &mut q[self.active];
                    ui.push_id(("coordinates", self.active), |ui| {
                        acts(ui, |ui| {
                            for (axis, v) in ["X", "Y"].into_iter().zip(pt.iter_mut()) {
                                let mut pct = *v * 100.;
                                let input = DragValue::new(&mut pct)
                                    .range(0.0..=100.0)
                                    .speed(0.1)
                                    .fixed_decimals(1)
                                    .prefix(format!("{axis} "))
                                    .suffix("%");
                                if field(ui, input, 96.).changed() {
                                    *v = pct / 100.;
                                    changed = true;
                                }
                            }
                            small(ui, "點數值可直接輸入百分比");
                        })
                    });
                    acts(ui, |ui| {
                        for (name, key, axis, step) in [
                            ("左移", Key::ArrowLeft, 0, -0.002),
                            ("右移", Key::ArrowRight, 0, 0.002),
                            ("上移", Key::ArrowUp, 1, -0.002),
                            ("下移", Key::ArrowDown, 1, 0.002),
                        ] {
                            let arrow = ui.memory(|m| m.focused().is_none())
                                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
                            if ui.button(name).clicked() || arrow {
                                pt[axis] = (pt[axis] + step).clamp(0., 1.);
                                changed = true;
                            }
                        }
                        small(ui, "每次移動 0.2%");
                    });
                }
                changed |= num(ui, "原稿寬高比", &mut o.aspect, 0., 20., 0.05, "");
                acts(ui, |ui| {
                    if ui
                        .button(if self.preview {
                            "調整四角"
                        } else {
                            "預覽拉正"
                        })
                        .clicked()
                    {
                        self.preview = !self.preview;
                        self.shown = None;
                        refresh = true;
                    }
                    if ui.button("重設四角").clicked() {
                        o.quad = Some([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]);
                        o.aspect = 0.;
                        self.preview = false;
                        self.shown = None;
                        refresh = true;
                    }
                });
            }
            changed |= num(ui, "拉正角度", &mut o.turn, -45., 45., 0.5, "°");
            changed |= self.handle.is_some();
        }
        ui.columns(2, |cols| {
            changed |= switch(&mut cols[0], &mut o.dark, "深色底").changed();
            changed |= num(&mut cols[1], "閾值", &mut o.threshold, 1, 254, 1., "");
        });
        if changed {
            self.dirty = self.photo.is_some();
            self.agreed = false;
        }
        acts(ui, |ui| {
            if ui.button("選取參考圖").clicked()
                && let Some(path) = FileDialog::new()
                    .add_filter("圖片", &["png", "jpg", "jpeg"])
                    .pick_file()
            {
                match Photo::open(path) {
                    Ok(p) => {
                        self.photo = Some(p);
                        self.applied = None;
                        self.previous = None;
                        self.options = PhotoOptions {
                            dark: self.options.dark,
                            threshold: self.options.threshold,
                            ..Default::default()
                        };
                        self.preview = false;
                        self.active = 0;
                        self.handle = None;
                        self.corner = None;
                        self.shown = None;
                        refresh = true;
                    }
                    Err(e) => self.err = format!("沒有套用新參考圖 · {e}"),
                }
            }
            let some = self.photo.is_some();
            refresh |= ui.add_enabled(some, Button::new("重算")).clicked();
            let restore = if self.dirty || !self.err.is_empty() {
                self.applied
            } else {
                self.previous
            };
            if let Some(saved) = restore
                && ui
                    .button(if self.dirty || !self.err.is_empty() {
                        "還原已核對設定"
                    } else {
                        "切換上次設定"
                    })
                    .clicked()
            {
                self.options = saved;
                self.preview = false;
                self.handle = None;
                self.corner = None;
                self.shown = None;
                refresh = true;
            }
            if some && self.options.crop != WHOLE && ui.button("用整張圖").clicked() {
                self.options.crop = WHOLE;
                refresh = true;
            }
            if ui.button("還原舊檔").clicked() {
                data.use_original();
                self.photo = None;
                self.applied = None;
                self.previous = None;
                self.shown = None;
                fresh = true;
            }
        });
        if refresh && let Some(photo) = &self.photo {
            if let Err(e) = data.apply_photo(photo, &self.options) {
                self.preview = false;
                self.shown = None;
                self.err = format!("沒有套用新設定，請調整後重算 · {e}");
                self.dirty = true;
                self.agreed = false;
            } else {
                if self.applied != Some(self.options) {
                    self.previous = self.applied.replace(self.options);
                }
                self.err.clear();
                fresh = true;
            }
        } else if fresh {
            self.err.clear();
        }
        if fresh {
            self.dirty = false;
            self.agreed = false;
            self.index = 0;
        }
        if !self.err.is_empty() {
            alert(ui, self.err.as_str());
        }
    }
}
/// The straightened picture with its outline in colour. Dragging marks the area
/// to use. Returns true once a new area is marked.
#[allow(clippy::too_many_arguments)]
fn frame_photo(
    ui: &mut Ui,
    photo: Option<&Photo>,
    o: &mut PhotoOptions,
    shown: &mut Option<(TextureHandle, PhotoOptions)>,
    corner: &mut Option<Pos2>,
    handle: &mut Option<usize>,
    active: &mut usize,
    preview: bool,
) -> bool {
    let Some(photo) = photo else { return false };
    let same = |a: &PhotoOptions| {
        (a.dark, a.threshold, a.turn) == (o.dark, o.threshold, o.turn) && (!preview || a == o)
    };
    if !shown.as_ref().is_some_and(|s| same(&s.1)) {
        let pic = if preview {
            match photo.rectified(o) {
                Ok(p) => p,
                Err(e) => {
                    alert(ui, e.to_string());
                    return false;
                }
            }
        } else {
            photo.view(o.turn)
        };
        let size = [pic.width() as usize, pic.height() as usize];
        let pixels = pic
            .pixels()
            .map(|p| {
                if o.is_ink(p.0) {
                    CYAN
                } else if p.0[1] < 128 {
                    BG
                } else {
                    Color32::from_gray((p.0[0] / 3) + 24)
                }
            })
            .collect();
        let image = ColorImage::new(size, pixels);
        let texture = ui
            .ctx()
            .load_texture("reference", image, TextureOptions::LINEAR);
        *shown = Some((texture, *o));
    }
    let texture = &shown.as_ref().unwrap().0;
    let real = texture.size_vec2();
    let mut marked = false;
    pad(ui, |ui| {
        let room = vec2(
            ui.available_width(),
            if ui.ctx().content_rect().height() < 700. {
                148.
            } else {
                188.
            },
        );
        let k = (room.x / real.x).min(room.y / real.y);
        let (area, r) = ui.allocate_exact_size(room, Sense::drag());
        let rect = Rect::from_center_size(area.center(), real * k);
        let p = ui.painter_at(area);
        p.rect_filled(area, 5., BG);
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        p.image(texture.id(), rect, uv, Color32::WHITE);
        let at = |x: f32, y: f32| rect.min + vec2(x, y) * rect.size();
        if let Some(q) = o.quad.as_mut() {
            if preview {
                return;
            }
            if r.drag_started()
                && let Some(start) = ui.input(|i| i.pointer.press_origin())
            {
                *handle = q
                    .iter()
                    .enumerate()
                    .map(|(i, &[x, y])| (i, at(x, y).distance(start)))
                    .filter(|v| v.1 <= 25.)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i);
            }
            if let Some(i) = *handle {
                *active = i;
                if let Some(pos) = r.interact_pointer_pos() {
                    let pt = (rect.clamp(pos) - rect.min) / rect.size();
                    q[i] = [pt.x, pt.y];
                }
                if r.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                    *handle = None;
                    marked = true;
                }
            }
            for i in 0..4 {
                let pos = |i: usize| at(q[i][0], q[i][1]);
                let a = pos(i);
                p.line_segment([a, pos((i + 1) % 4)], Stroke::new(1.8_f32, ORANGE));
                p.circle_filled(a, 6., if *active == i { CYAN } else { ORANGE });
                p.circle_stroke(a, 6., Stroke::new(1_f32, BG));
                let label = area
                    .shrink(10.)
                    .clamp(a + (rect.center() - a).normalized() * 17.);
                p.circle_filled(label, 9., BG);
                p.text(
                    label,
                    Align2::CENTER_CENTER,
                    (i + 1).to_string(),
                    FontId::proportional(13.),
                    if *active == i { CYAN } else { ORANGE },
                );
            }
            r.on_hover_cursor(CursorIcon::Grab);
            return;
        }
        let mut used = Rect::from_min_max(at(o.crop[0], o.crop[1]), at(o.crop[2], o.crop[3]));
        if r.drag_started() {
            *corner = ui.input(|i| i.pointer.press_origin());
        }
        if let (Some(a), Some(b)) = (*corner, r.interact_pointer_pos()) {
            used = Rect::from_two_pos(rect.clamp(a), rect.clamp(b));
        }
        if r.drag_stopped() && corner.take().is_some() {
            let (a, b) = (
                (used.min - rect.min) / rect.size(),
                (used.max - rect.min) / rect.size(),
            );
            if b.x - a.x >= 0.05 && b.y - a.y >= 0.05 {
                o.crop = [a.x, a.y, b.x, b.y].map(|v| v.clamp(0., 1.));
                marked = true;
            }
        }
        let shade = Color32::from_black_alpha(150);
        for part in [
            Rect::from_min_max(rect.min, pos2(rect.right(), used.top())),
            Rect::from_min_max(pos2(rect.left(), used.bottom()), rect.max),
            Rect::from_min_max(
                pos2(rect.left(), used.top()),
                pos2(used.left(), used.bottom()),
            ),
            Rect::from_min_max(
                pos2(used.right(), used.top()),
                pos2(rect.right(), used.bottom()),
            ),
        ] {
            p.rect_filled(part, 0., shade);
        }
        p.rect_stroke(used, 0., Stroke::new(1.5_f32, ORANGE), StrokeKind::Inside);
        r.on_hover_cursor(CursorIcon::Crosshair)
            .on_hover_text("拖曳框選要比對的圖樣");
    });
    marked
}
impl Picker {
    /// Draws the comparison. Returns true to add the chosen file to the design.
    fn show(&mut self, ui: &mut Ui) -> bool {
        if self.data.is_none() {
            card(ui, |ui| {
                acts(ui, |ui| {
                    ui.spinner();
                    ui.label("正在整理選取檔案…");
                })
            });
            return false;
        }
        card(ui, |ui| {
            if self.photo.is_none()
                && let Some(data) = &self.data
            {
                let head = format!("{} 份候選　·　略過 {} 份", data.choices.len(), data.skipped);
                pad(ui, |ui| {
                    ui.add(Label::new(data.source.to_string()).truncate())
                        .on_hover_text(data.source.to_string());
                    small(ui, head);
                });
            }
            let open = self.photo.is_some();
            fold(
                ui,
                "photo",
                "外部參考圖 · PNG／JPEG",
                "",
                open,
                |ui| self.photo_rows(ui),
            );
            let Some(data) = &self.data else { return };
            if self.dirty || !self.err.is_empty() {
                caution(ui, "下方為上次結果，重算成功後才能確認。");
            } else if let Some(name) = data.photo_name() {
                note(ui, format!("已套用外圖 · {name}"));
            }
        });
        let Self {
            data: Some(data),
            dirty,
            agreed,
            index,
            err,
            ..
        } = self
        else {
            return false;
        };
        card(ui, |ui| {
            let tied = data.choices.get(1).is_some_and(|v| {
                v.score
                    .zip(data.choices[0].score)
                    .is_some_and(|(a, b)| b.0 - a.0 < 3.)
            });
            if data.mask.is_none() {
                note(
                    ui,
                    "沒有可讀縮圖，按檔名列出。請對照原作，程式不會自行配對。",
                );
            } else if tied {
                alert(ui, "前兩份差距小於 3 個百分點，請核對檔名、尺寸和方向。");
            } else {
                note(ui, "只校正參考圖。轉入時保留 DST 原方向。");
            }
            ScrollArea::vertical()
                .id_salt("candidates")
                .max_height(3.4 * LINE)
                .show_rows(ui, LINE, data.choices.len(), |ui, rows| {
                    for i in rows {
                        let v = &data.choices[i];
                        let score = v
                            .score
                            .map_or(String::new(), |(n, _)| format!("{n:.0}% {}", v.direction()));
                        if item(ui, None, &v.file.to_string(), &score, i == *index)
                            .on_hover_text(v.location().display().to_string())
                            .clicked()
                        {
                            *index = i;
                            *agreed = false;
                        }
                    }
                });
            ui.add_space(4.);
        });
        let pick = &data.choices[*index];
        card(ui, |ui| {
            let (w, h) = pick.size;
            pad(ui, |ui| {
                ui.label(format!(
                    "{w:.1} × {h:.1} mm　{} 落針　{} 換色",
                    pick.count, pick.changes
                ));
                let Some(old) = &data.mask else {
                    swatch(ui, &pick.mask, None);
                    return;
                };
                let aligned = pick.reference_view(old);
                ui.columns(3, |col| {
                    small(&mut col[0], "參考 · 對齊後");
                    swatch(&mut col[0], &aligned, None);
                    small(&mut col[1], "DST · 原方向");
                    swatch(&mut col[1], &pick.mask, None);
                    small(&mut col[2], "差異疊圖");
                    swatch(&mut col[2], &aligned, Some(&pick.mask));
                });
                small(
                    ui,
                    "白色為重疊，藍色僅參考圖，橘色僅 DST。排序允許 1 格誤差。",
                );
            });
        });
        dock(ui, |ui| {
            if *dirty || !err.is_empty() {
                caution(ui, "請展開外部參考圖，按重算或還原舊檔。");
                return false;
            }
            check(ui, agreed, "已核對此作品與方向，僅轉入選定的 DST 針跡");
            ui.add_enabled_ui(*agreed, |ui| {
                primary_or(ui, "加入目前作品", "請先勾選上方的核對確認")
            })
            .inner
        })
    }
}
fn swatch(ui: &mut Ui, mask: &[bool], overlay: Option<&[bool]>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 152.), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 5., BG);
    let base = rect.center() - Vec2::splat(72.);
    for (i, &v) in mask.iter().enumerate() {
        let col = match (v, overlay.map(|m| m[i])) {
            (true, Some(true)) => Color32::WHITE,
            (false, Some(true)) => ORANGE,
            (true, _) => CYAN,
            _ => continue,
        };
        {
            let row = i / 48;
            p.rect_filled(
                Rect::from_min_size(
                    base + vec2((i % 48) as f32, row as f32) * 3.,
                    Vec2::splat(3.),
                ),
                0.,
                col,
            );
        }
    }
}
impl Studio {
    pub(super) fn compare_ui(&mut self, ctx: &eg::Context) {
        let Some(mut d) = self.bench.comparison.take() else {
            return;
        };
        if d.data.is_none() {
            match d.rx.try_recv() {
                Ok(Ok(v)) => d.data = Some(v),
                Ok(Err(e)) => {
                    self.status = Status::fail(format!("未轉入 · {e:#}"));
                    return;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80))
                }
                Err(_) => {
                    self.status = Status::hint("比對未完成，請減少檔案數量後重試");
                    return;
                }
            }
        }
        let mut confirm = false;
        let title = "舊檔與 DST 圖形核對";
        let close = dialog(ctx, "compare-legacy", title, "取消返回", 560., |ui| {
            confirm = d.show(ui);
        });
        if confirm {
            self.add(d.data.as_ref().unwrap().confirm(d.index));
        } else if !close {
            self.bench.comparison = Some(d);
        }
    }
}

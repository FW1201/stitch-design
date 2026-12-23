use super::*;
use std::sync::mpsc::{Receiver, TryRecvError};
use stitch_design::matching::Comparison;

pub(super) struct Picker {
    rx: Receiver<Result<Comparison>>,
    data: Option<Comparison>,
    index: usize,
    photo: Option<PathBuf>,
    dirty: bool,
    dark: bool,
    threshold: u8,
    err: String,
    agreed: bool,
}
impl Picker {
    pub(super) fn fixture(data: Comparison) -> Self {
        Self {
            rx: std::sync::mpsc::channel().1,
            data: Some(data),
            index: 0,
            photo: None,
            dirty: false,
            dark: false,
            threshold: 150,
            err: String::new(),
            agreed: false,
        }
    }
    pub(super) fn start(old: PathBuf, files: Vec<PathBuf>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Comparison::scan(old, files));
        });
        Self {
            rx,
            data: None,
            index: 0,
            photo: None,
            dirty: false,
            dark: false,
            threshold: 150,
            err: String::new(),
            agreed: false,
        }
    }
}
impl Picker {
    /// Draws the comparison. Returns true to add the chosen file to the design.
    fn show(&mut self, ui: &mut Ui) -> bool {
        let Self {
            data,
            photo,
            dark,
            threshold,
            dirty,
            agreed,
            index,
            err,
            ..
        } = self;
        let Some(data) = data else {
            card(ui, |ui| {
                acts(ui, |ui| {
                    ui.spinner();
                    ui.label("正在整理選取檔案…");
                })
            });
            return false;
        };
        let head = format!("{} 份候選　·　略過 {} 份", data.choices.len(), data.skipped);
        let mut fresh = false;
        card(ui, |ui| {
            pad(ui, |ui| {
                ui.add(Label::new(data.source.to_string()).truncate())
                    .on_hover_text(data.source.to_string());
                small(ui, head);
            });
            fold(
                ui,
                "photo",
                "外部參考圖 · PNG／JPEG",
                "",
                false,
                |ui| {
                    note(
                        ui,
                        "適用缺少縮圖的 PXP 或 PFD。先裁掉畫面工具列及留白以外的雜物。",
                    );
                    let mut refresh = false;
                    let mut changed = switch(ui, dark, "深色底").changed();
                    changed |= num(ui, "閾值", threshold, 1, 254, 1., "");
                    if changed {
                        *dirty = photo.is_some();
                        *agreed = false;
                    }
                    acts(ui, |ui| {
                        if ui.button("選取參考圖").clicked()
                            && let Some(path) = FileDialog::new()
                                .add_filter("圖片", &["png", "jpg", "jpeg"])
                                .pick_file()
                        {
                            *photo = Some(path);
                            refresh = true;
                        }
                        refresh |= ui
                            .add_enabled(photo.is_some(), Button::new("重算"))
                            .clicked();
                        if ui.button("還原舊檔").clicked() {
                            data.use_original();
                            *photo = None;
                            fresh = true;
                        }
                    });
                    if refresh && let Some(path) = photo {
                        fresh = true;
                        if let Err(e) = data.use_photo(path.clone(), *dark, *threshold) {
                            *err = format!("沒有套用新參考圖 · {e}");
                            data.use_original();
                        } else {
                            err.clear();
                        }
                    } else if fresh {
                        err.clear();
                    }
                    if fresh {
                        *dirty = false;
                        *agreed = false;
                        *index = 0;
                    }
                    if !err.is_empty() {
                        alert(ui, err.as_str());
                    }
                },
            );
            if let Some(name) = data.photo_name() {
                note(ui, format!("已套用外圖 · {name}"));
            }
        });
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
                note(ui, "僅旋轉或翻轉參考圖。轉入時保留 DST 原方向。");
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

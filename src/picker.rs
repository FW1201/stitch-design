use super::*;
use std::sync::mpsc::{Receiver, TryRecvError};
use stitch_design::matching::Comparison;

pub(super) struct Picker {
    rx: Receiver<Result<Comparison>>,
    data: Option<Comparison>,
    index: usize,
    agreed: bool,
}
impl Picker {
    pub(super) fn fixture(data: Comparison) -> Self {
        Self {
            rx: std::sync::mpsc::channel().1,
            data: Some(data),
            index: 0,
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
            agreed: false,
        }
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
                    self.status = format!("未轉入 · {e:#}");
                    return;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80))
                }
                Err(_) => {
                    self.status = "比對未完成，請減少檔案數量後重試".into();
                    return;
                }
            }
        }
        let mut confirm = false;
        let mut close = false;
        let modal = eg::Modal::new(Id::new("compare-legacy")).show(ctx, |ui| {
            ui.set_width(540.);
            ui.set_max_height((ctx.content_rect().height() - 50.).max(360.));
            ui.horizontal(|ui| {
                ui.heading("舊檔與 DST 圖形核對");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = symbol(ui, "x", "取消返回").clicked();
                });
            });
            let Some(data) = &d.data else {
                ui.spinner();
                ui.label("正在整理選取檔案…");
                return;
            };
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 130.).max(300.))
                .show(ui, |ui| {
                    ui.add(
                        Label::new(format!(
                            "{}　·　{} 份候選　·　略過 {} 份",
                            data.source,
                            data.choices.len(),
                            data.skipped
                        ))
                        .truncate(),
                    )
                    .on_hover_text(&data.source);
                    if data.mask.is_some() {
                        let tied = data.choices.get(1).is_some_and(|v| {
                            v.score
                                .zip(data.choices[0].score)
                                .is_some_and(|(a, b)| b.0 - a.0 < 3.)
                        });
                        if tied {
                            ui.colored_label(
                                warn(ui),
                                "前兩份差距小於 3 個百分點，請核對檔名、尺寸和方向。",
                            );
                        } else {
                            ui.small("僅旋轉或翻轉舊檔縮圖。轉入時保留 DST 原方向。");
                        }
                    } else {
                        ui.small("沒有可讀縮圖，按檔名列出。請對照原作，程式不會自行配對。");
                    }
                    ScrollArea::vertical()
                        .id_salt("candidates")
                        .max_height(112.)
                        .show(ui, |ui| {
                            for (i, v) in data.choices.iter().enumerate() {
                                let label = v.score.map_or(String::new(), |(n, _)| {
                                    format!("{n:.0}% {}　", v.direction())
                                });
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 29.],
                                        Button::selectable(
                                            i == d.index,
                                            format!("{label}{}", v.file),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(v.location().display().to_string())
                                    .clicked()
                                {
                                    d.index = i;
                                    d.agreed = false;
                                }
                            }
                        });
                    let pick = &data.choices[d.index];
                    let (w, h) = pick.size;
                    ui.label(format!(
                        "{w:.1} × {h:.1} mm　{} 落針　{} 換色",
                        pick.count, pick.changes
                    ));
                    if let Some(old) = &data.mask {
                        let aligned = pick.reference_view(old);
                        ui.columns(3, |col| {
                            col[0].label("舊檔 · 對齊後");
                            swatch(&mut col[0], &aligned, None);
                            col[1].label("DST · 原方向");
                            swatch(&mut col[1], &pick.mask, None);
                            col[2].label("差異疊圖");
                            swatch(&mut col[2], &aligned, Some(&pick.mask));
                        });
                        ui.small("白色為重疊，藍色僅舊檔，橘色僅 DST。排序允許 1 格誤差。");
                    } else {
                        swatch(ui, &pick.mask, None);
                    }
                    ui.checkbox(&mut d.agreed, "已核對此作品與方向，僅轉入選定的 DST 針跡");
                    confirm = ui
                        .add_enabled_ui(d.agreed, |ui| primary(ui, "加入目前作品"))
                        .inner;
                });
        });
        if confirm {
            self.add(d.data.as_ref().unwrap().confirm(d.index));
        } else if !close && !modal.should_close() {
            self.bench.comparison = Some(d);
        }
    }
}

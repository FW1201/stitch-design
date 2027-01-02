//! Local work orders. Reuse the expanded stitch stream and the production sheet's
//! thread/time accounting. Neither pricing nor roster estimation marks rows done.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Default)]
pub(super) struct Quote {
    pub(super) open: bool,
    revision: Option<u64>,
    batch: bool,
    customer: String,
    order: String,
    fees: Fees,
    copies: u32,
    one: Option<Result<Work>>,
    roster: Option<Result<Work>>,
    pending: Option<Pending>,
    message: String,
}

struct Pending {
    rx: mpsc::Receiver<Result<Work>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default, Clone, Copy)]
struct Work {
    pieces: u64,
    stitches: u64,
    changes: u64,
    meters: f64,
    seconds: f64,
}

impl Work {
    fn add(&mut self, p: &Project, v: &[Point]) -> Result<()> {
        let info = sheet::inspect(v, p.trim, &p.profile);
        let n: usize = info.sections.iter().map(|s| s.stitches).sum();
        anyhow::ensure!(n > 0, "沒有可估價的針跡");
        self.pieces += 1;
        self.stitches += n as u64;
        self.changes += info.sections.len().saturating_sub(1) as u64;
        self.meters += info.supply / 1000.;
        self.seconds += info.seconds;
        Ok(())
    }

    fn total(mut self, profile: &Profile, copies: u32) -> Self {
        self.pieces *= u64::from(copies);
        self.stitches *= u64::from(copies);
        self.changes *= u64::from(copies);
        self.meters *= f64::from(copies);
        self.seconds = self.seconds * f64::from(copies)
            + f64::from(profile.setup_secs)
            + self.pieces.saturating_sub(1) as f64 * f64::from(profile.exchange_secs);
        self
    }
}

fn roster(p: &Project, font: &[u8], stop: &AtomicBool) -> Result<Work> {
    anyhow::ensure!(!p.rows.is_empty(), "請先匯入名單");
    let mut codes = std::collections::HashSet::new();
    let mut work = Work::default();
    for (i, r) in p.rows.iter().enumerate() {
        anyhow::ensure!(!stop.load(Ordering::Relaxed), "已取消估價");
        let line = if r.line > 0 { r.line } else { i + 2 };
        anyhow::ensure!(codes.insert(&r.code), "第 {line} 列代碼重複，請先修正名單");
        let (bytes, _) = p
            .compose(r, font)
            .with_context(|| format!("名單第 {line} 列"))?;
        work.add(p, &read(&bytes)?.points)
            .with_context(|| format!("名單第 {line} 列"))?;
    }
    Ok(work)
}

#[derive(Default)]
struct Fees {
    setup: u32,
    thousand: bool,
    unit: u32,
    material: u32,
    hourly: u32,
    meter_cents: u32,
    minimum: u32,
    discount: u32,
}

struct Bill {
    labor: u128,
    supplies: u128,
    machine: u128,
    thread: u128,
    subtotal: u128,
    deduction: u128,
    due: u128,
}
impl Fees {
    fn bill(&self, w: Work) -> Bill {
        let price = u128::from(self.unit);
        let labor = if self.thousand {
            (u128::from(w.stitches) * price).div_ceil(1000)
        } else {
            u128::from(w.pieces) * price
        };
        let supplies = u128::from(w.pieces) * u128::from(self.material);
        // Bill the quantities displayed on the order, rounding each charge once.
        let seconds = u128::from(w.seconds.round() as u64);
        let cm = u128::from((w.meters * 100.).round() as u64);
        let machine = (seconds * u128::from(self.hourly) + 1800) / 3600;
        let thread = (cm * u128::from(self.meter_cents) + 5000) / 10000;
        let subtotal = u128::from(self.setup) + labor + supplies + machine + thread;
        let deduction = (subtotal * u128::from(self.discount.min(100)) + 50) / 100;
        let due = (subtotal - deduction).max(u128::from(self.minimum));
        Bill {
            labor,
            supplies,
            machine,
            thread,
            subtotal,
            deduction,
            due,
        }
    }
}

// Code 39 uses five bars and four spaces. A character group determines the
// wide space. Within the group a pair of wide bars specifies the character.
fn pattern(c: u8) -> u16 {
    let (slot, gap) = match c {
        b'1'..=b'9' => (c - b'1', 1),
        b'0' => (9, 1),
        b'A'..=b'J' => (c - b'A', 2),
        b'K'..=b'T' => (c - b'K', 3),
        b'U'..=b'Z' => (c - b'U', 0),
        b'*' => (9, 0),
        _ => unreachable!("validated Code 39 symbol"),
    };
    let (a, b) = [
        (0, 4),
        (1, 4),
        (0, 1),
        (2, 4),
        (0, 2),
        (1, 2),
        (3, 4),
        (0, 3),
        (1, 3),
        (2, 3),
    ][slot as usize];
    (1 << (8 - 2 * a)) | (1 << (8 - 2 * b)) | (1 << (7 - 2 * gap))
}

fn barcode(code: &str) -> Result<String> {
    anyhow::ensure!(
        valid_code(code),
        "工單編號限 1–8 碼大寫英數，請避開系統保留名稱"
    );
    let mut bars = String::new();
    let mut x = 12;
    for c in std::iter::once(b'*').chain(code.bytes()).chain(*b"*") {
        let symbol = pattern(c);
        for i in 0..9 {
            let width = if symbol & (1 << (8 - i)) != 0 { 3 } else { 1 };
            if i % 2 == 0 {
                bars.push_str(&format!(r#"<rect x="{x}" width="{width}" height="40"/>"#));
            }
            x += width;
        }
        x += 1;
    }
    let units = x + 11;
    Ok(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {units} 40" width="{:.1}mm" height="16mm" fill="black" role="img" aria-label="Code 39 {code}">{bars}</svg>"#,
        units as f64 * 0.4
    ))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

impl Quote {
    fn breakdown(&self, w: Work) -> Vec<(String, String)> {
        let f = &self.fees;
        let bill = f.bill(w);
        let basis = if f.thousand { "千針" } else { "件" };
        vec![
            ("數量".into(), format!("{} 件", w.pieces)),
            (
                "總針數 / 換色".into(),
                format!("{} 針 / {} 次", w.stitches, w.changes),
            ),
            (
                "預估用線".into(),
                format!("{:.2} 公尺", (w.meters * 100.).round() / 100.),
            ),
            (
                "預估機時".into(),
                format!(
                    "{} 分 {} 秒",
                    w.seconds.round() as u64 / 60,
                    w.seconds.round() as u64 % 60
                ),
            ),
            ("起版費".into(), format!("{} 元", f.setup)),
            (
                format!("加工費（{} 元 / {basis}）", f.unit),
                format!("{} 元", bill.labor),
            ),
            (
                format!("材料費（{} 元 / 件）", f.material),
                format!("{} 元", bill.supplies),
            ),
            (
                format!("機時費（{} 元 / 小時）", f.hourly),
                format!("{} 元", bill.machine),
            ),
            (
                format!("繡線費（{:.2} 元 / 公尺）", f64::from(f.meter_cents) / 100.),
                format!("{} 元", bill.thread),
            ),
            ("小計".into(), format!("{} 元", bill.subtotal)),
            (
                format!("折抵 {}%", f.discount),
                format!("−{} 元", bill.deduction),
            ),
            ("最低收費".into(), format!("{} 元", f.minimum)),
        ]
    }
    fn html(&self, w: Work, title: &str) -> Result<String> {
        let svg = barcode(&self.order)?;
        let lines = self
            .breakdown(w)
            .into_iter()
            .map(|(k, v)| format!("<tr><th>{k}</th><td>{v}</td></tr>"))
            .collect::<String>();
        Ok(format!(
            r#"<!doctype html><html lang="zh-Hant"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>估價工單 · {id}</title>
<style>
@page{{size:A4;margin:18mm}}
body{{margin:2em auto;padding:0 1em;max-width:700px;font:16px/1.5 system-ui,sans-serif;color:#12365c;overflow-wrap:anywhere}}
header{{display:flex;justify-content:space-between;flex-wrap:wrap;align-items:center;border-bottom:3px solid #1876cb}}
aside{{text-align:center;letter-spacing:.15em;color:black}}svg{{display:block}}
table{{width:100%;border-collapse:collapse}}td,th{{border-bottom:1px solid #bad5ef;padding:.5em;text-align:left;font-weight:400}}
td,h2{{text-align:right;font-variant-numeric:tabular-nums}}small{{color:#415d79}}
@media print{{body{{margin:0;padding:0}}}}
</style><header><div><small>STITCH DESIGN</small><h1>估價工單</h1></div><aside>{svg}{id}</aside></header>
<p>客戶　{customer}</p><p>品項　{title} · {scope}</p>
<table>{lines}</table><h2>應收合計　NT$ {due}</h2><small>{NOTE}</small></html>"#,
            id = self.order,
            customer = escape(self.customer.trim()),
            title = escape(title),
            scope = if self.batch {
                "整份名單，每列一件"
            } else {
                "目前設計"
            },
            due = self.fees.bill(w).due
        ))
    }

    fn body(&mut self, ui: &mut Ui, profile: &Profile, start: &mut bool) -> Option<Work> {
        ui.spacing_mut().item_spacing.x = 28.;
        ui.columns(2, |cols| {
            for ui in cols.iter_mut() {
                ui.spacing_mut().item_spacing.x = 8.;
            }
            let ui = &mut cols[0];
            card(ui, |ui| {
                pick(
                    ui,
                    &mut self.batch,
                    &[(false, "目前設計"), (true, "整份名單")],
                );
                if self.batch {
                    note(ui, "每列一件，含已完成及未勾選的資料。");
                    if self.pending.is_some() {
                        acts(ui, |ui| {
                            ui.spinner();
                            ui.label("依名單逐列計算中…");
                        });
                    } else if acts(ui, |ui| ui.button("計算整份名單").clicked()) {
                        *start = true;
                    }
                } else {
                    num(ui, "件數", &mut self.copies, 1, 99999, 1., " 件");
                }
                row(ui, "工單編號（Code 39）", |ui| {
                    limited(ui, &mut self.order, "1–8 碼大寫英數", 140., 8);
                });
                self.order.make_ascii_uppercase();
                row(ui, "客戶（選填）", |ui| {
                    limited(ui, &mut self.customer, "僅用於本次報價", 170., 80);
                });
                let f = &mut self.fees;
                pick(
                    ui,
                    &mut f.thousand,
                    &[(false, "按件計費"), (true, "按千針計費")],
                );
                num(ui, "起版費", &mut f.setup, 0, 999999, 1., " 元");
                num(
                    ui,
                    if f.thousand {
                        "每千針單價"
                    } else {
                        "每件加工單價"
                    },
                    &mut f.unit,
                    0,
                    999999,
                    1.,
                    " 元",
                );
                num(ui, "每件材料費", &mut f.material, 0, 999999, 1., " 元");
                num(ui, "機時費 / 小時", &mut f.hourly, 0, 999999, 1., " 元");
                row(ui, "繡線費 / 公尺", |ui| {
                    let mut rate = f64::from(f.meter_cents) / 100.;
                    let value = DragValue::new(&mut rate)
                        .fixed_decimals(2)
                        .range(0.0..=9999.99)
                        .speed(0.01)
                        .suffix(" 元");
                    if field(ui, value, WIDE).changed() {
                        f.meter_cents = (rate * 100.).round() as u32;
                    }
                });
                num(ui, "最低收費", &mut f.minimum, 0, 999999, 1., " 元");
                num(ui, "折抵比例", &mut f.discount, 0, 100, 1., " %");
            });
            let ui = &mut cols[1];
            let mut total = None;
            group(ui, "工單明細", |ui| {
                pad(ui, |ui| {
                    match if self.batch { &self.roster } else { &self.one } {
                        None => {
                            small(ui, "請計算名單後檢視總額。");
                        }
                        Some(Err(e)) => caution(ui, format!("{e:#}")),
                        Some(Ok(work)) => {
                            let w = work.total(profile, if self.batch { 1 } else { self.copies });
                            for (k, v) in self.breakdown(w) {
                                fact(ui, &k, v);
                            }
                            ui.add_space(10.);
                            small(ui, NOTE);
                            total = Some(w);
                        }
                    }
                })
            });
            total
        })
    }

    fn footer(&self, ui: &mut Ui, work: Option<Work>) -> Option<Work> {
        ui.separator();
        let due = work
            .map(|w| format!("NT$ {}", self.fees.bill(w).due))
            .unwrap_or_else(|| "待計算".into());
        let valid = valid_code(&self.order);
        let clicked = ui
            .horizontal(|ui| {
                ui.label(
                    RichText::new(format!("應收合計　{due}"))
                        .size(22.)
                        .color(accent(ui))
                        .strong(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(work.is_some() && valid, |ui| {
                        action(ui, "", "另存可列印工單 · HTML")
                    })
                    .inner
                    .clicked()
                })
                .inner
            })
            .inner;
        if !valid {
            caution(ui, "請填入有效的 1–8 碼大寫英數工單編號。");
        } else if !self.message.is_empty() {
            ui.add(Label::new(&self.message).truncate())
                .on_hover_text(&self.message);
        }
        work.filter(|_| clicked)
    }
}

const NOTE: &str = "機時含準備及換件。機時費、繡線費可填 0，依明細數量各自四捨五入至元。千針費按比例進位至元，整單折抵四捨五入後套用最低收費。";

impl Studio {
    pub(super) fn quote_dialog(&mut self, ctx: &eg::Context) {
        if !self.quote.open {
            return;
        }
        if self.quote.revision.is_some_and(|r| r != self.revision) {
            self.quote = Quote::default();
            self.status = Status::hint("設計已變更，請重新估價。");
            return;
        }
        if self.quote.revision.is_none() {
            let path = self.flow(true);
            let q = &mut self.quote;
            q.revision = Some(self.revision);
            q.batch = self.tab == 1;
            q.copies = self.p.profile.copies.clamp(1, 99999);
            if q.order.is_empty() {
                q.order = self.code.clone();
            }
            q.one = Some(
                path.as_ref()
                    .as_ref()
                    .map_err(|e| anyhow::anyhow!("{e:#}"))
                    .and_then(|v| {
                        let mut work = Work::default();
                        work.add(&self.p, v)?;
                        Ok(work)
                    }),
            );
        }
        let q = &mut self.quote;
        if let Some(task) = &q.pending {
            match task.rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(60))
                }
                result => {
                    q.roster =
                        Some(result.unwrap_or_else(|_| Err(anyhow::anyhow!("名單計算中斷"))));
                    q.pending = None;
                }
            }
        }
        let mut start = false;
        let mut save = None;
        let mut close = false;
        let modal = eg::Modal::new(Id::new("quote-work-order"))
            .frame(sheet(ctx))
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 110.).clamp(580., 790.));
                ui.horizontal(|ui| {
                    ui.heading("估價工單");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button("關閉").clicked();
                    });
                });
                let work = ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 205.).max(120.))
                    .scroll_bar_visibility(eg::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| q.body(ui, &self.p.profile, &mut start))
                    .inner;
                save = q.footer(ui, work);
            });
        if close || modal.should_close() {
            self.quote = Quote {
                fees: std::mem::take(&mut q.fees),
                ..Default::default()
            };
            return;
        }
        if let Some(w) = save {
            q.message = match q.html(w, &self.p.profile.title).and_then(|html| {
                if let Some(path) = FileDialog::new()
                    .set_file_name(format!("Quote-{}.html", q.order))
                    .add_filter("HTML", &["html"])
                    .save_file()
                {
                    save_picked(&path, "html", html.as_bytes())?;
                    Ok("已儲存工單，可用瀏覽器開啟並列印。".into())
                } else {
                    Ok(String::new())
                }
            }) {
                Ok(s) => s,
                Err(e) => format!("無法儲存工單 · {e:#}"),
            };
        }
        if start {
            self.quote.roster = None;
            self.quote.message.clear();
            let job = (|| -> Result<Pending> {
                let font = self.font()?.to_vec();
                let project = self.p.clone();
                let (tx, rx) = mpsc::channel();
                let stop = Arc::new(AtomicBool::new(false));
                let cancel = stop.clone();
                std::thread::Builder::new().spawn(move || {
                    let _ = tx.send(roster(&project, &font, &cancel));
                })?;
                Ok(Pending { rx, stop })
            })();
            match job {
                Ok(job) => self.quote.pending = Some(job),
                Err(e) => self.quote.roster = Some(Err(e)),
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_modal_estimates_without_editing_and_rejects_stale_quotes() -> Result<()> {
        let ctx = eg::Context::default();
        setup(&ctx);
        let mut app = Studio::new();
        app.add_text();
        app.p.sync_colors();
        let before = app.p.clone();
        let dst = app.p.output("Q002")?;
        app.quote.open = true;
        for i in 0..3 {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 650.))),
                ..Default::default()
            };
            let output = ctx.run(raw, |ctx| app.quote_dialog(ctx));
            if i == 2 {
                for label in ["應收合計", "另存可列印工單"] {
                    assert!(output.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t)
                        if t.galley.text().contains(label) &&
                        s.clip_rect.intersect(ctx.content_rect()).contains_rect(t.visual_bounding_rect())
                    )), "小視窗底部未顯示 {label}");
                }
            }
        }
        let single = app.quote.one.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(single.stitches, stats(&read(&dst)?.points).stitches as u64);
        app.quote.customer = "客戶".into();
        app.revision += 1;
        let _ = ctx.run(RawInput::default(), |ctx| app.quote_dialog(ctx));
        assert!(!app.quote.open && app.quote.customer.is_empty());
        assert!(app.p == before);
        assert_eq!(dst, app.p.output("Q002")?);
        Ok(())
    }

    #[test]
    fn sheet_time_and_thread_include_setup_only_once() {
        let mut p = Project::default();
        p.profile.setup_secs = 50.;
        p.profile.exchange_secs = 12.;
        p.profile.copies = 3;
        p.profile.fabric_mm = 0.25;
        let v = [
            Point::new(32, 0, Kind::Sew),
            Point::new(32, 0, Kind::Color),
            Point::new(32, 6, Kind::Sew),
        ];
        let mut work = Work::default();
        assert!(work.add(&p, &[]).is_err());
        work.add(&p, &v).unwrap();
        let w = work.total(&p.profile, p.profile.copies);
        let metrics = sheet::inspect(&v, p.trim, &p.profile);
        assert_eq!((w.pieces, w.stitches, w.changes), (3, 6, 3));
        assert!((w.meters - metrics.supply * 0.003).abs() < 1e-10);
        assert_eq!(w.seconds, metrics.total_seconds);
    }

    #[test]
    fn machine_and_thread_charges_are_optional_and_rounded_once_per_order() {
        let mut q = Quote {
            order: "B01".into(),
            ..Default::default()
        };
        let w = Work {
            pieces: 2,
            seconds: 900.,
            meters: 3.50,
            ..Default::default()
        };
        q.fees.unit = 20;
        assert_eq!(q.fees.bill(w).due, 40);
        q.fees.hourly = 302;
        assert_eq!(q.fees.bill(w).due, 116);
        q.fees.meter_cents = 150;
        let b = q.fees.bill(w);
        assert_eq!((b.machine, b.thread, b.due), (76, 5, 121));
        let html = q.html(w, "測試").unwrap();
        assert!(
            html.contains("機時費（302 元 / 小時）")
                && html.contains("繡線費（1.50 元 / 公尺）")
                && html.contains("NT$ 121")
        );
        q.fees.hourly = 0;
        assert_eq!(q.fees.bill(w).due, 45);
        q.fees.discount = 10;
        assert_eq!(q.fees.bill(w).due, 40);
    }

    #[test]
    fn whole_dollar_rounding_and_minimum_after_discount() {
        let w = Work {
            stitches: 1001,
            pieces: 2,
            ..Default::default()
        };
        let mut fees = Fees {
            setup: 21,
            material: 5,
            unit: 13,
            discount: 10,
            thousand: true,
            minimum: 42,
            ..Default::default()
        };
        let bill = fees.bill(w);
        assert_eq!(
            (bill.labor, bill.subtotal, bill.deduction, bill.due),
            (14, 45, 5, 42)
        );
        fees.thousand = false;
        assert_eq!(fees.bill(w).due, 51);
        fees.discount = 100;
        fees.minimum = 0;
        assert_eq!(fees.bill(w).due, 0);
    }

    #[test]
    fn code39_valid_alphanumeric_symbols_only() {
        assert_eq!(pattern(b'*'), 0x094);
        assert_eq!(pattern(b'0'), 0x034);
        assert_eq!(pattern(b'1'), 0x121);
        assert_eq!(pattern(b'A'), 0x109);
        assert_eq!(pattern(b'K'), 0x103);
        assert_eq!(pattern(b'Z'), 0x0d0);
        let patterns = (b'A'..=b'Z')
            .chain(b'0'..=b'9')
            .chain(*b"*")
            .map(pattern)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(patterns.len(), 37);
        assert!(patterns.iter().all(|p| p.count_ones() == 3));
        assert_eq!(barcode("A1").unwrap().matches("<rect ").count(), 20);
        for code in ["", "A*", "000000000", "<script>", "張三"] {
            assert!(barcode(code).is_err());
        }
    }

    #[test]
    fn print_escapes_dynamic_inputs_and_keeps_customer_out_of_barcode() {
        let q = Quote {
            order: "A010".into(),
            customer: "許 & 陳</p><script>alert(1)</script>".into(),
            ..Default::default()
        };
        let html = q
            .html(Work::default(), "\"><img src=x onerror='x'>")
            .unwrap();
        assert!(!html.contains("<script"));
        assert!(!html.contains("<img"));
        assert!(html.contains("許 &amp; 陳&lt;/p&gt;"));
        assert!(html.contains("&#39;x&#39;"));
        let svg = html
            .split_once("<svg ")
            .unwrap()
            .1
            .split_once("</svg>")
            .unwrap()
            .0;
        assert!(svg.contains("A010") && !svg.contains("許"));
    }

    #[test]
    fn batch_accounting_uses_actual_rows_without_changing_progress() {
        let stop = AtomicBool::new(false);
        let mut p = Project::default();
        assert!(roster(&p, TC, &stop).is_err());
        p.rows.push(Row {
            code: "A01".into(),
            name: "山".into(),
            selected: true,
            ..Default::default()
        });
        p.rows.push(Row {
            code: "A02".into(),
            name: "山".into(),
            done: true,
            ..Default::default()
        });
        let before = p.clone();
        let w = roster(&p, TC, &stop).unwrap();
        let (bytes, _) = p.compose(&p.rows[0], TC).unwrap();
        assert_eq!(w.pieces, 2);
        assert_eq!(
            w.stitches,
            2 * stats(&read(&bytes).unwrap().points).stitches as u64
        );
        assert!(p == before);
        p.rows[1].code = "A01".into();
        assert!(roster(&p, TC, &stop).is_err());
        stop.store(true, Ordering::Relaxed);
        assert!(
            roster(&p, TC, &stop)
                .err()
                .unwrap()
                .to_string()
                .contains("取消")
        );
    }
}

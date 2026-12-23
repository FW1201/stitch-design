//! All reports consume the same expanded event stream as the writer.
use crate::{dst::*, model::Layer, production::*};
use anyhow::{Result, ensure};
use std::fmt::Write;
#[derive(Clone, Default, Debug)]
pub struct Section {
    pub start: usize,
    pub end: usize,
    pub stitches: usize,
    pub jumps: usize,
    pub length: f64,
    pub supply: f64,
    pub travel: f64,
    pub groups: usize,
}
#[derive(Default)]
pub struct Info {
    pub sections: Vec<Section>,
    pub seconds: f64,
    pub total_seconds: f64,
    pub supply: f64,
    pub small: usize,
    pub large: usize,
    pub far: usize,
    pub longest: f64,
}
pub fn inspect(v: &[Point], trim: usize, c: &Profile) -> Info {
    let mut a = Info::default();
    if v.is_empty() {
        return a;
    }
    a.sections.push(Section {
        start: 1,
        ..Default::default()
    });
    let (mut x, mut y, mut zeros) = (0, 0, 0);
    for (i, p) in v.iter().enumerate() {
        let d = libm::hypot((p.x - x) as f64, (p.y - y) as f64) / 10.;
        let cur = a.sections.last_mut().unwrap();
        cur.end = i + 1;
        if p.op != Kind::Jump || d != 0. {
            zeros = 0
        }
        match p.op {
            Kind::Sew => {
                cur.stitches += 1;
                cur.length += d;
                a.longest = a.longest.max(d);
                let long = d > c.max_stitch as f64 + 0.00001;
                a.small += usize::from(d + 0.00001 < c.min_stitch as f64);
                a.large += usize::from(long);
                a.seconds += 60. / if long { c.slow } else { c.speed } as f64
            }
            Kind::Jump => {
                cur.jumps += 1;
                cur.travel += d;
                a.far += usize::from(d > c.jump as f64 + 0.00001);
                if d == 0. {
                    zeros += 1;
                    if zeros == trim {
                        cur.groups += 1;
                        zeros = 0;
                        a.seconds += c.trim_secs as f64
                    }
                } else {
                    a.seconds += 60. / c.slow as f64
                }
            }
            Kind::Color => {
                a.seconds += c.change_secs as f64;
                a.sections.push(Section {
                    start: i + 2,
                    end: i + 1,
                    ..Default::default()
                })
            }
            _ => {}
        }
        x = p.x;
        y = p.y;
    }
    for s in &mut a.sections {
        s.supply = (s.length
            + s.stitches as f64 * c.fabric_mm as f64 * 2.
            + (s.groups + 1) as f64 * c.tail_mm as f64)
            * (1. + c.waste as f64 / 100.);
        a.supply += s.supply;
    }
    a.seconds *= 100. / c.efficiency.max(1.) as f64;
    a.total_seconds = c.setup_secs as f64
        + c.copies as f64 * a.seconds
        + c.copies.saturating_sub(1) as f64 * c.exchange_secs as f64;
    a
}
fn safe(s: &str) -> String {
    if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\n', '\r']) {
        format!("'{s}")
    } else {
        s.into()
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
pub fn thread_csv(slots: &[Spool], info: &Info) -> Result<Vec<u8>> {
    let mut w = csv::Writer::from_writer(vec![239, 187, 191]);
    w.write_record([
        "順序",
        "針位",
        "品牌",
        "材質",
        "粗細",
        "線號",
        "線色",
        "色碼",
        "起始指令",
        "結束指令",
        "落針",
        "跳針",
        "線跡長 mm",
        "移框 mm",
        "疑似切線",
        "預估備線 mm",
    ])?;
    for (i, s) in slots.iter().enumerate() {
        let p = info.sections.get(i);
        w.write_record([
            (i + 1).to_string(),
            needle(s),
            safe(&s.brand),
            safe(&s.material),
            safe(&s.weight),
            safe(&s.code),
            safe(&s.name),
            s.hex(),
            p.map(|t| t.start.to_string()).unwrap_or_default(),
            p.map(|t| t.end.to_string()).unwrap_or_default(),
            p.map(|t| t.stitches.to_string()).unwrap_or_default(),
            p.map(|t| t.jumps.to_string()).unwrap_or_default(),
            p.map(|t| format!("{:.1}", t.length)).unwrap_or_default(),
            p.map(|t| format!("{:.1}", t.travel)).unwrap_or_default(),
            p.map(|t| t.groups.to_string()).unwrap_or_default(),
            p.map(|t| format!("{:.1}", t.supply)).unwrap_or_default(),
        ])?;
    }
    Ok(w.into_inner()?)
}
fn needle(s: &Spool) -> String {
    if s.needle == 0 {
        "待定".into()
    } else {
        s.needle.to_string()
    }
}
pub fn action(p: &Point) -> &'static str {
    match p.op {
        Kind::Sew => "落針",
        Kind::Jump => "跳針",
        Kind::Color => "換色",
        Kind::Trim => "切線",
    }
}
pub fn stitch_csv(v: &[Point]) -> Result<Vec<u8>> {
    let mut w = csv::Writer::from_writer(vec![239, 187, 191]);
    w.write_record([
        "序號",
        "色段",
        "動作",
        "X mm",
        "Y mm",
        "ΔX mm",
        "ΔY mm",
        "距離 mm",
    ])?;
    let (mut x, mut y, mut n) = (0, 0, 1);
    for (i, p) in v.iter().enumerate() {
        let mm = |t: i32| format!("{:.1}", t as f64 / 10.);
        w.write_record([
            (i + 1).to_string(),
            n.to_string(),
            action(p).into(),
            mm(p.x),
            mm(p.y),
            mm(p.x - x),
            mm(p.y - y),
            format!(
                "{:.2}",
                libm::hypot((p.x - x) as f64, (p.y - y) as f64) / 10.
            ),
        ])?;
        if p.op == Kind::Color {
            n += 1
        }
        x = p.x;
        y = p.y;
    }
    Ok(w.into_inner()?)
}
pub fn card(
    v: &[Point],
    slots: &[Spool],
    code: &str,
    c: &Profile,
    trim: usize,
    hoop: [f32; 2],
) -> Result<Vec<u8>> {
    let info = inspect(v, trim, c);
    let s = stats(v);
    ensure!(
        s.stitches > 0 && info.sections.len() == slots.len(),
        "請先完成作品配線"
    );
    let (w, h) = s.size();
    let ww = (s.bounds[0] + s.bounds[1] + 40) as f64 / 10.;
    let hh = (s.bounds[2] + s.bounds[3] + 40) as f64 / 10.;
    let mut html = format!(
        r#"<!doctype html><html lang="zh-Hant-TW"><meta charset="utf-8"><title>繡花樣張 · {}</title><style>body{{max-width:960px;margin:25px auto;color:#173140;font:15px/1.6 system-ui,sans-serif;padding:12px;overflow-wrap:anywhere}}header{{border-top:6px solid #147b78}}table{{border-collapse:collapse;width:100%;font-size:14px}}td,th{{text-align:left;border-bottom:1px solid #adc2c6;padding:6px}}svg{{width:100%;height:310px;background:#263741;print-color-adjust:exact}}tr{{break-inside:avoid}}b{{color:#0d696a}}@media print{{body{{margin:0}}svg{{width:{ww}mm;height:{hh}mm;max-width:none}}.measure{{width:50mm;height:2mm;border:1px solid black;box-sizing:border-box}}}}</style><header><h1>{}　{}</h1><p>Stitch Design　·　Tajima TEMX-C1501　·　製版 {}</p></header><p>圖樣 {w:.1} × {h:.1} mm　／　框 {} × {} mm　／　{} 落針　／　{} 跳針　／　{} 換色</p><svg viewBox="{} {} {} {}">"#,
        escape(code),
        escape(code),
        escape(&c.title),
        escape(&c.author),
        hoop[0],
        hoop[1],
        s.stitches,
        s.jumps,
        s.changes,
        -s.bounds[1] - 20,
        -s.bounds[2] - 20,
        s.bounds[0] + s.bounds[1] + 40,
        s.bounds[2] + s.bounds[3] + 40
    );
    let (mut x, mut y, mut k) = (0, 0, 0);
    let mut path = String::new();
    for p in v
        .iter()
        .chain(std::iter::once(&Point::new(0, 0, Kind::Color)))
    {
        match p.op {
            Kind::Sew => write!(path, "M{x} {y}L{} {}", p.x, -p.y)?,
            Kind::Color => {
                write!(
                    html,
                    r#"<path fill="none" stroke="{}" stroke-width="1.7" d="{path}"/>"#,
                    slots[k].hex()
                )?;
                k += 1;
                path.clear()
            }
            _ => {}
        }
        x = p.x;
        y = -p.y;
    }
    write!(
        html,
        "</svg><p>估算每件 {:.1} 分　·　{} 件約 {:.1} 分　·　{} / {} 針每分　·　切線 {} 秒　·　換色 {} 秒</p><table><thead><tr><th>序</th><th>針位</th><th>繡線</th><th>色碼</th><th>落針</th><th>線跡 mm</th><th>移框 mm</th><th>疑似切線</th><th>備線 mm</th></tr></thead><tbody>",
        info.seconds / 60.,
        c.copies,
        info.total_seconds / 60.,
        c.speed,
        c.slow,
        c.trim_secs,
        c.change_secs
    )?;
    for (i, (p, t)) in info.sections.iter().zip(slots).enumerate() {
        write!(
            html,
            "<tr><td>{:02}</td><td>{}</td><td>{} {} {}</td><td><span style='color:{}'>◉</span> {}</td><td>{}</td><td>{:.1}</td><td>{:.1}</td><td>{}</td><td>{:.1}</td></tr>",
            i + 1,
            needle(t),
            escape(&format!("{} {} {}", t.brand, t.material, t.weight)),
            escape(&t.code),
            escape(&t.name),
            t.hex(),
            t.hex(),
            p.stitches,
            p.length,
            p.travel,
            p.groups,
            p.supply
        )?;
    }
    write!(
        html,
        "</tbody></table><p>備註　{}</p><b>試繡樣張 · 列印請選 100% 並核對 50 mm 校正條</b><div class=measure></div><p>圖樣含邊界需 {ww:.1} × {hh:.1} mm，請選足夠紙張。總備線 {:.2} m，厚度 {} mm、耗損 {}%、每段或切線尾量 {} mm。工時依效率 {}%、準備 {} 秒與每次換件 {} 秒估算。零位移連跳 {trim} 筆視為一組，實際剪線須核對面板。件數與速度只供估時。</p></html>",
        escape(&c.notes),
        info.supply * c.copies as f64 / 1000.,
        c.fabric_mm,
        c.waste,
        c.tail_mm,
        c.efficiency,
        c.setup_secs,
        c.exchange_secs
    )?;
    Ok(html.into_bytes())
}

/// What the operator does while the machine stands still: a short name for
/// menus and the wording for the printed sheet.
pub const TASKS: [(&str, &str); 7] = [
    ("檢查", "換料或檢查"),
    ("放裁片", "放上裁片並對齊定位線"),
    ("修剪布邊", "確認固定，修剪多餘布邊"),
    ("放泡棉", "放上泡棉"),
    ("撕除泡棉", "撕除泡棉"),
    ("黏貼配件", "黏貼亮片或配件"),
    ("換線", "更換繡線"),
];
/// Suggested stops for objects made by the applique tool: after which colour
/// section to stop, and the entry in `TASKS`.
pub fn applique_stops(layers: &[Layer]) -> Vec<(usize, usize)> {
    let mut stops: Vec<(usize, usize)> = Vec::new();
    let mut section = 0;
    for l in layers.iter().filter(|l| !l.points.is_empty()) {
        if section == 0 || l.color {
            section += 1;
        }
        section += l.parts() - 1;
        let task = if l.name.starts_with("貼布 · 定位") {
            1
        } else if l.name.starts_with("貼布 · 固定") {
            2
        } else {
            continue;
        };
        match stops.last_mut() {
            Some(last) if last.0 == section => last.1 = task,
            _ => stops.push((section, task)),
        }
    }
    stops
}
/// A printable work sheet for the manual stops. A DST only holds colour
/// changes, so the stops themselves are set on the machine panel.
pub fn steps(
    v: &[Point],
    slots: &[Spool],
    code: &str,
    trim: usize,
    c: &Profile,
    stops: &[(usize, usize)],
) -> Result<Vec<u8>> {
    let info = inspect(v, trim, c);
    let s = stats(v);
    let n = info.sections.len();
    ensure!(s.stitches > 0 && n == slots.len(), "請先完成作品配線");
    ensure!(
        !stops.is_empty()
            && stops.windows(2).all(|q| q[0].0 < q[1].0)
            && stops
                .iter()
                .all(|q| (1..n).contains(&q.0) && q.1 < TASKS.len()),
        "請依序選擇停機位置與動作"
    );
    let [right, left, top, bottom] = s.bounds;
    let view = format!(
        "{} {} {} {}",
        -left - 20,
        -top - 20,
        left + right + 40,
        top + bottom + 40
    );
    // One path for each colour section.
    let mut paths = vec![String::new()];
    let (mut x, mut y) = (0, 0);
    for p in v {
        match p.op {
            Kind::Sew => write!(paths.last_mut().unwrap(), "M{x} {}L{} {}", -y, p.x, -p.y)?,
            Kind::Color => paths.push(String::new()),
            _ => {}
        }
        (x, y) = (p.x, p.y);
    }
    ensure!(paths.len() == n, "色段數不符");
    let list = |a: usize, b: usize| {
        if a == b {
            format!("第 {a} 色段")
        } else {
            format!("第 {a}–{b} 色段")
        }
    };
    let panel = stops
        .iter()
        .map(|q| q.0.to_string())
        .collect::<Vec<_>>()
        .join("、");
    let on_needle = |t: &Spool| match t.needle {
        0 => "未指定針位".to_string(),
        k => format!("針 {k}"),
    };
    let title = match c.title.trim() {
        "" => String::new(),
        t => format!("{}　·　", escape(t)),
    };
    let mut html = format!(
        r#"<!doctype html><html lang="zh-Hant-TW"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>停機步驟表 · {0}</title><style>body{{max-width:960px;margin:24px auto;padding:0 14px;color:#143137;font:16px/1.65 system-ui,"PingFang TC","Microsoft JhengHei",sans-serif;overflow-wrap:anywhere}}header{{border-top:6px solid #147b78}}h1{{font-size:26px;margin:.5em 0 .2em}}section{{display:grid;grid-template-columns:300px 1fr;gap:20px;border-top:1px solid #adc2c6;padding:16px 0;break-inside:avoid}}svg{{width:100%;height:190px;background:#f4f8f8;border:1px solid #c9dcd8;print-color-adjust:exact}}h2{{font-size:19px;margin:0 0 .3em}}p{{margin:.25em 0}}.do{{border-left:5px solid #b85c12;padding:.35em .8em;margin-top:.6em;font-weight:650}}.warn{{border:2px solid #b85c12;border-radius:8px;padding:.6em 1em}}@media(max-width:640px){{section{{display:block}}}}</style><header><h1>停機步驟表　{0}</h1><p>{1}{2} 落針　·　{3} 色段　·　{4} 次停機</p></header><p class="warn"><b>請在機台面板設定停機：第 {panel} 色段結束後。</b><br>DST 只記錄換色，不含停機指令。換色後是否停車由面板設定決定，請先空車核對。</p>"#,
        escape(code),
        title,
        s.stitches,
        n,
        stops.len()
    );
    let mut first = 1;
    let mut sewn = 0;
    for (i, stop) in stops
        .iter()
        .map(|&(a, b)| (a, Some(b)))
        .chain([(n, None)])
        .enumerate()
    {
        let (last, task) = stop;
        let part = &info.sections[first - 1..last];
        let count: usize = part.iter().map(|q| q.stitches).sum();
        write!(
            html,
            r#"<section><svg viewBox="{view}" role="img" aria-label="步驟 {} 針路">"#,
            i + 1
        )?;
        for (k, path) in paths[..last].iter().enumerate() {
            let now = k + 1 >= first;
            write!(
                html,
                r#"<path fill="none" stroke="{}" stroke-width="{}" d="{path}"/>"#,
                if now { "#0b6b67" } else { "#b9c8c8" },
                if now { 2.2 } else { 1.2 }
            )?;
        }
        write!(
            html,
            "</svg><div><h2>步驟 {}　{}</h2>",
            i + 1,
            list(first, last)
        )?;
        for t in &slots[first - 1..last] {
            write!(
                html,
                "<p><span style='color:{}'>●</span> {}　{}</p>",
                t.hex(),
                on_needle(t),
                escape(format!("{} {} {}", t.brand, t.code, t.name).trim())
            )?;
        }
        write!(
            html,
            "<p>本步 {count} 針，累計第 {} 至 {} 針。</p>",
            sewn + 1,
            sewn + count
        )?;
        sewn += count;
        if let Some(task) = task {
            write!(
                html,
                "<p class=do>☐ 停機　{}　→　下一步：{}</p>",
                TASKS[task].1,
                on_needle(&slots[last])
            )?;
        } else {
            html.push_str("<p class=do>☐ 完成，取下前核對成品</p>");
        }
        html.push_str("</div></section>");
        first = last + 1;
    }
    html.push_str("<p>停機期間請勿移動繡框或原點。裁片、泡棉與配件不可碰到針桿與壓腳，重新啟動前先核對針位。本表由設計資料產生，尚未經實機驗證。</p></html>");
    Ok(html.into_bytes())
}

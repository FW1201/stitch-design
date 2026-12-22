use crate::{dst::*, model::*, production::*};
use anyhow::{Context, Result, ensure};
type V = [i32; 2];
fn length(a: V, b: V) -> f64 {
    libm::hypot((b[0] - a[0]) as f64, (b[1] - a[1]) as f64)
}
fn unit(a: V, b: V) -> [f64; 2] {
    let d = length(a, b).max(1.);
    [(b[0] - a[0]) as f64 / d, (b[1] - a[1]) as f64 / d]
}
fn add(a: V, d: [f64; 2], f: f64) -> V {
    std::array::from_fn(|i| a[i] + (d[i] * f).round() as i32)
}
// Only thin nearly collinear interior points, never corners, repeated penetrations or events.
pub fn restep(input: &[Point], mm: f32, thin: bool) -> Result<Vec<Point>> {
    ensure!((0.3..=12.1).contains(&mm), "請檢查補針上限");
    let mut out = Vec::new();
    let mut a = [0, 0];
    for (i, p) in input.iter().enumerate() {
        let b = [p.x, p.y];
        ensure!(
            b.iter().all(|v| v.unsigned_abs() <= 99999),
            "縮放超出座標範圍"
        );
        if p.op == Kind::Sew {
            if thin
                && out.last().is_some_and(|s: &Point| s.op == Kind::Sew)
                && let Some(n) = input.get(i + 1).filter(|p| p.op == Kind::Sew)
            {
                let c = [n.x, n.y];
                let d = length(a, c);
                if length(a, b) > 0.
                    && length(b, c) > 0.
                    && length(a, b) < 3.
                    && d <= mm as f64 * 10.
                    && d > length(b, c)
                    && length(a, b) + length(b, c) - d < 0.04
                {
                    continue;
                }
            }
            let n = (length(a, b) / (mm as f64 * 10.)).ceil().max(1.) as usize;
            ensure!(n + out.len() <= MAX, "補針後超過上限");
            for k in 1..n {
                let f = k as f64 / n as f64;
                let q = add(a, [(b[0] - a[0]) as f64, (b[1] - a[1]) as f64], f);
                out.push(Point::new(q[0], q[1], Kind::Sew));
            }
        }
        if p.op != Kind::Trim {
            a = b
        }
        out.push(*p);
        ensure!(out.len() <= MAX, "指令數超限");
    }
    Ok(out)
}
pub(crate) fn satin(pts: &[V], line: &Line) -> Result<Vec<V>> {
    ensure!(line.corner <= 3 && line.caps <= 6, "請核對轉角與封口");
    ensure!(line.caps == 0 || !line.closed, "封閉線請將端部封口設為 0");
    let mut out = vec![pts[0]];
    let w = line.width as f64 * 5.;
    let cap = |a: V, b: V, seq: &mut Vec<V>, end: bool| {
        let d = unit(a, b);
        let mut fan = vec![];
        for i in 0..line.caps {
            let center = add(a, d, (i as f64 + 1.) * 2.);
            let sign = if i % 2 == 0 { 1. } else { -1. };
            for s in [sign, -sign] {
                fan.push(add(center, [-d[1], d[0]], w * s));
            }
        }
        if end {
            fan.reverse()
        }
        seq.extend(fan)
    };
    cap(pts[0], pts[1], &mut out, false);
    for i in 1..pts.len() - 1 {
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        let u = unit(a, b);
        let v = unit(b, c);
        let cos = (u[0] * v[0] + u[1] * v[1]).clamp(-1., 1.);
        let side = if i % 2 == 0 { 1. } else { -1. };
        let normal = |d: [f64; 2]| [-d[1], d[0]];
        let room = length(a, b).min(length(b, c));
        if cos < -0.98 || (line.corner == 1 && cos < 0.8) {
            out.push(b);
        } else if line.corner == 2 && cos < 0.8 {
            let t = w.min(room * 0.45);
            out.extend([add(b, normal(u), side * t), b, add(b, normal(v), -side * t)]);
        } else {
            let half = ((1. + cos) * 0.5).sqrt();
            let radius = if line.corner == 3 {
                (w / half).min(w * 1.5)
            } else {
                w
            };
            let limit = room * ((1. + cos) / (1. - cos).max(1e-9)).sqrt() * 0.9;
            out.push(add(
                b,
                normal([(u[0] + v[0]) / (2. * half), (u[1] + v[1]) / (2. * half)]),
                side * radius.min(limit),
            ));
        }
        ensure!(out.len() < MAX, "轉角補針超限");
    }
    let end = pts.len() - 1;
    cap(pts[end], pts[end - 1], &mut out, true);
    out.push(pts[end]);
    out.dedup();
    ensure!(out.len() >= 2, "走線過短");
    let mut safe = vec![out[0]];
    for pair in out.windows(2) {
        let n = (length(pair[0], pair[1]) / 120.).ceil() as usize;
        ensure!(safe.len() + n <= MAX, "包針超限");
        for j in 1..=n {
            safe.push(std::array::from_fn(|k| {
                pair[0][k] + ((pair[1][k] - pair[0][k]) as f64 * j as f64 / n as f64).round() as i32
            }))
        }
    }
    Ok(safe)
}
impl Layer {
    /// Extract only one contiguous needle run. Do not infer paths through jumps.
    pub fn runs_for_edit(&self) -> Vec<std::ops::Range<usize>> {
        let mut start = None;
        let mut out = vec![];
        for (i, s) in self
            .points
            .iter()
            .map(|p| p.op == Kind::Sew)
            .chain(std::iter::once(false))
            .enumerate()
        {
            if s {
                start.get_or_insert(i);
            } else if let Some(a) = start.take()
                && i > a + 1
            {
                out.push(a..i)
            }
        }
        out
    }
    pub fn recover_line(&self, index: usize) -> Result<Line> {
        let range = self
            .runs_for_edit()
            .get(index)
            .context("無連續落針段")?
            .clone();
        let mut knots: Vec<_> = self.points[range]
            .iter()
            .map(|p| [p.x + self.x, p.y + self.y])
            .collect();
        knots.dedup();
        ensure!(
            (2..=10000).contains(&knots.len())
                && knots.iter().flatten().all(|i| i.unsigned_abs() <= 9999),
            "此段太短、過長或超出走線範圍"
        );
        Ok(Line {
            knots,
            ..Default::default()
        })
    }
}
impl Project {
    pub fn stages(&self, code: &str) -> Result<Vec<u8>> {
        ensure!(
            self.schedule(&self.layers).len() == 3,
            "請單獨選用三色段貼布作品"
        );
        self.stage_files(code, &[1, 2], true)
    }
    /// Split at zero-motion colour changes, retaining the complete project's coordinate system.
    pub fn separate(&self, code: &str, breaks: &[usize]) -> Result<Vec<u8>> {
        self.stage_files(code, breaks, false)
    }
    fn stage_files(&self, code: &str, breaks: &[usize], applique: bool) -> Result<Vec<u8>> {
        ensure!(
            !breaks.is_empty()
                && breaks.len() <= 98
                && breaks.windows(2).all(|p| p[0] < p[1])
                && breaks[0] > 0,
            "請依序選擇 1 至 98 個分檔位置"
        );
        let digits = if breaks.len() >= 9 { 2 } else { 1 };
        ensure!(
            valid_code(code) && code.len() + digits <= 8,
            "分段代碼最多 {} 碼",
            8 - digits
        );
        self.output(code)?;
        let pts = self.planned(&self.layers)?;
        let mut pos = (0, 0);
        for p in &pts {
            ensure!(
                p.op != Kind::Color || pos == (p.x, p.y),
                "換色含位移，請先逐針修整"
            );
            if p.op != Kind::Trim {
                pos = (p.x, p.y)
            }
        }
        let changes: Vec<_> = pts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.op == Kind::Color).then_some(i))
            .collect();
        ensure!(
            *breaks.last().unwrap() <= changes.len(),
            "分檔位置超過色段數"
        );
        let mut start = 0;
        let mut parts = Vec::new();
        for end in breaks.iter().map(|n| changes[n - 1]).chain([pts.len()]) {
            let part = &pts[start..end];
            ensure!(part.iter().any(|p| p.op == Kind::Sew), "分檔後有空白段");
            parts.push(part);
            start = end + 1;
        }
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let mut prev = [0, 0];
        use std::io::Write;
        let mut notes = String::from(
            "各段為獨立檔，請保持繡框與原點一致。每段皆回原點，請自行確認停機及換料。\n",
        );
        for (i, part) in parts.iter().enumerate() {
            let id = format!("{code}{:0digits$}", i + 1);
            ensure!(
                valid_code(&id),
                "分檔名稱 {id} 為系統保留名稱，請更換機台代碼"
            );
            let mut raw = vec![];
            if prev != [0, 0] {
                raw.push(Point::new(prev[0], prev[1], Kind::Jump));
            }
            raw.extend_from_slice(part);
            let bytes = encode(&raw, &id, self.trim)?;
            let parsed = read(&bytes)?;
            self.profile.check_path(&parsed.points, self.hoop)?;
            let last = part
                .iter()
                .rev()
                .find(|p| p.op != Kind::Trim)
                .context("空色段")?;
            prev = [last.x, last.y];
            w.start_file(
                format!("{id}.DST"),
                zip::write::SimpleFileOptions::default(),
            )?;
            w.write_all(&bytes)?;
            notes.push_str(&format!(
                "{id}.DST　{}　{} 落針\n",
                if applique {
                    ["定位", "固定", "包邊"][i].to_owned()
                } else {
                    let first = if i == 0 { 1 } else { breaks[i - 1] + 1 };
                    format!("原色段 {}–{}", first, first + stats(part).changes)
                },
                stats(&parsed.points).stitches
            ));
        }
        w.start_file("Order.txt", zip::write::SimpleFileOptions::default())?;
        w.write_all(notes.as_bytes())?;
        Ok(w.finish()?.into_inner())
    }
}
impl Project {
    pub fn mounted_positions(&self, idx: usize, pitch: f32, diameter: f32) -> Result<Vec<u8>> {
        self.mounted_set(&[idx], pitch, diameter)
    }

    pub fn mounted_set(&self, ids: &[usize], pitch: f32, diameter: f32) -> Result<Vec<u8>> {
        ensure!(
            !ids.is_empty() && ids.windows(2).all(|ab| ab[0] < ab[1]),
            "請依物件順序選取不重複的走線"
        );
        ensure!((1.0..=15.0).contains(&diameter), "亮片直徑請設 1–15 mm");
        let original = route(&self.layers, &self.profile)?;
        let planned = self.profile.transform(original.clone())?;
        let expanded = expand(&planned, self.trim)?;
        self.profile.check_path(&expanded, self.hoop)?;
        let turn = |mut x: f64, mut y: f64| {
            if self.profile.mirror_x {
                x = -x
            }
            if self.profile.mirror_y {
                y = -y
            }
            for _ in 0..self.profile.angle {
                (x, y) = (-y, x)
            }
            (x, y)
        };
        let a = original.last().context("空白作品")?;
        let b = planned.last().context("無定位")?;
        let (x, y) = turn(a.x as f64, a.y as f64);
        let (dx, dy) = ((b.x as f64 - x) / 10., (b.y as f64 - y) / 10.);
        let mut out = csv::Writer::from_writer(vec![239, 187, 191]);
        let mut header = vec![
            "序號",
            "輸出 X mm",
            "輸出 Y mm",
            "沿線 mm",
            "直徑 mm",
            "與前面亮片重疊",
        ];
        if ids.len() > 1 {
            header.extend(["物件序號", "線內序號", "重疊對象序號"]);
        }
        out.write_record(header)?;
        let mut grid = std::collections::HashMap::<(i32, i32), Vec<(f64, f64, usize)>>::new();
        let d = diameter as f64;
        let mut serial = 0;
        for &idx in ids {
            let l = self.layers.get(idx).context("走線已移除")?;
            let raw = crate::atelier::placements(l, pitch)
                .map_err(|e| anyhow::anyhow!("物件 {} 無法定位 · {e}", idx + 1))?;
            let mut r = csv::Reader::from_reader(&raw[..]);
            for row in r.records() {
                serial += 1;
                ensure!(serial <= 100000, "合併後超過十萬片，請分批製作");
                let line = row?;
                let (x, y) = turn(line[1].parse()?, line[2].parse()?);
                let (x, y) = (x + dx, y + dy);
                self.profile
                    .disc_clearance(self.hoop, x, y, d * 0.5 + 0.008)
                    .with_context(|| {
                        format!("物件 {} 第 {} 片外緣未通過框具檢查", idx + 1, &line[0])
                    })
                    .map_err(|e| anyhow::anyhow!("{e:#}"))?;
                let (gx, gy) = ((x / d).floor() as i32, (y / d).floor() as i32);
                let mut conflict = None;
                'near: for i in gx - 1..=gx + 1 {
                    for j in gy - 1..=gy + 1 {
                        if let Some(neighbors) = grid.get(&(i, j))
                            && let Some(&(_, _, other)) = neighbors
                                .iter()
                                .find(|(u, v, _)| (x - u).powi(2) + (y - v).powi(2) < d * d - 1e-8)
                        {
                            conflict = Some(other);
                            break 'near;
                        }
                    }
                }
                grid.entry((gx, gy)).or_default().push((x, y, serial));
                let mut record = vec![
                    serial.to_string(),
                    format!("{x:.2}"),
                    format!("{y:.2}"),
                    line[3].to_string(),
                    format!("{d:.1}"),
                    if conflict.is_some() { "重疊" } else { "—" }.into(),
                ];
                if ids.len() > 1 {
                    record.extend([
                        (idx + 1).to_string(),
                        line[0].to_string(),
                        conflict.map(|i| i.to_string()).unwrap_or_default(),
                    ]);
                }
                out.write_record(record)?;
            }
        }
        Ok(out.into_inner()?)
    }
}
impl Project {
    pub fn placement_sheet(&self, idx: usize, pitch: f32, diameter: f32) -> Result<Vec<u8>> {
        self.placement_set(&[idx], pitch, diameter)
    }
    pub fn placement_set(&self, ids: &[usize], pitch: f32, diameter: f32) -> Result<Vec<u8>> {
        use std::fmt::Write;
        let table = self.mounted_set(ids, pitch, diameter)?;
        let mut csv = csv::Reader::from_reader(&table[..]);
        let [w, h] = self.hoop;
        let [cx, cy] = self.profile.frame_center.map(|x| x as f64 / 10.);
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="{} {} {w} {h}"><g fill="none" stroke="#334455" stroke-width="0.12"><path d="M-2 0H2 M0 -2V2"/>"##,
            cx - w as f64 / 2.,
            -cy - h as f64 / 2.
        );
        for row in csv.records() {
            let row = row?;
            ensure!(&row[5] == "—", "第 {} 片重疊，請調整間距或直徑", &row[0]);
            let y = -row[2].parse::<f64>()?;
            write!(
                svg,
                r#"<circle cx="{}" cy="{y}" r="{}"/><circle cx="{}" cy="{y}" r="0.15"/>"#,
                &row[1],
                diameter as f64 / 2.,
                &row[1]
            )?;
        }
        svg.push_str("</g></svg>");
        Ok(svg.into_bytes())
    }
}
impl Line {
    pub fn foam(&self) -> Result<Self> {
        ensure!(
            !self.closed && self.knots.first() != self.knots.last() && self.knots.len() >= 2,
            "泡棉封口請選開放線"
        );
        let mut line = self.clone();
        let a = line.knots[0];
        let last = *line.knots.last().unwrap();
        let start = line.knots.iter().find(|&&p| p != a).unwrap();
        let end = line.knots.iter().rev().find(|&&p| p != last).unwrap();
        let room = length(a, *start)
            .min(length(last, *end))
            .min(length(a, last));
        let caps = (room / 5.)
            .floor()
            .min((line.width * 1.5).ceil() as f64)
            .min(6.) as u8;
        ensure!(caps > 0, "端部太短，請調整節點");
        line.mode = 3;
        line.step = 0.3;
        line.caps = caps;
        line.build()?;
        Ok(line)
    }
}

impl Project {
    /// Convert the whole selection or leave the original project untouched.
    pub fn foam_lines(&self, ids: &[usize]) -> Result<Self> {
        ensure!(
            !ids.is_empty() && ids.windows(2).all(|r| r[0] < r[1]),
            "請選取不同走線"
        );
        let mut p = self.clone();
        for &id in ids {
            let l = p.layers.get_mut(id).context("物件已移除")?;
            ensure!(
                !l.locked && !l.modified && l.parts() == 1,
                "第 {} 件已鎖定、手改或含換色",
                id + 1
            );
            let mut next = l.line.as_ref().context("請只選取原走線")?.foam()?.build()?;
            next.keep_properties(l);
            next.name = l.name.clone();
            *l = next;
        }
        p.sync_colors();
        let route = expand(&p.planned(&p.layers)?, p.trim)?;
        p.profile.check_path(&route, p.hoop)?;
        Ok(p)
    }
    pub fn clear_pitch(&self, ids: &[usize], pitch: f32, diameter: f32) -> Result<(f32, usize)> {
        ensure!(
            (1.0..=30.0).contains(&pitch) && (1.0..=15.).contains(&diameter),
            "請檢查間距與直徑"
        );
        // Bound the search. A larger pitch does not necessarily clear intersecting guides.
        let start = (pitch.max(diameter) * 10.).ceil() as usize;
        for j in (start..=300).take(41) {
            let step = j as f32 / 10.;
            let data = self.mounted_set(ids, step, diameter)?;
            let mut count = 0;
            let mut clear = true;
            for row in csv::Reader::from_reader(&data[..]).records() {
                if &row?[5] == "重疊" {
                    clear = false;
                    break;
                }
                count += 1;
            }
            if clear && count >= ids.len() {
                return Ok((step, count));
            }
        }
        anyhow::bail!("試算範圍內仍有重疊，請調整起點、方向或縮小直徑")
    }
}

//! Local digitizing operations. Distances in design space are tenths of a millimetre.
use crate::{dst::*, model::*, production::*};
use anyhow::{Context, Result, bail, ensure};
use zigzag_core::{design::Design, document::Document, formats, geom::P, params::Kind as Stitch};
pub fn catalog(index: usize) -> Result<Vec<Spool>> {
    let line = formats::thread_library::lines()
        .get(index)
        .context("找不到線卡")?;
    Ok(line
        .threads
        .iter()
        .map(|t| Spool {
            rgb: t.rgb,
            brand: line.maker.into(),
            material: line.line.into(),
            code: t.number.into(),
            name: t.name.into(),
            ..Spool::new(0)
        })
        .collect())
}
pub const MODES: [&str; 12] = [
    "填繡",
    "緞面",
    "走針",
    "螺旋填繡",
    "輪廓繡",
    "毛毯針",
    "十字繡",
    "迴紋繡",
    "小花樣",
    "雙色漸層",
    "貼布三段",
    "立體泡棉試樣",
];
#[derive(Clone)]
pub struct Digitize {
    pub mode: usize,
    pub fabric: usize,
    pub overlap: bool,
    pub split: f64,
    pub short: bool,
    pub minimum: f64,
    pub second: [u8; 3],
    pub motif: String,
    pub tile: f64,
    pub every: bool,
}
impl Default for Digitize {
    fn default() -> Self {
        Self {
            mode: 0,
            fabric: 0,
            overlap: true,
            split: 6.,
            short: true,
            minimum: 0.2,
            second: [234, 127, 53],
            motif: "0,1 1,0 2,1 1,2 0,1".into(),
            tile: 3.,
            every: false,
        }
    }
}
fn motif(text: &str) -> Result<Vec<Vec<(f64, f64)>>> {
    ensure!(text.len() <= 2048, "花樣點數過多");
    text.split('/')
        .map(|line| {
            let mut pts = vec![];
            for pair in line.split_whitespace() {
                let (x, y) = pair.split_once(',').context("花樣請填 X,Y，以空格分隔")?;
                let (x, y) = (x.parse::<f64>()?, y.parse::<f64>()?);
                ensure!(x.abs() <= 50. && y.abs() <= 50., "花樣座標超限");
                pts.push((x, y))
            }
            ensure!(
                pts.len() >= 2 && pts.iter().any(|p| p != &pts[0]),
                "花樣至少要有兩個不同的點"
            );
            Ok(pts)
        })
        .collect()
}
impl Layer {
    pub(crate) fn use_design_colors(&mut self, design: &Design) {
        if design.blocks.len() == self.parts() {
            self.inks = design
                .blocks
                .iter()
                .enumerate()
                .map(|(i, b)| Spool {
                    rgb: b.color,
                    name: format!("圖稿色 {}", i + 1),
                    ..Spool::new(i)
                })
                .collect()
        }
    }
    fn rebuilt(&self, d: &Document) -> Result<Self> {
        let mut new = Self::svg(&self.name, d.to_svg()?)?;
        let colors = std::mem::take(&mut new.inks);
        new.keep_properties(self);
        if !colors.is_empty() {
            new.inks = colors
                .into_iter()
                .map(|t| {
                    self.inks
                        .iter()
                        .find(|x| x.rgb == t.rgb)
                        .cloned()
                        .unwrap_or(t)
                })
                .collect()
        }
        new.raster = self.raster.clone();
        Ok(new)
    }
    pub fn digitize(
        &self,
        idx: usize,
        options: &Digitize,
        s: &Style,
        ink: [u8; 3],
    ) -> Result<Self> {
        ensure!(!self.locked, "請先解鎖物件");
        let o = options;
        let mut d = self.doc()?;
        ensure!(
            idx < d.shapes.len() && o.mode < MODES.len(),
            "請選取有效圖形"
        );
        d.settings.fabric = zigzag_core::params::FABRICS
            .get(o.fabric)
            .context("布料設定有誤")?
            .id
            .into();
        d.settings.remove_overlaps = o.overlap;
        d.settings.min_stitch_mm = o.minimum;
        let targets: Vec<usize> = if o.every {
            (0..d.shapes.len()).collect()
        } else {
            vec![idx]
        };
        for &i in &targets {
            let shape = &mut d.shapes[i];
            let p = &mut shape.params;
            let kind = match o.mode {
                0 | 9 => Stitch::Fill,
                1 | 11 => Stitch::Satin,
                2 => Stitch::Run,
                3 | 4 => Stitch::Contour,
                5 => Stitch::Blanket,
                6 => Stitch::Cross,
                7 => Stitch::Meander,
                8 => Stitch::Motif,
                10 => Stitch::Applique,
                _ => bail!("未知針法"),
            };
            p.kind = Some(kind);
            p.angle = Some(s.angle as f64);
            p.len = (s.length > 0.).then_some(s.length as f64);
            p.spacing = Some(if o.mode == 11 {
                (s.spacing as f64 * 0.7).max(0.2)
            } else {
                s.spacing as f64
            });
            p.underlay = Some(o.mode != 11 && s.underlay);
            p.pull = Some(s.pull as f64);
            p.short_stitches = Some(o.short);
            p.split = Some(o.split);
            p.spiral = Some(o.mode == 3);
            p.motif = None;
            p.tile = None;
            p.fade = None;
            p.colors = None;
            if o.mode == 8 {
                p.motif = Some(motif(&o.motif)?);
                p.tile = Some((o.tile, o.tile))
            }
            if !o.every || o.mode == 9 {
                p.thread = Some(ink);
                shape.color = ink;
            }
            if o.mode == 9 {
                ensure!(o.second != ink, "請挑選兩個不同顏色");
                p.fade = Some(100.);
            }
        }
        if o.mode == 9 {
            ensure!(targets.len() == 1, "漸層請逐圖形套用");
            d.settings.remove_overlaps = false;
            let duplicates = d.duplicate(&targets, P::new(0., 0.))?;
            let j = *duplicates.first().context("無法建立第二色")?;
            let shape = &mut d.shapes[j];
            shape.params.fade = Some(-100.);
            shape.params.thread = Some(o.second);
            shape.color = o.second;
            shape.params.underlay = Some(false);
        }
        let mut out = self.rebuilt(&d)?;
        if o.mode == 9 {
            ensure!(out.parts() >= 2, "未能建立兩段漸層")
        }
        if o.mode == 10 {
            ensure!(out.parts() >= 3, "此圖形無法產生三段貼布");
            out.note = "貼布 · 定位、固定、包邊。換色不保證機器暫停，請先核對面板。".into()
        }
        if o.mode == 11 {
            out.note = "泡棉密針試樣 · 需確認端部封口與材料厚度後試繡".into()
        }
        Ok(out)
    }
    pub fn offset_outline(&self, idx: usize, mm: f64, step: f64) -> Result<Self> {
        ensure!(!self.locked && mm.abs() <= 50., "請先解鎖或檢查偏移範圍");
        let mut d = self.doc()?;
        ensure!(idx < d.shapes.len(), "找不到選取的圖形");
        if mm != 0. {
            d.grow(idx, mm * 10.)?;
        }
        let other: Vec<_> = (0..d.shapes.len()).filter(|i| *i != idx).collect();
        if !other.is_empty() {
            d.delete_many(&other)?;
        }
        let p = &mut d.shapes[0].params;
        p.kind = Some(Stitch::Run);
        p.len = Some(step);
        p.underlay = Some(false);
        let mut out = self.rebuilt(&d)?;
        out.name = format!("輪廓 {mm:+.1} mm");
        out.color = false;
        out.raster = None;
        Ok(out)
    }
    pub fn slice(&self, idx: usize, cut: [[f64; 2]; 2]) -> Result<Self> {
        ensure!(!self.locked, "請先解鎖物件");
        let mut d = self.doc()?;
        ensure!(idx < d.shapes.len(), "找不到選取的圖形");
        let count = d.shapes.len();
        d.knife(&[idx], &cut.map(|[x, y]| P::new(10. * x, -10. * y)))?;
        ensure!(d.shapes.len() > count, "切割線需穿越完整輪廓");
        let mut out = self.rebuilt(&d)?;
        out.note = format!("已切割 · 可分別編輯 {} 個圖形", d.shapes.len());
        Ok(out)
    }
    pub fn simplify(&self, mm: f64) -> Result<Self> {
        ensure!(
            !self.locked && (0.01..=2.).contains(&mm),
            "請檢查簡化公差或解鎖"
        );
        let mut d = self.doc()?;
        d.simplify_paths(&(0..d.shapes.len()).collect::<Vec<_>>(), mm * 10.)?;
        self.rebuilt(&d)
    }
    pub fn split_runs(&self) -> Result<Vec<Self>> {
        ensure!(!self.locked && self.parts() > 1, "請選擇可編輯的多色物件");
        let mut prev = (0, 0);
        let mut layers = vec![];
        for (i, run) in self.points.split(|p| p.op == Kind::Color).enumerate() {
            ensure!(
                run.iter().any(|p| p.op == Kind::Sew),
                "有空色段，請先逐針修整"
            );
            let mut pts = vec![Point::new(prev.0, prev.1, Kind::Jump)];
            pts.extend_from_slice(run);
            let end = run.last().unwrap();
            prev = (end.x, end.y);
            let mut l = Layer::new(&format!("{} · {:02}", self.name, i + 1), pts);
            l.keep_properties(self);
            l.inks = vec![self.inks.get(i).cloned().unwrap_or_else(|| Spool::new(i))];
            l.color = i > 0 || self.color;
            l.modified = true;
            layers.push(l);
        }
        Ok(layers)
    }
}

impl Project {
    pub fn sewn_box(&self, ids: &[usize]) -> Result<[i32; 4]> {
        let mut bounds = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        for &id in ids {
            let l = self.layers.get(id).context("物件已變更")?;
            for p in l.points.iter().filter(|p| p.op == Kind::Sew) {
                let (x, y) = (p.x + l.x, p.y + l.y);
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x),
                    bounds[3].max(y),
                ];
            }
        }
        ensure!(bounds[0] <= bounds[2], "請先選取有落針的物件");
        Ok(bounds)
    }
    /// Scale in design axes and then rotate counter-clockwise in machine coordinates.
    pub fn reshape(
        &mut self,
        ids: &[usize],
        scale: [f64; 2],
        degrees: f64,
        redraw: bool,
        keep_pitch: bool,
    ) -> Result<()> {
        ensure!(
            scale.iter().all(|v| (0.2..=3.).contains(&v.abs())) && degrees.abs() <= 360.,
            "請使用 20–300% 與 ±360° 以內的角度"
        );
        let (s, c) = match degrees.rem_euclid(360.) {
            0. => (0., 1.),
            90. => (1., 0.),
            180. => (0., -1.),
            270. => (-1., 0.),
            _ => (
                libm::sin(degrees.to_radians()),
                libm::cos(degrees.to_radians()),
            ),
        };
        let [x, y] = scale;
        self.transform_selection(
            ids,
            [x * c, x * s, -y * s, y * c],
            false,
            redraw,
            keep_pitch,
        )
    }
    /// Transform about one common sewn bounding box. Commit only if all layers could be planned.
    pub fn transform_set(
        &mut self,
        ids: &[usize],
        action: usize,
        ratio: f64,
        redraw: bool,
    ) -> Result<()> {
        self.transform_density(ids, action, ratio, redraw, false)
    }
    pub fn transform_density(
        &mut self,
        ids: &[usize],
        action: usize,
        ratio: f64,
        redraw: bool,
        keep_pitch: bool,
    ) -> Result<()> {
        ensure!(
            !ids.is_empty() && (1..=6).contains(&action) && (0.1..=5.).contains(&ratio),
            "請選取物件與有效倍率"
        );
        let m = match action {
            1 => [ratio, 0., 0., ratio],
            2 => [0., 1., -1., 0.],
            3 => [0., -1., 1., 0.],
            4 => [-1., 0., 0., 1.],
            5 => [1., 0., 0., -1.],
            _ => [1., 0., 0., 1.],
        };
        self.transform_selection(ids, m, action == 6, redraw, keep_pitch)
    }
    fn transform_selection(
        &mut self,
        ids: &[usize],
        m: [f64; 4],
        center: bool,
        redraw: bool,
        keep_pitch: bool,
    ) -> Result<()> {
        let [x0, y0, x1, y1] = self.sewn_box(ids)?;
        let mut seen = std::collections::HashSet::new();
        for &id in ids {
            ensure!(seen.insert(id), "選取物件重複");
            ensure!(!self.layers[id].locked, "選取範圍含鎖定物件");
        }
        let cx = (x0 + x1) as f64 / 2.;
        let cy = (y0 + y1) as f64 / 2.;
        let [a, b, c, d] = m;
        let (sx, sy) = (libm::hypot(a, b), libm::hypot(c, d));
        let apply = |x: f64, y: f64| [x * a + y * c, x * b + y * d];
        let local = |x: i32, y: i32| apply(x as f64, y as f64).map(|v| v.round() as i32);
        let mut next = self.layers.clone();
        for &id in ids {
            let l = &mut next[id];
            let [dx, dy] = apply(l.x as f64 - cx, l.y as f64 - cy);
            let [x, y] = if center { [dx, dy] } else { [dx + cx, dy + cy] };
            if !center {
                if redraw && !l.modified && l.line.is_some() {
                    let mut line = l.line.clone().unwrap();
                    for p in &mut line.knots {
                        *p = local(p[0], p[1]);
                    }
                    let mut out = line.build()?;
                    out.keep_properties(l);
                    out.name = l.name.clone();
                    *l = out;
                } else if redraw && !l.modified && l.source.is_some() {
                    *l = l.transform_vector(m)?;
                } else {
                    for p in &mut l.points {
                        [p.x, p.y] = local(p.x, p.y);
                    }
                    if let Some(line) = &mut l.line {
                        for pt in &mut line.knots {
                            *pt = local(pt[0], pt[1]);
                        }
                    }
                    l.modified = true;
                    l.reusable = false;
                    if redraw && ((sx - 1.).abs() > 1e-7 || (sy - 1.).abs() > 1e-7) {
                        let pre = stats(&l.points).stitches;
                        let mut runs = 0;
                        if keep_pitch {
                            (l.points, runs) =
                                crate::repair::keep_pitch(&self.layers[id].points, &l.points)?;
                        }
                        l.points = crate::finishing::restep(
                            &l.points,
                            self.profile.max_stitch.clamp(0.3, 12.1),
                            sx.min(sy) < 1.,
                        )?;
                        l.note = format!(
                            "分針 {} → {} 針 · 重排 {runs} 段包針或填繡，請核對密度",
                            pre,
                            stats(&l.points).stitches
                        );
                    } else {
                        l.note = "針跡變形，請核對密度。日後重算會取代這次針點變形。".into()
                    }
                }
            }
            l.x = x.round() as i32;
            l.y = y.round() as i32;
        }
        expand(&route(&next, &self.profile)?, self.trim)?;
        self.layers = next;
        self.sync_colors();
        Ok(())
    }
    /// Reorder only inside contiguous islands. Never cross a manual, ordered or imported object.
    pub fn arrange(&mut self, group: bool) -> Result<(f64, f64)> {
        ensure!(
            (2..=10000).contains(&self.layers.len()),
            "請選用 2 至 10000 個物件的作品"
        );
        self.sync_colors();
        let distance = |layers: &[Layer]| -> Result<f64> {
            let v = expand(&route(layers, &self.profile)?, self.trim)?;
            Ok(crate::sheet::inspect(&v, self.trim, &self.profile)
                .sections
                .iter()
                .map(|s| s.travel)
                .sum())
        };
        let before = distance(&self.layers)?;
        let anchor = |l: &Layer| {
            l.locked
                || l.group != 0
                || l.parts() != 1
                || l.modified
                || l.original.is_some()
                || l.points.is_empty()
                || l.link == Link::Sew
        };
        let layers = &self.layers;
        let mut order = vec![];
        let mut start = 0;
        let mut pos = (0, 0);
        let mut eligible = false;
        let fixed =
            |i: usize| anchor(&layers[i]) || layers.get(i + 1).is_some_and(|l| l.link == Link::Sew);
        while start < layers.len() {
            let mut end = start + 1;
            if !fixed(start) {
                while end < layers.len()
                    && end - start < 2000
                    && !fixed(end)
                    && (group || !layers[end].color && layers[end].inks == layers[start].inks)
                {
                    end += 1;
                }
            }
            eligible |= end - start >= 2;
            let mut left = (start..end).collect::<Vec<_>>();
            while !left.is_empty() {
                let at = left
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, i)| {
                        let l = &layers[**i];
                        let pt = l
                            .points
                            .first()
                            .copied()
                            .unwrap_or(Point::new(0, 0, Kind::Jump));
                        (
                            order
                                .last()
                                .is_some_and(|&k: &usize| layers[k].inks != l.inks),
                            i64::from(pt.x + l.x - pos.0).pow(2)
                                + i64::from(pt.y + l.y - pos.1).pow(2),
                        )
                    })
                    .unwrap()
                    .0;
                let i = left.remove(at);
                order.push(i);
                let l = &layers[i];
                if let Some(b) = l.points.last() {
                    pos = (b.x + l.x, b.y + l.y)
                }
            }
            start = end;
        }
        ensure!(
            eligible,
            "沒有可重排的相鄰物件。已保留群組、鎖定、平針接線、多色、手改及 DST 順序。"
        );
        let mut sorted = self.clone();
        sorted.move_order(&order)?;
        for i in 1..order.len() {
            if group && !fixed(order[i]) && !fixed(order[i - 1]) {
                sorted.layers[i].color = sorted.layers[i].inks != sorted.layers[i - 1].inks
            }
        }
        sorted.sync_colors();
        let after = distance(&sorted.layers)?;
        ensure!(
            group || after < before - 0.001,
            "候選順序沒有縮短移框，保留原順序"
        );
        if group {
            ensure!(
                sorted.schedule(&sorted.layers).len() <= self.schedule(layers).len(),
                "候選順序增加換色，保留原順序"
            );
        }
        self.layers = sorted.layers;
        self.sync_colors();
        Ok((before, after))
    }
}
/// Only extract a complete, unique and internally consistent embedded DST.
pub fn embedded(input: &[u8]) -> Result<Vec<u8>> {
    let label = crate::artwork::legacy_label(input)?;
    optional_embedded(input)?.with_context(|| {
        format!("辨識為 {label}，未找到可驗證的完整內嵌 DST。請配對另存的 DST，或檢查 PFD 縮圖。")
    })
}
pub(crate) fn optional_embedded(input: &[u8]) -> Result<Option<Vec<u8>>> {
    crate::artwork::legacy_label(input)?;
    ensure!(input.len() <= 25_000_000, "來源檔過大");
    let mut candidate = None;
    for (n, (i, _)) in input
        .windows(3)
        .enumerate()
        .filter(|(_, b)| *b == b"LA:")
        .enumerate()
    {
        ensure!(n < 128, "候選標記過多");
        let Some(b) = input.get(i + 512..) else {
            continue;
        };
        if !input[i..i + 512].windows(3).any(|k| k == b"ST:") {
            continue;
        }
        let Some(end) = b
            .as_chunks::<3>()
            .0
            .iter()
            .take(MAX + 1)
            .position(|r| *r == [0, 0, 243])
        else {
            continue;
        };
        let bytes = &input[i..i + 512 + 3 * (end + 1)];
        if let Ok(old) = read(bytes) {
            let st = stats(&old.points);
            if old.reported[0] as usize == old.points.len().saturating_sub(3 * st.fours)
                && old.reported[1] as usize == st.changes + 1
                && old.reported[2..] == st.bounds
            {
                ensure!(candidate.is_none(), "找到多份子檔，請先由原軟體確認圖樣");
                candidate = Some(bytes.to_vec())
            }
        }
    }
    Ok(candidate)
}

/// Sample a hand-drawn guide for a separate placement sheet. No sequin commands in the DST.
pub fn placements(layer: &Layer, pitch: f32) -> Result<Vec<u8>> {
    let mut path = layer.line.clone().context("請先選手畫線")?;
    ensure!(
        !layer.modified && (1.0..=30.).contains(&pitch),
        "請先核對未修改的原走線與間距"
    );
    path.mode = 0;
    path.step = 0.5;
    path.lock = 0;
    let pts = path.build()?.points;
    let mut writer = csv::Writer::from_writer(vec![239, 187, 191]);
    writer.write_record(["亮片定位序號", "設計 X mm", "設計 Y mm", "沿線 mm"])?;
    let mut next = 0.;
    let mut distance = 0.;
    let mut n = 0;
    let mut previous: Option<&Point> = None;
    for p in pts.iter().filter(|p| p.op == Kind::Sew) {
        if let Some(q) = previous {
            let dx = (p.x - q.x) as f64;
            let dy = (p.y - q.y) as f64;
            let len = libm::hypot(dx, dy);
            while len > 0. && next <= distance + len {
                let frac = (next - distance) / len;
                let x = ((q.x + layer.x) as f64 + dx * frac) / 10.;
                let y = ((q.y + layer.y) as f64 + dy * frac) / 10.;
                n += 1;
                ensure!(n <= 100000, "請縮短路線");
                writer.write_record([
                    n.to_string(),
                    format!("{x:.2}"),
                    format!("{y:.2}"),
                    format!("{:.2}", next / 10.),
                ])?;
                next += pitch as f64 * 10.;
            }
            distance += len;
        }
        previous = Some(p)
    }
    ensure!(n > 0, "請加長路線");
    Ok(writer.into_inner()?)
}

impl Layer {
    fn transform_vector(&self, [a, b, c, d]: [f64; 4]) -> Result<Self> {
        let mut doc = self.doc()?;
        doc.transform(
            &(0..doc.shapes.len()).collect::<Vec<_>>(),
            [a, -b, -c, d, 0., 0.],
        )?;
        let mut out = self.rebuilt(&doc)?;
        out.inks = self.inks.clone();
        if self.recipe.is_some() {
            let [u, v, w, z] = self.text_transform.unwrap_or([1., 0., 0., 1.]);
            out.text_transform = Some([a * u + c * v, b * u + d * v, a * w + c * z, b * w + d * z]);
            out.recipe = self.recipe.clone();
            out.font_id = self.font_id;
        }
        out.note = "已依向量重算，請核對實際落針尺寸".into();
        Ok(out)
    }
    pub fn reletter(&self, text: &str, style: &Style, font: &[u8]) -> Result<Self> {
        ensure!(!self.locked && self.recipe.is_some(), "請選可編輯文字");
        let mut fresh = lettering(text, style, font)?;
        if let Some(m) = self.text_transform {
            ensure!(
                m.iter().all(|v| v.abs() <= 100.),
                "累積變形過大，請重新建立文字"
            );
            fresh = fresh.transform_vector(m)?;
        }
        fresh.keep_properties(self);
        Ok(fresh)
    }
}

impl Project {
    pub fn match_brand(&self, brand: usize) -> Result<(Vec<Spool>, Vec<f64>)> {
        let card = formats::thread_library::lines()
            .get(brand)
            .context("線卡不存在")?;
        let mut schedule = self.schedule(&self.layers);
        ensure!(
            (1..=1000).contains(&schedule.len()),
            "請選用 1–1000 段的作品"
        );
        let mut differences = Vec::with_capacity(schedule.len());
        for item in &mut schedule {
            let (t, d) = card.nearest(item.rgb);
            differences.push(d);
            *item = Spool {
                rgb: t.rgb,
                brand: card.maker.into(),
                material: card.line.into(),
                code: t.number.into(),
                name: t.name.into(),
                needle: item.needle,
                weight: String::new(),
            };
        }
        Ok((schedule, differences))
    }
    pub fn put_schedule(&mut self, slots: &[Spool]) -> Result<()> {
        ensure!(
            self.schedule(&self.layers).len() == slots.len() && slots.iter().all(Spool::valid),
            "配線表與作品不符"
        );
        let mut i = 0;
        for l in self.layers.iter_mut().filter(|l| !l.points.is_empty()) {
            if i > 0 && !l.color {
                i -= 1;
            }
            let end = i + l.parts();
            l.inks = slots[i..end].to_vec();
            i = end;
        }
        self.sync_colors();
        Ok(())
    }
}

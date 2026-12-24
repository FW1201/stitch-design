//! Editing a DST is local to needle runs. Travel, colour and cut events are never interpolated.
use crate::{dst::*, model::*, production::*};
use anyhow::{Context, Result, ensure};
use std::ops::Range;

fn delta(a: Point, b: Point) -> [f64; 2] {
    [b.x as f64 - a.x as f64, b.y as f64 - a.y as f64]
}
fn norm(v: [f64; 2]) -> f64 {
    libm::hypot(v[0], v[1])
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

// Find disjoint candidate spans inside mixed runs. A break resets handedness.
// These are editor suggestions only, never automatic changes to the needle stream.
pub fn candidates(points: &[Point]) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut sign = 0.;
    for (i, q) in points.windows(3).enumerate() {
        if i < start {
            continue;
        }
        if q.iter().all(|p| p.op == Kind::Sew)
            && let Some((next, _)) = regular(q, sign)
        {
            sign = next;
            if i + 3 - start == 10000 {
                result.push(start..i + 3);
                start = i + 3;
                sign = 0.;
            }
        } else {
            if i + 2 - start >= 8 {
                result.push(start..i + 2);
                start = i + 2;
            } else {
                start = i + 1;
            }
            sign = 0.;
        }
    }
    if points.len() >= start + 8 {
        result.push(start..points.len());
    }
    result
}
fn regular(q: &[Point], sign: f64) -> Option<(f64, f64)> {
    let u = delta(q[0], q[1]);
    let v = delta(q[1], q[2]);
    let t = delta(q[0], q[2]);
    let step = norm(t);
    let cross = u[0] * t[1] - u[1] * t[0];
    (step >= 1.
        && step <= norm(u) * 1.3
        && norm(u) >= 4.
        && norm(v) >= 4.
        && dot(u, v) < -0.55 * norm(u) * norm(v)
        && cross.abs() > 0.65 * norm(u) * step
        && sign * cross <= 0.)
        .then_some((cross, step))
}

// A narrow class of stitches: alternating, roughly parallel edges advancing without reversals.
// No attempt to classify lock stitches, fills, or a mixed run.
pub fn rails(run: &[Point]) -> Result<f64> {
    ensure!(
        (8..=10000).contains(&run.len())
            && run.iter().all(|p| p.op == Kind::Sew
                && p.x.unsigned_abs() <= 99999
                && p.y.unsigned_abs() <= 99999),
        "請選 8–10000 個連續交替落針"
    );
    let mut d = 0.;
    let mut sign = 0.;
    for q in run.windows(3) {
        let (cross, step) = regular(q, sign).context("此段含轉折、鎖針或非規則包針，請縮小範圍")?;
        sign = cross;
        d += step;
    }
    Ok(d / (run.len() - 2) as f64 / 10.)
}
pub fn respace(run: &[Point], mm: f32) -> Result<Vec<Point>> {
    graduated(run, mm, mm)
}
/// Vary the same-side pitch along each rail. The two endpoints on each rail
/// and the parity of the final crossing remain fixed.
pub fn graduated(run: &[Point], start: f32, end_pitch: f32) -> Result<Vec<Point>> {
    let out = spread(run, start, end_pitch)?;
    rails(&out).context("新間距會造成針列折返或過疏，請縮小調整幅度")?;
    Ok(out)
}
fn spread(run: &[Point], start: f32, end_pitch: f32) -> Result<Vec<Point>> {
    let avg = rails(run)?;
    ensure!(
        [start, end_pitch].iter().all(|v| (0.2..=5.).contains(v)),
        "同側針距請設 0.2–5 mm"
    );
    let mm = (start as f64 + end_pitch as f64) * 0.5;
    let odd = run.len() % 2;
    // Fix the two rail endpoints, preserving the side of the last stitch.
    let steps = ((run.len() - 1) / 2) as f64;
    let n = (steps * avg / mm).round().max((3 + odd) as f64) as usize * 2 + 2 - odd;
    ensure!(n <= 10000, "重排後超過 10000 針");
    let mut out = vec![run[0]; n];
    for side in 0..2 {
        let edge: Vec<_> = run.iter().copied().skip(side).step_by(2).collect();
        let mut distance = vec![0.];
        for ab in edge.windows(2) {
            distance.push(distance.last().unwrap() + norm(delta(ab[0], ab[1])));
        }
        let end = edge.len() - 1;
        let mut j = 1;
        let count = (n + 1 - side) / 2;
        for k in 0..count {
            let t = k as f64 / (count - 1) as f64;
            let d = if start == end_pitch {
                distance[end] * k as f64 / (count - 1) as f64
            } else if k == count - 1 {
                distance[end]
            } else {
                distance[end] * t * (start as f64 + 0.5 * (end_pitch as f64 - start as f64) * t)
                    / mm
            };
            while j < end && distance[j] < d {
                j += 1
            }
            let a = edge[j - 1];
            let v = delta(a, edge[j]);
            let f = (d - distance[j - 1]) / (distance[j] - distance[j - 1]);
            out[2 * k + side] = Point::new(
                a.x + (v[0] * f).round() as i32,
                a.y + (v[1] * f).round() as i32,
                Kind::Sew,
            );
        }
    }
    ensure!(
        out.first() == run.first() && out.last() == run.last(),
        "重排後起訖不符"
    );
    Ok(out)
}
/// Move both rails outwards, or inwards when negative. The first and last
/// stitch stay, so the neighbouring travel and cut records remain valid.
pub fn widen(run: &[Point], mm: f32) -> Result<Vec<Point>> {
    rails(run)?;
    let out = shifted(run, mm)?;
    sound(&out, run)?;
    Ok(out)
}
fn shifted(run: &[Point], mm: f32) -> Result<Vec<Point>> {
    ensure!((-1. ..=1.).contains(&mm), "每側請設 −1 到 1 mm");
    let n = run.len();
    // One crossing swings with the needle grid. Average the crossings around
    // it, always measured from the odd rail to the even one.
    let across: Vec<[f64; 2]> = (1..n)
        .map(|i| {
            let d = delta(run[i - 1], run[i]);
            if i % 2 == 1 { d } else { d.map(|v| -v) }
        })
        .collect();
    let shift = mm as f64 * 10.;
    // On a slant, rounding every stitch alike would lose up to a third of a
    // small amount. Carry the remainder along each rail instead.
    let mut rest = [[0.; 2]; 2];
    Ok((0..n)
        .map(|i| {
            if i == 0 || i + 1 == n {
                return run[i];
            }
            let near = &across[i.saturating_sub(4)..(i + 4).min(n - 1)];
            let d = near
                .iter()
                .fold([0., 0.], |s, d| [s[0] + d[0], s[1] + d[1]]);
            let f = if i % 2 == 1 { shift } else { -shift } / norm(d).max(1e-9);
            let carry = &mut rest[i % 2];
            let step = [0, 1].map(|k| {
                let want = d[k] * f + carry[k];
                carry[k] = want - want.round();
                want.round() as i32
            });
            Point::new(run[i].x + step[0], run[i].y + step[1], Kind::Sew)
        })
        .collect())
}
/// Every crossing must keep its direction, stay within one DST record and
/// neither rail may run backwards.
fn sound(out: &[Point], run: &[Point]) -> Result<()> {
    match unsound(out, run) {
        None => Ok(()),
        Some(i) => anyhow::bail!("第 {} 針附近太窄、太寬或轉折過急，請縮小調整幅度", i + 1),
    }
}
fn unsound(out: &[Point], run: &[Point]) -> Option<usize> {
    for i in 1..out.len() {
        let (a, b) = (delta(run[i - 1], run[i]), delta(out[i - 1], out[i]));
        let far = (out[i].x - out[i - 1].x)
            .abs()
            .max((out[i].y - out[i - 1].y).abs());
        if norm(b) < 4. || far > 121 || dot(a, b) <= 0.5 * norm(a) * norm(b) {
            return Some(i);
        }
        if i >= 2 && dot(delta(run[i - 2], run[i]), delta(out[i - 2], out[i])) < 0. {
            return Some(i - 1);
        }
    }
    None
}
/// How a stretch of satin is to be sewn again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recipe {
    /// Same-side pitch at the start and at the end, in millimetres.
    Pitch(f32, f32),
    /// Added to each side, in millimetres.
    Width(f32),
}
impl Recipe {
    pub fn apply(self, run: &[Point]) -> Result<Vec<Point>> {
        match self {
            Self::Pitch(a, b) => graduated(run, a, b),
            Self::Width(mm) => widen(run, mm),
        }
    }
    /// The same recipe for a part of the original stretch, from and to in 0–1.
    pub fn part(self, [from, to]: [f32; 2]) -> Self {
        match self {
            Self::Pitch(a, b) if a != b => Self::Pitch(a + (b - a) * from, a + (b - a) * to),
            other => other,
        }
    }
    /// Index in the input next to the first fault, if the recipe fails.
    fn fault(self, run: &[Point]) -> Option<usize> {
        let (out, i) = match self {
            Self::Pitch(a, b) => {
                let out = spread(run, a, b).ok()?;
                let mut sign = 0.;
                let i = out.windows(3).position(|q| match regular(q, sign) {
                    Some((cross, _)) => {
                        sign = cross;
                        false
                    }
                    None => true,
                })? + 1;
                (out, i)
            }
            Self::Width(mm) => {
                let out = shifted(run, mm).ok()?;
                let i = unsound(&out, run)?;
                (out, i)
            }
        };
        let far = |p: &Point| norm(delta(out[i], *p));
        (0..run.len()).min_by(|&a, &b| far(&run[a]).total_cmp(&far(&run[b])))
    }
}
/// A usable part of a stretch and its share of the original length.
pub type Part = (Range<usize>, [f32; 2]);
/// Cut a stretch at each fault and keep the parts the recipe accepts. Stitches
/// between the parts stay as they are.
pub fn split_to_fit(run: &[Point], recipe: Recipe) -> Vec<Part> {
    let total = run.len().max(2) as f32 - 1.;
    let mut parts = Vec::new();
    let mut todo: Vec<_> = std::iter::once(0..run.len()).collect();
    while let Some(r) = todo.pop() {
        if r.len() < 8 {
            continue;
        }
        let share = [r.start as f32 / total, (r.end - 1) as f32 / total];
        let part = recipe.part(share);
        let input = &run[r.clone()];
        if part.apply(input).is_ok() {
            parts.push((r, share));
            continue;
        }
        let Some(i) = part.fault(input) else { continue };
        let cut = r.start + i.clamp(1, r.len() - 1);
        // Later part first, so the parts come out in sewing order.
        todo.push(cut..r.end);
        todo.push(r.start..cut);
    }
    parts
}
pub fn outline(run: &[Point]) -> Result<Vec<u8>> {
    rails(run)?;
    let mut ring: Vec<_> = run
        .iter()
        .step_by(2)
        .chain(run.iter().skip(1).step_by(2).rev())
        .collect();
    let x = ring.iter().map(|p| p.x).min().unwrap();
    let y = ring.iter().map(|p| p.y).max().unwrap();
    let w = ring.iter().map(|p| p.x - x).max().unwrap();
    let h = ring.iter().map(|p| y - p.y).max().unwrap();
    ensure!(w > 0 && h > 0 && w.max(h) <= 10000, "輪廓範圍異常");
    let d = ring
        .drain(..)
        .map(|p| format!("{} {}", p.x - x, y - p.y))
        .collect::<Vec<_>>()
        .join(" ");
    Ok(format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {w} {h}"><path fill="#167c81" d="M{d}Z"/></svg>"##,w as f64/10.,h as f64/10.).into_bytes())
}
impl Layer {
    pub fn patch(&self, r: Range<usize>, new: &[Point]) -> Result<Self> {
        ensure!(!self.locked, "物件已鎖定");
        let old = self.points.get(r.clone()).context("指令範圍已變更")?;
        ensure!(
            old.len() >= 2 && new.len() >= 2 && old.iter().chain(new).all(|p| p.op == Kind::Sew),
            "僅能替換連續落針，請避開移框、剪線及換色"
        );
        ensure!(
            old.first() == new.first() && old.last() == new.last(),
            "替換須保留兩端針點，請復原起訖或另建副本"
        );
        ensure!(self.points.len() - r.len() + new.len() <= MAX, "指令超限");
        let mut result = self.clone();
        result.points.splice(r, new.iter().copied());
        result.modified = true;
        result.reusable = false;
        result.note = format!("局部重建 {} → {} 針。{}", old.len(), new.len(), self.note);
        Ok(result)
    }
    pub fn patch_line(&self, r: Range<usize>, line: &Line) -> Result<Self> {
        let mut pts = line.build()?.points;
        pts.remove(0);
        for p in &mut pts {
            p.x -= self.x;
            p.y -= self.y;
        }
        self.patch(r, &pts)
    }
}
impl Project {
    pub fn checked_patch(&self, id: usize, layer: Layer) -> Result<Self> {
        let mut copy = self.clone();
        *copy.layers.get_mut(id).context("來源已移除")? = layer;
        let output = expand(&copy.planned(&copy.layers)?, copy.trim)?;
        copy.profile.check_path(&output, copy.hoop)?;
        Ok(copy)
    }
}
// Refit only disjoint, independently validated two-rail spans. Preserve all other commands.
pub(crate) fn keep_pitch(before: &[Point], scaled: &[Point]) -> Result<(Vec<Point>, usize)> {
    ensure!(before.len() == scaled.len(), "縮放前後指令不符");
    let mut out = Vec::with_capacity(before.len());
    let mut count = 0;
    let mut start = 0;
    // Reserve fill regions before searching for satin. Never classify an
    // unsupported scaled fill as a set of unrelated short satin columns.
    let mut spans: Vec<(Range<usize>, Option<Vec<Point>>)> = Vec::new();
    let mut added = 0;
    let mut base = 0;
    for r in crate::fabric::fills(before)
        .into_iter()
        .chain(std::iter::once(before.len()..before.len()))
    {
        spans.extend(
            candidates(&before[base..r.start])
                .into_iter()
                .map(|s| (s.start + base..s.end + base, None)),
        );
        base = r.end;
        if r.is_empty() {
            break;
        }
        let rows = crate::fabric::Rows::detect(&before[r.clone()])?;
        if let Ok(b) = crate::fabric::Rows::detect(&scaled[r.clone()])
            && ((rows.pitch - b.pitch).abs() > 0.01 || b.step > rows.step + 0.1)
            && let Ok(next) = b.rebuild(rows.pitch.clamp(0.2, 2.), rows.step.clamp(0.6, 10.), true)
            && (rows.count() != crate::fabric::Rows::detect(&next)?.count()
                || next.len() != r.len())
        {
            added += next.len();
            ensure!(added <= MAX, "密度重算後指令超限");
            spans.push((r, Some(next)));
        }
    }
    // Splice in input order, including satin spans before any later fill.
    for (span, fill) in spans {
        let a = &before[span.clone()];
        let b = &scaled[span.clone()];
        if let Some(next) = fill.or_else(|| {
            respace(b, rails(a).ok()? as f32)
                .ok()
                .filter(|v| v.len() != a.len())
        }) {
            ensure!(
                out.len() + span.start - start + next.len() <= MAX,
                "密度重算後指令超限"
            );
            out.extend_from_slice(&scaled[start..span.start]);
            out.extend(next);
            start = span.end;
            count += 1;
        }
    }
    out.extend_from_slice(&scaled[start..]);
    ensure!(out.len() <= MAX, "密度重算後指令超限");
    Ok((out, count))
}

impl Layer {
    /// One immutable source and one splice pass. Reject invalid batches before committing.
    pub fn refit_columns(&self, ranges: &[Range<usize>], mm: f32) -> Result<Self> {
        self.refit_gradient(ranges, mm, mm)
    }
    pub fn refit_gradient(&self, ranges: &[Range<usize>], start: f32, end: f32) -> Result<Self> {
        self.refit(ranges, start, end, None)
    }
    pub fn refit_fills(
        &self,
        ranges: &[Range<usize>],
        pitch: f32,
        step: f32,
        stagger: bool,
    ) -> Result<Self> {
        self.refit(ranges, pitch, pitch, Some((step, stagger)))
    }
    fn refit(
        &self,
        ranges: &[Range<usize>],
        mm: f32,
        end_pitch: f32,
        fill: Option<(f32, bool)>,
    ) -> Result<Self> {
        let mut result = self.resew(ranges, |_, input| {
            if let Some((step, stagger)) = fill {
                crate::fabric::Rows::detect(input).and_then(|rows| rows.rebuild(mm, step, stagger))
            } else {
                graduated(input, mm, end_pitch)
            }
        })?;
        let label = if fill.is_some() {
            "填繡列距"
        } else {
            "包針同側"
        };
        result.note = if mm == end_pitch {
            format!("共重排 {} 段 · {label}目標 {mm:.2} mm", ranges.len())
        } else {
            format!(
                "共重排 {} 段包針 · 同側 {mm:.2} → {end_pitch:.2} mm",
                ranges.len()
            )
        };
        Ok(result)
    }
    /// Refit parts of satin columns, each with its share of the recipe.
    pub fn refit_parts(&self, parts: &[Part], recipe: Recipe) -> Result<Self> {
        let ranges: Vec<_> = parts.iter().map(|p| p.0.clone()).collect();
        let mut result = self.resew(&ranges, |i, input| recipe.part(parts[i].1).apply(input))?;
        let n = parts.len();
        result.note = match recipe {
            Recipe::Pitch(a, b) if a == b => format!("共重排 {n} 段 · 包針同側目標 {a:.2} mm"),
            Recipe::Pitch(a, b) => format!("共重排 {n} 段包針 · 同側 {a:.2} → {b:.2} mm"),
            Recipe::Width(mm) => format!(
                "共{} {n} 段包針 · 每側 {:.2} mm",
                if mm < 0. { "收窄" } else { "加寬" },
                mm.abs()
            ),
        };
        Ok(result)
    }
    fn resew(
        &self,
        ranges: &[Range<usize>],
        make: impl Fn(usize, &[Point]) -> Result<Vec<Point>>,
    ) -> Result<Self> {
        ensure!(!self.locked && !ranges.is_empty(), "請選取未鎖定物件的針段");
        let mut output = Vec::new();
        let mut cursor = 0;
        for (i, r) in ranges.iter().enumerate() {
            let input = self.points.get(r.clone()).context("範圍超出來源")?;
            ensure!(cursor <= r.start, "針段重疊或次序有誤");
            let next = make(i, input).map_err(|e| anyhow::anyhow!("第 {} 段 · {e}", i + 1))?;
            ensure!(
                input.first() == next.first() && input.last() == next.last(),
                "起訖不符"
            );
            ensure!(
                output.len() + r.start - cursor + next.len() <= MAX,
                "重排後指令超限"
            );
            output.extend_from_slice(&self.points[cursor..r.start]);
            output.extend(next);
            cursor = r.end;
        }
        output.extend_from_slice(&self.points[cursor..]);
        ensure!(output.len() <= MAX, "重排後指令超限");
        let mut result = self.clone();
        result.points = output;
        result.modified = true;
        result.reusable = false;
        Ok(result)
    }
    pub fn restore_dst(&self) -> Result<Self> {
        ensure!(!self.locked, "物件已鎖定");
        let mut result = self.clone();
        result.points = read(self.original.as_deref().context("找不到原始 DST")?)?.points;
        ensure!(
            result.parts() == self.parts(),
            "換色段數已改變，請另存原始 DST 後重新匯入"
        );
        result.modified = false;
        result.reusable = false;
        result.note = "已還原原始 DST 針跡，保留物件位置與配線。".into();
        Ok(result)
    }
}

/// Distances between the actual sewn segments and rail edges, in 0.1 mm units.
/// Stop at the first contact per pair. A bounded work budget avoids hanging
/// the editor on dense overlapping runs.
pub fn close_columns(
    points: &[Point],
    runs: &[Range<usize>],
    chosen: &[bool],
) -> Result<Vec<(usize, usize, f64)>> {
    close_columns_at(points, runs, chosen, 2)
}
/// Inclusive threshold in tenths of a millimetre, in the same units as the geometry.
pub fn close_columns_at(
    points: &[Point],
    runs: &[Range<usize>],
    chosen: &[bool],
    limit: i32,
) -> Result<Vec<(usize, usize, f64)>> {
    ensure!((0..=10).contains(&limit), "間距範圍為 0–1 mm");
    ensure!(runs.len() == chosen.len(), "選取段數有誤");
    fn dist(p: Point, a: Point, b: Point) -> f64 {
        let d = delta(a, b);
        let v = delta(a, p);
        let t = (dot(v, d) / dot(d, d).max(1.)).clamp(0., 1.);
        norm([v[0] - t * d[0], v[1] - t * d[1]])
    }
    fn gap(a: Point, b: Point, c: Point, d: Point) -> f64 {
        let side = |p, q, r| {
            let [x, y] = delta(p, q);
            let [u, v] = delta(p, r);
            x * v - y * u
        };
        if side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0. {
            return 0.;
        }
        dist(a, c, d)
            .min(dist(b, c, d))
            .min(dist(c, a, b))
            .min(dist(d, a, b))
    }
    let mut boxes = Vec::new();
    let mut prev = 0;
    for (i, r) in runs.iter().enumerate() {
        ensure!(
            r.start >= prev && r.end <= points.len() && r.len() >= 2,
            "段落範圍有誤"
        );
        prev = r.end;
        let mut b = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];
        for p in &points[r.clone()] {
            ensure!(
                p.op == Kind::Sew && p.x.unsigned_abs() <= 109999 && p.y.unsigned_abs() <= 109999,
                "請僅檢查連續落針"
            );
            b = [b[0].min(p.x), b[1].max(p.x), b[2].min(p.y), b[3].max(p.y)];
        }
        boxes.push((b, i));
    }
    boxes.sort_unstable();
    let mut result = Vec::new();
    let mut budget = 4_000_000i32;
    let edges = |i: usize| {
        let r = runs[i].clone();
        r.clone().flat_map(move |a| {
            (a + 1..=(a + 2).min(r.end - 1)).map(move |b| (points[a], points[b]))
        })
    };
    for (n, &(b, i)) in boxes.iter().enumerate() {
        for &(o, j) in &boxes[n + 1..] {
            if o[0] > b[1] + limit {
                break;
            }
            budget -= 1;
            ensure!(budget >= 0, "相鄰筆畫太多，請分批選取或以逐針模式核對");
            if !(chosen[i] || chosen[j]) || b[3] + limit < o[2] || o[3] + limit < b[2] {
                continue;
            }
            let mut near = f64::INFINITY;
            'outer: for (a, z) in edges(i) {
                if a.x.max(z.x) + limit < o[0]
                    || a.x.min(z.x) > o[1] + limit
                    || a.y.max(z.y) + limit < o[2]
                    || a.y.min(z.y) > o[3] + limit
                {
                    continue;
                }
                for (c, d) in edges(j) {
                    budget -= 1;
                    ensure!(budget >= 0, "相鄰筆畫太多，請分批選取或以逐針模式核對");
                    if a.x.max(z.x) + limit < c.x.min(d.x)
                        || a.x.min(z.x) > c.x.max(d.x) + limit
                        || a.y.max(z.y) + limit < c.y.min(d.y)
                        || a.y.min(z.y) > c.y.max(d.y) + limit
                    {
                        continue;
                    }
                    near = f64::min(near, gap(a, z, c, d));
                    if near == 0. {
                        break 'outer;
                    }
                }
            }
            if near <= f64::from(limit) {
                result.push((i.min(j), i.max(j), near / 10.));
            }
        }
    }
    result.sort_by_key(|v| (v.0, v.1));
    Ok(result)
}

/// References use original instruction numbers, even after a width-only preview.
#[derive(Debug)]
pub struct Neighbor {
    pub layer: usize,
    pub column: usize,
    pub range: Range<usize>,
}
#[derive(Debug, Default)]
pub struct Clearance {
    /// First index is local. Second indexes local columns followed by neighbors.
    pub pairs: Vec<(usize, usize, f64)>,
    pub neighbors: Vec<Neighbor>,
}
impl Project {
    pub fn column_clearance(
        &self,
        id: usize,
        original: &[Range<usize>],
        selected: &[bool],
    ) -> Result<Clearance> {
        self.column_clearance_at(id, original, selected, 2)
    }
    pub fn column_clearance_at(
        &self,
        id: usize,
        original: &[Range<usize>],
        selected: &[bool],
        limit: i32,
    ) -> Result<Clearance> {
        let edited = self.layers.get(id).context("找不到試算物件")?;
        ensure!(original.len() == selected.len(), "選取段數有誤");
        let mut points = Vec::new();
        let mut runs = Vec::new();
        let mut neighbors = Vec::new();
        let mut scanned = 0usize;
        for (i, layer) in std::iter::once((id, edited)).chain(
            self.layers
                .iter()
                .enumerate()
                .filter(|(i, l)| *i != id && !l.hidden),
        ) {
            scanned += layer.points.len();
            ensure!(scanned <= 2_000_000, "可見物件針數過多，請分批核對");
            ensure!(
                layer.x.unsigned_abs() <= 10000 && layer.y.unsigned_abs() <= 10000,
                "物件座標無效"
            );
            let found;
            let spans = if i == id {
                original
            } else {
                found = candidates(&layer.points);
                &found
            };
            for (column, r) in spans.iter().enumerate() {
                let start = points.len();
                for pt in layer.points.get(r.clone()).context("包針範圍有誤")? {
                    ensure!(
                        pt.x.unsigned_abs() <= 99999 && pt.y.unsigned_abs() <= 99999,
                        "針位座標無效"
                    );
                    points.push(Point::new(pt.x + layer.x, pt.y + layer.y, pt.op));
                }
                runs.push(start..points.len());
                if i != id {
                    neighbors.push(Neighbor {
                        layer: i,
                        column,
                        range: r.clone(),
                    });
                }
            }
        }
        let mut flags = selected.to_vec();
        flags.resize(runs.len(), false);
        Ok(Clearance {
            pairs: close_columns_at(&points, &runs, &flags, limit)?,
            neighbors,
        })
    }
}

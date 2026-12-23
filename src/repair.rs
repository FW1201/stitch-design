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
    rails(&out).context("新間距會造成針列折返或過疏，請縮小調整幅度")?;
    Ok(out)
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
        ensure!(!self.locked && !ranges.is_empty(), "請選取未鎖定物件的針段");
        let mut output = Vec::new();
        let mut cursor = 0;
        for (i, r) in ranges.iter().enumerate() {
            let input = self.points.get(r.clone()).context("範圍超出來源")?;
            ensure!(cursor <= r.start, "針段重疊或次序有誤");
            let next = if let Some((step, stagger)) = fill {
                crate::fabric::Rows::detect(input).and_then(|rows| rows.rebuild(mm, step, stagger))
            } else {
                graduated(input, mm, end_pitch)
            }
            .map_err(|e| anyhow::anyhow!("第 {} 段 · {e}", i + 1))?;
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

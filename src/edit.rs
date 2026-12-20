//! Geometry is millimetres on a downward-positive SVG canvas until stitch planning.
use crate::{
    dst::{Kind, Point},
    model::{Layer, Style},
};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use zigzag_core::{bezier, document::Document, geom::P};
pub struct Baseline {
    pub points: Vec<(f32, f32)>,
    pub length: f32,
}
impl Baseline {
    pub fn new(s: &Style) -> Result<Option<Self>> {
        if s.path.trim().is_empty() && s.arc == 0. {
            return Ok(None);
        }
        ensure!(!s.vertical, "路徑文字請先改用橫排");
        let points: Vec<_> = if !s.path.trim().is_empty() {
            ensure!(s.path.len() < 4096, "路徑過長");
            let paths = bezier::from_svg_d(&s.path);
            ensure!(
                paths.len() == 1 && paths[0].anchors.len() >= 2,
                "請輸入一條 SVG 路徑，例如 M0 20 Q40 -10 80 20"
            );
            let path = &paths[0];
            path.segments()
                .into_iter()
                .flat_map(|(i, j)| bezier::sample(&path.cubic(i, j), 64))
                .map(|p| (p.x as f32, p.y as f32))
                .collect()
        } else {
            ensure!(s.arc.abs() <= 270., "弧度超出範圍");
            let angle = s.arc.to_radians();
            let r = s.width / angle;
            (0..=128)
                .map(|i| {
                    let a = angle * (i as f32 / 128. - 0.5);
                    (r * libm::sinf(a), r * (1. - libm::cosf(a)))
                })
                .collect()
        };
        let length = points
            .windows(2)
            .map(|v| libm::hypotf(v[1].0 - v[0].0, v[1].1 - v[0].1))
            .sum::<f32>();
        ensure!(
            length > 0.1
                && length <= 2000.
                && points
                    .iter()
                    .all(|(x, y)| x.abs() < 2000. && y.abs() < 2000.),
            "請檢查路徑長度與座標"
        );
        Ok(Some(Self { points, length }))
    }
    pub fn at(&self, mut d: f32) -> (f32, f32, f32) {
        for v in self.points.windows(2) {
            let (x, y) = v[0];
            let (dx, dy) = (v[1].0 - x, v[1].1 - y);
            let len = libm::hypotf(dx, dy);
            if len > 0. && d <= len {
                return (x + dx * d / len, y + dy * d / len, libm::atan2f(dy, dx));
            }
            d -= len;
        }
        let (x, y) = *self.points.last().unwrap();
        (x, y, 0.)
    }
}
pub enum Edit {
    Shift(f64, f64),
    Incoming(f64, f64),
    Outgoing(f64, f64),
    Split,
    Delete,
}
impl Layer {
    pub fn doc(&self) -> Result<Document> {
        Document::from_svg(self.source.as_deref().context("沒有向量來源")?, "ART", None)
    }
    pub fn redigitize(&self, shape: usize, s: &Style, thread: [u8; 3]) -> Result<Self> {
        use zigzag_core::params::Kind as Fill;
        let mut d = self.doc()?;
        let item = d.shapes.get_mut(shape).context("圖形編號超出範圍")?;
        let p = &mut item.params;
        p.kind = Some(match s.mode {
            0 => Fill::Fill,
            1 => Fill::Satin,
            _ => Fill::Run,
        });
        if s.length > 0. {
            p.len = Some(s.length as f64)
        }
        p.spacing = Some(s.spacing as f64);
        p.angle = Some(s.angle as f64);
        p.pull = Some(s.pull as f64);
        p.underlay = Some(s.underlay);
        p.thread = Some(thread);
        item.color = thread;
        let mut result = Self::svg(&self.name, d.to_svg()?)?;
        result.keep_properties(self);
        result.x = self.x;
        result.y = self.y;
        result.color = self.color;
        result.raster = self.raster.clone();
        Ok(result)
    }
    pub fn edited(&self, shape: usize, part: usize, index: usize, edit: Edit) -> Result<Self> {
        let mut d = self.doc()?;
        ensure!(shape < d.shapes.len(), "找不到選定的圖形");
        let mut p = d.edit_path(shape)?;
        let sub = p.get_mut(part).context("找不到輪廓")?;
        let n = sub.anchors.len();
        let a = sub.anchors.get_mut(index).context("找不到節點")?;
        let delta = |dx: f64, dy: f64| -> Result<P> {
            ensure!(dx.abs() <= 500. && dy.abs() <= 500., "節點位移過大");
            Ok(P::new(dx * 10., -dy * 10.))
        };
        match edit {
            Edit::Shift(dx, dy) => {
                let m = delta(dx, dy)?;
                a.p = a.p + m;
                a.h_in = a.h_in + m;
                a.h_out = a.h_out + m;
            }
            Edit::Incoming(dx, dy) => a.h_in = a.p + delta(dx, dy)?,
            Edit::Outgoing(dx, dy) => a.h_out = a.p + delta(dx, dy)?,
            Edit::Split => {
                ensure!(index + 1 < n || sub.closed, "末端沒有下一段");
                bezier::split(&mut p, part, index, 0.5);
            }
            Edit::Delete => {
                ensure!(n > sub.min_anchors(), "無法再刪除此輪廓的節點");
                bezier::delete(&mut p, &[(part, index)]);
            }
        }
        d.set_path(shape, &p)?;
        let mut next = Self::svg(&self.name, d.to_svg()?)?;
        next.keep_properties(self);
        next.x = self.x;
        next.y = self.y;
        next.color = self.color;
        next.raster = self.raster.clone();
        Ok(next)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Warning {
    pub record: usize,
    pub reason: &'static str,
    pub pos: (i32, i32),
}
/// Advisory, not a machine setting. Report the first threshold crossing per cell/run.
pub fn warnings(points: &[Point], jump: usize, limit: usize) -> Vec<Warning> {
    let mut bins = HashMap::<(i32, i32), usize>::new();
    let (mut last, mut run) = ((0i32, 0i32), 0);
    let mut issues = Vec::new();
    for (i, p) in points.iter().enumerate() {
        let mut push = |reason| {
            issues.push(Warning {
                record: i + 1,
                reason,
                pos: (p.x, p.y),
            })
        };
        if p.op == Kind::Jump {
            run += 1;
            if run == jump {
                push("連跳達設定值")
            }
        } else {
            run = 0
        }
        if p.op == Kind::Sew {
            if (p.x - last.0).abs() < 3 && (p.y - last.1).abs() < 3 {
                push("短針 < 0.3 mm")
            }
            let n = bins
                .entry((p.x.div_euclid(10), p.y.div_euclid(10)))
                .or_default();
            *n += 1;
            if *n == limit + 1 {
                push("每平方毫米落針偏密")
            }
        }
        last = (p.x, p.y);
    }
    issues
}

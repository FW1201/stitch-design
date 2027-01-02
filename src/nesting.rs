//! Lay out one editable design in machine coordinates. A preview is never
//! committed until the encoded machine path and the editable file both pass.
use super::*;
use anyhow::ensure;
use std::{
    collections::BTreeMap,
    sync::{Arc, mpsc},
};
use stitch_design::production::Link;

#[derive(Default)]
pub(super) struct Nest {
    pub(super) open: bool,
    grid: Grid,
    travel: bool,
    session: Option<Session>,
}

#[derive(Clone, Copy, PartialEq)]
struct Grid {
    rows: usize,
    cols: usize,
    horizontal: f32,
    vertical: f32,
    snake: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            rows: 2,
            cols: 2,
            horizontal: 5.,
            vertical: 5.,
            snake: true,
        }
    }
}

struct Preview {
    project: Project,
    path: Vec<Point>,
    size: [f32; 2],
    stats: Stats,
    problem: Option<String>,
}

struct Session {
    revision: u64,
    source: Arc<Project>,
    running: Option<(Grid, mpsc::Receiver<Result<Preview>>)>,
    ready: Option<(Grid, Result<Preview>)>,
}

fn eligible(p: &Project) -> Result<()> {
    ensure!(
        p.rows.is_empty(),
        "此作品有批次名單。請從校稿另存單件作品，再開啟單件排列。"
    );
    ensure!(!p.layers.is_empty(), "請先加入要排列的作品");
    ensure!(
        !p.layers.iter().any(|l| l.locked || l.hidden),
        "排列會移動整件作品，請先解除鎖定並顯示所有物件。"
    );
    Ok(())
}

// Include the start of each sewn segment, but not positioning jumps to local
// layer origins. Those jumps are checked separately in the finished DST.
fn bounds(path: &[Point]) -> Result<[i32; 4]> {
    let mut b = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];
    let mut prev = [0, 0];
    for p in path {
        if p.op == Kind::Sew {
            b = [
                b[0].min(p.x).min(prev[0]),
                b[1].max(p.x).max(prev[0]),
                b[2].min(p.y).min(prev[1]),
                b[3].max(p.y).max(prev[1]),
            ];
        }
        if p.op != Kind::Trim {
            prev = [p.x, p.y];
        }
    }
    ensure!(b[0] <= b[1], "作品沒有落針");
    Ok(b)
}

fn inverse(profile: &Profile, mut x: i32, mut y: i32) -> [i32; 2] {
    for _ in 0..profile.angle {
        (x, y) = (y, -x);
    }
    [
        if profile.mirror_x { -x } else { x },
        if profile.mirror_y { -y } else { y },
    ]
}

fn prepare(source: &Project, grid: Grid) -> Result<Preview> {
    eligible(source)?;
    ensure!(
        (1..=20).contains(&grid.rows)
            && (1..=20).contains(&grid.cols)
            && grid.rows * grid.cols >= 2,
        "請排列至少兩件，每行與每列最多 20 件"
    );
    let count = grid.rows * grid.cols;
    ensure!(
        [grid.horizontal, grid.vertical]
            .iter()
            .all(|v| (0.1..=100.).contains(v)),
        "間距限 0.1 至 100 mm"
    );
    ensure!(
        source.layers.iter().map(|l| l.points.len()).sum::<usize>() <= MAX / count,
        "排列後超過指令上限，請減少件數"
    );
    // Artwork and original DST bytes also get cloned. Bound that allocation
    // before duplicating, then validate the actual archived file below.
    ensure!(
        serde_json::to_vec(&source.layers)?.len() <= 64_000_000 / count,
        "排列後專案過大，請減少件數"
    );
    let mut orientation = source.profile.clone();
    orientation.center = false;
    orientation.offset = [0, 0];
    let path = orientation.transform(route(&source.layers, &orientation)?)?;
    ensure!(
        stats(&path).changes * count < source.profile.max_colors,
        "超過色段上限，請減少件數"
    );
    let [left, right, bottom, top] = bounds(&path)?;
    let mut cell = source.clone();
    cell.sync_colors();
    let (w, h) = (right - left, top - bottom);
    let dx = w + (grid.horizontal * 10.).round() as i32;
    let dy = h + (grid.vertical * 10.).round() as i32;
    let total = [
        w + dx * (grid.cols as i32 - 1),
        h + dy * (grid.rows as i32 - 1),
    ];
    // With automatic centering, the output profile owns the final translation.
    let center = if cell.profile.center {
        [0; 2]
    } else {
        std::array::from_fn(|i| cell.profile.frame_center[i] - cell.profile.offset[i])
    };
    let first = cell
        .layers
        .iter()
        .position(|l| !l.points.is_empty())
        .context("作品沒有落針")?;
    let change =
        cell.layers[first].inks.first() != cell.layers.iter().rev().find_map(|l| l.inks.last());
    let mut next_group = cell.layers.iter().map(|l| l.group).max().unwrap_or(0);
    let mut p = Project {
        layers: Vec::with_capacity(source.layers.len() * count),
        ..source.clone()
    };
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            let column = if grid.snake && row % 2 == 1 {
                grid.cols - col - 1
            } else {
                col
            };
            let [x, y] = inverse(
                &orientation,
                center[0] - total[0] / 2 - left + column as i32 * dx,
                center[1] + total[1] / 2 - top - row as i32 * dy,
            );
            let mut groups = BTreeMap::new();
            for (i, original) in cell.layers.iter().enumerate() {
                let mut layer = original.clone();
                layer.x += x;
                layer.y += y;
                if row != 0 || col != 0 {
                    if i == first {
                        layer.link = Link::Trim;
                        layer.color |= change;
                    }
                    if layer.group != 0 {
                        if let std::collections::btree_map::Entry::Vacant(slot) =
                            groups.entry(layer.group)
                        {
                            next_group = next_group.checked_add(1).context("群組編號已滿")?;
                            slot.insert(next_group);
                        }
                        layer.group = groups[&layer.group];
                    }
                }
                p.layers.push(layer);
            }
        }
    }
    p.sync_colors();
    p.check_schedule(&p.layers)?;
    let bytes = encode(&p.planned(&p.layers)?, "NEST", p.trim)?;
    let path = read(&bytes)?.points;
    let problem = p
        .profile
        .check_path(&path, p.hoop)
        .err()
        .map(|e| e.to_string());
    if problem.is_none() {
        p.checked_package(false)?;
    }
    Ok(Preview {
        project: p,
        stats: stats(&path),
        path,
        size: total.map(|v| v as f32 / 10.),
        problem,
    })
}

impl Session {
    // At most one in-flight project per dialog. If settings changed during a
    // calculation, drop that result and schedule only the last requested grid.
    fn update(&mut self, grid: Grid, ctx: &eg::Context) {
        if let Some((requested, rx)) = &self.running {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80));
                    return;
                }
                Err(_) => Err(anyhow::anyhow!("排版中斷，請重試")),
                Ok(result) => result,
            };
            if grid == *requested {
                self.ready = Some((grid, result));
            }
            self.running = None;
        }
        if self.ready.as_ref().is_some_and(|(g, _)| *g == grid) {
            return;
        }
        self.ready = None;
        if ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let project = Arc::clone(&self.source);
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("nest".into())
            .spawn(move || {
                let _ = tx.send(prepare(&project, grid));
                ctx.request_repaint();
            }) {
            Ok(_) => self.running = Some((grid, rx)),
            Err(e) => self.ready = Some((grid, Err(e.into()))),
        }
    }
}

fn canvas(ui: &mut Ui, size: Vec2, preview: Option<&Result<Preview>>, travel: bool) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let paint = ui.painter_at(rect);
    paint.rect_filled(rect, 9, Color32::from_rgb(16, 37, 69));
    let Some(Ok(view)) = preview else {
        let message = if preview.is_some() {
            "請調整排版設定"
        } else {
            "正在檢查針跡與移框路徑…"
        };
        paint.text(
            rect.center(),
            Align2::CENTER_CENTER,
            message,
            FontId::proportional(16.),
            Color32::WHITE,
        );
        return;
    };
    let p = &view.project;
    let [x, y] = p.profile.frame_center;
    let center = pos2(x as f32, -y as f32);
    let frame = vec2(p.hoop[0], p.hoop[1]) * 10.;
    let [r, l, t, b] = view.stats.bounds;
    let extent = Rect::from_min_max(pos2(-l as f32, -t as f32), pos2(r as f32, b as f32))
        .union(Rect::from_center_size(center, frame));
    let k = ((size.x - 38.) / extent.width()).min((size.y - 38.) / extent.height());
    let at = |x: i32, y: i32| rect.center() + (pos2(x as f32, -y as f32) - extent.center()) * k;
    let edge = |size: Vec2, color| {
        let stroke = Stroke::new(1.4_f32, color);
        if p.profile.oval {
            paint.add(Shape::ellipse_stroke(at(x, y), size * k * 0.5, stroke));
        } else {
            paint.rect_stroke(
                Rect::from_center_size(at(x, y), size * k),
                2,
                stroke,
                StrokeKind::Inside,
            );
        }
    };
    edge(frame, Color32::from_rgb(123, 180, 255));
    let inner = frame - Vec2::splat(20. * p.profile.inset);
    if p.profile.inset > 0. && inner.min_elem() > 0. {
        edge(inner, Color32::from_rgb(101, 211, 225));
    }
    for zone in &p.profile.zones {
        paint.add(Shape::closed_line(
            zone.iter().map(|&[x, y]| at(x, y)).collect(),
            Stroke::new(2_f32, Color32::LIGHT_RED),
        ));
    }
    let mut prev = at(0, 0);
    let mut ink = 0;
    let stride = view.path.len().div_ceil(36_000).max(1);
    for (i, pt) in view.path.iter().enumerate() {
        let next = at(pt.x, pt.y);
        if pt.op == Kind::Color {
            ink += 1;
        } else if i % stride == 0 && pt.op == Kind::Sew {
            let [r, g, b] = p.threads.get(ink).map_or([255; 3], |v| v.0);
            paint.line_segment(
                [prev, next],
                Stroke::new(1.35_f32, Color32::from_rgb(r, g, b)),
            );
        } else if travel && pt.op == Kind::Jump && prev != next && i % stride == 0 {
            paint.line_segment(
                [prev, next],
                Stroke::new(0.7_f32, Color32::from_rgb(255, 190, 92)),
            );
        }
        prev = next;
    }
    paint.circle_stroke(at(0, 0), 3.5, Stroke::new(1_f32, Color32::WHITE));
}

impl Studio {
    fn apply_nest(&mut self, session: Session, grid: Grid) -> Result<()> {
        ensure!(
            self.revision == session.revision && self.p == *session.source,
            "作品已變更，請重新排列"
        );
        ensure!(
            !self.work.draft && self.ctl.job.is_none() && !self.desk.drawing,
            "請先完成目前的編輯"
        );
        let (requested, preview) = session.ready.context("請等待排版完成")?;
        ensure!(grid == requested, "排版設定已改變，請重新預覽");
        let view = preview?;
        if let Some(issue) = view.problem {
            anyhow::bail!(issue);
        }
        self.checkpoint();
        self.p = view.project;
        self.invalidate();
        self.chosen = 0;
        self.point = 0;
        self.desk.slot = 0;
        self.progress = 1.;
        self.play = false;
        self.sync_editor();
        self.status = Status::done(format!(
            "已排列 {} 件，共 {} 針 · 請核對換色及剪線後試繡",
            grid.rows * grid.cols,
            view.stats.stitches
        ));
        Ok(())
    }

    pub(super) fn nest_dialog(&mut self, ctx: &eg::Context) {
        if !self.nest.open {
            self.nest.session = None;
            return;
        }
        if self.nest.session.is_none() {
            if self.guard_draft() {
                self.nest.open = false;
                return;
            }
            if let Err(e) = eligible(&self.p) {
                self.status = Status::hint(e.to_string());
                self.nest.open = false;
                return;
            }
            self.play = false;
            self.nest.session = Some(Session {
                revision: self.revision,
                source: Arc::new(self.p.clone()),
                running: None,
                ready: None,
            });
        }
        let nest = &mut self.nest;
        let Some(session) = nest.session.as_mut() else {
            return;
        };
        if session.revision != self.revision {
            nest.open = false;
            nest.session = None;
            self.status = Status::hint("作品已變更，請重新排版");
            return;
        }
        let width = (ctx.content_rect().width() - 110.).clamp(700., 1100.);
        let height = (ctx.content_rect().height() - 224.).clamp(342., 650.);
        let mut cancel = false;
        let mut apply = false;
        let modal = eg::Modal::new(Id::new("repeat-grid")).frame(sheet(ctx)).show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.heading("多件同框");
                let [w,h] = self.p.hoop;
                small(ui, format!("繡框 {w:.1} × {h:.1} mm　內縮 {:.1} mm　禁區 {} 處", self.p.profile.inset, self.p.profile.zones.len()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    cancel = ui.button("取消").clicked();
                });
            });
            ui.add_space(6.);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(244., height), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(244.);
                    let g = &mut nest.grid;
                    card(ui, |ui| {
                    num(ui,"橫向件數", &mut g.cols, 1, 20, 0.2, " 件");
                    num(ui,"縱向件數", &mut g.rows, 1, 20, 0.2, " 件");
                    num(ui,"水平間距", &mut g.horizontal, 0.1, 100., 0.1, " mm");
                    num(ui,"垂直間距", &mut g.vertical, 0.1, 100., 0.1, " mm");
                    switch(ui, &mut g.snake, "逐行往返");
                    switch(ui, &mut nest.travel, "顯示移框路徑");
                    });
                    ui.add_space(8.);
                    small(ui, "整件排列，件與件之間剪線。間距依落針範圍計算，包含原件，可一次復原。");
                    session.update(*g, ctx);
                    let valid = matches!(session.ready.as_ref(), Some((key, Ok(view))) if key == g && view.problem.is_none());
                    ui.add_space(10.);
                    apply = ui.add_enabled_ui(valid, |ui| primary(ui, &format!("套用 {} 件", g.rows * g.cols))).inner;
                });
                ui.add_space(12.);
                canvas(ui,vec2(width - 264., height),session.ready.as_ref().map(|v| &v.1),nest.travel);
            });
            ui.add_space(6.);
            match &session.ready {
                Some((_,Ok(view))) => {
                    let [w,h] = view.size;
                    let total = format!("{w:.1} × {h:.1} mm　{} 針　換色 {} 次", view.stats.stitches, view.stats.changes);
                    if let Some(issue) = &view.problem {
                        caution(ui, format!("{total}　{issue}"));
                    } else {
                        done(ui, format!("{total}　繡框與路徑檢查通過，請先試繡。"));
                    }
                }
                Some((_,Err(e))) => caution(ui, e.to_string()),
                None => { small(ui, "放開滑鼠後更新預覽。"); }
            }
        });
        if apply || cancel || modal.should_close() {
            nest.open = false;
            let grid = nest.grid;
            let session = nest.session.take();
            if apply
                && let Some(session) = session
                && let Err(err) = self.apply_nest(session, grid)
            {
                self.status = Status::fail(err.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Project {
        let mut layer = Layer::new(
            "手改針跡",
            vec![
                Point::new(-20, -10, Kind::Jump),
                Point::new(-20, -10, Kind::Sew),
                Point::new(20, -10, Kind::Sew),
                Point::new(20, 10, Kind::Sew),
                Point::new(-20, 10, Kind::Sew),
                Point::new(-20, -10, Kind::Sew),
            ],
        );
        layer.group = 9;
        layer.modified = true;
        layer.link = Link::Sew;
        layer.inks = vec![Spool::new(3)];
        layer.recipe = Some(("字".into(), Default::default()));
        layer.x = 300;
        layer.y = 25;
        let mut p = Project {
            layers: vec![layer],
            hoop: [80., 60.],
            ..Default::default()
        };
        p.sync_colors();
        p
    }

    fn prepared(app: &Studio, grid: Grid) -> Session {
        Session {
            source: Arc::new(app.p.clone()),
            revision: app.revision,
            running: None,
            ready: Some((grid, prepare(&app.p, grid))),
        }
    }

    #[test]
    fn editable_copies_keep_manual_points_ink_order_and_independent_groups() -> Result<()> {
        let mut p = sample();
        let mut second = p.layers[0].clone();
        second.color = true;
        second.inks = vec![Spool::new(5)];
        p.layers.push(second);
        p.sync_colors();
        let before = p.clone();
        let view = prepare(&p, Grid::default())?;
        assert!(p == before);
        assert!(view.problem.is_none());
        assert_eq!(view.stats.stitches, 40);
        assert_eq!(view.stats.changes, 7);
        let positions = [(-45, 35), (45, 35), (45, -35), (-45, -35)];
        for (i, pair) in view.project.layers.as_chunks::<2>().0.iter().enumerate() {
            assert_eq!((pair[0].x, pair[0].y), positions[i]);
            assert_eq!(pair[0].group, 9 + i as u32);
            assert_eq!(pair[0].group, pair[1].group);
            if i != 0 {
                assert_eq!(pair[0].link, Link::Trim);
                assert!(pair[0].color);
            }
            for j in 0..2 {
                assert!(pair[j].modified);
                assert_eq!(pair[j].points, p.layers[j].points);
                assert_eq!(pair[j].recipe, p.layers[j].recipe);
                assert_eq!(pair[j].inks, p.layers[j].inks);
            }
        }
        assert_eq!(read(&view.project.output("NEST")?)?.points, view.path);
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("多件.stitch");
        save_new(&path, &view.project.checked_package(false)?)?;
        assert!(Project::load(&path)? == view.project);
        Ok(())
    }

    #[test]
    fn spacing_follows_output_rotation_mirror_and_frame_center() -> Result<()> {
        let mut p = sample();
        p.profile.angle = 1;
        p.profile.mirror_y = true;
        p.profile.frame_center = [30, -20];
        p.profile.offset = [-50, 40];
        let grid = Grid {
            horizontal: 3.2,
            vertical: 6.6,
            ..Default::default()
        };
        let view = prepare(&p, grid)?;
        assert!(view.problem.is_none());
        assert_eq!(bounds(&view.path)?, [-6, 66, -93, 53]);
        assert_eq!(view.size, [7.2, 14.6]);
        assert_eq!(view.stats.changes, 0);
        assert_eq!(view.stats.stitches, 20);
        assert_eq!(view.stats.fours, 4);
        p.profile.center = true;
        assert_eq!(bounds(&prepare(&p, grid)?.path)?, [-86, -14, -33, 113]);
        Ok(())
    }

    #[test]
    fn hoop_inset_ellipse_and_crossing_jumps_block_commit() -> Result<()> {
        let mut app = Studio::new();
        app.p = sample();
        app.p.hoop = [13., 9.];
        let grid = Grid::default();
        assert!(prepare(&app.p, grid)?.problem.is_none());
        app.p.profile.oval = true;
        assert!(prepare(&app.p, grid)?.problem.is_some());
        app.p.profile.oval = false;
        app.p.profile.inset = 0.5;
        assert!(prepare(&app.p, grid)?.problem.is_some());
        app.p.profile.inset = 0.;
        // The way from the origin to the first needle point crosses a clamp, even
        // though the four rectangles of sewn stitches lie outside it.
        let path = prepare(&app.p, grid)?.path;
        let first = path.iter().find(|p| p.op == Kind::Sew).unwrap();
        let [x, y] = [first.x / 3, first.y / 3];
        app.p.profile.zones = vec![vec![[x - 1, y], [x + 1, y - 1], [x + 1, y + 1]]];
        assert!(prepare(&app.p, grid)?.problem.unwrap().contains("禁區"));
        let before = app.p.clone();
        let result = app.apply_nest(prepared(&app, grid), grid);
        assert!(result.is_err() && app.history.is_empty() && app.p == before);
        Ok(())
    }

    #[test]
    fn rejects_active_orders_hidden_locked_and_excessive_grids() {
        let mut p = sample();
        let grid = Grid::default();
        p.rows.push(Row::default());
        assert!(prepare(&p, grid).is_err());
        p.rows.clear();
        p.layers[0].locked = true;
        assert!(prepare(&p, grid).is_err());
        p.layers[0].locked = false;
        p.layers[0].hidden = true;
        assert!(prepare(&p, grid).is_err());
        p.layers[0].hidden = false;
        assert!(
            prepare(
                &p,
                Grid {
                    cols: usize::MAX,
                    ..grid
                }
            )
            .is_err()
        );
        assert!(
            prepare(
                &p,
                Grid {
                    vertical: f32::NAN,
                    ..grid
                }
            )
            .is_err()
        );
        p.profile.require_needles = true;
        assert!(prepare(&p, grid).is_err());
    }

    #[test]
    fn dialog_disallows_stale_commits_and_applies_as_one_undo() -> Result<()> {
        let mut app = Studio::new();
        app.p = sample();
        let grid = Grid::default();
        let stale = prepared(&app, grid);
        app.p.layers[0].x += 10;
        assert!(app.apply_nest(stale, grid).is_err());
        assert!(
            app.apply_nest(prepared(&app, grid), Grid { rows: 3, ..grid })
                .is_err()
        );
        assert!(app.history.is_empty());
        let before = app.p.clone();
        let ctx = eg::Context::default();
        setup(&ctx);
        app.nest.open = true;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 650.))),
                    ..Default::default()
                },
                |ctx| app.nest_dialog(ctx),
            );
            if app.nest.session.as_ref().unwrap().ready.is_some() {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.p == before && app.history.is_empty());
        let ready = app.nest.session.take().unwrap();
        app.apply_nest(ready, grid)?;
        assert_eq!(app.p.layers.len(), 4);
        assert_eq!(app.history.len(), 1);
        app.p = app.history.pop().unwrap();
        app.invalidate();
        assert!(app.p == before);
        Ok(())
    }
}

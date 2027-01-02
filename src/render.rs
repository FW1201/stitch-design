//! Isolated presentation layer. Neither placement on a photo nor the heatmap
//! changes stitch coordinates, machine settings or the saved project.
use super::*;
use ::image::{Rgba, RgbaImage, imageops};
use anyhow::ensure;
use std::{
    collections::HashMap,
    sync::{Arc, mpsc},
    time::Duration,
};

const NAVY: [u8; 3] = [17, 39, 71];
const BG_COLORS: [([u8; 3], &str); 5] = [
    (NAVY, "深藍"),
    ([245, 243, 237], "米白"),
    ([55, 103, 127], "丹寧"),
    ([183, 115, 119], "玫瑰"),
    ([31, 34, 37], "黑色"),
];
const TEMPS: [Color32; 5] = [
    Color32::from_rgb(48, 133, 230),
    Color32::from_rgb(46, 192, 171),
    Color32::from_rgb(254, 202, 80),
    Color32::from_rgb(251, 140, 58),
    Color32::from_rgb(232, 66, 70),
];
type Key2 = (i32, i32);
#[derive(Clone, Copy, Default)]
struct Cell {
    first: usize,
    count: usize,
    first_color: usize,
    last_color: usize,
}
struct Segment {
    a: Pos2,
    b: Pos2,
    rgb: [u8; 3],
}
pub(super) struct Plan {
    segments: Vec<Segment>,
    cells: HashMap<Key2, Cell>,
    hottest: Vec<Key2>,
    bounds: Rect,
    records: usize,
}
impl Plan {
    pub(super) fn new(points: &[Point], inks: &[[u8; 3]]) -> Result<Self> {
        ensure!(!inks.is_empty(), "缺少繡線資料");
        let mut cells = HashMap::<Key2, Cell>::new();
        let mut segments = vec![];
        let mut bounds = Rect::NOTHING;
        let mut prev = Pos2::ZERO;
        let mut color = 0;
        for (i, p) in points.iter().enumerate() {
            let q = pos2(p.x as f32 * 0.1, -(p.y as f32) * 0.1);
            if p.op == Kind::Sew {
                bounds.extend_with(prev);
                bounds.extend_with(q);
                let cell = cells
                    .entry((p.x.div_euclid(10), p.y.div_euclid(10)))
                    .or_insert(Cell {
                        first: i,
                        first_color: color,
                        ..Default::default()
                    });
                cell.count += 1;
                cell.last_color = color;
                segments.push(Segment {
                    a: prev,
                    b: q,
                    rgb: inks[color.min(inks.len() - 1)],
                });
            } else if p.op == Kind::Color {
                color += 1;
            }
            prev = q;
        }
        ensure!(!segments.is_empty(), "請先加入有落針的物件");
        let mut hottest: Vec<_> = cells.keys().copied().collect();
        hottest.sort_unstable_by_key(|k| (std::cmp::Reverse(cells[k].count), cells[k].first));
        Ok(Self {
            segments,
            cells,
            hottest,
            bounds: bounds.expand(1.5),
            records: points.len(),
        })
    }
    fn size(&self) -> Vec2 {
        self.bounds.size() - Vec2::splat(3.)
    }
    fn ratio(&self) -> f32 {
        self.bounds.aspect_ratio().clamp(0.5, 2.5)
    }
}

fn tint([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
fn intensity(count: usize, limit: usize) -> usize {
    if count > limit {
        4
    } else if count == limit {
        3
    } else if count * 4 >= limit * 3 {
        2
    } else if count * 3 >= limit {
        1
    } else {
        0
    }
}
fn cell_rect((x, y): Key2) -> Rect {
    Rect::from_min_size(pos2(x as f32, -1. - y as f32), Vec2::splat(1.))
}
fn fit(view: Rect, aspect: f32) -> Rect {
    let w = view.width().min(view.height() * aspect);
    Rect::from_center_size(view.center(), vec2(w, w / aspect))
}
fn dimensions(long: u32, aspect: f32) -> [u32; 2] {
    if aspect > 1. {
        [long, (long as f32 / aspect).round().max(1.) as u32]
    } else {
        [(long as f32 * aspect).round().max(1.) as u32, long]
    }
}
fn load_photo(p: &std::path::Path) -> Result<RgbaImage> {
    ensure!(std::fs::metadata(p)?.len() <= 25_000_000, "照片上限 25 MB");
    let data = std::fs::read(p)?;
    let kind = ::image::guess_format(&data)?;
    ensure!(
        matches!(kind, ::image::ImageFormat::Png | ::image::ImageFormat::Jpeg),
        "請選擇 PNG 或 JPEG"
    );
    let (w, h) =
        ::image::ImageReader::with_format(std::io::Cursor::new(&data), kind).into_dimensions()?;
    ensure!(
        w > 0
            && h > 0
            && u64::from(w) * u64::from(h) <= 32_000_000
            && w.max(h) <= w.min(h).saturating_mul(6),
        "照片過大或比例超過 6:1，請先裁切"
    );
    let pic = ::image::load_from_memory_with_format(&data, kind)?;
    Ok(if w.max(h) > 1920 {
        pic.resize(1920, 1920, imageops::FilterType::Triangle)
            .to_rgba8()
    } else {
        pic.to_rgba8()
    })
}

// Each stitch is an anti-aliased filament shaded across its cross section.
// Walk along the major axis rather than filling the whole bounding box of
// long diagonals. A bounded width keeps tiny designs and repeated stitches cheap.
fn filament(pic: &mut RgbaImage, a: Pos2, b: Pos2, rad: f32, rgb: [u8; 3], lit: bool) {
    let vertical = (b.y - a.y).abs() > (b.x - a.x).abs();
    let transpose = |p: Pos2| if vertical { pos2(p.y, p.x) } else { p };
    let (a, b) = (transpose(a), transpose(b));
    let v = b - a;
    let len = v.length().max(0.01);
    let normal = if len <= 0.01 {
        vec2(0., 1.)
    } else {
        vec2(-v.y, v.x) / len
    };
    let light = if vertical {
        vec2(-0.8, -0.6)
    } else {
        vec2(-0.6, -0.8)
    };
    let gloss = normal.dot(light);
    let slope = if v.x.abs() < 0.01 { 0. } else { v.y / v.x };
    let (w, h) = if vertical {
        (pic.height(), pic.width())
    } else {
        pic.dimensions()
    };
    let padding = rad + 1.;
    let x0 = (a.x.min(b.x) - padding).floor().max(0.) as u32;
    let x1 = ((a.x.max(b.x) + padding).ceil() as u32).min(w);
    for x in x0..x1 {
        let px = x as f32 + 0.5;
        let center = a.y + (px - a.x).clamp(v.x.min(0.), v.x.max(0.)) * slope;
        let y0 = (center - 1.5 * padding).floor().max(0.) as u32;
        let y1 = ((center + 1.5 * padding).ceil() as u32).min(h);
        for y in y0..y1 {
            let d = pos2(px, y as f32 + 0.5) - a;
            let along = (d.dot(v) / len).clamp(0., len);
            let dist = (d - v * (along / len)).length();
            let alpha = (rad + 0.5 - dist).clamp(0., 1.);
            if alpha <= 0. {
                continue;
            }
            let mut out = rgb;
            if lit {
                let side = (d.dot(normal) / rad).clamp(-1., 1.);
                let end = (along.min(len - along) / (rad * 2.)).min(1.);
                let rim = (1. - side * side).sqrt();
                let diffuse = 0.49 + 0.4 * rim + 0.18 * side * gloss + 0.14 * end;
                let shine = (1. - (side - gloss * 0.4).abs() * 1.85).max(0.).powi(2)
                    * (0.15 + 0.23 * gloss.abs())
                    * end;
                out = rgb.map(|c| {
                    (c as f32 * diffuse + (255. - c as f32) * shine).clamp(0., 255.) as u8
                });
            }
            let to = if vertical {
                pic.get_pixel_mut(y, x)
            } else {
                pic.get_pixel_mut(x, y)
            };
            let old = to[3] as f32 * (1. - alpha) / 255.;
            for j in 0..3 {
                to[j] =
                    ((alpha * out[j] as f32 + old * to[j] as f32) / (alpha + old)).round() as u8;
            }
            to[3] = ((alpha + old) * 255.).round() as u8;
        }
    }
}

#[derive(Clone, Copy)]
struct LayoutMap {
    scale: f32,
    offset: Vec2,
}
impl LayoutMap {
    fn new(bounds: Rect, frame: Rect) -> Self {
        let scale = (frame.width() / bounds.width()).min(frame.height() / bounds.height());
        Self {
            scale,
            offset: frame.center().to_vec2() - bounds.center().to_vec2() * scale,
        }
    }
    fn xy(&self, p: Pos2) -> Pos2 {
        p * self.scale + self.offset
    }
    fn draw(&self, frame: &mut RgbaImage, segs: &[Segment], lit: bool) {
        let r = if lit {
            (0.172 * self.scale).clamp(0.75, 6.)
        } else {
            (0.07 * self.scale).clamp(0.6, 2.)
        };
        for seg in segs {
            filament(frame, self.xy(seg.a), self.xy(seg.b), r, seg.rgb, lit);
        }
    }
}

fn thread_layer(plan: &Plan, lit: bool) -> RgbaImage {
    let [w, h] = dimensions(1800, plan.ratio());
    let mut pic = RgbaImage::new(w, h);
    let map = LayoutMap::new(
        plan.bounds,
        Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32)),
    );
    map.draw(&mut pic, &plan.segments, lit);
    pic
}

fn linen(w: u32, h: u32, matte: [u8; 3]) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        let t = (((x % 4) * 3 + (y % 5) * 2) % 7) as i16 - 3;
        let [r, g, b] = matte.map(|c| (c as i16 + t).clamp(0, 255) as u8);
        Rgba([r, g, b, 255])
    })
}

pub(super) fn movie_frames(
    plan: &Plan,
    matte: [u8; 3],
    seconds: u16,
    mut callback: impl FnMut(&RgbaImage, u16) -> Result<()>,
) -> Result<()> {
    let [r, g, b] = matte;
    let mut frame = RgbaImage::from_pixel(768, 480, Rgba([r, g, b, 255]));
    let map = LayoutMap::new(
        plan.bounds,
        Rect::from_min_size(pos2(20., 20.), vec2(728., 440.)),
    );
    let n = plan.segments.len();
    let count = n.min(60);
    let duration = usize::from(seconds.clamp(2, 20)) * 100;
    // Round absolute frame boundaries rather than accumulating a frame-rate error.
    let intervals = count.saturating_sub(1).max(1);
    for i in 0..count {
        map.draw(
            &mut frame,
            &plan.segments[i * n / count..(i + 1) * n / count],
            true,
        );
        callback(
            &frame,
            if count == 1 {
                duration as u16 + 100
            } else if i + 1 == count {
                100
            } else {
                (((i + 1) * duration / intervals) - (i * duration / intervals)) as u16
            },
        )?;
    }
    Ok(())
}

fn animate(plan: &Plan, matte: [u8; 3], seconds: u16) -> Result<Vec<u8>> {
    // A fixed palette prevents color flicker as each successive thread appears.
    let mut palette = Vec::with_capacity(768);
    for i in 0..216 {
        palette.extend([
            (i / 36 * 51) as u8,
            ((i / 6) % 6 * 51) as u8,
            (i % 6 * 51) as u8,
        ]);
    }
    palette.extend(matte);
    let mut exact = HashMap::new();
    exact.insert(matte, 216u8);
    for s in &plan.segments {
        if exact.len() >= 40 {
            break;
        }
        if let std::collections::hash_map::Entry::Vacant(e) = exact.entry(s.rgb) {
            e.insert((palette.len() / 3) as u8);
            palette.extend(s.rgb);
        }
    }
    let mut bytes = vec![];
    let mut enc = gif::Encoder::new(&mut bytes, 768, 480, &palette)?;
    enc.set_repeat(gif::Repeat::Infinite)?;
    movie_frames(plan, matte, seconds, |frame, delay| {
        let data = frame
            .pixels()
            .map(|p| {
                let [r, g, b, _] = p.0;
                if [r, g, b] == matte {
                    return 216;
                }
                let digit = |a: u8| ((a as u16 + 25) / 51) as u8;
                exact
                    .get(&[r, g, b])
                    .copied()
                    .unwrap_or_else(|| 36 * digit(r) + 6 * digit(g) + digit(b))
            })
            .collect::<Vec<u8>>();
        let mut shot = gif::Frame::from_indexed_pixels(768, 480, data, None);
        shot.delay = delay;
        enc.write_frame(&shot)?;
        Ok(())
    })?;
    enc.into_inner()?;
    Ok(bytes)
}

struct Plate {
    pixels: Arc<RgbaImage>,
    texture: TextureHandle,
}
impl Plate {
    fn new(ctx: &eg::Context, img: RgbaImage) -> Self {
        let size = [img.width() as usize, img.height() as usize];
        let texture = ctx.load_texture(
            "stitch-look",
            ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
            TextureOptions::LINEAR,
        );
        Self {
            pixels: Arc::new(img),
            texture,
        }
    }
    fn aspect(&self) -> f32 {
        self.pixels.width() as f32 / self.pixels.height() as f32
    }
    fn paint(&self, painter: &Painter, rect: Rect) {
        painter.image(
            self.texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}

#[derive(Clone, Copy)]
struct Placement {
    scale: f32,
    pos: Vec2,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            scale: 0.42,
            pos: Vec2::splat(0.5),
        }
    }
}
impl Placement {
    fn rect(&self, canvas: Rect, aspect: f32) -> Rect {
        let size = fit(canvas, aspect).size() * self.scale;
        let half = size * 0.5;
        Rect::from_center_size(
            (canvas.min + self.pos * canvas.size()).clamp(canvas.min + half, canvas.max - half),
            size,
        )
    }
}

#[derive(Clone)]
struct Scene {
    layer: Arc<RgbaImage>,
    photo: Option<Arc<RgbaImage>>,
    matte: [u8; 3],
    placement: Placement,
}
impl Scene {
    fn composite(&self) -> RgbaImage {
        let w = self.layer.width();
        let h = self.layer.height();
        if let Some(photo) = &self.photo {
            let mut out = photo.as_ref().clone();
            let rect =
                Rect::from_min_size(Pos2::ZERO, vec2(out.width() as f32, out.height() as f32));
            let box_ = self.placement.rect(rect, w as f32 / h as f32);
            let art = imageops::resize(
                self.layer.as_ref(),
                (box_.width() as u32).max(1),
                (box_.height() as u32).max(1),
                imageops::FilterType::Triangle,
            );
            imageops::overlay(&mut out, &art, box_.left() as i64, box_.top() as i64);
            out
        } else {
            let mut out = linen(w, h, self.matte);
            imageops::overlay(&mut out, self.layer.as_ref(), 0, 0);
            out
        }
    }
}
fn png(pic: &RgbaImage) -> Result<Vec<u8>> {
    let mut out = vec![];
    pic.write_to(
        &mut std::io::Cursor::new(&mut out),
        ::image::ImageFormat::Png,
    )?;
    Ok(out)
}

/// Target file, its extension and the finished bytes.
type Export = (PathBuf, &'static str, mpsc::Receiver<Result<Vec<u8>>>);

#[derive(Default)]
pub(super) struct Render {
    pub open: bool,
    pub mode: usize,
    source_revision: u64,
    plan: Option<Arc<Plan>>,
    palette: usize,
    placement: Placement,
    photo: Option<Plate>,
    layers: [Option<Plate>; 2],
    worker: Option<(usize, mpsc::Receiver<RgbaImage>)>,
    progress: Option<Export>,
    message: String,
    zoom: f32,
    pan: Vec2,
    active: usize,
    seconds: u16,
}
impl Studio {
    pub(super) fn render_tools(&mut self, ui: &mut Ui) {
        let r = if ui.ctx().content_rect().width() >= 1152. {
            tool(ui, "eye", "預覽")
        } else {
            symbol(ui, "eye", "成品預覽")
        };
        if r.on_hover_text("針跡密度、立體繡線、成衣套圖及動畫匯出")
            .clicked()
        {
            if self.guard_draft() {
                return;
            }
            self.work.render.open = true;
            self.work.render.mode = 2;
            self.play = false;
        }
    }
    pub(super) fn render_dialog(&mut self, ctx: &eg::Context) {
        if !self.work.render.open {
            return;
        }
        if self.work.render.plan.is_some() && self.work.render.source_revision != self.revision {
            // Workers return bytes only. Dropping their receiver discards stale
            // results even when the export file picker was already accepted.
            self.work.render = Render::default();
            self.status = Status::hint("作品已變更，請重新開啟成品預覽");
            return;
        }
        if self.work.render.plan.is_none() {
            let points = self.flow(false);
            let result = (|| -> Result<Plan> {
                let pts = points
                    .as_ref()
                    .as_ref()
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                let colors = (0..=stats(pts).changes)
                    .map(|i| {
                        let c = self.thread_color(i);
                        [c.r(), c.g(), c.b()]
                    })
                    .collect::<Vec<_>>();
                Plan::new(pts, &colors)
            })();
            match result {
                Ok(plan) => {
                    let r = &mut self.work.render;
                    r.source_revision = self.revision;
                    r.plan = Some(Arc::new(plan));
                    r.zoom = 1.;
                    r.pan = Vec2::ZERO;
                    r.active = 0;
                    if r.seconds == 0 {
                        r.seconds = 6;
                    }
                    self.play = false;
                }
                Err(e) => {
                    self.work.render.open = false;
                    self.status = Status::fail(format!("預覽未完成 · {e}"));
                    return;
                }
            }
        }
        let hidden = self.p.layers.iter().any(|l| l.hidden);
        let r = &mut self.work.render;
        let plan = Arc::clone(r.plan.as_ref().unwrap());
        r.poll(ctx);
        let mut close = false;
        let mut goto = None;
        let bounds = ctx.content_rect().size();
        let width = (bounds.x - 100.).clamp(720., 1320.);
        let height = (bounds.y - 220.).clamp(300., 800.);
        let modal = eg::Modal::new(Id::new("preview-tools"))
            .frame(sheet(ctx))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.heading("成品預覽");
                    ui.add_space(10.);
                    if let Some(mode) = strip(
                        ui,
                        Some(r.mode),
                        &["針跡", "密度圖", "立體繡線", "成衣套圖"],
                        360.,
                    ) {
                        r.mode = mode;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui.button("返回編輯").clicked();
                        let s = plan.size();
                        small(
                            ui,
                            format!("{:.1} × {:.1} mm　{} 針", s.x, s.y, plan.segments.len()),
                        );
                    });
                });
                ui.add_space(6.);
                r.request_layer(&plan);
                ui.horizontal_top(|ui| {
                    let size = vec2(width - 268., height);
                    r.viewport(ui, &plan, size, self.ctl.jump_count);
                    ui.add_space(6.);
                    ui.allocate_ui_with_layout(
                        vec2(248., height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(248.);
                            ScrollArea::vertical()
                                .id_salt(("preview-settings", r.mode))
                                .max_height(height)
                                .show(ui, |ui| {
                                    ui.set_width(238.);
                                    if r.mode == 1 {
                                        goto = r.heat_settings(ui, &plan, &mut self.ctl.jump_count);
                                    } else {
                                        r.settings(ui, &plan);
                                    }
                                });
                        },
                    );
                });
                ui.add_space(5.);
                if !r.message.is_empty() {
                    ui.add(Label::new(&r.message).truncate())
                        .on_hover_text(&r.message);
                } else if hidden {
                    caution(ui, "此預覽包含畫布隱藏物件。輸出前請確認內容。");
                } else {
                    small(
                        ui,
                        "設計座標 · 預覽及照片僅供示意，實際尺寸與顏色仍需試繡。",
                    );
                }
            });
        if r.worker.is_some() || r.progress.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        if close || goto.is_some() || modal.should_close() {
            if r.progress.is_some() {
                r.message = "正在製作匯出檔，完成後即可關閉。".into();
                return;
            }
            r.open = false;
            r.plan = None;
            r.layers = Default::default();
            r.worker = None;
            r.message.clear();
            if let Some(at) = goto {
                self.switch_page(2, None);
                self.ctl.last_tab = 2;
                self.ctl.drag = None;
                self.nav.records = false;
                self.jumps = false;
                self.locate(at, plan.records);
            }
        }
    }
}
impl Render {
    fn request_layer(&mut self, plan: &Arc<Plan>) {
        if self.mode == 1 || self.worker.is_some() {
            return;
        }
        let lit = usize::from(self.mode != 0);
        if self.layers[lit].is_some() {
            return;
        }
        let plan = Arc::clone(plan);
        let (tx, rx) = mpsc::channel();
        self.worker = Some((lit, rx));
        std::thread::spawn(move || {
            let _ = tx.send(thread_layer(&plan, lit != 0));
        });
    }
    fn poll(&mut self, ctx: &eg::Context) {
        if let Some((slot, rx)) = &self.worker {
            match rx.try_recv() {
                Ok(img) => {
                    self.layers[*slot] = Some(Plate::new(ctx, img));
                    self.worker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.message = "無法產生成品圖".into();
                }
                Err(_) => {}
            }
        }
        if let Some((path, ext, rx)) = &self.progress {
            match rx.try_recv() {
                Ok(data) => {
                    self.message = match data.and_then(|bytes| save_picked(path, ext, &bytes)) {
                        Ok(()) => format!("已另存 · {}", target(path, ext).0.display()),
                        Err(e) => format!("無法匯出 · {e}"),
                    };
                    self.progress = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.progress = None;
                    self.message = "匯出中斷，沒有寫入檔案".into();
                }
                Err(_) => {}
            }
        }
    }
    fn viewport(&mut self, ui: &mut Ui, plan: &Plan, size: Vec2, limit: usize) {
        let (rect, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8, look(ui).stage);
        let canvas = rect.shrink(14.);
        let matte = tint(BG_COLORS[self.palette].0);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        if self.mode == 3
            && let Some(photo) = &self.photo
        {
            let fit_photo = fit(canvas, photo.aspect());
            photo.paint(&p, fit_photo);
            if r.dragged() {
                self.placement.pos = (self.placement.pos + r.drag_delta() / fit_photo.size())
                    .clamp(Vec2::ZERO, Vec2::splat(1.));
            }
            if let Some(art) = &self.layers[1] {
                let a = self.placement.rect(fit_photo, art.aspect());
                art.paint(&p, a);
                if r.hovered() {
                    p.rect_stroke(a, 3, Stroke::new(1.2_f32, accent(ui)), StrokeKind::Outside);
                }
            }
            r.on_hover_cursor(CursorIcon::Grab);
            return;
        }
        if r.dragged() {
            self.pan += r.drag_delta();
        }
        if let Some(cursor) = r.hover_pos() {
            let mult =
                ui.input(|i| workspace::magnification(i.zoom_delta(), i.smooth_scroll_delta.y));
            let prior = self.zoom;
            self.zoom = (self.zoom * mult).clamp(1., 12.);
            self.pan += (cursor - canvas.center() - self.pan) * (1. - self.zoom / prior);
        }
        let max_pan = canvas.size() * (self.zoom * 0.5);
        self.pan = self.pan.clamp(-max_pan, max_pan);
        let frame = fit(
            Rect::from_center_size(canvas.center() + self.pan, canvas.size() * self.zoom),
            plan.ratio(),
        );
        p.rect_filled(frame, 6, if self.mode == 1 { tint(NAVY) } else { matte });
        if self.mode == 1 {
            let map = LayoutMap::new(plan.bounds, frame);
            for (&key, cell) in &plan.cells {
                let src = cell_rect(key);
                let dest = Rect::from_min_max(map.xy(src.min), map.xy(src.max));
                if dest.intersects(rect) {
                    p.rect_filled(
                        dest.shrink((map.scale * 0.05).min(0.45)),
                        0,
                        TEMPS[intensity(cell.count, limit)],
                    );
                }
            }
            if let Some(q) = r.hover_pos() {
                let loc = (q.to_vec2() - map.offset) / map.scale;
                let key = (loc.x.floor() as i32, (-loc.y).floor() as i32);
                if let Some(b) = plan.cells.get(&key) {
                    if r.clicked() {
                        self.active = plan.hottest.iter().position(|k| *k == key).unwrap_or(0);
                    }
                    r.on_hover_text(format!("{} 針/mm² · 第 {} 筆起", b.count, b.first + 1));
                }
            }
            let src = cell_rect(plan.hottest[self.active]);
            let dest = Rect::from_min_max(map.xy(src.min), map.xy(src.max)).expand(2.);
            p.rect_stroke(
                dest,
                2,
                Stroke::new(2_f32, Color32::WHITE),
                StrokeKind::Outside,
            );
            p.circle_stroke(
                dest.center(),
                dest.width().max(13.),
                Stroke::new(1.1_f32, Color32::WHITE),
            );
        } else if let Some(layer) = &self.layers[usize::from(self.mode != 0)] {
            p.image(layer.texture.id(), frame, uv, Color32::WHITE);
        } else {
            p.text(
                frame.center(),
                Align2::CENTER_CENTER,
                "正在繪製繡線…",
                FontId::proportional(16.),
                on_thread(matte),
            );
        }
    }

    fn view_controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if symbol(ui, "minus", "縮小").clicked() {
                self.zoom = (self.zoom / 1.3).max(1.);
            }
            ui.label(format!("{:.0}%", self.zoom * 100.));
            if symbol(ui, "plus", "放大").clicked() {
                self.zoom = (self.zoom * 1.3).min(12.);
            }
            if ui.button("重設視角").clicked() {
                self.zoom = 1.;
                self.pan = Vec2::ZERO;
            }
        });
    }

    fn heat_settings(&mut self, ui: &mut Ui, plan: &Plan, limit: &mut usize) -> Option<usize> {
        ui.heading("落針密度");
        num(ui, "門檻", limit, 2, 100, 0.2, " 針/mm²");
        let high = plan
            .hottest
            .partition_point(|k| plan.cells[k].count > *limit);
        ui.horizontal(|ui| {
            small(ui, "低");
            for c in TEMPS {
                let (r, _) = ui.allocate_exact_size(vec2(22., 10.), Sense::hover());
                ui.painter().rect_filled(r, 3, c);
            }
            small(ui, "高");
        });
        ui.label(format!("超過門檻 {high} 格，共 {} 格", plan.cells.len()));
        ui.add_space(8.);
        card(ui, |ui| {
            pad(ui, |ui| {
                let key = plan.hottest[self.active];
                let cell = plan.cells[&key];
                ui.strong(format!("{} 針/mm²　排名 {}", cell.count, self.active + 1));
                small(ui, format!("X {}　Y {} mm", key.0, key.1));
                let colors = if cell.first_color == cell.last_color {
                    format!("色段 {}", cell.first_color + 1)
                } else {
                    format!(
                        "首尾色段 {} → {}",
                        cell.first_color + 1,
                        cell.last_color + 1
                    )
                };
                small(ui, format!("{colors} · 第 {} 筆起", cell.first + 1));
            });
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.active > 0, Button::new("上一格"))
                .clicked()
            {
                self.active -= 1;
            }
            if ui
                .add_enabled(self.active + 1 < plan.hottest.len(), Button::new("下一格"))
                .clicked()
            {
                self.active += 1;
            }
            if ui.button("最高").clicked() {
                self.active = 0;
            }
        });
        if primary(ui, "逐針定位這一格") {
            return Some(plan.cells[&plan.hottest[self.active]].first);
        }
        self.view_controls(ui);
        small(ui, "點選方格檢查。僅統計落針，疊繡及底針請人工核對。");
        None
    }

    fn settings(&mut self, ui: &mut Ui, plan: &Arc<Plan>) {
        if self.mode == 3 {
            ui.heading("成衣套圖");
            ui.horizontal(|ui| {
                if ui.button("選擇照片…").clicked()
                    && let Some(path) = FileDialog::new()
                        .add_filter("照片", &["png", "jpg", "jpeg"])
                        .pick_file()
                {
                    match load_photo(&path) {
                        Ok(pic) => {
                            self.photo = Some(Plate::new(ui.ctx(), pic));
                            self.placement = Default::default();
                            self.message.clear();
                        }
                        Err(e) => self.message = format!("讀取失敗 · {e}"),
                    }
                }
                if self.photo.is_some() && ui.button("移除").clicked() {
                    self.photo = None;
                }
            });
            if self.photo.is_some() {
                ui.label("圖案大小");
                slide(ui, &mut self.placement.scale, 0.05, 0.99, 0.01);
                small(ui, "拖曳移動圖案，比例僅供展示。");
                if ui.button("恢復置中").clicked() {
                    self.placement = Default::default();
                }
                small(ui, "套圖 PNG 會包含照片，請確認使用授權。");
            } else {
                small(ui, "匯入 PNG 或 JPEG 衣物照片，圖案可拖曳定位。");
            }
        } else {
            ui.heading("預覽布色");
            ui.horizontal(|ui| {
                for (i, (color, label)) in BG_COLORS.iter().enumerate() {
                    if chip(ui, tint(*color), self.palette == i, label, 29.)
                        .on_hover_text(*label)
                        .clicked()
                    {
                        self.palette = i;
                    }
                }
            });
            self.view_controls(ui);
            small(ui, "拖曳平移、滾輪縮放。匯出會保留完整設計。");
        }
        ui.add_space(8.);
        ui.separator();
        let ready = self.layers[usize::from(self.mode != 0)].is_some();
        ui.add_enabled_ui(self.progress.is_none() && ready, |ui| {
            let photo = self.mode == 3;
            ui.add_enabled_ui(!photo || self.photo.is_some(), |ui| {
                if primary(
                    ui,
                    if photo {
                        "另存套圖 PNG"
                    } else {
                        "另存成品 PNG"
                    },
                ) {
                    self.export(plan, "png", false);
                }
            });
            if ui
                .button("透明背景 PNG")
                .on_hover_text("只輸出繡線，不含照片")
                .clicked()
            {
                self.export(plan, "png", true);
            }
            if !photo {
                ui.add_space(6.);
                ui.strong("立體刺繡動畫");
                num(ui, "繡製時間", &mut self.seconds, 2, 20, 0.2, " 秒");
                ui.horizontal(|ui| {
                    for ext in ["gif", "mp4"] {
                        if ui.button(format!("匯出 {}", ext.to_uppercase())).clicked() {
                            self.export(plan, ext, false);
                        }
                    }
                });
                small(ui, "768 × 480 · 無聲 · 完成後停留 1 秒");
            }
        });
        if self.progress.is_some() {
            ui.spinner();
        }
    }

    fn export(&mut self, plan: &Arc<Plan>, ext: &'static str, transparent: bool) {
        let Some(layer) = &self.layers[usize::from(self.mode != 0)] else {
            return;
        };
        let Some(path) = FileDialog::new()
            .add_filter(ext.to_uppercase(), &[ext])
            .set_file_name(format!("Stitch-Preview.{ext}"))
            .save_file()
        else {
            return;
        };
        let scene = Scene {
            layer: layer.pixels.clone(),
            photo: self
                .photo
                .as_ref()
                .filter(|_| self.mode == 3)
                .map(|p| p.pixels.clone()),
            matte: BG_COLORS[self.palette].0,
            placement: self.placement,
        };
        let seconds = self.seconds;
        let (tx, rx) = mpsc::channel();
        let plan = plan.clone();
        self.progress = Some((path, ext, rx));
        self.message = format!("正在製作 {}…", ext.to_uppercase());
        std::thread::spawn(move || {
            let res = match ext {
                "gif" => animate(&plan, scene.matte, seconds),
                "mp4" => super::movie::mp4(&plan, scene.matte, seconds),
                _ if transparent => png(scene.layer.as_ref()),
                _ => png(&scene.composite()),
            };
            let _ = tx.send(res);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<Point> {
        vec![
            Point::new(-10, -1, Kind::Jump),
            Point::new(-5, -2, Kind::Sew),
            Point::new(-6, -1, Kind::Sew),
            Point::new(-6, -1, Kind::Color),
            Point::new(-1, -1, Kind::Sew),
            Point::new(0, 0, Kind::Jump),
            Point::new(0, 6, Kind::Sew),
            Point::new(80, 60, Kind::Sew),
        ]
    }

    fn sample() -> Plan {
        Plan::new(&fixture(), &[[242, 65, 69], [29, 160, 206]]).unwrap()
    }

    #[test]
    fn negative_coordinates_match_density_warning_and_exclude_jumps() {
        let points = fixture();
        let plan = sample();
        let warning = stitch_design::edit::warnings(&points, 4, 2);
        let count = warning
            .iter()
            .filter(|w| w.reason.contains("平方毫米"))
            .count();
        assert_eq!(count, 1);
        assert_eq!(plan.cells.values().filter(|c| c.count > 2).count(), count);
        assert_eq!(plan.hottest[0], (-1, -1));
        let hot = plan.cells[&plan.hottest[0]];
        assert_eq!(
            (hot.first, hot.count, hot.first_color, hot.last_color),
            (1, 3, 0, 1)
        );
        assert_eq!(plan.segments[2].rgb, [29, 160, 206]);
        assert_eq!(plan.cells[&(0, 0)].count, 1);
        assert_eq!(intensity(3, 2), 4);
        assert_eq!(intensity(2, 2), 3);
        assert!(Plan::new(&points[..1], &[NAVY]).is_err());
        assert!(Plan::new(&points, &[]).is_err());
    }

    #[test]
    fn transparent_png_and_mockup_are_isolated_from_original_photo() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("衣物.png");
        let photo = RgbaImage::from_pixel(128, 88, Rgba([255, 232, 189, 255]));
        let original = png(&photo)?;
        std::fs::write(&path, &original)?;
        let art = RgbaImage::from_pixel(30, 12, Rgba([0, 0, 220, 255]));
        let mut scene = Scene {
            layer: Arc::new(art),
            photo: Some(Arc::new(load_photo(&path)?)),
            matte: NAVY,
            placement: Placement::default(),
        };
        let proof = scene.composite();
        assert_eq!(proof.dimensions(), photo.dimensions());
        assert_eq!(proof.get_pixel(0, 0), photo.get_pixel(0, 0));
        assert_ne!(proof.get_pixel(64, 44), photo.get_pixel(64, 44));
        scene.placement.pos = Vec2::ZERO;
        assert_ne!(scene.composite(), proof);
        assert_eq!(std::fs::read(&path)?, original);
        assert_eq!(
            ::image::load_from_memory(&png(&proof)?)?.into_rgba8(),
            proof
        );
        Ok(())
    }

    #[test]
    fn thread_layer_shades_across_stitches_without_filling_background() -> Result<()> {
        let mut img = RgbaImage::new(72, 48);
        filament(
            &mut img,
            pos2(4., 23.),
            pos2(68., 23.),
            5.,
            [180, 90, 20],
            true,
        );
        assert_eq!(img.get_pixel(0, 0)[3], 0);
        assert_ne!(img.get_pixel(32, 20)[0], img.get_pixel(32, 26)[0]);
        assert!(img.get_pixel(32, 23)[3] > 230);
        assert_eq!(::image::load_from_memory(&png(&img)?)?.into_rgba8(), img);
        Ok(())
    }

    #[test]
    fn gif_has_progressive_stitches_and_exact_final_hold() -> Result<()> {
        let src = sample();
        let bytes = animate(&src, NAVY, 5)?;
        let mut gif = gif::DecodeOptions::new().read_info(std::io::Cursor::new(bytes))?;
        let mut elapsed = 0;
        let mut counts = vec![];
        while let Some(frame) = gif.read_next_frame()? {
            assert_eq!((frame.width, frame.height), (768, 480));
            elapsed += frame.delay;
            counts.push(frame.buffer.iter().filter(|p| **p != 216).count());
        }
        assert_eq!(elapsed, 600);
        assert_eq!(counts.len(), src.segments.len());
        assert!(counts[0] > 0 && counts[0] < *counts.last().unwrap());
        Ok(())
    }

    #[test]
    fn closing_or_invalidating_preview_preserves_project_and_discards_stale_file() -> Result<()> {
        let ctx = eg::Context::default();
        setup(&ctx);
        let mut app = Studio::new();
        app.add_text();
        app.p.sync_colors();
        let before = app.p.clone();
        let bytes = app.p.output("SIM001")?;
        app.work.render.mode = 1;
        app.work.render.open = true;
        for _ in 0..3 {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 650.))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| app.render_dialog(ctx));
        }
        assert!(app.work.render.plan.is_some());
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("過期.png");
        let (tx, rx) = mpsc::channel();
        app.work.render.progress = Some((path.clone(), "png", rx));
        tx.send(Ok(vec![4, 2])).unwrap();
        app.revision += 1;
        let _ = ctx.run(RawInput::default(), |ctx| app.render_dialog(ctx));
        assert!(!app.work.render.open && !path.exists());
        assert!(app.p == before);
        assert_eq!(bytes, app.p.output("SIM001")?);
        Ok(())
    }
}

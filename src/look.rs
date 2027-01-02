//! One place for colour, spacing and the controls every panel shares.
//! Panels describe settings, this module decides how they look.
use super::*;
use eg::collapsing_header::CollapsingState;
use std::hash::Hash;

pub(super) struct Look {
    pub panel: Color32,
    pub card: Color32,
    pub stage: Color32,
    pub line: Color32,
    pub edge: Color32,
    pub field: Color32,
    pub ink: Color32,
    pub sub: Color32,
    pub key: Color32,
    pub deep: Color32,
    pub soft: Color32,
    pub on_key: Color32,
    pub warn: Color32,
    pub err: Color32,
    pub off: Color32,
}
const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const DAY: Look = Look {
    panel: hex(0xF1F6FE),
    card: hex(0xFFFFFF),
    stage: hex(0xE5EEFC),
    line: hex(0xE0E9F7),
    edge: hex(0x7789A5),
    field: hex(0xF2F6FC),
    ink: hex(0x102951),
    sub: hex(0x4A607E),
    key: hex(0x1357CA),
    deep: hex(0x0B3D9B),
    soft: hex(0xE1EDFF),
    on_key: hex(0xFFFFFF),
    warn: hex(0xA13F14),
    err: hex(0xB3261E),
    off: hex(0x7185A4),
};
const NIGHT: Look = Look {
    panel: hex(0x101D38),
    card: hex(0x172A4A),
    stage: hex(0x08152C),
    line: hex(0x294165),
    edge: hex(0x748FB6),
    field: hex(0x11223F),
    ink: hex(0xF2F7FF),
    sub: hex(0xB2C5E4),
    key: hex(0x85B9FF),
    deep: hex(0xB7D7FF),
    soft: hex(0x203F6A),
    on_key: hex(0x081933),
    warn: hex(0xFF9D6B),
    err: hex(0xFF9A92),
    off: hex(0x8097BA),
};
/// Corner radius of cards, then of buttons and fields.
const CARD: u8 = 12;
const EDGE: u8 = 8;
/// Height of a setting row and of the control inside it.
const ROW: f32 = 42.;
const FIELD: f32 = 32.;
/// Space between the edge of a card and its content, sideways.
const INSET: f32 = 14.;
/// Space around the content of a panel.
const PAGE: f32 = 16.;
/// Height of a line in a list.
pub(super) const LINE: f32 = 38.;
/// Every number field in a row shares this width, so the values line up.
pub(super) const WIDE: f32 = 104.;
const TEXT: f32 = 15.;
const HINT: f32 = 14.;

pub(super) fn tone(dark: bool) -> &'static Look {
    if dark { &NIGHT } else { &DAY }
}
pub(super) fn look(ui: &Ui) -> &'static Look {
    tone(ui.visuals().dark_mode)
}
pub(super) fn ink(ui: &Ui) -> Color32 {
    look(ui).ink
}
pub(super) fn accent(ui: &Ui) -> Color32 {
    look(ui).key
}
pub(super) fn muted(ui: &Ui) -> Color32 {
    look(ui).sub
}
pub(super) fn warn(ui: &Ui) -> Color32 {
    look(ui).warn
}
/// Black or white, whichever reads better on a thread colour.
pub(super) fn on_thread(c: Color32) -> Color32 {
    if c.r() as u32 * 3 + c.g() as u32 * 6 + c.b() as u32 > 1350 {
        BG
    } else {
        Color32::WHITE
    }
}

/// The built-in font, embedded once for the whole interface. `FONT` is copied wherever it is used.
pub(super) static TC: &[u8] = FONT;
/// Fonts, text sizes and spacing. Runs once at start-up.
pub(super) fn setup(ctx: &eg::Context) {
    let mut f = FontDefinitions::default();
    let mut face = FontData::from_static(TC);
    face.tweak.y_offset_factor = -0.04;
    f.font_data.insert("TC".into(), face.into());
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        f.families.get_mut(&family).unwrap().insert(0, "TC".into())
    }
    ctx.set_fonts(f);
    ctx.set_theme(eg::ThemePreference::Light);
    ctx.style_mut(|s| {
        for (key, size) in [
            (TextStyle::Body, TEXT),
            (TextStyle::Button, TEXT),
            (TextStyle::Small, HINT),
            (TextStyle::Heading, 19.),
        ] {
            s.text_styles.insert(key, FontId::proportional(size));
        }
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.button_padding = vec2(14., 4.);
        s.spacing.icon_spacing = 7.;
        s.spacing.interact_size = vec2(40., FIELD);
        s.spacing.menu_margin = 8.into();
        s.spacing.window_margin = 16.into();
        s.spacing.icon_width = 18.;
        s.spacing.combo_width = 80.;
        s.animation_time = 0.1;
        s.interaction.tooltip_delay = 0.35;
    });
    // ⌘ with plus and minus zooms the canvas instead of the whole interface.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.set_visuals(visuals(false));
}
pub(super) fn visuals(dark: bool) -> Visuals {
    let l = tone(dark);
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.window_fill = l.panel;
    v.window_stroke = Stroke::new(1_f32, l.edge);
    v.window_corner_radius = CARD.into();
    v.menu_corner_radius = 10.into();
    let shade = eg::Shadow {
        offset: [0, 4],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 38 }),
    };
    v.window_shadow = shade;
    v.popup_shadow = shade;
    v.panel_fill = l.card;
    v.faint_bg_color = l.field;
    v.extreme_bg_color = l.field;
    v.text_edit_bg_color = Some(l.field);
    v.hyperlink_color = l.key;
    v.warn_fg_color = l.warn;
    v.error_fg_color = l.err;
    v.override_text_color = Some(l.ink);
    v.weak_text_color = Some(l.sub);
    v.selection.bg_fill = l.soft;
    v.selection.stroke = Stroke::new(1_f32, l.key);
    v.text_cursor.stroke = Stroke::new(1.5_f32, l.key);
    v.handle_shape = eg::style::HandleShape::Circle;
    v.interact_cursor = Some(CursorIcon::PointingHand);
    v.widgets.noninteractive.bg_fill = l.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, l.line);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1_f32, l.ink);
    for w in [&mut v.widgets.inactive, &mut v.widgets.open] {
        w.bg_fill = l.edge;
        w.weak_bg_fill = l.card;
        w.bg_stroke = Stroke::new(1_f32, l.edge);
        w.fg_stroke = Stroke::new(1_f32, l.ink);
    }
    v.widgets.hovered.bg_fill = l.key;
    v.widgets.hovered.weak_bg_fill = l.field;
    v.widgets.hovered.bg_stroke = Stroke::new(1_f32, l.off);
    v.widgets.active.bg_fill = l.deep;
    v.widgets.active.weak_bg_fill = l.soft;
    v.widgets.active.bg_stroke = Stroke::new(1_f32, l.key);
    for w in [&mut v.widgets.hovered, &mut v.widgets.active] {
        w.fg_stroke = Stroke::new(1.5_f32, l.ink);
    }
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = EDGE.into();
        w.expansion = 0.;
    }
    v
}

/// Draws the hairline between two rows. The first row of a card has none.
fn rule(ui: &mut Ui) {
    let top = ui.min_rect();
    if top.height() > 1. {
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top(),
            Stroke::new(1_f32, look(ui).line),
        );
    }
}
pub(super) fn ring(ui: &Ui, r: &Response, rect: Rect) {
    if r.has_focus() {
        ui.painter().rect_stroke(
            rect,
            EDGE,
            Stroke::new(1.5_f32, look(ui).key),
            StrokeKind::Outside,
        );
    }
}
pub(super) fn words(
    ui: &Ui,
    text: &str,
    size: f32,
    col: Color32,
    width: f32,
    wrap: bool,
) -> Galley {
    let mut job = eg::text::LayoutJob::simple(text.into(), FontId::proportional(size), col, width);
    if !wrap {
        job.wrap = eg::text::TextWrapping::truncate_at_width(width);
    }
    ui.fonts_mut(|f| f.layout_job(job))
}
type Galley = std::sync::Arc<eg::Galley>;
/// Puts a line of text on the middle of a row.
pub(super) fn put(ui: &Ui, at: Pos2, text: Galley, col: Color32) {
    let y = at.y - text.size().y * 0.5;
    ui.painter().galley(pos2(at.x, y), text, col);
}

pub(super) fn card<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(look(ui).card)
        .corner_radius(CARD)
        .inner_margin(Margin::symmetric(INSET as i8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.;
            body(ui)
        })
        .inner
}
/// A titled card. The title sits above it, aligned with the rows inside.
pub(super) fn group<R>(ui: &mut Ui, head: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    group_with(ui, head, "", body)
}
pub(super) fn group_with<R>(
    ui: &mut Ui,
    head: &str,
    tail: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    if ui.min_rect().height() > 1. {
        ui.add_space(12.);
    }
    let l = look(ui);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 20.), Sense::hover());
    let head = words(ui, head, TEXT, l.ink, r.width() - 2. * INSET, false);
    let used = head.size().x;
    put(ui, r.left_center() + vec2(INSET, 0.), head, l.ink);
    if !tail.is_empty() {
        let short = words(
            ui,
            tail,
            HINT,
            l.sub,
            (r.width() - used - 34.).max(0.),
            false,
        );
        let x = r.right() - INSET - short.size().x;
        put(ui, pos2(x, r.center().y), short, l.sub);
        res.on_hover_text(tail);
    }
    card(ui, body)
}
/// Free content inside a card, such as a line of buttons.
pub(super) fn pad<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    rule(ui);
    Frame::new()
        .inner_margin(Margin::symmetric(0, 10))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.;
            body(ui)
        })
        .inner
}
/// Buttons side by side, wrapping when the panel is narrow.
pub(super) fn acts<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    pad(ui, |ui| ui.horizontal_wrapped(body).inner)
}
/// A setting: its name on the left, its control on the right.
pub(super) fn row<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    rule(ui);
    bare(ui, label, body)
}
fn bare<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(ui.available_width(), ROW);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_height(ROW);
        ui.spacing_mut().item_spacing.x = 8.;
        let r = body(ui);
        if !label.is_empty() {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(label).truncate());
            });
        }
        r
    })
    .inner
}
/// A quiet heading for the rows below it, inside a card.
pub(super) fn head(ui: &mut Ui, text: &str) {
    rule(ui);
    let l = look(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    let text = words(ui, text, HINT, l.sub, r.width(), false);
    put(ui, r.left_center() + vec2(0., 3.), text, l.sub);
}
/// A name and a read-only value.
pub(super) fn fact(ui: &mut Ui, label: &str, value: impl Into<String>) {
    let (value, l) = (value.into(), look(ui));
    let size = vec2(ui.available_width(), 28.);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let name = words(ui, label, HINT, l.sub, r.width() * 0.6, false);
    let left = r.width() - name.size().x - 12.;
    put(ui, r.left_center(), name, l.sub);
    let value = words(ui, &value, TEXT, l.ink, left, false);
    put(
        ui,
        r.right_center() - vec2(value.size().x, 0.),
        value,
        l.ink,
    );
}

fn plain<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let l = look(ui);
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = l.field;
        w.inactive.bg_stroke = Stroke::new(1_f32, l.field);
        w.hovered.bg_stroke = Stroke::new(1_f32, l.off);
        body(ui)
    })
    .inner
}
pub(super) fn field(ui: &mut Ui, v: DragValue<'_>, width: f32) -> Response {
    plain(ui, |ui| ui.add_sized([width, FIELD], v))
}
/// A compact number for places that hold several in one line.
pub(super) fn val<T: eg::emath::Numeric>(
    ui: &mut Ui,
    v: &mut T,
    lo: T,
    hi: T,
    speed: f64,
    unit: &str,
) -> bool {
    let v = DragValue::new(v).range(lo..=hi).speed(speed).suffix(unit);
    field(ui, v, 78.).changed()
}
/// The same width as `num`, for a row that holds a button as well.
pub(super) fn entry<T: eg::emath::Numeric>(
    ui: &mut Ui,
    v: &mut T,
    lo: T,
    hi: T,
    speed: f64,
    unit: &str,
) -> bool {
    let v = DragValue::new(v).range(lo..=hi).speed(speed).suffix(unit);
    field(ui, v, WIDE).changed()
}
/// A number setting on a row of its own.
pub(super) fn num<T: eg::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    v: &mut T,
    lo: T,
    hi: T,
    speed: f64,
    unit: &str,
) -> bool {
    let v = DragValue::new(v).range(lo..=hi).speed(speed).suffix(unit);
    row(ui, label, |ui| field(ui, v, WIDE)).changed()
}
/// A slider with its number beside it.
pub(super) fn slide<T: eg::emath::Numeric>(
    ui: &mut Ui,
    v: &mut T,
    lo: T,
    hi: T,
    step: f64,
) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 74.).max(60.);
        let track = ui.add(
            Slider::new(&mut *v, lo..=hi)
                .step_by(step)
                .show_value(false),
        );
        let digits = if step < 1. { 2 } else { 0 };
        let typed = DragValue::new(v)
            .range(lo..=hi)
            .speed(step)
            .fixed_decimals(digits);
        let typed = field(ui, typed, 58.);
        track.changed() || typed.changed()
    })
    .inner
}
/// A colour that opens the colour picker.
pub(super) fn hue(ui: &mut Ui, rgb: &mut [u8; 3]) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = vec2(38., 26.);
        ui.color_edit_button_srgb(rgb)
    })
    .inner
}
/// Edits a length stored in 0.1 mm steps as millimetres. The stored number stays an integer.
pub(super) fn tenths(v: &mut i32) -> DragValue<'_> {
    DragValue::new(v)
        .speed(1.)
        .custom_formatter(|n, _| format!("{:.1}", n / 10.))
        .custom_parser(|s| {
            let s = s.trim().trim_end_matches("mm").trim_end();
            Some((s.parse::<f64>().ok()? * 10.).round())
        })
}
/// Two coordinates in millimetres on one row, below the name when it is a long one.
pub(super) fn pair(ui: &mut Ui, label: &str, x: &mut i32, y: &mut i32) {
    let col = look(ui).ink;
    let name = words(ui, label, TEXT, col, f32::INFINITY, true).size().x;
    let long = name + 190. > ui.available_width();
    if long {
        head(ui, label);
    } else {
        rule(ui);
    }
    bare(ui, if long { "" } else { label }, |ui| {
        ui.colored_label(muted(ui), "mm");
        for (name, v) in [("Y", y), ("X", x)] {
            field(ui, tenths(v).range(-9999..=9999), 58.);
            ui.colored_label(muted(ui), name);
        }
    });
}
pub(super) fn line(ui: &mut Ui, s: &mut String, tip: &str, width: f32) -> Response {
    limited(ui, s, tip, width, usize::MAX)
}
/// `line` with a maximum number of characters.
pub(super) fn limited(ui: &mut Ui, s: &mut String, tip: &str, width: f32, max: usize) -> Response {
    plain(ui, |ui| {
        ui.add(
            TextEdit::singleline(s)
                .char_limit(max)
                .hint_text(RichText::new(tip).color(look(ui).sub))
                .margin(Margin::symmetric(9, 5))
                .desired_width((width - 18.).max(20.)),
        )
    })
}
/// A search box that stands on the panel colour.
pub(super) fn search(ui: &mut Ui, s: &mut String, tip: &str) -> Response {
    let l = look(ui);
    Frame::new()
        .fill(l.card)
        .stroke(Stroke::new(1_f32, l.edge))
        .corner_radius(EDGE)
        .inner_margin(Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                ui.add(svg(ui, "find", 17., l.sub));
                let text = TextEdit::singleline(s)
                    .frame(false)
                    .hint_text(RichText::new(tip).color(l.sub))
                    .margin(Margin::symmetric(4, 5))
                    .desired_width(f32::INFINITY);
                ui.add(text)
            })
            .inner
        })
        .inner
}
/// A name above a text box as wide as the card.
pub(super) fn text(ui: &mut Ui, label: &str, s: &mut String, tip: &str) -> Response {
    pad(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 7.;
        if !label.is_empty() {
            small(ui, label);
        }
        line(ui, s, tip, ui.available_width())
    })
}
/// A text box with several lines.
pub(super) fn area(
    ui: &mut Ui,
    s: &mut String,
    tip: &str,
    rows: usize,
    size: f32,
    max: usize,
) -> Response {
    plain(ui, |ui| {
        ui.add(
            TextEdit::multiline(s)
                .char_limit(max)
                .font(FontId::proportional(size))
                .hint_text(RichText::new(tip).color(look(ui).sub))
                .margin(Margin::symmetric(9, 7))
                .desired_rows(rows)
                .desired_width(f32::INFINITY),
        )
    })
}

/// A line of a list. `col` is the thread colour, `tail` a short remark on the right.
pub(super) fn item(
    ui: &mut Ui,
    col: Option<Color32>,
    text: &str,
    tail: &str,
    on: bool,
) -> Response {
    let l = look(ui);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), LINE), Sense::click());
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, enabled, on, text));
    let face = r.shrink2(vec2(0., 2.));
    if on {
        ui.painter().rect_filled(face, EDGE, l.soft);
    } else if res.hovered() {
        ui.painter().rect_filled(face, EDGE, l.field);
    }
    let mut x = 10.;
    if let Some(col) = col {
        let spot = Rect::from_center_size(r.left_center() + vec2(18., 0.), Vec2::splat(18.));
        let edge = Stroke::new(1_f32, l.off);
        ui.painter().rect(spot, 5, col, edge, StrokeKind::Inside);
        x = 36.;
    }
    let mut room = r.width() - x - 10.;
    if !tail.is_empty() {
        let tail = words(ui, tail, HINT, l.sub, room * 0.5, false);
        room -= tail.size().x + 10.;
        put(
            ui,
            r.right_center() - vec2(tail.size().x + 10., 0.),
            tail,
            l.sub,
        );
    }
    let name = words(ui, text, TEXT, l.ink, room, false);
    put(ui, r.left_center() + vec2(x, 0.), name, l.ink);
    ring(ui, &res, face);
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(text)
}

/// A search result: what it is, its state, and where to find it.
pub(super) fn hit(ui: &mut Ui, name: &str, state: &str, route: &str) -> Response {
    rule(ui);
    let l = look(ui);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::click());
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    let face = r.shrink2(vec2(0., 2.)).expand2(vec2(6., 0.));
    if res.hovered() {
        ui.painter().rect_filled(face, EDGE, l.soft);
    }
    let state = words(ui, state, HINT, l.sub, r.width() * 0.4, false);
    let room = r.width() - state.size().x - 12.;
    let up = r.left_center() - vec2(0., 11.);
    put(ui, pos2(r.right() - state.size().x, up.y), state, l.sub);
    let name = words(ui, name, TEXT, l.ink, room, false);
    put(ui, up, name, l.ink);
    let route = words(ui, route, HINT, l.sub, r.width(), false);
    put(ui, up + vec2(0., 23.), route, l.sub);
    ring(ui, &res, face);
    res.on_hover_cursor(CursorIcon::PointingHand)
}
/// A setting that takes effect at once. The whole row is the target.
pub(super) fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    rule(ui);
    let l = look(ui);
    let width = ui.available_width();
    let text = words(ui, label, TEXT, l.ink, width - 50., true);
    let size = vec2(width, ROW.max(text.size().y + 18.));
    let (r, mut res) = ui.allocate_exact_size(size, Sense::click());
    if res.clicked() {
        *on = !*on;
        res.mark_changed();
    }
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *on, label));
    put(ui, r.left_center(), text, l.ink);
    let t = ui.ctx().animate_bool(res.id, *on);
    let track = Rect::from_center_size(r.right_center() - vec2(19., 0.), vec2(38., 22.));
    let base = if res.hovered() { l.sub } else { l.off };
    ui.painter()
        .rect_filled(track, 11., base.lerp_to_gamma(l.key, t));
    let knob = pos2(track.left() + 11. + 16. * t, track.center().y);
    ui.painter().circle_filled(knob, 8.5, l.card);
    ring(ui, &res, r.expand2(vec2(4., -2.)));
    res.on_hover_cursor(CursorIcon::PointingHand)
}
/// A box to tick: confirmations and lists where several items can be chosen.
pub(super) fn check(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let l = look(ui);
    let room = if ui.layout().is_horizontal() {
        f32::INFINITY
    } else {
        ui.available_width() - 27.
    };
    let text = words(ui, label, TEXT, l.ink, room, true);
    let size = vec2(27. + text.size().x, FIELD.max(text.size().y + 4.));
    let (r, mut res) = ui.allocate_exact_size(size, Sense::click());
    if res.clicked() {
        *on = !*on;
        res.mark_changed();
    }
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *on, label));
    let b = Rect::from_center_size(r.left_center() + vec2(10., 0.), Vec2::splat(18.));
    let t = ui.ctx().animate_bool(res.id, *on);
    let edge = if res.hovered() || *on { l.key } else { l.off };
    ui.painter().rect(
        b,
        5,
        l.field.lerp_to_gamma(l.key, t),
        Stroke::new(1.5_f32, edge),
        StrokeKind::Inside,
    );
    if t > 0. {
        let at = |x: f32, y: f32| b.min + vec2(x, y);
        ui.painter().add(Shape::line(
            vec![at(4.6, 9.4), at(7.8, 12.6), at(13.6, 6.)],
            Stroke::new(2_f32, l.on_key.gamma_multiply(t)),
        ));
    }
    put(ui, r.left_center() + vec2(27., 0.), text, l.ink);
    ring(ui, &res, r.expand2(vec2(3., -1.)));
    res.on_hover_cursor(CursorIcon::PointingHand)
}

/// Mutually exclusive options. Falls back to a grid when one line is too narrow.
/// Returns the option that was clicked, also when it was already chosen.
pub(super) fn segs(ui: &mut Ui, on: Option<usize>, labels: &[&str]) -> Option<usize> {
    rule(ui);
    ui.add_space(8.);
    let r = strip(ui, on, labels, ui.available_width());
    ui.add_space(8.);
    r
}
pub(super) fn strip(ui: &mut Ui, on: Option<usize>, labels: &[&str], width: f32) -> Option<usize> {
    let l = look(ui);
    let text: Vec<_> = labels
        .iter()
        .map(|s| words(ui, s, TEXT, l.ink, f32::INFINITY, true))
        .collect();
    let need: f32 = text.iter().map(|g| g.size().x + 20.).sum::<f32>() + 6.;
    let widest = text.iter().map(|g| g.size().x + 14.).fold(0., f32::max);
    let one = need <= width.max(1.);
    let columns = if one {
        labels.len()
    } else {
        (((width - 6.) / widest).floor() as usize).clamp(1, labels.len())
    };
    let width = if width.is_finite() { width } else { need };
    let rows = labels.len().div_ceil(columns);
    let tall = if one { 30. } else { 32. };
    let size = vec2(width, rows as f32 * tall + 6.);
    let (r, area) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(r, 9, l.field);
    let extra = (width - need) / labels.len() as f32;
    let mut x = r.left() + 3.;
    let mut hit = None;
    for (i, g) in text.into_iter().enumerate() {
        let w = if one {
            g.size().x + 20. + extra
        } else {
            (width - 6.) / columns as f32
        };
        if !one {
            x = r.left() + 3. + (i % columns) as f32 * w;
        }
        let y = r.top() + 3. + (i / columns) as f32 * tall;
        let cell = Rect::from_min_size(pos2(x, y), vec2(w, tall));
        x += w;
        let res = ui.interact(cell, area.id.with(i), Sense::click());
        let (enabled, chosen) = (ui.is_enabled(), on == Some(i));
        res.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, enabled, chosen, labels[i])
        });
        if chosen {
            let edge = Stroke::new(1_f32, l.edge);
            ui.painter()
                .rect(cell.shrink(0.5), 7, l.card, edge, StrokeKind::Inside);
        } else if res.hovered() {
            ui.painter().rect_filled(cell.shrink(1.), 7, l.soft);
        }
        let col = if chosen { l.ink } else { l.sub };
        let at = cell.center() - vec2(g.size().x * 0.5, 0.);
        let y = at.y - g.size().y * 0.5;
        ui.painter()
            .galley_with_override_text_color(pos2(at.x, y), g, col);
        ring(ui, &res, cell.shrink(1.));
        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            hit = Some(i);
        }
    }
    hit
}
/// `segs` bound to a value. True when the value changed.
pub(super) fn pick<T: PartialEq + Clone>(ui: &mut Ui, v: &mut T, items: &[(T, &str)]) -> bool {
    let labels: Vec<_> = items.iter().map(|i| i.1).collect();
    let on = items.iter().position(|i| i.0 == *v);
    let hit = segs(ui, on, &labels);
    if let Some(i) = hit {
        *v = items[i].0.clone();
    }
    hit.is_some() && hit != on
}

/// A list that opens on click, for more choices than segments can hold.
pub(super) fn choices(id: impl Hash, width: f32) -> ComboBox {
    ComboBox::from_id_salt(id)
        .width(width)
        .icon(|ui, r, face, open| {
            let (c, s) = (r.center(), if open { -1. } else { 1. });
            let tip = [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)];
            ui.painter().add(Shape::line(
                tip.map(|p| c + vec2(p.x, p.y * s)).to_vec(),
                Stroke::new(1.6_f32, face.fg_stroke.color),
            ));
        })
}
/// Settings that stay out of the way until needed. `tail` previews their state.
pub(super) fn fold<R>(
    ui: &mut Ui,
    id: impl Hash,
    title: &str,
    tail: &str,
    open: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    rule(ui);
    let l = look(ui);
    let id = ui.make_persistent_id(id);
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, open);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    if res.clicked() {
        state.toggle(ui);
    }
    let (enabled, is_open) = (ui.is_enabled(), state.is_open());
    res.widget_info(|| WidgetInfo::selected(WidgetType::CollapsingHeader, enabled, is_open, title));
    let col = if res.hovered() { l.key } else { l.ink };
    let turn = eg::emath::Rot2::from_angle(state.openness(ui.ctx()) * std::f32::consts::FRAC_PI_2);
    let c = r.left_center() + vec2(7., 0.);
    ui.painter().add(Shape::line(
        [vec2(-2.5, -5.), vec2(2.5, 0.), vec2(-2.5, 5.)]
            .map(|p| c + turn * p)
            .to_vec(),
        Stroke::new(1.6_f32, if res.hovered() { l.key } else { l.sub }),
    ));
    let name = words(ui, title, TEXT, col, r.width() - 22., false);
    let used = name.size().x;
    put(ui, r.left_center() + vec2(22., 0.), name, col);
    if !tail.is_empty() {
        let short = words(
            ui,
            tail,
            HINT,
            l.sub,
            (r.width() - used - 34.).max(0.),
            false,
        );
        let at = r.right_center() - vec2(short.size().x, 0.);
        put(ui, at, short, l.sub);
    }
    ring(ui, &res, r.expand2(vec2(4., -2.)));
    let res = res.on_hover_cursor(CursorIcon::PointingHand);
    if !tail.is_empty() {
        res.on_hover_text(tail);
    }
    let shown = state.show_body_unindented(ui, |ui| {
        Frame::new()
            .inner_margin(Margin {
                left: 12,
                bottom: 6,
                ..Margin::ZERO
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui)
            })
            .inner
    });
    // What opens below the edge of the panel comes into view, its title first.
    let moving = state.is_open() && state.openness(ui.ctx()) < 1.;
    if let Some(shown) = shown.as_ref().filter(|_| moving) {
        let tall = (ui.clip_rect().height() - ROW).max(ROW);
        let end = shown.response.rect.bottom().min(r.top() + tall);
        ui.scroll_to_rect(Rect::from_min_max(r.min, pos2(r.right(), end)), None);
    }
    state.store(ui.ctx());
    shown.map(|r| r.inner)
}

/// Explains the row above it.
pub(super) fn note(ui: &mut Ui, text: impl Into<String>) {
    let text = RichText::new(text).size(HINT).color(look(ui).sub);
    let first = ui.min_rect().height() < 1.;
    Frame::new()
        .inner_margin(Margin {
            top: if first { 10 } else { 2 },
            bottom: 10,
            ..Margin::ZERO
        })
        .show(ui, |ui| ui.add(Label::new(text).wrap()));
}
/// How wide `small` text is, to leave room for it.
/// A quiet line inside `pad` or a dialog.
pub(super) fn small(ui: &mut Ui, text: impl Into<String>) -> Response {
    let text = RichText::new(text).size(HINT).color(look(ui).sub);
    ui.label(text)
}
fn flag(ui: &mut Ui, icon: &str, col: Color32, text: String) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        let (r, _) = ui.allocate_exact_size(vec2(17., 22.), Sense::hover());
        svg(ui, icon, 16., col).paint_at(ui, Rect::from_center_size(r.center(), vec2(16., 16.)));
        ui.add(Label::new(RichText::new(text).color(col)).wrap());
    });
}
pub(super) fn alert(ui: &mut Ui, text: impl Into<String>) {
    let col = look(ui).warn;
    pad(ui, |ui| flag(ui, "warn", col, text.into()));
}
pub(super) fn good(ui: &mut Ui, text: impl Into<String>) {
    let col = look(ui).key;
    pad(ui, |ui| flag(ui, "check", col, text.into()));
}
/// The same warning for a dialog, without the row padding.
pub(super) fn caution(ui: &mut Ui, text: impl Into<String>) {
    let col = look(ui).warn;
    flag(ui, "warn", col, text.into());
}

/// A finished step in a dialog, without the row padding.
pub(super) fn done(ui: &mut Ui, text: impl Into<String>) {
    let col = look(ui).key;
    flag(ui, "check", col, text.into());
}

/// The one main action of a page.
pub(super) fn primary(ui: &mut Ui, text: &str) -> bool {
    primary_or(ui, text, "")
}
/// `why` tells what is missing while the button is disabled.
pub(super) fn primary_or(ui: &mut Ui, text: &str, why: &str) -> bool {
    let size = vec2(ui.available_width(), 40.);
    let mut res = solid(ui, size, "", text);
    if !why.is_empty() {
        res = res.on_disabled_hover_text(why);
    }
    res.clicked()
}
/// The filled button of the top bar, as wide as its label.
pub(super) fn action(ui: &mut Ui, icon: &str, text: &str) -> Response {
    let g = words(ui, text, TEXT, look(ui).on_key, f32::INFINITY, true);
    solid(ui, vec2(g.size().x + 62., 36.), icon, text)
}
fn solid(ui: &mut Ui, size: Vec2, icon: &str, text: &str) -> Response {
    let l = look(ui);
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));
    let t = ui.ctx().animate_bool(res.id, res.hovered());
    ui.painter()
        .rect_filled(r, EDGE, l.key.lerp_to_gamma(l.deep, t));
    let side = if icon.is_empty() { 0. } else { 27. };
    let g = words(ui, text, TEXT, l.on_key, r.width() - 20. - side, false);
    let at = r.center() + vec2((side - g.size().x) * 0.5, 0.);
    if side > 0. {
        let spot = Rect::from_center_size(at - vec2(18., 0.), Vec2::splat(18.));
        svg(ui, icon, 18., l.on_key).paint_at(ui, spot);
    }
    put(ui, at, g, l.on_key);
    ring(ui, &res, r.expand(2.));
    res.on_hover_cursor(CursorIcon::PointingHand)
}

/// The cloth shown behind the stitches.
pub(super) fn fabric(light: bool) -> Color32 {
    if light { hex(0xF9FBFF) } else { hex(0x102549) }
}
/// A colour to choose. The chosen one carries a ring.
pub(super) fn chip(ui: &mut Ui, col: Color32, on: bool, name: &str, size: f32) -> Response {
    let l = look(ui);
    let (r, res) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::selected(WidgetType::ColorButton, enabled, on, name));
    let edge = if res.hovered() { l.ink } else { l.off };
    let face = r.shrink(if on { 3.5 } else { 1. });
    ui.painter()
        .rect(face, 5, col, Stroke::new(1_f32, edge), StrokeKind::Inside);
    if on || res.has_focus() {
        ui.painter()
            .rect_stroke(r, 8, Stroke::new(2_f32, l.key), StrokeKind::Inside);
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
}
/// The open surface around the hoop, a shade away from the cloth.
pub(super) fn surface(light: bool) -> Color32 {
    if light { hex(0xE3ECFA) } else { hex(0x0A1834) }
}
/// A direction of stitches. People read it to the left, as turning objects is; designs store
/// it to the right.
pub(super) fn lean(ui: &mut Ui, label: &str, angle: &mut i32) {
    let mut left = -*angle;
    if num(ui, label, &mut left, -180, 180, 1., "°") {
        *angle = -left;
    }
}
/// The stitch length, which the program chooses at 0.
pub(super) fn pace(ui: &mut Ui, length: &mut f32) {
    row(ui, "針距", |ui| {
        if *length == 0. {
            if ui.button("自動 · 改手動").clicked() {
                *length = 2.5
            }
        } else {
            entry(ui, length, 0.5, 10., 0.1, " mm");
            if ui.button("自動").clicked() {
                *length = 0.
            }
        }
    });
}
/// Tools that float over the canvas in the middle of `at`, as wide as their content.
pub(super) fn shelf(ui: &mut Ui, at: Rect, id: &str, add: impl FnOnce(&mut Ui)) {
    let id = ui.id().with(id);
    let size: Vec2 = ui.data(|d| d.get_temp(id)).unwrap_or(vec2(320., 42.));
    let r = Rect::from_center_size(at.center(), size);
    let r = r.translate(vec2((at.left() - r.left()).max(0.), 0.));
    // Registered first, so the tools stay on top and the canvas below ignores the gaps.
    ui.interact(r, id.with("back"), Sense::click_and_drag());
    let l = look(ui);
    let room = Rect::from_min_size(r.min, vec2(at.width().max(size.x), size.y));
    let mut child = ui.new_child(UiBuilder::new().max_rect(room));
    // On a narrow canvas the tools move closer, so that all of them fit.
    child.spacing_mut().item_spacing.x = if at.width() > 640. { 4. } else { 2. };
    child.spacing_mut().interact_size.y = 34.;
    let now = Frame::new()
        .fill(l.card)
        .stroke(Stroke::new(1_f32, l.line))
        .corner_radius(CARD)
        .inner_margin(Margin::symmetric(6, 4))
        .shadow(eg::Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(28),
        })
        .show(&mut child, |ui| ui.horizontal(add))
        .response
        .rect
        .size();
    if (now - size).length() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint();
    }
}
/// A short line on the drawing itself, such as the size while an object is dragged.
pub(super) fn tag(ui: &Painter, within: Rect, at: Pos2, text: &str, strong: bool) {
    let size = if strong { 15. } else { 13. };
    let text = ui.layout_no_wrap(
        text.into(),
        FontId::proportional(size),
        hex(if strong { 0xFFFFFF } else { 0xE4EEFF }),
    );
    let half = text.size() * 0.5 + vec2(9., if strong { 6. } else { 3. });
    let area = within.shrink2(half + Vec2::splat(4.));
    let at = if area.is_positive() {
        area.clamp(at)
    } else {
        at
    };
    let back = Rect::from_center_size(at, half * 2.);
    ui.rect_filled(back, 6, hex(0x1A302F).gamma_multiply(0.94));
    ui.galley(at - text.size() * 0.5, text, Color32::WHITE);
}
/// Choices shown as pictures with their names. Returns the one that was clicked.
pub(super) fn tiles(
    ui: &mut Ui,
    on: Option<usize>,
    items: &[(&str, &str)],
    columns: usize,
) -> Option<usize> {
    const GAP: f32 = 8.;
    const TALL: f32 = 68.;
    rule(ui);
    ui.add_space(10.);
    let l = look(ui);
    let n = columns as f32;
    let wide = (ui.available_width() - GAP * (n - 1.)) / n;
    let rows = items.len().div_ceil(columns) as f32;
    let size = vec2(ui.available_width(), rows * (TALL + GAP) - GAP);
    let (r, area) = ui.allocate_exact_size(size, Sense::hover());
    ui.add_space(10.);
    let mut hit = None;
    for (i, &(icon, label)) in items.iter().enumerate() {
        let at = vec2(
            (i % columns) as f32 * (wide + GAP),
            (i / columns) as f32 * (TALL + GAP),
        );
        let cell = Rect::from_min_size(r.min + at, vec2(wide, TALL));
        let res = ui.interact(cell, area.id.with(i), Sense::click());
        let (enabled, chosen) = (ui.is_enabled(), on == Some(i));
        res.widget_info(|| {
            WidgetInfo::selected(WidgetType::SelectableLabel, enabled, chosen, label)
        });
        let (back, edge, col) = if chosen {
            (l.soft, l.key, l.key)
        } else if res.hovered() {
            (l.soft, l.line, l.ink)
        } else {
            (l.field, l.line, l.sub)
        };
        let pen = Stroke::new(if chosen { 1.5_f32 } else { 1. }, edge);
        ui.painter().rect(cell, EDGE, back, pen, StrokeKind::Inside);
        let spot = Rect::from_center_size(cell.center() - vec2(0., 12.), Vec2::splat(25.));
        svg(ui, icon, 25., col).paint_at(ui, spot);
        let name = words(ui, label, 13.5, l.ink, wide - 6., false);
        let x = cell.center().x - name.size().x * 0.5;
        put(ui, pos2(x, cell.center().y + 19.), name, l.ink);
        ring(ui, &res, cell);
        if res
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(label)
            .clicked()
        {
            hit = Some(i);
        }
    }
    hit
}
/// `tiles` bound to a value. True when the value changed.
pub(super) fn pick_tile<T: PartialEq + Clone>(
    ui: &mut Ui,
    v: &mut T,
    items: &[(T, &str, &str)],
    columns: usize,
) -> bool {
    let shown: Vec<_> = items.iter().map(|i| (i.1, i.2)).collect();
    let on = items.iter().position(|i| i.0 == *v);
    let hit = tiles(ui, on, &shown, columns);
    if let Some(i) = hit {
        *v = items[i].0.clone();
    }
    hit.is_some() && hit != on
}
/// The card with the playback controls below the canvas.
pub(super) fn player(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(look(ui).card)
        .corner_radius(CARD)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            add(ui)
        });
}
/// A position in the stitch order, drawn over the thread colours.
/// `bands` holds the first stitch, the end and the colour of each section.
pub(super) fn track(
    ui: &mut Ui,
    at: &mut f32,
    bands: &[(usize, usize, Color32)],
    width: f32,
) -> Response {
    let l = look(ui);
    let (r, mut res) = ui.allocate_exact_size(vec2(width, 34.), Sense::click_and_drag());
    let total = bands.last().map_or(0, |b| b.1);
    let line = Rect::from_center_size(r.center(), vec2(r.width() - 16., 8.));
    let old = *at;
    if let Some(p) = res.interact_pointer_pos() {
        *at = ((p.x - line.left()) / line.width()).clamp(0., 1.);
    }
    if res.has_focus() && total > 0 {
        let arrows = EventFilter {
            horizontal_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(res.id, arrows));
        let step = ui.input(|i| {
            i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32
        });
        *at = (*at + step / total as f32).clamp(0., 1.);
    }
    if *at != old {
        res.mark_changed();
    }
    let now = *at as f64;
    let enabled = ui.is_enabled();
    res.widget_info(|| WidgetInfo::slider(enabled, now, "針序位置"));
    let x = |n: usize| line.left() + line.width() * n as f32 / total.max(1) as f32;
    let knob = pos2(line.left() + line.width() * *at, line.center().y);
    if total == 0 {
        ui.painter().rect_filled(line, 4, l.field);
    }
    let gap = if bands.len() < 60 { 1. } else { 0. };
    for &(a, b, col) in bands {
        let (left, right) = (x(a), x(b) - gap);
        if right <= left {
            continue;
        }
        let part = Rect::from_min_max(pos2(left, line.top()), pos2(right, line.bottom()));
        let soft = col.lerp_to_gamma(l.card, 0.62);
        ui.painter().rect_filled(part, 3, soft);
        if knob.x > left {
            let done = part.with_max_x(right.min(knob.x));
            ui.painter().rect_filled(done, 3, col);
        }
    }
    let size = if res.hovered() || res.dragged() {
        8.5
    } else {
        7.5
    };
    let pen = Stroke::new(2_f32, l.key);
    ui.painter().circle(knob, size, l.card, pen);
    ring(ui, &res, r.expand2(vec2(2., -3.)));
    res.on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Clone, Copy)]
struct Dock {
    rect: Rect,
    used: f32,
}
impl Default for Dock {
    fn default() -> Self {
        Self {
            rect: Rect::NOTHING,
            used: 0.,
        }
    }
}
/// A scrolling panel that keeps `dock` content in view below the scroll area.
pub(super) fn body(ui: &mut Ui, salt: impl Hash + Copy, add: impl FnOnce(&mut Ui)) {
    let full = ui.max_rect();
    stage(ui, salt, full, CornerRadius::ZERO, add);
    ui.allocate_rect(full, Sense::hover());
}
/// `body` in the lower right corner of a window.
pub(super) fn side(ui: &mut Ui, salt: impl Hash + Copy, add: impl FnOnce(&mut Ui)) {
    let corner = CornerRadius {
        se: CARD,
        ..CornerRadius::ZERO
    };
    stage(ui, salt, ui.max_rect(), corner, add);
}
/// Draws `body` in `full` and returns the height that would show all of it.
fn stage(
    ui: &mut Ui,
    salt: impl Hash + Copy,
    full: Rect,
    corners: CornerRadius,
    add: impl FnOnce(&mut Ui),
) -> f32 {
    let id = Id::new("dock");
    let key = Id::new(salt).with("dock-height");
    let l = look(ui);
    let tall: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(0.);
    let foot = if tall > 0. { tall + 2. * FOOT } else { 0. };
    let (view, base) = full.split_top_bottom_at_y(full.bottom() - foot);
    if foot > 0. {
        ui.painter().rect_filled(base, corners, l.card);
        ui.painter()
            .hline(base.x_range(), base.top(), Stroke::new(1_f32, l.line));
    }
    let dock = Dock {
        rect: base,
        used: 0.,
    };
    ui.data_mut(|d| d.insert_temp(id, dock));
    let mut top = ui.new_child(UiBuilder::new().max_rect(view));
    let inside = ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink([false; 2])
        .show(&mut top, |ui| {
            Frame::new().inner_margin(PAGE).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui)
            });
        });
    let used = ui
        .data_mut(|d| d.remove_temp::<Dock>(id))
        .map_or(0., |d| d.used);
    if (used - tall).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(key, used));
        ui.ctx().request_repaint();
    }
    inside.content_size.y + if used > 0. { used + 2. * FOOT } else { 0. }
}
/// The surface of a dialog that lays out its own title and content.
pub(super) fn sheet(ctx: &eg::Context) -> Frame {
    let look = tone(ctx.style().visuals.dark_mode);
    Frame::new()
        .fill(look.panel)
        .stroke(Stroke::new(1_f32, look.edge))
        .corner_radius(CARD)
        .shadow(ctx.style().visuals.window_shadow)
        .inner_margin(20)
}
/// A dialog over the dimmed window, as tall as its content when there is room.
/// Title and `dock` content stay in view. Returns true once it should close.
pub(super) fn dialog(
    ctx: &eg::Context,
    id: impl Hash,
    title: &str,
    tip: &str,
    width: f32,
    add: impl FnOnce(&mut Ui),
) -> bool {
    let id = Id::new(id);
    let key = id.with("dialog-height");
    let mut close = false;
    let modal = eg::Modal::new(id)
        .frame(sheet(ctx).inner_margin(0))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.;
            close = heading_bar(ui, title, tip);
            let limit = (ctx.content_rect().height() - 36. - BAR).max(200.);
            let tall: Option<f32> = ui.data(|d| d.get_temp(key));
            let full = Rect::from_min_size(
                ui.cursor().min,
                vec2(width, tall.unwrap_or(limit).min(limit)),
            );
            let need = {
                let mut inner = ui.new_child(UiBuilder::new().max_rect(full));
                inner.spacing_mut().item_spacing.y = 8.;
                let corners = CornerRadius {
                    sw: CARD,
                    se: CARD,
                    ..CornerRadius::ZERO
                };
                stage(&mut inner, id.with("body"), full, corners, add)
            };
            ui.allocate_rect(full, Sense::hover());
            if tall.is_none_or(|t| (t - need).abs() > 0.5) {
                ui.data_mut(|d| d.insert_temp(key, need));
                ctx.request_repaint();
            }
        });
    close || modal.should_close()
}
/// A window that floats over the design without dimming it.
/// Its content starts with `heading_bar`, usually followed by `inset`.
pub(super) fn window<'a>(ctx: &eg::Context, title: impl Into<WidgetText>) -> eg::Window<'a> {
    eg::Window::new(title)
        .title_bar(false)
        .frame(Frame::window(&ctx.style()).inner_margin(0))
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
}
const BAR: f32 = 52.;
/// Space above and below the action at the bottom of a panel.
const FOOT: f32 = 14.;
/// The title of a dialog or window. Returns true when its close button is clicked,
/// which is left out while `tip` is empty.
pub(super) fn heading_bar(ui: &mut Ui, title: &str, tip: &str) -> bool {
    let l = look(ui);
    ui.spacing_mut().item_spacing.y = 0.;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), BAR), Sense::hover());
    let corners = CornerRadius {
        nw: CARD,
        ne: CARD,
        ..CornerRadius::ZERO
    };
    ui.painter().rect_filled(r, corners, l.card);
    ui.painter()
        .hline(r.x_range(), r.bottom(), Stroke::new(1_f32, l.line));
    let name = words(ui, title, 18., l.ink, r.width() - 74., false);
    put(ui, r.left_center() + vec2(18., 0.), name, l.ink);
    if tip.is_empty() {
        return false;
    }
    let spot = Rect::from_center_size(r.right_center() - vec2(29., 0.), Vec2::splat(34.));
    ui.new_child(UiBuilder::new().id_salt("close").max_rect(spot))
        .scope(|ui| symbol(ui, "x", tip).clicked())
        .inner
}
/// The content of a window below its `heading_bar`.
pub(super) fn inset<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .inner_margin(PAGE)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.;
            add(ui)
        })
        .inner
}
/// The canvas background in the part `r` of a window, rounded where it meets a corner.
pub(super) fn backdrop(ui: &Ui, r: Rect, right: bool) {
    let corners = CornerRadius {
        sw: CARD,
        se: if right { CARD } else { 0 },
        ..CornerRadius::ZERO
    };
    ui.painter().rect_filled(r, corners, look(ui).stage);
}
/// Keeps its content at the bottom of the panel, or in place outside `body`.
pub(super) fn dock<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = Id::new("dock");
    let Some(d) = ui.data(|d| d.get_temp::<Dock>(id)) else {
        return pad(ui, add);
    };
    let gap = if d.used > 0. { 10. } else { 0. };
    let rect = Rect::from_min_size(
        d.rect.min + vec2(PAGE, FOOT + d.used + gap),
        vec2(
            d.rect.width() - 2. * PAGE,
            (d.rect.height() - 2. * FOOT).max(0.),
        ),
    );
    let builder = UiBuilder::new()
        .id_salt(("dock", d.used > 0.))
        .max_rect(rect)
        .layout(Layout::top_down(Align::Min));
    let mut child = ui.new_child(builder);
    child.set_clip_rect(d.rect);
    child.spacing_mut().item_spacing.y = 10.;
    let r = add(&mut child);
    let used = d.used + gap + child.min_rect().height();
    ui.data_mut(|m| m.insert_temp(id, Dock { used, ..d }));
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    fn light(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = v as f32 / 255.;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    fn ratio(a: Color32, b: Color32) -> f32 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    #[test]
    fn contrast_is_readable() {
        for l in [&DAY, &NIGHT] {
            for back in [l.panel, l.card, l.field] {
                for text in [l.ink, l.sub, l.warn, l.err] {
                    assert!(ratio(text, back) >= 4.5, "{text:?} on {back:?}");
                }
            }
            for (text, back) in [
                (l.on_key, l.key),
                (l.on_key, l.deep),
                (l.key, l.soft),
                (l.ink, l.soft),
                (l.key, l.card),
            ] {
                assert!(ratio(text, back) >= 4.5, "{text:?} on {back:?}");
            }
            assert!(ratio(l.off, l.card) >= 3.);
        }
    }
    #[test]
    fn coordinates_read_and_type_in_millimetres() {
        let page = Page::new(vec2(320., 200.));
        let (mut x, mut y) = (0, -95);
        let mut draw = |ui: &mut Ui| {
            pair(ui, "位置", &mut x, &mut y);
        };
        page.click("-9.5", &mut draw);
        let all = Modifiers::COMMAND;
        let press = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        page.run(vec![press(Key::A, all)], &mut draw);
        page.run(vec![Event::Text("12.3".into())], &mut draw);
        page.run(vec![press(Key::Enter, Modifiers::NONE)], &mut draw);
        let shown = page.run(vec![], &mut draw);
        assert!(shown.iter().any(|t| t.0 == "12.3"), "{shown:?}");
        assert!(shown.iter().any(|t| t.0 == "mm"), "{shown:?}");
        assert_eq!((x, y), (0, 123));
    }
    struct Page {
        ctx: eg::Context,
        size: Vec2,
    }
    impl Page {
        fn new(size: Vec2) -> Self {
            let ctx = eg::Context::default();
            setup(&ctx);
            Self { ctx, size }
        }
        fn run(&self, events: Vec<Event>, mut ui: impl FnMut(&mut Ui)) -> Vec<(String, Rect)> {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            };
            let out = self.ctx.run(raw, |ctx| {
                CentralPanel::default()
                    .frame(Frame::new())
                    .show(ctx, &mut ui);
            });
            out.shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) if s.clip_rect.intersects(t.visual_bounding_rect()) => {
                        Some((t.galley.job.text.clone(), t.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect()
        }
        fn click(&self, label: &str, mut ui: impl FnMut(&mut Ui)) {
            for _ in 0..3 {
                self.run(vec![], &mut ui);
            }
            let all = self.run(vec![], &mut ui);
            let pos = all.iter().find(|t| t.0 == label).unwrap().1.center();
            let press = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            self.run(vec![Event::PointerMoved(pos)], &mut ui);
            self.run(vec![press(true)], &mut ui);
            self.run(vec![press(false)], &mut ui);
        }
    }
    #[test]
    fn controls_report_changes() {
        let page = Page::new(vec2(300., 500.));
        let (mut a, mut b, mut mode, mut hits) = (false, false, 0, 0);
        for label in ["鎖定比例", "已核對", "曲線", "曲線", "主要"] {
            page.click(label, |ui| {
                group(ui, "設定", |ui| {
                    hits += usize::from(switch(ui, &mut a, "鎖定比例").changed());
                    hits += usize::from(check(ui, &mut b, "已核對").changed());
                    let set = [(0, "橫排"), (1, "直排"), (2, "曲線")];
                    hits += usize::from(pick(ui, &mut mode, &set));
                    hits += usize::from(primary(ui, "主要"));
                });
            });
        }
        assert!(a && b);
        assert_eq!((mode, hits), (2, 4));
    }
    #[test]
    fn narrow_options_wrap_inside_the_card() {
        let page = Page::new(vec2(300., 500.));
        let labels = ["色塊", "邊線", "鉛筆", "墨線", "相片明暗繡", "平行填繡"];
        let all = page.run(vec![], |ui| {
            card(ui, |ui| segs(ui, Some(1), &labels));
        });
        for l in labels {
            let r = all.iter().find(|t| t.0 == l).unwrap().1;
            assert!(r.left() >= 12. && r.right() <= 288., "{l} {r:?}");
        }
    }
    #[test]
    fn dock_stays_visible() {
        let page = Page::new(vec2(320., 300.));
        let mut hits = 0;
        let mut ui = |ui: &mut Ui| {
            body(ui, "tall", |ui| {
                ui.add_space(1500.);
                dock(ui, |ui| hits += usize::from(primary(ui, "套用")));
                ui.add_space(500.);
            });
        };
        page.click("套用", &mut ui);
        let all = page.run(vec![], &mut ui);
        let r = all.iter().find(|t| t.0 == "套用").unwrap().1;
        assert!(r.bottom() < 300. && r.top() > 230., "{r:?}");
        assert_eq!(hits, 1);
    }
}

#[test]
fn blue_palette_contrast() {
    let lum = |c: Color32| {
        let chan = |x: u8| {
            let x = x as f32 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * chan(c.r()) + 0.7152 * chan(c.g()) + 0.0722 * chan(c.b())
    };
    let ratio = |a, b| {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    for t in [&DAY, &NIGHT] {
        for fg in [t.ink, t.sub, t.err, t.warn, t.key] {
            assert!(ratio(fg, t.card) >= 4.5);
        }
        assert!(ratio(t.on_key, t.key) >= 4.5);
        assert!(ratio(t.edge, t.field) >= 3.);
        assert!(ratio(t.key, t.soft) >= 3.);
    }
}

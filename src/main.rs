#![cfg_attr(windows, windows_subsystem = "windows")]
use anyhow::{Context as _, Result};
use eframe::egui::{self as eg, *};
use rfd::FileDialog;
use stitch_design::{
    batch,
    dst::*,
    model::*,
    transfer::{Folder, Transport, save_new},
};
const CYAN: Color32 = Color32::from_rgb(0, 212, 255);
const ORANGE: Color32 = Color32::from_rgb(255, 119, 65);
const BG: Color32 = Color32::from_rgb(13, 17, 23);
const FG: Color32 = Color32::from_rgb(230, 237, 243);
const MUTED: Color32 = Color32::from_rgb(143, 166, 187);
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1240., 800.])
            .with_min_inner_size([1000., 650.])
            .with_app_id("io.github.fw1201.stitchdesign"),
        ..Default::default()
    };
    eframe::run_native(
        "Stitch Design",
        options,
        Box::new(|cc| {
            let ctx = &cc.egui_ctx;
            let mut f = FontDefinitions::default();
            f.font_data
                .insert("TC".into(), FontData::from_static(FONT).into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                f.families.get_mut(&family).unwrap().push("TC".into())
            }
            ctx.set_fonts(f);
            ctx.set_theme(eg::ThemePreference::Dark);
            let mut v = Visuals::dark();
            v.panel_fill = Color32::from_rgb(21, 29, 39);
            v.extreme_bg_color = BG;
            v.override_text_color = Some(FG);
            v.selection.bg_fill = Color32::from_rgb(17, 80, 110);
            v.widgets.inactive.bg_fill = Color32::from_rgb(38, 51, 66);
            v.widgets.hovered.bg_fill = Color32::from_rgb(42, 75, 97);
            ctx.set_visuals(v);
            ctx.style_mut(|s| {
                s.spacing.item_spacing = vec2(8., 8.);
                s.spacing.button_padding = vec2(10., 6.);
                s.spacing.interact_size.y = 26.;
                for key in [TextStyle::Body, TextStyle::Button] {
                    s.text_styles.insert(key, FontId::proportional(15.));
                }
            });
            Ok(Box::new(Studio::new()))
        }),
    )
}
fn title(ui: &mut Ui, s: &str) {
    ui.add_space(6.);
    ui.label(RichText::new(s).size(17.).strong().color(CYAN));
}
fn primary(ui: &mut Ui, t: &str) -> bool {
    ui.add(
        Button::new(RichText::new(t).color(BG).strong())
            .fill(CYAN)
            .min_size(vec2(ui.available_width(), 35.)),
    )
    .clicked()
}
fn val<T: eg::emath::Numeric>(
    ui: &mut Ui,
    v: &mut T,
    lo: T,
    hi: T,
    speed: f64,
    unit: &str,
) -> bool {
    ui.add(DragValue::new(v).range(lo..=hi).speed(speed).suffix(unit))
        .changed()
}
fn pair(ui: &mut Ui, x: &mut i32, y: &mut i32) {
    ui.horizontal(|ui| {
        ui.label("X");
        val(ui, x, -9999, 9999, 1., "");
        ui.label("Y");
        val(ui, y, -9999, 9999, 1., "");
    });
}
struct Studio {
    p: Project,
    text: String,
    code: String,
    font: Option<Vec<u8>>,
    font_name: String,
    status: String,
    chosen: usize,
    point: usize,
    tab: usize,
    confirmed: bool,
    strict: bool,
    jumps: bool,
    zoom: f32,
    pan: Vec2,
    play: bool,
    progress: f32,
    width: f64,
    colors: u32,
    white: bool,
    history: Vec<Project>,
    redo: Vec<Project>,
    trial: Vec<Point>,
    frames: u32,
    export_library: bool,
    preview_row: Option<usize>,
    row_view: Option<(usize, Vec<Point>)>,
}
impl Studio {
    fn new() -> Self {
        let p = Project::default();
        let mut s = stitch_design::model::Style::default();
        s.height = 18.;
        s.gap = 3.;
        let trial = lettering("山海工坊", &s, FONT)
            .and_then(|l| expand(&l.points, 4))
            .unwrap_or_default();
        Self {
            p,
            text: "山海工坊".into(),
            code: "A0000001".into(),
            font: None,
            font_name: "Noto Sans TC".into(),
            status: "試驗版   ·   請先核對繡框、原點及剪線設定，再以廢布試繡。".into(),
            chosen: 0,
            point: 0,
            tab: 0,
            confirmed: false,
            strict: false,
            jumps: false,
            zoom: 1.,
            pan: Vec2::ZERO,
            play: false,
            progress: 1.,
            width: 50.,
            colors: 3,
            white: true,
            history: vec![],
            redo: vec![],
            trial,
            frames: 0,
            export_library: false,
            preview_row: None,
            row_view: None,
        }
    }
    fn checkpoint(&mut self) {
        if self.history.len() >= 12 {
            self.history.remove(0);
        }
        self.history.push(self.p.clone());
        self.redo.clear();
    }
    fn font(&self) -> Result<&[u8]> {
        if self.p.custom {
            self.font
                .as_deref()
                .context("此專案使用外部字型，請重新指定")
        } else {
            Ok(FONT)
        }
    }
    fn add(&mut self, l: Result<Layer>) {
        match l {
            Err(e) => self.status = format!("無法加入 · {e:#}"),
            Ok(l) => {
                self.checkpoint();
                self.chosen = self.p.layers.len();
                self.point = 0;
                self.status = format!("已加入 {}   {}", l.name, l.note);
                self.p.layers.push(l);
                self.progress = 1.;
                self.tab = 0;
            }
        }
    }
    fn notify(&mut self, result: Result<()>, msg: &str) {
        self.status = match result {
            Ok(()) => msg.into(),
            Err(e) => format!("操作未完成 · {e:#}"),
        }
    }
    fn save(&mut self, template: bool) {
        let suffix = if template { "stitchtemplate" } else { "stitch" };
        if let Some(path) = FileDialog::new()
            .set_file_name(format!("Design.{suffix}"))
            .save_file()
        {
            let r = self.p.save(&path.with_extension(suffix), template);
            self.notify(r, "已另存新檔。範本只保留排版與機型參數。")
        }
    }
    fn top(&mut self, ctx: &eg::Context) {
        TopBottomPanel::top("bar")
            .frame(Frame::new().fill(BG).inner_margin(14))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("STITCH").size(21.).strong().color(CYAN));
                    ui.label(RichText::new("Design").size(21.).strong());
                    ui.separator();
                    if ui.button("新建").clicked() {
                        self.checkpoint();
                        self.p = Project::default();
                        self.font = None;
                        self.font_name = "Noto Sans TC".into();
                        self.text.clear();
                        self.confirmed = false;
                        self.tab = 0;
                        self.chosen = 0;
                    }
                    if ui.button("開啟").clicked()
                        && let Some(path) = FileDialog::new()
                            .add_filter("設計與範本", &["stitch", "stitchtemplate"])
                            .pick_file()
                    {
                        match Project::load(&path) {
                            Ok(p) => {
                                self.checkpoint();
                                self.p = p;
                                self.chosen = 0;
                                self.confirmed = false;
                                self.font = None;
                                self.font_name = if self.p.custom {
                                    "請重新指定"
                                } else {
                                    "Noto Sans TC"
                                }
                                .into();
                                self.status = "已載入專案，請核對設定".into()
                            }
                            Err(e) => self.status = format!("讀取失敗 · {e}"),
                        }
                    }
                    if ui.button("另存專案").clicked() {
                        self.save(false)
                    }
                    if ui
                        .button("存為範本")
                        .on_hover_text("僅保留排版與機型設定")
                        .clicked()
                    {
                        self.save(true)
                    }
                    if ui
                        .add_enabled(!self.history.is_empty(), Button::new("復原"))
                        .clicked()
                    {
                        self.redo.push(self.p.clone());
                        self.p = self.history.pop().unwrap();
                        self.confirmed = false;
                    }
                    if ui
                        .add_enabled(!self.redo.is_empty(), Button::new("重做"))
                        .clicked()
                    {
                        self.history.push(self.p.clone());
                        self.p = self.redo.pop().unwrap();
                        self.confirmed = false;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.selectable_value(
                            &mut self.tab,
                            1,
                            format!("批次名單  {}", self.p.rows.len()),
                        );
                        ui.selectable_value(&mut self.tab, 0, "設計工作區");
                    });
                });
            });
    }
    fn tools(&mut self, ui: &mut Ui) {
        title(ui, "01    文字打版");
        ui.add(
            TextEdit::multiline(&mut self.text)
                .font(FontId::proportional(20.))
                .desired_rows(2)
                .desired_width(220.),
        );
        ui.label(RichText::new(&self.font_name).color(MUTED));
        ui.horizontal(|ui| {
            if ui.button("外加字型").clicked()
                && let Some(path) = FileDialog::new()
                    .add_filter("字型", &["ttf", "otf", "ttc", "bx", "stitchfont"])
                    .pick_file()
            {
                if let Ok(data) = std::fs::read(&path)
                    && stitch_design::glyph::validate(&data)
                {
                    self.font = Some(data);
                    self.font_name = path.file_name().unwrap().to_string_lossy().into_owned();
                    self.p.custom = true;
                } else {
                    self.status = "無法讀取字型".into()
                }
            }
            if ui.button("內建").clicked() {
                self.p.custom = false;
                self.font = None;
                self.font_name = "Noto Sans TC".into()
            }
        });
        let s = &mut self.p.style;
        Grid::new("letter")
            .num_columns(2)
            .spacing([14., 6.])
            .show(ui, |ui| {
                ui.label("字高");
                val(ui, &mut s.height, 3., 100., 0.1, " mm");
                ui.end_row();
                ui.label("字距");
                val(ui, &mut s.gap, 0., 30., 0.1, " mm");
                ui.end_row();
                ui.label("行長上限");
                val(ui, &mut s.width, 3., 500., 0.5, " mm");
                ui.end_row();
            });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut s.vertical, false, "橫排");
            ui.selectable_value(&mut s.vertical, true, "直排");
        });
        ui.horizontal(|ui| {
            for (i, k) in ["填繡", "緞面", "走針"].iter().enumerate() {
                ui.selectable_value(&mut s.mode, i, *k);
            }
        });
        ui.collapsing("智慧排版與針法", |ui| {
            ui.checkbox(&mut s.fit_gap, "優先縮減字距");
            ui.checkbox(&mut s.fit_width, "允許沿排版方向壓縮");
            ui.horizontal(|ui| {
                ui.label("最低比例");
                val(ui, &mut s.minimum, 30., 100., 1., "%");
            });
            ui.horizontal(|ui| {
                ui.label("行距");
                val(ui, &mut s.spacing, 0.2, 2., 0.01, " mm");
            });
            ui.horizontal(|ui| {
                ui.label("方向");
                val(ui, &mut s.angle, -180, 180, 1., "°");
            });
            ui.horizontal(|ui| {
                ui.label("拉力補償");
                val(ui, &mut s.pull, 0., 2., 0.01, " mm");
            });
            ui.checkbox(&mut s.underlay, "底針");
            ui.label("文字位置 · 0.1 mm");
            pair(ui, &mut s.x, &mut s.y);
        });
        if self.tab == 0 && primary(ui, "＋  加入文字物件") {
            self.add(
                self.font()
                    .and_then(|font| lettering(&self.text, &self.p.style, font)),
            )
        }
        ui.separator();
        if self.tab == 1 {
            title(ui, "02    名單套版");
            ui.label("每列姓名套用上述設定，疊加到現有物件。");
            if ui.button("載入 CSV / XLSX").clicked()
                && let Some(path) = FileDialog::new()
                    .add_filter("名單", &["csv", "xlsx"])
                    .pick_file()
            {
                match batch::import(&path) {
                    Ok(rows) => {
                        self.checkpoint();
                        self.p.rows = rows;
                        self.status = "核對姓名、編號和代碼後執行預檢".into()
                    }
                    Err(e) => self.status = format!("{e:#}"),
                }
            }
            ui.checkbox(&mut self.p.print_id, "姓名後加編號");
            ui.checkbox(&mut self.strict, "有異常就整批暫停");
            if primary(ui, "逐件預檢") {
                self.run_batch(false)
            }
            if ui.button("另存本機檢查表").clicked()
                && let Some(p) = FileDialog::new().set_file_name("Report.csv").save_file()
            {
                self.notify(
                    batch::report(&self.p.rows, &p.with_extension("csv")),
                    "名單報表已儲存，請妥善保管",
                );
            }
        } else {
            title(ui, "02    圖案與繡檔");
            ui.collapsing("點陣圖描圖設定", |ui| {
                ui.horizontal(|ui| {
                    ui.label("寬度");
                    val(ui, &mut self.width, 5., 400., 1., " mm");
                });
                ui.horizontal(|ui| {
                    ui.label("分色");
                    val(ui, &mut self.colors, 2, 10, 1., " 色");
                });
                ui.checkbox(&mut self.white, "移除白色區域");
            });
            if ui.button("匯入 SVG、PNG、JPG、DST").clicked()
                && let Some(path) = FileDialog::new()
                    .add_filter("圖案與針跡", &["svg", "png", "jpg", "jpeg", "dst"])
                    .pick_file()
            {
                self.add(Layer::import(&path, self.width, self.colors, self.white))
            }
            ui.separator();
            title(ui, "03    物件與針序");
            for (i, l) in self.p.layers.iter().enumerate() {
                if ui
                    .selectable_value(&mut self.chosen, i, format!("{:02}    {}", i + 1, l.name))
                    .clicked()
                {
                    self.point = 0
                }
            }
            if self.p.layers.is_empty() {
                ui.colored_label(MUTED, "尚未加入物件");
            }
            self.layer(ui);
            if std::mem::take(&mut self.export_library) {
                match stitch_design::glyph::library(&self.p.layers) {
                    Ok(data) => {
                        if let Some(path) =
                            FileDialog::new().set_file_name("My.stitchfont").save_file()
                        {
                            self.notify(
                                save_new(&path.with_extension("stitchfont"), &data),
                                "已建立針跡字庫，請由外加字型載入",
                            )
                        }
                    }
                    Err(e) => self.status = e.to_string(),
                }
            }
        }
    }
    fn layer(&mut self, ui: &mut Ui) {
        if self.p.layers.is_empty() {
            return;
        }
        self.chosen = self.chosen.min(self.p.layers.len() - 1);
        let i = self.chosen;
        let l = &mut self.p.layers[i];
        ui.small("位移 · 0.1 mm");
        pair(ui, &mut l.x, &mut l.y);
        if i > 0 {
            ui.checkbox(&mut l.color, "此物件前換色");
        }
        if !l.note.is_empty() {
            ui.colored_label(ORANGE, &l.note);
        }
        ui.collapsing("自建針跡字庫", |ui| {
            ui.label("每個物件分別命名為一字，匯出全體字形。");
            ui.text_edit_singleline(&mut l.name);
            if ui.button("匯出字庫").clicked() {
                self.status = "準備匯出".into();
                self.export_library = true;
            }
        });
        let mut action = 0;
        ui.horizontal(|ui| {
            if i > 0 && ui.button("提前").clicked() {
                action = 1
            }
            if ui.button("移除").clicked() {
                action = 2
            }
        });
        if let Some(b) = &l.original
            && ui.button("原始 DST 另存副本").clicked()
            && let Some(path) = FileDialog::new().set_file_name("COPY.DST").save_file()
        {
            self.status = match save_new(&path, b) {
                Ok(()) => "已保留原始位元組".into(),
                Err(e) => e.to_string(),
            }
        }
        if !l.points.is_empty() {
            self.point = self.point.min(l.points.len() - 1);
            ui.collapsing("逐針修整", |ui| {
                ui.add(Slider::new(&mut self.point, 0..=l.points.len() - 1));
                let p = &mut l.points[self.point];
                ui.label(match p.op {
                    Kind::Sew => "落針",
                    Kind::Color => "換色",
                    Kind::Trim => "剪線",
                    Kind::Jump => "移框",
                });
                if p.op != Kind::Trim {
                    pair(ui, &mut p.x, &mut p.y)
                }
                ui.horizontal(|ui| {
                    if ui.button("插針").clicked() {
                        action = 3
                    }
                    if ui.button("刪針").clicked() {
                        action = 4
                    }
                    if ui.button("剪線").clicked() {
                        action = 5
                    }
                });
            });
        }
        if ui.button("在此針後換色").clicked() && !l.points.is_empty() {
            action = 6
        }
        if action > 0 {
            self.checkpoint();
            let v = &mut self.p.layers[i].points;
            match action {
                1 => {
                    self.p.layers.swap(i, i - 1);
                    self.chosen -= 1
                }
                2 => {
                    self.p.layers.remove(i);
                }
                3 | 5 | 6 => {
                    let mut p = v[self.point];
                    p.op = match action {
                        3 => Kind::Sew,
                        6 => Kind::Color,
                        _ => Kind::Trim,
                    };
                    v.insert(self.point + 1, p);
                    self.point += 1
                }
                4 => {
                    v.remove(self.point);
                }
                _ => {}
            }
        }
    }
    fn run_batch(&mut self, send: bool) {
        let dir = if send {
            let Some(d) = FileDialog::new().pick_folder() else {
                return;
            };
            Some(d)
        } else {
            None
        };
        if self.p.custom && self.font.is_none() {
            self.status = "請重新載入外加字型".into();
            return;
        }
        let font = if self.p.custom {
            self.font.as_deref().unwrap()
        } else {
            FONT
        };
        let mut target = dir.as_deref().map(Folder);
        match self.p.batch(
            font,
            self.strict,
            target.as_mut().map(|s| s as &mut dyn Transport),
        ) {
            Ok((a, b)) => {
                self.status = format!(
                    "{} {a} 筆  ·  異常 {b} 筆  ·  完成後請另存專案以保留進度",
                    if send {
                        "已核對送出"
                    } else {
                        "預檢通過"
                    }
                )
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    fn output(&mut self, ui: &mut Ui, points: &Result<Vec<Point>>) {
        title(ui, "機台設定");
        ui.strong("Tajima TEMX-C1501");
        ui.colored_label(MUTED, "試驗設定   /   USB 或資料夾");
        ui.separator();
        ui.label("原點置中可繡區 · mm");
        ui.horizontal(|ui| {
            if val(ui, &mut self.p.hoop[0], 1., 1000., 1., "") {
                self.confirmed = false
            }
            ui.label("×");
            if val(ui, &mut self.p.hoop[1], 1., 1000., 1., "") {
                self.confirmed = false
            }
        });
        ui.horizontal(|ui| {
            ui.label("剪線連跳");
            if val(ui, &mut self.p.trim, 1, 9, 1., " 筆") {
                self.confirmed = false
            }
        });
        ui.small("只套用至新剪線指令");
        ui.separator();
        let mut ok;
        if self.tab == 0 {
            title(ui, "輸出預檢");
            if let Ok(v) = points {
                let s = stats(v);
                let (w, h) = s.size();
                ui.label(RichText::new(format!("{w:.1} × {h:.1} mm")).size(19.));
                Grid::new("checks").spacing([18., 7.]).show(ui, |ui| {
                    for (k, v) in [
                        ("落針", s.stitches),
                        ("跳針", s.jumps),
                        ("換色", s.changes),
                        ("最長連跳", s.longest),
                        ("四連零跳", s.fours),
                        ("短針 < 0.3 mm", s.short),
                    ] {
                        ui.label(k);
                        ui.strong(v.to_string());
                        ui.end_row()
                    }
                });
                ok = s.fits(self.p.hoop[0], self.p.hoop[1]) && s.stitches > 0;
                if !ok {
                    ui.colored_label(
                        ORANGE,
                        if s.stitches == 0 {
                            "請先加入物件"
                        } else {
                            "路徑超出可繡區"
                        },
                    );
                } else {
                    ui.colored_label(CYAN, "路徑在設定範圍內");
                }
                if s.longest >= self.p.trim {
                    ui.colored_label(ORANGE, "請核對連跳剪線位置");
                }
            } else {
                ok = false;
                ui.colored_label(ORANGE, points.as_ref().unwrap_err().to_string());
            }
            ui.separator();
            ui.label("機台代碼 · 最多 8 碼");
            ui.add(
                TextEdit::singleline(&mut self.code)
                    .char_limit(8)
                    .desired_width(175.),
            );
            ok &= valid_code(&self.code);
        } else {
            title(ui, "批次進度");
            ui.label(format!(
                "已送出 {} / {} 筆",
                self.p.rows.iter().filter(|r| r.done).count(),
                self.p.rows.len()
            ));
            ui.label("只處理勾選的未送出項目。每次輸出前重新預檢。");
            ok = self.p.rows.iter().any(|r| r.selected && !r.done);
        }
        ui.checkbox(&mut self.confirmed, "已核對原點與可繡範圍");
        ui.add_enabled_ui(ok && self.confirmed, |ui| {
            if primary(
                ui,
                if self.tab == 0 {
                    "匯出試繡 DST"
                } else {
                    "批次輸出至資料夾"
                },
            ) {
                if self.tab == 1 {
                    self.run_batch(true)
                } else if let Some(dir) = FileDialog::new().pick_folder() {
                    let result = self
                        .p
                        .output(&self.code)
                        .and_then(|bytes| Folder(&dir).deliver(&self.code, &bytes));
                    self.status = match result {
                        Ok(true) => format!("{}.DST 已寫入並回讀，請上機走框核對", self.code),
                        Ok(false) => "已有相同檔案，未重複寫入".into(),
                        Err(e) => e.to_string(),
                    };
                }
            }
        });
        ui.small("不覆寫同名異檔。傳送後仍需由操作員確認並啟動機台。");
    }
    fn table(&mut self, ui: &mut Ui) {
        title(ui, "工單名單");
        ui.label("CSV 或 XLSX 首列使用「姓名」「學號」「代碼」。後兩欄可省略。");
        ui.horizontal(|ui| {
            for (t, b) in [("全選", true), ("全不選", false)] {
                if ui.button(t).clicked() {
                    for r in &mut self.p.rows {
                        r.selected = b
                    }
                }
            }
            if ui.button("新增一列").clicked() {
                self.p.rows.push(Row {
                    selected: true,
                    code: format!("A{:07}", self.p.rows.len() + 1),
                    ..Default::default()
                })
            }
        });
        ScrollArea::both().show(ui, |ui| {
            Grid::new("rows")
                .striped(true)
                .spacing([8., 7.])
                .show(ui, |ui| {
                    for k in ["選取", "列", "代碼", "姓名", "編號", "檢查結果", "預覽"]
                    {
                        ui.strong(k);
                    }
                    ui.end_row();
                    for (i, r) in self.p.rows.iter_mut().enumerate() {
                        if r.done {
                            ui.colored_label(CYAN, "完成");
                        } else {
                            ui.checkbox(&mut r.selected, "");
                        }
                        ui.label((i + 2).to_string());
                        for v in [&mut r.code, &mut r.name, &mut r.id] {
                            if ui
                                .add_enabled(
                                    !r.done,
                                    TextEdit::singleline(v)
                                        .min_size(vec2(98., 26.))
                                        .desired_width(98.),
                                )
                                .changed()
                            {
                                r.issue.clear()
                            }
                        }
                        if r.hold {
                            if ui.button("確認前導零").clicked() {
                                r.hold = false
                            }
                        } else {
                            ui.colored_label(
                                if r.issue.starts_with("異常") || r.issue.starts_with("未送出")
                                {
                                    ORANGE
                                } else {
                                    MUTED
                                },
                                &r.issue,
                            );
                        }
                        if ui.button("檢視").clicked() {
                            self.preview_row = Some(i)
                        }
                        ui.end_row();
                    }
                });
        });
        if let Some(i) = self.preview_row.take()
            && let Some(r) = self.p.rows.get(i)
        {
            match self
                .font()
                .and_then(|f| self.p.compose(r, f))
                .and_then(|(b, _)| read(&b))
            {
                Ok(d) => self.row_view = Some((i, d.points)),
                Err(e) => self.status = format!("第 {} 列 · {e}", i + 2),
            }
        }
    }
    fn canvas(&mut self, ui: &mut Ui, v: &[Point]) {
        let demo = self.p.layers.is_empty() && self.row_view.is_none();
        let v = if demo { &self.trial[..] } else { v };
        ui.horizontal(|ui| {
            ui.strong(if self.row_view.is_some() {
                "名單試排"
            } else if demo {
                "範例預覽 · 尚未加入作品"
            } else {
                "針跡預覽"
            });
            ui.checkbox(&mut self.jumps, "移框");
            if ui.button("−").clicked() {
                self.zoom = (self.zoom / 1.2).max(0.2)
            }
            if ui.button("＋").clicked() {
                self.zoom = (self.zoom * 1.2).min(20.)
            }
            if ui.button("置中").clicked() {
                self.pan = Vec2::ZERO;
                self.zoom = 1.;
            }
            ui.small(format!("{:.0}%", self.zoom * 100.));
        });
        let (r, res) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                (ui.available_height() - 50.).max(150.),
            ),
            Sense::drag(),
        );
        if res.dragged() {
            self.pan += res.drag_delta()
        }
        if res.hovered() {
            self.zoom =
                (self.zoom * ui.input(|i| (i.smooth_scroll_delta.y * 0.003).exp())).clamp(0.2, 20.)
        }
        let painter = ui.painter_at(r);
        let mid = r.center() + self.pan;
        let [w, h] = self.p.hoop;
        let k = ((r.width() - 56.) / w.max(1.)).min((r.height() - 76.) / h.max(1.)) * self.zoom;
        let area = Rect::from_center_size(mid, vec2(w * k, h * k));
        painter.rect_filled(area, 5., Color32::from_rgb(25, 38, 52));
        for i in -100..=100 {
            let d = i as f32 * 10. * k;
            let pen = Stroke::new(
                0.6_f32,
                if i == 0 {
                    Color32::from_rgb(66, 93, 110)
                } else {
                    Color32::from_rgb(37, 55, 72)
                },
            );
            if d.abs() < area.width() * 0.5 {
                painter.vline(mid.x + d, area.y_range(), pen);
            }
            if d.abs() < area.height() * 0.5 {
                painter.hline(area.x_range(), mid.y + d, pen);
            }
        }
        painter.rect_stroke(
            area,
            5.,
            Stroke::new(1.3_f32, Color32::from_rgb(75, 128, 154)),
            StrokeKind::Inside,
        );
        painter.text(
            area.left_top() - vec2(0., 9.),
            Align2::LEFT_BOTTOM,
            format!("{w} × {h} mm   /   10 mm 格線"),
            FontId::proportional(13.),
            MUTED,
        );
        let mut prev = mid;
        let mut col = 0;
        let n = (self.progress * v.len() as f32).round() as usize;
        for p in v.iter().take(n) {
            let q = mid + vec2(p.x as f32, -(p.y as f32)) * k / 10.;
            match p.op {
                Kind::Sew => {
                    let c = [CYAN, ORANGE, Color32::from_rgb(187, 143, 255), FG][col % 4];
                    painter.line_segment([prev, q], Stroke::new((k * 0.19).clamp(0.85, 3.), c));
                }
                Kind::Jump if self.jumps => {
                    painter.add(Shape::dashed_line(
                        &[prev, q],
                        Stroke::new(1.0_f32, ORANGE),
                        4.,
                        4.,
                    ));
                    if prev == q {
                        painter.circle_stroke(q, 3., Stroke::new(1.0_f32, ORANGE));
                    }
                }
                Kind::Color => {
                    col += 1;
                    painter.circle_filled(q, 3., ORANGE);
                }
                _ => {}
            }
            prev = q;
        }
        if n < v.len() {
            painter.circle_filled(prev, 4., FG);
        }
        ui.horizontal(|ui| {
            if ui.button(if self.play { "暫停" } else { "播放" }).clicked() {
                self.play = !self.play;
                if self.progress >= 1. {
                    self.progress = 0.
                }
            }
            ui.spacing_mut().slider_width = (ui.available_width() - 145.).max(50.);
            ui.add(Slider::new(&mut self.progress, 0.0..=1.0).show_value(false));
            ui.label(format!("{n} / {}", v.len()));
        });
        if self.play {
            self.progress = (self.progress + ui.input(|i| i.stable_dt) * 0.1).min(1.);
            self.play = self.progress < 1.;
            ui.ctx().request_repaint()
        }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &eg::Context, _: &mut eframe::Frame) {
        self.top(ctx);
        TopBottomPanel::bottom("status")
            .frame(Frame::new().fill(BG).inner_margin(10))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(ORANGE, "0.1   試繡版");
                    ui.separator();
                    ui.label(&self.status);
                });
            });
        SidePanel::left("tools")
            .exact_width(253.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(15),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.tools(ui));
            });
        let v = combine(&self.p.layers).and_then(|p| expand(&p, self.p.trim));
        SidePanel::right("checks")
            .exact_width(242.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(15),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.output(ui, &v));
            });
        CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(18))
            .show(ctx, |ui| {
                if self.tab == 0 {
                    self.canvas(ui, v.as_deref().unwrap_or_default())
                } else {
                    self.table(ui)
                }
            });
        if let Some((i, data)) = self.row_view.take() {
            let mut open = true;
            eg::Window::new(format!("第 {} 列 · 試排預覽", i + 2))
                .open(&mut open)
                .default_size(vec2(720., 480.))
                .show(ctx, |ui| {
                    self.row_view = Some((i, vec![]));
                    self.canvas(ui, &data);
                });
            self.row_view = open.then_some((i, data));
        }
        self.frames += 1;
        if let Some(path) = std::env::var_os("STITCH_UI_CHECK") {
            if self.frames == 1 && std::env::var_os("STITCH_CHECK_BATCH").is_some() {
                self.tab = 1;
                self.p.rows = vec![
                    Row {
                        name: "青山".into(),
                        code: "A0000001".into(),
                        id: "001".into(),
                        selected: true,
                        ..Default::default()
                    },
                    Row {
                        code: "A0000002".into(),
                        id: "002".into(),
                        selected: true,
                        ..Default::default()
                    },
                ];
                self.run_batch(false);
            }
            if self.frames == 4 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            let mut captured = false;
            ctx.input(|i| {
                for e in &i.events {
                    if let Event::Screenshot { image, .. } = e {
                        let pixels: Vec<_> =
                            image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        if let Ok(file) = std::fs::File::create_new(&path) {
                            let _ = image::write_buffer_with_format(
                                &mut std::io::BufWriter::new(file),
                                &pixels,
                                image.width() as u32,
                                image.height() as u32,
                                image::ColorType::Rgba8,
                                image::ImageFormat::Png,
                            );
                        }
                        captured = true;
                    }
                }
            });
            if captured || self.frames > 100 {
                ctx.send_viewport_cmd(ViewportCommand::Close)
            }
            ctx.request_repaint();
        }
    }
}

//! Review changes in a modal before applying a single undoable edit.
use super::*;
use std::ops::Range;
use stitch_design::{glyph, repair};
#[derive(Default)]
pub(super) struct Review {
    waiting: Option<std::sync::mpsc::Receiver<Result<(Project, String)>>>,
    rules: stitch_design::matching::RackRules,
    ramp: bool,
    last_pitch: f32,
    boundary: usize,
    step: f32,
    stagger: bool,
    stock: Vec<Spool>,
    limit: f32,
    cut: Option<Vec<u8>>,
    info: String,
    mode: &'static str,
    index: usize,
    ranges: Vec<Range<usize>>,
    selected: Vec<bool>,
    split: usize,
    chars: String,
    threads: Vec<Spool>,
    delta: Vec<f64>,
    pitch: f32,
    prepared: Option<Project>,
    msg: String,
}
impl Review {
    pub(super) fn compare_frames(
        f: impl FnOnce() -> Result<(Project, String)> + Send + 'static,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        Self {
            mode: "放入指定範圍",
            waiting: Some(rx),
            ..Default::default()
        }
    }
    pub(super) fn fit(result: Result<(Project, String)>) -> Self {
        match result {
            Ok((p, info)) => Self {
                info,
                ..Self::change("放入指定範圍", Ok(p))
            },
            Err(e) => Self::change("放入指定範圍", Err(e)),
        }
    }
    pub(super) fn fill(result: Result<(Project, String)>) -> Self {
        match result {
            Ok((p, info)) => Self {
                info,
                ..Self::change("填繡列重排", Ok(p))
            },
            Err(e) => Self::change("填繡列重排", Err(e)),
        }
    }
    pub(super) fn applique(result: Result<(Project, Vec<u8>)>) -> Self {
        match result {
            Ok((p, svg)) => Self {
                cut: Some(svg),
                ..Self::change("閉合線製作貼布", Ok(p))
            },
            Err(e) => Self::change("閉合線製作貼布", Err(e)),
        }
    }
    pub(super) fn fills(l: &Layer) -> Self {
        let ranges = stitch_design::fabric::fills(&l.points);
        Self {
            mode: "填繡分段重排",
            selected: vec![true; ranges.len()],
            ranges,
            pitch: 0.4,
            step: 2.,
            stagger: true,
            ..Default::default()
        }
    }
    pub(super) fn gradient_demo(l: &Layer) -> Self {
        Self {
            ramp: true,
            pitch: 0.4,
            last_pitch: 1.2,
            ..Self::columns(l)
        }
    }
    pub(super) fn columns(l: &Layer) -> Self {
        let ranges = repair::candidates(&l.points);
        Self {
            mode: "包針分段重排",
            selected: vec![true; ranges.len()],
            ranges,
            pitch: 0.6,
            last_pitch: 1.0,
            ..Default::default()
        }
    }
    pub(super) fn sampler(l: &Layer) -> Self {
        Self {
            mode: "整張字樣轉字庫",
            ranges: glyph::sections(&l.points, 0),
            ..Default::default()
        }
    }
    pub(super) fn rack(data: (Vec<Spool>, Vec<f64>), stock: Vec<Spool>) -> Self {
        Self {
            mode: "機台針位配色",
            stock,
            limit: 8.,
            selected: data.1.iter().map(|&v| v <= 8.).collect(),
            ..Self::color(data)
        }
    }
    pub(super) fn color(data: (Vec<Spool>, Vec<f64>)) -> Self {
        Self {
            mode: "整件比對品牌線卡",
            selected: vec![true; data.0.len()],
            threads: data.0,
            delta: data.1,
            ..Default::default()
        }
    }
    pub(super) fn change(mode: &'static str, p: Result<Project>) -> Self {
        match p {
            Ok(next) => Self {
                mode,
                prepared: Some(next),
                ..Default::default()
            },
            Err(e) => Self {
                mode,
                msg: format!("{e:#}"),
                ..Default::default()
            },
        }
    }
    fn select(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (label, v) in [("全選", true), ("清除", false)] {
                if ui.button(label).clicked() {
                    self.selected.fill(v);
                    self.prepared = None;
                    self.msg.clear();
                }
            }
            ui.label(format!(
                "已選 {} / {}",
                self.selected.iter().filter(|v| **v).count(),
                self.selected.len()
            ));
        });
    }
}
fn sketch(ui: &mut Ui, pts: &[Point], height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 6., BG);
    if pts.is_empty() {
        return;
    }
    let (mut min, mut max) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    let xy = |q: &Point| vec2(q.x as f32, -(q.y as f32));
    for q in pts {
        min = min.min(xy(q));
        max = max.max(xy(q));
    }
    let k =
        ((r.width() - 24.) / (max.x - min.x).max(1.)).min((height - 20.) / (max.y - min.y).max(1.));
    let at = |q: &Point| r.center() + (xy(q) - (min + max) * 0.5) * k;
    for pair in pts.windows(2).take(20000) {
        if pair[1].op == Kind::Sew {
            p.line_segment([at(&pair[0]), at(&pair[1])], Stroke::new(1.1_f32, CYAN));
        }
    }
    if pts.len() <= 1600 {
        for q in pts.iter().filter(|q| q.op == Kind::Sew) {
            p.circle_filled(at(q), 1.35, Color32::from_rgb(177, 233, 247));
        }
    }
    if let Some(first) = pts.iter().find(|q| q.op == Kind::Sew) {
        p.circle_filled(at(first), 3., Color32::WHITE);
    }
    if let Some(last) = pts.iter().rfind(|q| q.op == Kind::Sew) {
        p.circle_filled(at(last), 3., ORANGE);
    }
}
impl Studio {
    pub(super) fn review_edits(&mut self, ctx: &eg::Context) {
        if let Some((mut m, mut i)) = self.bench.merge.take() {
            let mut export = false;
            let mut close = false;
            let modal = eg::Modal::new(Id::new("combine-fonts")).show(ctx, |ui| {
                ui.set_width(520.);
                ui.horizontal(|ui| {
                    ui.heading("合併兩份開放字庫");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = symbol(ui, "x", "取消合併").clicked();
                    });
                });
                ui.label(format!(
                    "新增 {} 字 · 重複 {} 字 · 採用補充字形 {} 字",
                    m.additions,
                    m.conflicts.len(),
                    m.conflicts.iter().filter(|v| v.1).count()
                ));
                if !m.conflicts.is_empty() {
                    ui.small("點選重複字比對。預設沿用主字庫，字寬與基線隨字形保留。");
                    ScrollArea::vertical()
                        .id_salt("duplicates")
                        .max_height(94.)
                        .show_rows(ui, 30., m.conflicts.len().div_ceil(7), |ui, rows| {
                            for row in rows {
                                ui.horizontal(|ui| {
                                    for (j, &(ch, pick)) in
                                        m.conflicts.iter().enumerate().skip(row * 7).take(7)
                                    {
                                        ui.selectable_value(
                                            &mut i,
                                            j,
                                            format!("{ch} · {}", if pick { "補" } else { "主" }),
                                        );
                                    }
                                });
                            }
                        });
                    let (ch, mut choice) = m.conflicts[i];
                    if let Some(paths) = m.comparison(ch) {
                        ui.columns(2, |cols| {
                            for (k, col) in cols.iter_mut().enumerate() {
                                col.selectable_value(
                                    &mut choice,
                                    k == 1,
                                    format!(
                                        "{}「{ch}」 · {} 針",
                                        ["主字庫", "補充字庫"][k],
                                        stats(paths[k]).stitches
                                    ),
                                );
                                sketch(col, paths[k], 138.);
                            }
                        });
                        m.conflicts[i].1 = choice;
                    }
                }
                ui.small("請只合併有權使用的字庫。兩份來源都會保留。");
                export = primary(ui, "另存合併字庫");
            });
            if export {
                self.local_file("Merged.stitchfont", m.export());
            }
            if !close && !modal.should_close() {
                self.bench.merge = Some((m, i));
            }
            return;
        }
        let Some(mut d) = self.bench.review.take() else {
            return;
        };
        if let Some(rx) = &d.waiting {
            match rx.try_recv() {
                Ok(v) => d = Review::fit(v),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(60))
                }
                Err(_) => d = Review::fit(Err(anyhow::anyhow!("試算中斷，請重新選取物件"))),
            }
        }
        let mut close = false;
        let mut apply = None;
        let mut save = None;
        let mut template = false;
        let id = self.chosen;
        let Some(l) = self.p.layers.get(id) else {
            return;
        };
        let result = eg::Modal::new(Id::new(("edit-review", d.mode))).show(ctx, |ui| {
            ui.set_width(538.);
            ui.set_max_height((ctx.content_rect().height() - 52.).clamp(380., 700.));
            ui.horizontal(|ui| {
                ui.heading(d.mode);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if symbol(ui, "x", "取消並返回").clicked() {
                        close = true;
                    }
                });
            });
            ui.separator();
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 132.).clamp(310., 620.))
                .show(ui, |ui| {
                    if d.waiting.is_some(){
                        ui.spinner();ui.label("正在比較兩個方向的落針、移框及禁區…");
                        if ui.button("取消預覽").clicked(){close=true;}
                        return;
                    }
                    match d.mode {
                        "整件比對品牌線卡" | "機台針位配色" => {
                            let old = self.p.schedule(&self.p.layers);
                            if old.len() != d.threads.len() {
                                close = true;
                                return;
                            }
                            if d.stock.is_empty() {
                                ui.label(format!(
                                    "{} · 保留原針位，取消勾選可保留原線。",
                                    d.threads[0].brand
                                ));
                            } else {
                                ui.collapsing("配線條件",|ui|{
                                    ui.horizontal_wrapped(|ui|{
                                        ui.checkbox(&mut d.rules.material,"同材質");
                                        ui.checkbox(&mut d.rules.weight,"同粗細");
                                        ui.checkbox(&mut d.rules.fixed,"固定原針位");
                                    });
                                    ui.small("原線空白規格不限，針位 0 可自由分配。修改後按下方按鈕重算。");
                                });
                                ui.horizontal_wrapped(|ui|{
                                    let single=ui.button("逐色最近").on_hover_text("每段各選最近色，允許共用針位").clicked();
                                    let unique=ui.button("不同色分針").on_hover_text("每組線色規格分配獨立針位，總色差最小。重新計算將取代手動分配。").clicked();
                                    if single || unique{
                                        let plan=d.rules.suggest(&old,&d.stock,unique);
                                        match plan{
                                            Ok((v,cost))=>{
                                                d.threads=v;d.delta=cost;
                                                d.selected=d.delta.iter().map(|&x|x<=d.limit as f64).collect();
                                                d.msg.clear();
                                            },Err(e)=>d.msg=e.to_string()
                                        }
                                    }
                                    let mut seen=[None;16];
                                    let clash=old.iter().zip(&d.threads).zip(&d.selected).any(|((a,b),&yes)|{
                                        let n=if yes{b.needle}else{a.needle} as usize;
                                        n!=0 && seen.get_mut(n).is_some_and(|x|x.replace(a.rgb).is_some_and(|rgb|rgb!=a.rgb))
                                    });
                                    if clash{ui.colored_label(warn(ui),"不同原色共用針位");}else{ui.small("點針位可手動改配");}
                                });
                                ui.horizontal(|ui| {
                                    ui.label("色差上限");
                                    val(ui, &mut d.limit, 0., 100., 0.5, "");
                                    if ui.button("勾選符合色段").clicked() {
                                        d.selected =
                                            d.delta.iter().map(|&v| v <= d.limit as f64).collect();
                                        d.msg.clear();
                                    }
                                });
                            }
                            d.select(ui);
                            ui.small("色段　原線 → 新線　　ΔE₀₀ 越小越接近，請核對實體線卡。");
                            ScrollArea::vertical()
                                .id_salt("inks")
                                .max_height(260.)
                                .show(ui, |ui| {
                                    for (i, (a, b)) in old.iter().zip(&mut d.threads).enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.checkbox(
                                                &mut d.selected[i],
                                                format!("{:02}", i + 1),
                                            );
                                            for s in [a, &*b] {
                                                let [r, g, b] = s.rgb;
                                                let (rect, _) = ui.allocate_exact_size(
                                                    vec2(22., 22.),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect(
                                                    rect,
                                                    4.,
                                                    Color32::from_rgb(r, g, b),
                                                    Stroke::new(1_f32, MUTED),
                                                    StrokeKind::Inside,
                                                );
                                                ui.add_sized(
                                                    [
                                                        if d.stock.is_empty() { 125. } else { 95. },
                                                        22.,
                                                    ],
                                                    Label::new(format!("{} {}", s.code, s.name))
                                                        .truncate(),
                                                )
                                                .on_hover_text(format!(
                                                    "{} {} {}　{} {}",
                                                    s.brand, s.code, s.name, s.material, s.weight
                                                ));
                                            }
                                            if !d.stock.is_empty() {
                                                ComboBox::from_id_salt(("use-slot", i))
                                                    .width(78.)
                                                    .selected_text(format!(
                                                        "{} → {}",
                                                        if a.needle == 0 {
                                                            "待".to_owned()
                                                        } else {
                                                            a.needle.to_string()
                                                        },
                                                        b.needle
                                                    ))
                                                    .show_ui(ui, |ui| {
                                                        for thread in d.stock.iter().filter(|t|d.rules.compatible(a,t)) {
                                                            if ui
                                                                .selectable_label(
                                                                    thread.needle == b.needle,
                                                                    format!(
                                                                        "針 {}　{} {} · {} {}",
                                                                        thread.needle,
                                                                        thread.code,
                                                                        thread.name,thread.material,thread.weight
                                                                    ),
                                                                )
                                                                .clicked()
                                                            {
                                                                *b = thread.clone();
                                                                use zigzag_core::formats::{
                                                                    delta_e2000, rgb_to_lab,
                                                                };
                                                                d.delta[i] = delta_e2000(
                                                                    rgb_to_lab(a.rgb),
                                                                    rgb_to_lab(b.rgb),
                                                                );
                                                                d.selected[i] = true;
                                                                d.msg.clear();
                                                            }
                                                        }
                                                    });
                                            }
                                            if !d.stock.is_empty() {
                                                let mismatch = (!a.material.is_empty() && a.material != b.material)
                                                    || (!a.weight.is_empty() && a.weight != b.weight);
                                                if mismatch {
                                                    ui.colored_label(warn(ui),"異線").on_hover_text(format!(
                                                        "原線 {} {} → {} {}\n請展開配線條件，勾選同材質或同粗細後重算。",
                                                        a.material,a.weight,b.material,b.weight));
                                                }
                                            }
                                            let delta = format!("Δ {:.1}", d.delta[i]);
                                            if !d.stock.is_empty() && d.delta[i] > d.limit as f64 {
                                                ui.colored_label(warn(ui), delta);
                                            } else {
                                                ui.label(delta);
                                            }
                                            if d.stock.is_empty() {
                                                ui.label(if a.needle == 0 {
                                                    "待配".to_owned()
                                                } else {
                                                    format!("針 {}", a.needle)
                                                });
                                            }
                                        });
                                    }
                                });
                            let invalid=old.iter().zip(&d.threads).zip(&d.selected).position(|((a,b),&selected)|selected&&!d.rules.compatible(a,b));
                            if let Some(i)=invalid{ui.colored_label(warn(ui),format!("第 {} 色段不符配線條件，請重算或改配。",i+1));}
                            if invalid.is_none() && d.selected.iter().any(|v| *v) && primary(ui, "套用勾選色段") {
                                let mut next = self.p.clone();
                                let slots: Vec<_> = old
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, c)| {
                                        if d.selected[i] {
                                            d.threads[i].clone()
                                        } else {
                                            c
                                        }
                                    })
                                    .collect();
                                let apply_result = if d.stock.is_empty() {
                                    Ok(())
                                } else {
                                    stitch_design::matching::check_rack(&slots, &d.stock)
                                };
                                match apply_result.and_then(|_| next.put_schedule(&slots)) {
                                    Ok(()) => apply = Some(next),
                                    Err(e) => d.msg = e.to_string(),
                                }
                            }
                        }
                        "整張字樣轉字庫" => {
                            ui.label("請只使用已授權的字樣。依車縫順序逐段配字。");
                            ui.horizontal(|ui| {
                                let mut split = d.split;
                                ui.selectable_value(&mut split, 0, "依換色");
                                if ui.selectable_label(split > 0, "換色與剪線").clicked() {
                                    split = self.p.trim;
                                }
                                if split > 0 {
                                    ui.label("連續零跳");
                                    val(ui, &mut split, 1, 9, 0.2, " 次");
                                }
                                if d.split != split {
                                    d.split = split;
                                    d.ranges = glyph::sections(&l.points, split);
                                    d.index = 0;
                                    d.msg.clear();
                                }
                            });
                            if d.ranges.is_empty() || d.ranges.len() > 1000 {
                                ui.label("需有 1–1000 個字形段。");
                                return;
                            }
                            if ui
                                .add(
                                    TextEdit::singleline(&mut d.chars)
                                        .hint_text("例如　山海工坊")
                                        .desired_width(f32::INFINITY)
                                        .char_limit(1000),
                                )
                                .changed()
                            {
                                d.msg.clear();
                            }
                            let chars: Vec<_> = d.chars.chars().collect();
                            let mut seen = std::collections::BTreeSet::new();
                            let hint = if let Some((idx, ch)) = chars
                                .iter()
                                .enumerate()
                                .find(|(_, c)| c.is_whitespace() || !seen.insert(**c))
                            {
                                if ch.is_whitespace() {
                                    format!("第 {} 字為空白", idx + 1)
                                } else {
                                    format!("第 {} 字「{ch}」重複", idx + 1)
                                }
                            } else if chars.len() < d.ranges.len() {
                                format!("還需輸入 {} 字", d.ranges.len() - chars.len())
                            } else if chars.len() > d.ranges.len() {
                                format!("多了 {} 字，請核對分段", chars.len() - d.ranges.len())
                            } else {
                                String::new()
                            };
                            ui.label(format!(
                                "{} 字 ／ {} 段　{}",
                                chars.len(),
                                d.ranges.len(),
                                if hint.is_empty() {
                                    "逐段檢查筆畫是否完整"
                                } else {
                                    &hint
                                }
                            ));
                            ScrollArea::vertical()
                                .id_salt("chars")
                                .max_height(92.)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        for i in 0..d.ranges.len() {
                                            ui.selectable_value(
                                                &mut d.index,
                                                i,
                                                format!(
                                                    "{}  {}",
                                                    i + 1,
                                                    chars.get(i).unwrap_or(&'？')
                                                ),
                                            );
                                        }
                                    });
                                });
                            {
                                ui.horizontal(|ui| {
                                    let can_join = d.index + 1 < d.ranges.len()
                                        && !l.points
                                            [d.ranges[d.index].end..d.ranges[d.index + 1].start]
                                            .iter()
                                            .any(|p| p.op == Kind::Color);
                                    if ui
                                        .add_enabled(can_join, Button::new("合併下一筆畫"))
                                        .on_hover_text(
                                            "同一字有多筆畫時合併，保留字內剪線。不可跨換色。",
                                        )
                                        .clicked()
                                    {
                                        let next = d.ranges.remove(d.index + 1);
                                        d.ranges[d.index].end = next.end;
                                        d.msg.clear();
                                    }
                                    if ui.button("重設分段").clicked() {
                                        d.ranges = glyph::sections(&l.points, d.split);
                                        d.index = 0;
                                        d.msg.clear();
                                    }
                                });
                            }
                            if d.ranges.len()<1000 && d.ranges[d.index].len()>=4 {
                                ui.collapsing("手動分字",|ui|{
                                    let r=d.ranges[d.index].clone();
                                    let min=r.start+2;
                                    let max=r.end-2;
                                    if !(min..=max).contains(&d.boundary){d.boundary=r.start+r.len()/2;}
                                    ui.horizontal(|ui|{
                                        ui.label("在指令");
                                        val(ui,&mut d.boundary,min,max,0.2,"");
                                        ui.label("之後切開");
                                    });
                                    match glyph::split_at(&l.points,r,d.boundary){
                                        Ok(parts)=>{
                                            ui.columns(2,|col|{
                                                for (i,r) in parts.iter().enumerate(){sketch(&mut col[i],&l.points[r.clone()],72.);}
                                            });
                                            if ui.button("確認分成兩字").clicked(){
                                                d.ranges.splice(d.index..=d.index,parts);
                                                d.msg.clear();
                                            }
                                        }
                                        Err(e)=>{ui.small(e.to_string());}
                                    }
                                });
                            }
                            let range = &d.ranges[d.index];
                            ui.small(format!(
                                "第 {} 段 · 指令 {}–{}　白點起針、橘點收針",
                                d.index + 1,
                                range.start + 1,
                                range.end
                            ));
                            sketch(ui, &l.points[range.clone()], 118.);
                            if range.len() > 20000 {
                                ui.small("長段預覽只畫前兩萬筆。");
                            }
                            if ui
                                .add_enabled_ui(hint.is_empty(), |ui| {
                                    primary(ui, "建立 .stitchfont 字庫")
                                })
                                .inner
                            {
                                match glyph::from_groups(l, &d.chars, &d.ranges) {
                                    Ok(data) => save = Some(data),
                                    Err(e) => d.msg = e.to_string(),
                                }
                            }
                        }
                        "包針分段重排" | "填繡分段重排" => {
                            use stitch_design::fabric::Rows;
                            let fill = d.mode == "填繡分段重排";
                            if d.ranges.is_empty() {
                                ui.label("未找到符合的規則針段，請回到原段編輯。");
                                return;
                            }
                            d.select(ui);
                            ui.small(
                                "勾選要重排的段落，點選範圍可比較針路。兩端固定，移框與換色保留。",
                            );
                            ScrollArea::vertical()
                                .id_salt("columns")
                                .max_height(142.)
                                .show_rows(ui, 32., d.ranges.len(), |ui, rows| {
                                    for i in rows {
                                        let r = &d.ranges[i];
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(
                                                    &mut d.selected[i],
                                                    format!("{:02}", i + 1),
                                                )
                                                .changed()
                                            {
                                                d.prepared = None;
                                                d.msg.clear();
                                            }
                                            ui.selectable_value(
                                                &mut d.index,
                                                i,
                                                format!(
                                                    "指令 {}–{}　{} 針",
                                                    r.start + 1,
                                                    r.end,
                                                    r.len()
                                                ),
                                            );
                                            if fill {
                                                if let Ok(rows) = Rows::detect(&l.points[r.clone()])
                                                {
                                                    ui.label(format!(
                                                        "{} 列 · {:.2} mm",
                                                        rows.count(),
                                                        rows.pitch
                                                    ));
                                                }
                                            } else if let Ok(mm) =
                                                repair::rails(&l.points[r.clone()])
                                            {
                                                ui.label(format!("同側 {mm:.2} mm"));
                                            }
                                        });
                                    }
                                });
                            ui.horizontal(|ui| {
                                ui.label(if fill { "列距" } else { "同側目標" });
                                if val(
                                    ui,
                                    &mut d.pitch,
                                    0.2,
                                    if fill { 2. } else { 5. },
                                    0.05,
                                    " mm",
                                ) {
                                    d.prepared = None;
                                    d.msg.clear();
                                }
                                if fill {
                                    ui.label("針長上限");
                                    if val(ui, &mut d.step, 0.6, 10., 0.1, " mm") {
                                        d.prepared = None;
                                        d.msg.clear();
                                    }
                                }
                                if fill && ui.checkbox(&mut d.stagger, "隔列錯開半針").changed()
                                {
                                    d.prepared = None;
                                    d.msg.clear();
                                }
                            });
                            if !fill {
                                ui.horizontal_wrapped(|ui|{
                                    let mut changed=ui.checkbox(&mut d.ramp,"漸變密度").on_hover_text("沿車縫方向由同側目標漸變至末端，保留起訖。").changed();
                                    if d.ramp{
                                        ui.label("末端");
                                        changed|=val(ui,&mut d.last_pitch,0.2,5.,0.05," mm");
                                        if ui.button("交換疏密").clicked(){
                                            std::mem::swap(&mut d.pitch,&mut d.last_pitch);
                                            changed=true;
                                        }
                                    }
                                    if changed{d.prepared=None;d.msg.clear();}
                                });
                            }
                            let end_pitch=if d.ramp{d.last_pitch}else{d.pitch};
                            let pts = &l.points[d.ranges[d.index].clone()];
                            ui.columns(2, |c| {
                                c[0].label(format!("原段 · {} 針", pts.len()));
                                sketch(&mut c[0], pts, 98.);
                                let preview = if fill {
                                    Rows::detect(pts)
                                        .and_then(|r| r.rebuild(d.pitch, d.step, d.stagger))
                                } else {
                                    repair::graduated(pts, d.pitch,end_pitch)
                                };
                                match preview {
                                    Ok(next) => {
                                        c[1].label(format!(
                                            "試算 · {} 針　平均 {:.2} mm",
                                            next.len(),
                                            if fill {
                                                Rows::detect(&next)
                                                    .map(|r| r.pitch as f64)
                                                    .unwrap_or_default()
                                            } else {
                                                repair::rails(&next).unwrap_or_default()
                                            }
                                        ));
                                        sketch(&mut c[1], &next, 98.);
                                    }
                                    Err(e) => {
                                        c[1].colored_label(warn(&c[1]), e.to_string());
                                    }
                                }
                            });
                            let trial = ui.horizontal_wrapped(|ui| {
                            if !fill && ui.button("只勾選可重排段").on_hover_text("逐段檢查幾何條件，保留無法重排的原針路。整件仍需通過試算。").clicked(){
                                d.selected=d.ranges.iter().map(|r|repair::graduated(&l.points[r.clone()],d.pitch,end_pitch).is_ok()).collect();
                                d.prepared=None;
                                d.msg=format!("保留 {} 段原針路。請核對勾選項目。",d.selected.iter().filter(|v|!**v).count());
                            }
                            ui.button("試算勾選段落").clicked()
                            }).inner;
                            if trial {
                                let selected: Vec<_> = d
                                    .ranges
                                    .iter()
                                    .zip(&d.selected)
                                    .filter(|(_, v)| **v)
                                    .map(|(r, _)| r.clone())
                                    .collect();
                                let layer = if fill {
                                    l.refit_fills(&selected, d.pitch, d.step, d.stagger)
                                } else {
                                    l.refit_gradient(&selected, d.pitch,end_pitch)
                                };
                                match layer.and_then(|layer| self.p.checked_patch(id, layer)) {
                                    Ok(p) => {
                                        d.prepared = Some(p);
                                        d.msg.clear();
                                    }
                                    Err(e) => {
                                        d.prepared = None;
                                        d.msg = format!("{e:#}");
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    if let Some(next) = &d.prepared {
                        let count = |p: &Project| {
                            p.layers
                                .iter()
                                .map(|l| stats(&l.points).stitches)
                                .sum::<usize>()
                        };
                        ui.strong(format!("作品落針　{} → {} 針", count(&self.p), count(next)));
                        if !d.info.is_empty() {
                            ui.label(&d.info);
                        }
                        if d.cut.is_some() {
                            let ids=self.selected();
                            let n=ids.len();
                            if n==0||next.layers.len()!=self.p.layers.len()+2*n || ids[0]+3*n>next.layers.len(){
                                ui.label("選取範圍已改變，請重新預覽。");return;
                            }
                            let holes=next.layers[ids[0]..ids[0]+n].iter().filter(|v|v.name.contains(" · 孔 ")).count();
                            ui.label(format!("裁片 {} 件 · 內孔 {holes} 件 · 共 {} 個可編輯物件",n-holes,3*n));
                            if n-holes>1{ui.small("內片需獨立裁切與定位，請依定位線逐片放置。");}
                            ui.columns(3, |c| {
                                for (i,col) in c.iter_mut().enumerate(){
                                    let start=ids[0]+i*n;
                                    let stage=&next.layers[start..start+n];
                                    let pts:Vec<_>=stage.iter().flat_map(|l|l.points.iter().copied()).collect();
                                    col.label(format!("{}  {}針",stage[0].name,stats(&pts).stitches));
                                    sketch(col,&pts,100.);
                                }
                            });
                            ui.small(
                                "分別預覽各段。裁片以原尺寸輸出，列印選 100%。貼布三檔限單組作品。",
                            );
                            template = ui.button("另存裁片 SVG").clicked();
                        } else if !matches!(d.mode, "包針分段重排" | "填繡分段重排") {
                            if let Ok([x, y, u, v]) = next.sewn_box(&self.selected()) {
                                ui.label(format!(
                                    "選取範圍　{:.1} × {:.1} mm",
                                    (u - x) as f32 / 10.,
                                    (v - y) as f32 / 10.
                                ));
                            }
                            let a = &next.layers[id];
                            if matches!(d.mode,"尺寸與針數試算"|"放入指定範圍"){
                                let ids=self.selected();
                                let preview=|p:&Project|{
                                    let mut pts=vec![];
                                    for &i in &ids{
                                        let layer=&p.layers[i];
                                        if let Some(first)=layer.points.first(){pts.push(Point::new(first.x+layer.x,first.y+layer.y,Kind::Jump));}
                                        pts.extend(layer.points.iter().map(|v|Point::new(v.x+layer.x,v.y+layer.y,v.op)));
                                    }
                                    pts
                                };
                                ui.columns(2,|col|{
                                    col[0].label("原選取範圍");
                                    sketch(&mut col[0],&preview(&self.p),146.);
                                    col[1].label("調整後");
                                    sketch(&mut col[1],&preview(next),146.);
                                });
                                if !a.note.is_empty(){ui.small(&a.note);}
                            }else if d.mode == "填繡列重排" {
                                ui.columns(2, |c| {
                                    c[0].label("原針路");
                                    sketch(&mut c[0], &l.points, 146.);
                                    c[1].label("重排後");
                                    sketch(&mut c[1], &a.points, 146.);
                                });
                            } else {
                                sketch(ui, &a.points, 146.);
                            }
                            ui.small("預覽依各圖縮放，白點起針、橘點收針。長段只畫前兩萬筆。");
                            if let Err(e) = next
                                .planned(&next.layers)
                                .and_then(|v| expand(&v, next.trim))
                                .and_then(|v| next.profile.check_path(&v, next.hoop))
                            {
                                ui.colored_label(warn(ui), format!("請調整位置後再輸出 · {e}"));
                            }
                        }
                        if primary(ui, "確認套用，可復原") {
                            apply = d.prepared.take();
                        }
                    }
                    if !d.msg.is_empty() {
                        ui.colored_label(warn(ui), &d.msg);
                    }
                });
        });
        if let Some(p) = apply {
            self.checkpoint();
            if d.cut.is_some() {
                let ids = self.selected();
                self.chosen = ids[0];
                self.desk.multi = (ids[0]..ids[0] + ids.len() * 3).collect();
                self.bench.nodes = false;
            }
            self.p = p;
            self.clear_cursor();
            self.ctl.overwrite = false;
            self.bench.range_key = None;
            self.nav.sizing = Default::default();
            self.play = false;
            self.progress = 1.;
            self.status = Status::done(format!("已套用{} · 請核對針距、配線及繡框", d.mode));
        } else if template {
            self.local_file("Cut.svg", Ok(d.cut.clone().unwrap()));
            self.bench.review = Some(d);
        } else if let Some(bytes) = save {
            self.local_file("Sampler.stitchfont", Ok(bytes));
        } else if !close && !result.should_close() {
            self.bench.review = Some(d);
        }
    }
}

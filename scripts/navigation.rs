#[cfg(test)]
mod ui_smoke {
    use super::*;
    pub(super) struct Run {
        pub ctx: eg::Context,
        pub a: Studio,
        pub dims: Vec2,
        pub clipped: Vec<bool>,
        /// Runs the whole program frame instead of the main screens only.
        pub full: bool,
        pub time: Option<f64>,
        pub closing: bool,
        pub sent: Vec<ViewportCommand>,
        pub modifiers: Modifiers,
        pub rings: Vec<(Pos2, f32)>,
    }
    impl Run {
        pub fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Pos2)> {
            let a = &mut self.a;
            let full = self.full;
            let mut viewports = ViewportIdMap::default();
            viewports.insert(
                ViewportId::ROOT,
                ViewportInfo {
                    events: self
                        .closing
                        .then_some(ViewportEvent::Close)
                        .into_iter()
                        .collect(),
                    ..Default::default()
                },
            );
            self.closing = false;
            let raw = RawInput {
                time: self.time,
                viewports,
                modifiers: self.modifiers,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.dims)),
                events,
                ..Default::default()
            };
            let o = self.ctx.run(raw, |ctx| {
                if full {
                    a.frame(ctx);
                    return;
                }
                a.p.sync_colors();
                a.theme(ctx);
                a.top(ctx);
                a.theme(ctx);
                a.status_bar(ctx);
                a.workspace(ctx);
                a.draft_dialog(ctx);
                a.finder(ctx);
                a.review_edits(ctx);
                a.compare_ui(ctx);
            });
            if let Some(v) = o.viewport_output.get(&ViewportId::ROOT) {
                self.sent.extend(v.commands.iter().cloned());
            }
            self.rings.clear();
            for s in &o.shapes {
                if let eg::Shape::Circle(c) = &s.shape
                    && c.radius <= 9.
                    && s.clip_rect.contains(c.center)
                {
                    self.rings.push((c.center, c.radius));
                }
            }
            self.clipped.clear();
            o.shapes
                .iter()
                .filter_map(|s| {
                    if let eg::Shape::Text(t) = &s.shape {
                        let at = t.visual_bounding_rect().center();
                        self.clipped.push(!s.clip_rect.contains(at));
                        Some((t.galley.job.text.clone(), at))
                    } else {
                        None
                    }
                })
                .collect()
        }
        /// Where a label can be clicked now, ignoring text that is scrolled away.
        pub fn visible(&mut self, label: &str, partial: bool) -> Option<Pos2> {
            let found = self.frame(vec![]);
            found
                .into_iter()
                .zip(&self.clipped)
                .find(|((s, _), hidden)| {
                    !**hidden
                        && if partial {
                            s.starts_with(label)
                        } else {
                            s == label
                        }
                })
                .map(|((_, at), _)| at)
        }
        /// Scrolls the panels and dialogs until the label comes into view.
        pub fn reveal(&mut self, label: &str, partial: bool) -> Option<Pos2> {
            for x in [0.5, 0.88, 0.18, 0.73].map(|k| self.dims.x * k) {
                let over = pos2(x, self.dims.y * 0.55);
                for step in 0..40 {
                    let wheel = Event::MouseWheel {
                        unit: MouseWheelUnit::Point,
                        delta: vec2(0., if step == 0 { 9000. } else { -140. }),
                        modifiers: Default::default(),
                    };
                    self.frame(vec![Event::PointerMoved(over), wheel]);
                    for _ in 0..12 {
                        self.frame(vec![]);
                    }
                    if let Some(at) = self.visible(label, partial) {
                        return Some(at);
                    }
                }
            }
            None
        }
        pub fn new(dims: Vec2) -> Self {
            let ctx = eg::Context::default();
            setup(&ctx);
            let mut a = Studio::new();
            a.p.layers
                .push(lettering("山海工坊", &a.p.style, FONT).unwrap());
            a.desk.speed = 120;
            Self {
                ctx,
                a,
                dims,
                clipped: vec![],
                full: false,
                time: None,
                closing: false,
                sent: vec![],
                modifiers: Modifiers::default(),
                rings: vec![],
            }
        }
        /// Nodes on the canvas that are not chosen.
        pub fn nodes(&mut self) -> Vec<Pos2> {
            self.frame(vec![]);
            self.rings
                .iter()
                .filter(|r| r.1 == 3.)
                .map(|r| r.0)
                .collect()
        }
        /// The ring around the chosen needle point.
        pub fn circle(&mut self) -> Option<Pos2> {
            self.frame(vec![]);
            self.rings.iter().find(|r| r.1 == 6.).map(|r| r.0)
        }
        pub fn click(&mut self, label: &str, partial: bool) {
            for _ in 0..3 {
                self.frame(vec![]);
            }
            let mut target = self
                .visible(label, partial)
                .or_else(|| self.reveal(label, partial))
                .unwrap_or_else(|| panic!("no {label}, got {:?}", self.frame(vec![])));
            // A panel may still be scrolling after the last step. Press once it stands still.
            for _ in 0..60 {
                let now = self
                    .visible(label, partial)
                    .or_else(|| self.reveal(label, partial));
                match now {
                    Some(at) if at != target => target = at,
                    _ => break,
                }
            }
            assert!(
                Rect::from_min_size(Pos2::ZERO, self.dims).contains(target),
                "{label} hidden at {target:?}"
            );
            self.press(target);
        }
        pub fn press(&mut self, target: Pos2) {
            let event = |pressed| Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            self.frame(vec![Event::PointerMoved(target)]);
            self.frame(vec![event(true)]);
            self.frame(vec![event(false)]);
            self.frame(vec![]);
        }
    }
    #[test]
    fn full_menu_navigation_fourteen_angle_refinement() {
        use stitch_design::production::Line;
        let mut r = Run::new(vec2(1240., 800.));
        r.a.p.layers = vec![
            Line {
                closed: true,
                knots: vec![[-310, -40], [310, -40], [310, 40], [-310, 40]],
                ..Default::default()
            }
            .build()
            .unwrap(),
        ];
        r.a.p.sync_colors();
        let original = r.a.p.layers[0].points.clone();
        let options =
            r.a.p
                .search_angles(&[0], [80., 60.], 0., 4, true, false, false, None)
                .unwrap();
        let angle = options[1].angle;
        let label = format!("{angle:.1}°　等比 {:.1}%", options[1].zoom * 100.);
        r.a.bench.review = Some(assist::Review::angles(Ok(options)));
        r.click(&label, false);
        let center = format!("以 {angle:.1}° 為中心");
        assert!(r.visible(&center, true).is_some());
        r.click("以選取角度逐度細找", false);
        for _ in 0..500 {
            if r.visible("15 個角度可用", true).is_some() {
                assert_eq!(r.a.p.layers[0].points, original);
                r.click("細找 ±1° · 每 0.1°", false);
                for _ in 0..500 {
                    if r.visible("21 個角度可用", true).is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                assert!(r.visible("21 個角度可用", true).is_some());
                r.click("返回上次角度清單", false);
                assert!(r.visible("15 個角度可用", true).is_some());
                r.click("返回上次角度清單", false);
                assert!(r.visible(&center, true).is_some());
                r.frame(vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }]);
                assert!(r.a.bench.review.is_none());
                assert_eq!(r.a.p.layers[0].points, original);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("refined results did not appear");
    }
    #[test]
    fn full_menu_navigation_fourteen_work_orders() {
        use stitch_design::{matching::*, model::Row, production::Spool};
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            r.a.p.sync_colors();
            r.a.p.profile.batch_change = true;
            r.a.p.print_id = false;
            r.a.p.batch_spool = Some(Spool {
                needle: 4,
                ..Spool::new(1)
            });
            r.a.p.rows = ["#0000FF", "#FF0000", "#0000FF"]
                .into_iter()
                .enumerate()
                .map(|(i, c)| Row {
                    code: format!("JOB{i}"),
                    name: "山".into(),
                    selected: true,
                    name_rgb: c.into(),
                    ..Default::default()
                })
                .collect();
            let mut dialog = studio::OrderDialog::new(&r.a.bench);
            dialog.opts.stock = Some(rack(THREAD_SAMPLE.as_bytes()).unwrap());
            r.a.bench.order = Some(dialog);
            r.click("針位不足或衝突時自動分批", false);
            r.click("固定原針位", false);
            r.click("第 1 色段後", false);
            r.click("試算整批工單", false);
            for _ in 0..300 {
                if r.visible("另存工單 ZIP", false).is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            r.click("JOB1　名單", true);
            assert!(r.reveal("JOB1 · 面板停機 1 次", true).is_some());
            r.click("JOB1 已核對", true);
            r.click("下一件未核對", false);
            assert!(r.visible("已核對 1 / 3", true).is_some());
            assert!(r.visible("JOB0 已核對", true).is_some());
            r.click("返回調整配線與步驟", false);
            r.click("維持名單順序", false);
            assert!(r.a.bench.order.as_ref().unwrap().opts.keep_order);
            r.click("清空步驟", false);
            assert!(r.visible("另存工單 ZIP", false).is_none());
            r.click("試算整批工單", false);
            for _ in 0..300 {
                if r.visible("另存工單 ZIP", false).is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            assert!(r.visible("已核對 0 / 3", true).is_some());
            assert!(r.visible("名單順序 · 3 批", true).is_some());
            for n in 0..3 {
                r.click(&format!("JOB{n} 已核對"), true);
                r.click("下一件未核對", false);
            }
            assert!(r.visible("已核對 3 / 3", true).is_some());
            assert!(r.visible("JOB2 已核對", true).is_some());
            assert!(r.a.p.rows.iter().all(|row| !row.done));
        }
    }
    #[test]
    fn full_menu_navigation_fourteen_photo() {
        use stitch_design::matching::*;
        let tmp = tempfile::tempdir().unwrap();
        let path = |name: &str| tmp.path().join(name);
        let mut r = Run::new(vec2(1000., 650.));
        std::fs::write(path("demo.pxp"), b"000020 AutoStitch PXP").unwrap();
        std::fs::write(path("demo.dst"), r.a.p.output("DEMO").unwrap()).unwrap();
        image::GrayImage::from_fn(128, 128, |x, y| {
            image::Luma([if (30..98).contains(&x) && (20..55).contains(&y) {
                0
            } else {
                255
            }])
        })
        .save(path("ref.png"))
        .unwrap();
        let cmp = Comparison::scan(path("demo.pxp"), vec![path("demo.dst")]).unwrap();
        let opts = PhotoOptions {
            quad: Some([[0., 0.], [1., 0.], [1., 1.], [0., 1.]]),
            ..Default::default()
        };
        r.a.bench.comparison = Some(picker::Picker::with_photo(
            cmp,
            Photo::open(path("ref.png")).unwrap(),
            opts,
        ));
        r.click("2 右上", false);
        r.click("左移", false);
        assert!(r.visible("X 99.8%", true).is_some());
        assert!(r.visible("請展開外部參考圖", true).is_some());
        r.click("還原已核對設定", false);
        assert!(r.reveal("X 100.0%", true).is_some());
        r.click("左移", false);
        r.click("重算", false);
        assert!(r.visible("已核對此作品", true).is_some());
        r.click("切換上次設定", false);
        assert!(r.reveal("X 100.0%", true).is_some());
        r.click("切換上次設定", false);
        assert!(r.reveal("X 99.8%", true).is_some());
        r.click("X 99.8%", true);
        r.frame(vec![Event::Text("0".into())]);
        r.frame(vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        assert!(r.visible("X 0.0%", true).is_some());
        r.click("重算", false);
        assert!(r.visible("已核對此作品", true).is_none());
        r.click("還原已核對設定", false);
        assert!(r.reveal("X 99.8%", true).is_some());
        assert!(r.visible("已核對此作品", true).is_some());
        r.click("預覽拉正", false);
        r.click("調整四角", false);
    }
    #[test]
    fn full_menu_navigation_fourteen_clearance() {
        use stitch_design::{dst::*, model::*};
        let mut r = Run::new(vec2(1000., 650.));
        let mut pts = vec![Point::new(-100, 0, Kind::Jump)];
        pts.extend((0..51).map(|i| Point::new(-100 + i * 4, 12 * (i % 2), Kind::Sew)));
        let a = Layer::new("筆畫", pts);
        let mut b = a.clone();
        b.y = 16;
        b.locked = true;
        r.a.p.layers = vec![a, b];
        r.a.p.sync_colors();
        r.a.chosen = 0;
        let before = r.a.p.clone();
        r.a.bench.review = Some(assist::Review::clearance_demo(&r.a.p));
        r.click("試算勾選段落", false);
        r.click("原段 1 ↔ 物件 2", true);
        assert!(r.reveal("青色為加寬預覽", true).is_some());
        r.click("確認套用，可復原", false);
        assert_ne!(r.a.p.layers[0], before.layers[0]);
        assert_eq!(r.a.p.layers[1], before.layers[1]);
        assert!(r.a.history.pop().unwrap() == before);
    }
    #[test]
    fn full_menu_navigation_thirteen() {
        use stitch_design::{dst::*, model::*};
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            let mut v = vec![];
            for y in [0, 17] {
                v.push(Point::new(-100, y, Kind::Jump));
                v.extend((0..51).map(|i| Point::new(-100 + i * 4, y + 12 * (i % 2), Kind::Sew)));
            }
            r.a.p.layers = vec![Layer::new("間距", v.clone())];
            r.a.p.sync_colors();
            r.a.chosen = 0;
            r.a.bench.review = Some(assist::Review::clearance_demo(&r.a.p));
            r.click("0.5 mm", false);
            assert!(r.visible("確認套用，可復原", false).is_none());
            r.click("試算勾選段落", false);
            r.click("原段 1 ↔ 2", true);
            assert!(r.reveal("青色為原段 1", true).is_some());
            r.click("重排密度", false);
            assert!(r.visible("確認套用，可復原", false).is_none());
            r.click("拆開無法重排段", false);
            r.click("漸變密度", false);
            r.click("交換疏密", false);
            assert!(r.reveal("已開啟自動重拆", true).is_some());
            r.click("還原分段", false);
            assert_eq!(r.a.p.layers[0].points, v);
            r.a.bench.review = None;
            r.a.bench.order = Some(studio::OrderDialog::new(&r.a.bench));
            r.a.p.profile.batch_change = true;
            r.click("第 1 色段後", false);
            assert_eq!(r.a.bench.order.as_ref().unwrap().opts.stops, vec![(1, 0)]);
            r.click("清空步驟", false);
            assert!(r.a.bench.order.as_ref().unwrap().opts.stops.is_empty());
            println!("passed {size:?} · spacing, automatic split and batch stop controls");
        }
    }
    #[test]
    fn full_menu_navigation_twelve() {
        use stitch_design::{dst::*, matching::*, model::*, production::Spool};
        let frame = |x, y, a: i32, b: i32| {
            let mut l = Line {
                closed: true,
                knots: vec![[-a, -b], [a, -b], [a, b], [-a, b]],
                ..Default::default()
            }
            .build()
            .unwrap();
            (l.x, l.y) = (x, y);
            l
        };
        // A narrow stroke with a tight corner in the middle.
        let mut mid: Vec<([f64; 2], [f64; 2])> = (0..70)
            .map(|i| ([-150. + i as f64 * 1.9, 40.], [0., 1.]))
            .collect();
        for (n, turn) in [(15, true), (59, false)] {
            let ([x, y], _) = *mid.last().unwrap();
            for i in 1..=n {
                let (s, c) = (i as f64 * 6.).to_radians().sin_cos();
                mid.push(if turn {
                    ([x + 12. * s, y - 12. + 12. * c], [s, c])
                } else {
                    ([x, y - i as f64 * 1.9], [1., 0.])
                });
            }
        }
        let mut stroke: Vec<Point> = mid
            .iter()
            .enumerate()
            .map(|(i, (p, n))| {
                let at = |k: usize| (p[k] + n[k] * if i % 2 == 0 { -6. } else { 6. }).round();
                Point::new(at(0) as i32, at(1) as i32, Kind::Sew)
            })
            .collect();
        let first = stroke[0];
        stroke.insert(0, Point::new(first.x, first.y, Kind::Jump));
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            let count = |r: &Run| stats(&r.a.p.layers[0].points).stitches;
            r.a.p.layers = vec![Layer::new("筆畫", stroke.clone())];
            r.a.p.sync_colors();
            r.a.chosen = 0;
            // Split where the gradient fails, put it back, and apply it.
            r.a.bench.review = Some(assist::Review::gradient_demo(&r.a.p.layers[0]));
            assert!(r.visible("還原分段", false).is_none());
            r.click("拆開無法重排段", false);
            r.click("還原分段", false);
            assert!(r.visible("還原分段", false).is_none());
            r.click("拆開無法重排段", false);
            r.click("試算勾選段落", false);
            r.click("確認套用，可復原", false);
            assert!(r.a.bench.review.is_none() && count(&r) < 144);
            r.a.p = r.a.history.pop().unwrap();
            assert_eq!(r.a.p.layers[0].points, stroke);
            // A wider column keeps its stitches.
            r.a.bench.review = Some(assist::Review::columns(&r.a.p.layers[0]));
            r.click("調整針寬", false);
            r.click("試算勾選段落", false);
            r.click("確認套用，可復原", false);
            assert_eq!(count(&r), 144);
            assert_ne!(r.a.p.layers[0].points, stroke);

            // Pick another angle than the first one.
            r.a.p.layers = vec![frame(10, -150, 380, 40)];
            r.a.p.hoop = [80., 80.];
            r.a.p.sync_colors();
            let v = r.a.p.fit_angles(&[0], [80., 80.], 0., 4, true, true, true);
            let want = v.as_ref().unwrap().iter().find(|f| f.angle == 30.);
            let want = want.unwrap().project.layers.clone();
            r.a.bench.review = Some(assist::Review::angles(v));
            r.click("30.0°　等比", true);
            r.click("確認套用，可復原", false);
            assert_eq!(r.a.p.layers, want);

            // The rethreading plan can be dropped and asked for again.
            let spool = |needle, rgb| Spool {
                needle,
                brand: "範例".into(),
                code: format!("T{needle}"),
                name: String::new(),
                rgb,
                material: String::new(),
                weight: String::new(),
            };
            r.a.p.layers = vec![frame(-100, 0, 30, 30), frame(100, 0, 30, 30)];
            r.a.p.layers[1].color = true;
            for (l, rgb) in
                r.a.p
                    .layers
                    .iter_mut()
                    .zip([[250, 250, 250], [20, 90, 170]])
            {
                l.inks = vec![spool(0, rgb)];
            }
            r.a.p.sync_colors();
            let stock = vec![spool(1, [255, 255, 255]), spool(2, [200, 30, 30])];
            r.a.bench.review = Some(assist::Review::rack(
                rack_match(&r.a.p, &stock).unwrap(),
                stock,
            ));
            r.click("換線建議", false);
            r.click("還原原針位表", false);
            assert!(r.visible("還原原針位表", false).is_none());
            r.click("換線建議", false);
            assert!(r.visible("需要換線 1 支", false).is_some());
            r.click("套用勾選色段", false);
            let needles: Vec<_> =
                r.a.p
                    .schedule(&r.a.p.layers)
                    .iter()
                    .map(|s| s.needle)
                    .collect();
            assert_eq!(needles, [1, 3]);

            // Drag a frame on the reference picture.
            let dir = tempfile::tempdir().unwrap();
            let file = |s: &str| dir.path().join(s);
            std::fs::write(file("old.pxp"), b"000020 AutoStitch PXP").unwrap();
            std::fs::write(file("a.dst"), r.a.p.output("A").unwrap()).unwrap();
            image::GrayImage::from_fn(200, 200, |x, y| {
                image::Luma([if (40..160).contains(&x) && y % 20 < 8 {
                    20
                } else {
                    240
                }])
            })
            .save(file("a.png"))
            .unwrap();
            r.a.bench.comparison = Some(picker::Picker::with_photo(
                Comparison::scan(file("old.pxp"), vec![file("a.dst")]).unwrap(),
                Photo::open(file("a.png")).unwrap(),
                PhotoOptions::default(),
            ));
            for _ in 0..12 {
                r.frame(vec![]);
            }
            assert!(r.visible("用整張圖", false).is_none());
            let label = r.visible("四角拉正", false).unwrap();
            let from = pos2(size.x / 2. - 40., label.y + 60.);
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            r.frame(vec![Event::PointerMoved(from)]);
            r.frame(vec![button(from, true)]);
            for k in 1..=4 {
                r.frame(vec![Event::PointerMoved(from + vec2(18., 18.) * k as f32)]);
            }
            r.frame(vec![button(from + vec2(72., 72.), false)]);
            r.click("用整張圖", false);
            assert!(r.visible("用整張圖", false).is_none());
            r.click("四角拉正", false);
            r.click("預覽拉正", false);
            r.click("調整四角", false);
            r.click("重設四角", false);
            r.click("四角拉正", false);
            r.a.bench.comparison = None;

            // Stops come from the applique stages.
            r.a.p.layers = vec![frame(0, 0, 200, 120)];
            r.a.p.hoop = [100., 60.];
            r.a.p.sync_colors();
            r.a.p = r.a.bench.applique.make_set(&r.a.p, &[0]).unwrap().0;
            r.a.tab = 0;
            r.a.ctl.review = true;
            r.a.confirmed = true;
            r.click("更多格式", false);
            r.click("按換色分檔與停機步驟", false);
            r.click("依貼布段落帶入", false);
            assert_eq!(
                (&r.a.bench.stops[..], &r.a.bench.tasks[..]),
                (&[true; 2][..], &[1, 2][..])
            );
            assert!(r.a.stop_sheet(&[1, 2]).is_ok());
            // Three files for an applique. Three plain colours are not one.
            assert!(r.reveal("分段貼布 · 三檔", false).is_some());
            for l in &mut r.a.p.layers {
                l.name = "一般圖案".into();
            }
            assert!(r.reveal("按換色分檔與停機步驟", false).is_some());
            assert!(r.reveal("分段貼布 · 三檔", false).is_none());
        }
    }
    #[test]
    fn full_menu_navigation_previews() {
        use stitch_design::{dst::*, model::Layer};
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            let mut pts: Vec<_> = (0..=40)
                .map(|i| Point::new(4 * i, 30 * (i % 2), Kind::Sew))
                .collect();
            pts.push(Point::new(160, 0, Kind::Color));
            pts.push(Point::new(200, 0, Kind::Jump));
            pts.extend((0..=40).map(|i| Point::new(200 + 4 * i, 30 * (i % 2), Kind::Sew)));
            r.a.p.layers = vec![Layer::new("測試", pts.clone())];
            r.a.p.sync_colors();
            r.a.chosen = 0;
            r.a.confirmed = true;
            r.a.bench.review = Some(assist::Review::columns(&r.a.p.layers[0]));
            r.click("漸變密度", false);
            r.click("交換疏密", false);
            r.click("只勾選可重排段", false);
            r.click("試算勾選段落", false);
            assert!(r.frame(vec![]).iter().any(|(s, _)| s == "確認套用，可復原"));
            r.click("交換疏密", false);
            assert!(!r.frame(vec![]).iter().any(|(s, _)| s == "確認套用，可復原"));
            r.click("漸變密度", false);
            r.click("試算勾選段落", false);
            assert_eq!(r.a.p.layers[0].points, pts);
            r.click("清除", false);
            assert!(!r.frame(vec![]).iter().any(|(s, _)| s == "確認套用，可復原"));
            r.click("全選", false);
            r.click("試算勾選段落", false);
            r.click("確認套用，可復原", false);
            assert!(r.a.bench.review.is_none() && !r.a.confirmed);
            assert_eq!(stats(&r.a.p.layers[0].points).stitches, 110);
            assert_eq!(r.a.history.last().unwrap().layers[0].points, pts);
            let before = r.a.p.schedule(&r.a.p.layers);
            let matched = r.a.p.match_brand(0).unwrap();
            let first = matched.0[0].clone();
            r.a.bench.review = Some(assist::Review::color(matched));
            r.click("02", false);
            r.click("套用勾選色段", false);
            assert!(r.a.bench.review.is_none());
            assert_eq!(r.a.p.schedule(&r.a.p.layers), [first, before[1].clone()]);
            r.a.bench.review = Some(assist::Review::sampler(&r.a.p.layers[0]));
            r.click("換色與剪線", false);
            r.click("依換色", false);
            let shown = r.frame(vec![]);
            let button = shown
                .iter()
                .find(|(s, _)| s.contains("建立 .stitchfont"))
                .unwrap();
            assert!(button.1.y < size.y - 10.);
            r.frame(vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]);
            assert!(r.a.bench.review.is_none());
            let mut next = r.a.p.clone();
            next.reshape(&[0], [1.2, 1.2], 15., true, true).unwrap();
            let expected = next.layers[0].points.clone();
            r.a.bench.review = Some(assist::Review::change("尺寸與針數試算", Ok(next)));
            r.click("確認套用，可復原", false);
            assert_eq!(r.a.p.layers[0].points, expected);
            assert!(r.a.bench.review.is_none());
            println!("passed {size:?} · columns, selection reset, color, sampler, cancel and size");
        }
    }
    #[test]
    fn full_menu_navigation_ten() {
        use stitch_design::{fabric::Applique, matching::*, production::Line};
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            let rect = |k: i32| {
                Line {
                    knots: vec![[-k, -k], [k, -k], [k, k], [-k, k]],
                    closed: true,
                    ..Default::default()
                }
                .build()
                .unwrap()
            };
            r.a.p.layers = vec![rect(120), rect(45)];
            r.a.p.sync_colors();
            r.a.chosen = 1;
            r.a.desk.multi = (0..2).collect();
            r.a.bench.review = Some(assist::Review::applique(
                Applique::default().make_set(&r.a.p, &[0, 1]),
            ));
            r.click("確認套用，可復原", false);
            assert_eq!(r.a.selected().len(), 6);
            assert_eq!(r.a.chosen, 0);
            let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
            let mut colors = vec![stock[0].clone(), stock[0].clone(), stock[1].clone()];
            colors[1].rgb[1] += 1;
            for v in &mut colors {
                v.needle = 0;
            }
            r.a.p.put_schedule(&colors).unwrap();
            r.a.bench.review = Some(assist::Review::rack(
                rack_match(&r.a.p, &stock).unwrap(),
                stock,
            ));
            r.click("配線條件", false);
            r.click("固定原針位", false);
            r.click("同材質", false);
            r.click("同粗細", false);
            r.click("不同色分針", false);
            r.click("全選", false);
            r.click("套用勾選色段", false);
            let slots = r.a.p.schedule(&r.a.p.layers);
            assert_ne!(slots[0].needle, slots[1].needle);
            let pts: Vec<_> = (0..7)
                .flat_map(|y| {
                    (0..=6).map(move |x| {
                        Point::new((if y % 2 == 0 { x } else { 6 - x }) * 20, y * 5, Kind::Sew)
                    })
                })
                .collect();
            r.a.p.layers = vec![Layer::new("rows", pts)];
            r.a.desk.multi.clear();
            r.a.bench.review = Some(assist::Review::fills(&r.a.p.layers[0]));
            r.click("試算勾選段落", false);
            r.click("確認套用，可復原", false);
            assert!(r.a.p.layers[0].points.len() > 49);
            r.a.bench.review = Some(assist::Review::sampler(&r.a.p.layers[0]));
            r.click("手動分字", false);
            r.click("確認分成兩字", false);
            assert!(r.frame(vec![]).iter().any(|(s, _)| s.contains("／ 2 段")));
        }
    }
    #[test]
    fn full_menu_navigation_advanced() {
        use stitch_design::{fabric::Applique, matching::*, production::Line};
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            r.click("尺寸", false);
            // The nine dots carry no text. The first one sits right above the label.
            let label = r.reveal("固定點 · 中心", false).unwrap();
            r.press(label + vec2(137., -25.));
            assert_eq!(r.a.bench.pivot, 0);
            r.a.p.layers = vec![
                Line {
                    knots: vec![[-100, -60], [100, -60], [100, 60], [-100, 60]],
                    closed: true,
                    ..Default::default()
                }
                .build()
                .unwrap(),
            ];
            r.a.p.sync_colors();
            r.a.bench.review = Some(assist::Review::applique(
                Applique::default().make(&r.a.p, 0),
            ));
            r.click("確認套用，可復原", false);
            assert_eq!(r.a.p.layers.len(), 3);
            let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
            r.a.bench.review = Some(assist::Review::rack(
                rack_match(&r.a.p, &stock).unwrap(),
                stock,
            ));
            r.click("全選", false);
            r.click("套用勾選色段", false);
            assert!(r.a.p.schedule(&r.a.p.layers).iter().all(|s| s.needle != 0));
            println!("passed {size:?} · pivot, applique, needle assignment");
        }
    }
    #[test]
    fn full_menu_navigation_matching_and_letters() {
        use std::fs;
        use stitch_design::dst::{Kind, Point, encode};
        use stitch_design::matching::Comparison;
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("CARD.PXP");
        fs::write(&old, b"000020 AutoStitch PXP").unwrap();
        let a = temp.path().join("FIRST.DST");
        let b = temp.path().join("SECOND.DST");
        let mut pts = vec![Point::new(0, 0, Kind::Sew), Point::new(30, 30, Kind::Sew)];
        fs::write(&a, encode(&pts, "FIRST", 4).unwrap()).unwrap();
        pts.extend([
            Point::new(30, 30, Kind::Trim),
            Point::new(0, 40, Kind::Jump),
            Point::new(0, 40, Kind::Sew),
            Point::new(30, 5, Kind::Sew),
        ]);
        fs::write(&b, encode(&pts, "SECOND", 4).unwrap()).unwrap();
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            r.a.p.layers.clear();
            let c = Comparison::scan(old.clone(), vec![a.clone(), b.clone()]).unwrap();
            r.a.bench.comparison = Some(picker::Picker::fixture(c));
            r.click("加入目前作品", false);
            assert!(r.a.p.layers.is_empty());
            r.click("已核對此作品", true);
            r.click("SECOND.DST", false);
            r.click("加入目前作品", false);
            assert!(r.a.p.layers.is_empty());
            r.click("已核對此作品", true);
            r.click("加入目前作品", false);
            assert!(r.a.bench.comparison.is_none());
            assert_eq!(
                r.a.p.layers[0].original.as_deref(),
                Some(fs::read(&b).unwrap().as_slice())
            );
            r.a.bench.review = Some(assist::Review::sampler(&r.a.p.layers[0]));
            r.click("換色與剪線", false);
            assert!(r.frame(vec![]).iter().any(|(s, _)| s.contains("／ 2 段")));
            r.click("合併下一筆畫", false);
            assert!(r.frame(vec![]).iter().any(|(s, _)| s.contains("／ 1 段")));
            r.click("重設分段", false);
            assert!(r.frame(vec![]).iter().any(|(s, _)| s.contains("／ 2 段")));
            println!("passed {size:?} · choose, re-confirm, import and regroup");
        }
    }
    #[test]
    fn full_menu_navigation_seventeen_resizes_and_confirms() {
        let mut r = Run::new(vec2(1440., 800.));
        r.a.work.pinned = true;
        r.a.work.path = Some("長檔名測試.第一版.第二版.定稿.最終核對.stitch".into());
        r.frame(vec![]);
        assert!(r.visible("物件清單", false).is_some());
        r.dims = vec2(1000., 650.);
        r.frame(vec![]);
        assert!(r.visible("物件清單", false).is_none());
        r.click("輸出", false);
        assert!(r.visible("輸出 A0000001.DST", false).is_some());
        assert!(!r.a.confirmed);
        r.click("機台設定", false);
        assert!(r.a.work.machine);
        // The close icon uses a tooltip, not a rendered text label.
        r.frame(vec![]);
        assert!(r.visible("矩形框", false).is_some());
        r.frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
        assert!(!r.a.work.machine);
        r.click("我已核對原點與可繡範圍", false);
        assert!(r.a.confirmed);
        r.click("返回編輯", false);
        assert!(!r.a.confirmed);
        r.dims = vec2(1440., 800.);
        r.frame(vec![]);
        assert!(r.visible("物件清單", false).is_some());
    }

    /// The view moves and zooms, the design does not. One drag is one undo step.
    #[test]
    fn full_menu_navigation_nineteen_open_canvas() {
        for size in [vec2(1000., 650.), vec2(1440., 800.)] {
            let mut r = Run::new(size);
            r.click("物件", false);
            r.a.p.sync_colors();
            let saved = r.a.p.clone();
            let steps = r.a.history.len();
            let empty = pos2(150., r.dims.y * 0.72);
            let wheel = |unit, y| Event::MouseWheel {
                unit,
                delta: vec2(0., y),
                modifiers: Modifiers::default(),
            };
            // Two fingers move the surface, a mouse wheel zooms at the pointer.
            r.frame(vec![
                Event::PointerMoved(empty),
                wheel(MouseWheelUnit::Point, -30.),
            ]);
            for _ in 0..20 {
                r.frame(vec![]);
            }
            assert!(r.a.pan.y < -20. && r.a.zoom == 1., "{:?}", r.a.pan);
            r.frame(vec![wheel(MouseWheelUnit::Line, 2.)]);
            for _ in 0..20 {
                r.frame(vec![]);
            }
            assert!(r.a.zoom > 1.);
            r.frame(vec![Event::Zoom(0.3)]);
            assert!(r.a.zoom < 1.);
            // With the hand, a drag moves the surface, and without it while text is unfinished.
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            };
            for draft in [false, true] {
                r.a.work.draft = draft;
                r.a.board.hand = !draft;
                r.frame(vec![]);
                let old = r.a.pan;
                r.frame(vec![button(empty, true)]);
                for n in 1..=4 {
                    r.frame(vec![Event::PointerMoved(empty + vec2(12., -6.) * n as f32)]);
                }
                r.frame(vec![button(empty + vec2(48., -24.), false)]);
                assert!(!r.a.work.ask_draft, "moving the view needs no answer");
                assert!((r.a.pan - old).length() > 20., "draft {draft}");
            }
            r.a.work.draft = false;
            r.a.board.hand = false;
            assert!(r.a.p == saved && r.a.history.len() == steps);
            r.a.nav.fit = true;
            r.frame(vec![]);
            assert_eq!((r.a.pan, r.a.zoom), (Vec2::ZERO, 1.));
            // Objects beside the hoop are named and can be fetched.
            r.a.p.layers[0].x = 1500;
            r.a.nav.fit = true;
            r.frame(vec![]);
            assert!(r.a.zoom < 1.);
            assert!(r.visible("「山海工坊」超出繡框", false).is_some());
            r.click("移回繡框內", false);
            assert!(r.a.strays().is_empty() && r.visible("移回繡框內", false).is_none());
            // The button has room for its name on a wide canvas only.
            if r.visible("移除", false).is_some() {
                r.click("移除", false);
            } else {
                for pressed in [true, false] {
                    r.frame(vec![Event::Key {
                        key: Key::Delete,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Default::default(),
                    }]);
                }
            }
            assert!(r.a.p.layers.is_empty());
            r.a.text.clear();
            r.click("打字", false);
            assert!(r.a.tab == 0 && r.a.desk.design == 0);
        }
    }
    /// A short list fits on a small window, ten names at once.
    #[test]
    fn full_menu_navigation_nineteen_batch_lines() {
        let mut r = Run::new(vec2(1000., 650.));
        r.a.p.rows = (0..30)
            .map(|i| stitch_design::model::Row {
                code: format!("B{i:07}"),
                name: "山".into(),
                selected: true,
                ..Default::default()
            })
            .collect();
        r.click("批次", false);
        for i in 0..8 {
            assert!(r.visible(&format!("B{i:07}"), false).is_some(), "line {i}");
        }
        // The details of a name open beside the table.
        r.click("B0000003", false);
        assert!(r.visible("第 5 列", false).is_some());
        r.click("列", false);
        assert!(r.a.p.rows.iter().all(|r| !r.selected));
    }

    #[test]
    fn full_menu_navigation_seventeen_draft_and_keyboard() {
        let mut r = Run::new(vec2(1000., 650.));
        r.click("文字", false);
        r.a.text = "草稿".into();
        r.a.work.draft = true;
        r.click("配線", false);
        assert!(r.a.work.ask_draft);
        r.click("繼續編輯", false);
        assert!(r.a.work.draft && !r.a.work.ask_draft && r.a.tab == 0);
        assert_eq!(r.a.text, "草稿");
        r.click("配線", false);
        r.click("捨棄草稿", false);
        assert!(!r.a.work.draft);
        assert_eq!(r.a.text, "山海工坊");
        r.click("找功能", false);
        let key = |key, shift| {
            [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key,
                    pressed,
                    repeat: false,
                    physical_key: None,
                    modifiers: Modifiers {
                        shift,
                        ..Default::default()
                    },
                })
                .collect()
        };
        r.frame(vec![Event::Text("配線".into())]);
        r.frame(key(Key::Tab, false));
        r.frame(key(Key::Tab, true));
        assert!(r.a.nav.open);
        r.frame(key(Key::Escape, false));
        assert!(!r.a.nav.open);
        assert_eq!(r.a.tab, 0);
    }

    #[test]
    fn full_menu_navigation() {
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut r = Run::new(size);
            for (label, tab) in [
                ("物件", 0),
                ("尺寸", 0),
                ("針法", 0),
                ("配線", 3),
                ("走線", 4),
                ("逐針", 2),
                ("批次", 1),
                ("文字", 0),
            ] {
                r.click(label, false);
                assert_eq!(r.a.tab, tab, "{label}");
                match label {
                    "物件" => assert!(r.a.nav.files),
                    "尺寸" => assert_eq!(r.a.desk.design, 1),
                    "針法" => assert_eq!(r.a.desk.design, 2),
                    "文字" => assert_eq!(r.a.desk.design, 0),
                    _ => (),
                }
            }
            r.click("說明", false);
            r.click("新手引導", false);
            assert!(r.a.nav.guide);
            r.click("尺寸", false);
            assert!(r.a.nav.guide);
            for tab in [3, 4, 2, 2] {
                r.click("下一步", false);
                assert_eq!(r.a.tab, tab);
            }
            assert!(r.a.ctl.review);
            r.click("上一步", false);
            assert!(!r.a.ctl.review);
            r.click("說明", false);
            r.click("結束引導", false);
            assert!(!r.a.nav.guide);
            for id in 1..=128 {
                r.click("找功能", false);
                assert!(r.a.nav.open);
                r.frame(vec![Event::Text(format!("{id:03}"))]);
                r.click(&format!("{id:03}   "), true);
                assert!(!r.a.nav.open, "id {id}");
                assert!(r.a.status.contains(" · "), "missing action or status {id}");
                match id {
                    9 | 67..=76 => assert_eq!(r.a.tab, 2),
                    39..=50 | 110 => assert_eq!(r.a.tab, 3),
                    51..=66 => assert_eq!(r.a.tab, 4),
                    77..=90 | 115 | 118 => assert_eq!(r.a.tab, 1),
                    91..=107 => assert!(r.a.ctl.review),
                    108 | 116 => {
                        assert!(
                            r.a.status
                                .contains(if id == 108 { "待驗" } else { "未提供" })
                        )
                    }
                    10..=14 | 27 | 32..=33 | 38 | 109 | 114 | 120 => {
                        assert!(r.a.tab == 0 && r.a.nav.files)
                    }
                    15..=18 | 34..=36 | 111 | 113 => {
                        assert!(r.a.tab == 0 && !r.a.nav.files && r.a.desk.design == 1)
                    }
                    112 => assert!(r.a.tab == 0 && r.a.desk.design == 2),
                    _ if id != 128 => assert_eq!(r.a.tab, 0, "id {id}"),
                    _ => (),
                }
                // Each new window opens from the finder, and only that window.
                let a = &mut r.a;
                let shown = [
                    (117, a.library.open),
                    (118, a.work.proof.gallery),
                    (119, a.work.fonts.open),
                    (125, a.quote.open),
                    (126, a.nest.open),
                    (127, a.library.about),
                ];
                for (own, open) in shown {
                    assert_eq!(open, own == id, "id {id}, window {own}");
                }
                assert_eq!(a.work.render.open, (121..=124).contains(&id), "id {id}");
                if a.work.render.open {
                    assert_eq!(a.work.render.mode, [1, 2, 3, 2][id - 121]);
                }
                a.library.open = false;
                a.library.about = false;
                a.quote.open = false;
                a.nest.open = false;
                a.work.proof.gallery = false;
                a.work.fonts.open = false;
                a.work.render.open = false;
            }
            r.click("找功能", false);
            r.frame(vec![Event::Text("校稿  批次".into())]);
            assert!(r.visible("118   ", true).is_some(), "several keywords");
            r.frame(vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]);
            assert!(!r.a.nav.open);
            println!("passed {size:?}: 8 tools, 5 guide stages, 128 search results");
        }
    }
}

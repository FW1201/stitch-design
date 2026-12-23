#[cfg(test)]
mod ui_smoke {
    use super::*;
    struct Run {
        ctx: eg::Context,
        a: Studio,
        dims: Vec2,
        clipped: Vec<bool>,
    }
    impl Run {
        fn frame(&mut self, events: Vec<Event>) -> Vec<(String, Pos2)> {
            let a = &mut self.a;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.dims)),
                events,
                ..Default::default()
            };
            let o = self.ctx.run(raw, |ctx| {
                a.p.sync_colors();
                a.theme(ctx);
                a.top(ctx);
                a.theme(ctx);
                a.status_bar(ctx);
                a.workspace(ctx);
                a.finder(ctx);
                a.review_edits(ctx);
                a.compare_ui(ctx);
            });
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
        fn visible(&mut self, label: &str, partial: bool) -> Option<Pos2> {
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
        fn reveal(&mut self, label: &str, partial: bool) -> Option<Pos2> {
            for x in [self.dims.x * 0.5, self.dims.x - 150., 220.] {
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
        fn new(dims: Vec2) -> Self {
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
            }
        }
        fn click(&mut self, label: &str, partial: bool) {
            for _ in 0..3 {
                self.frame(vec![]);
            }
            let target = self
                .visible(label, partial)
                .or_else(|| self.reveal(label, partial))
                .unwrap_or_else(|| panic!("no {label}, got {:?}", self.frame(vec![])));
            assert!(
                Rect::from_min_size(Pos2::ZERO, self.dims).contains(target),
                "{label} hidden at {target:?}"
            );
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
            r.click("固定位置 · 中心", true);
            r.click("左上", false);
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
            r.click("結束引導", false);
            assert!(!r.a.nav.guide);
            for id in 1..=116 {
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
                    77..=90 | 115 => assert_eq!(r.a.tab, 1),
                    91..=107 => assert!(r.a.ctl.review),
                    108 | 116 => {
                        assert!(
                            r.a.status
                                .contains(if id == 108 { "待驗" } else { "未提供" })
                        )
                    }
                    10..=14 | 27 | 32..=33 | 38 | 109 | 114 => {
                        assert!(r.a.tab == 0 && r.a.nav.files)
                    }
                    15..=18 | 34..=36 | 111 | 113 => {
                        assert!(r.a.tab == 0 && !r.a.nav.files && r.a.desk.design == 1)
                    }
                    112 => assert!(r.a.tab == 0 && r.a.desk.design == 2),
                    _ => assert_eq!(r.a.tab, 0, "id {id}"),
                }
            }
            println!("passed {size:?}: 8 tools, 5 guide stages, 116 search results");
        }
    }
}

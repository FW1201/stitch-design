#[cfg(test)]
mod ui_smoke {
    use super::*;
    struct Run {
        ctx: eg::Context,
        a: Studio,
        dims: Vec2,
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
                TopBottomPanel::bottom("status").show(ctx, |ui| {
                    ui.label(&a.status);
                });
                a.workspace(ctx);
                a.finder(ctx);
                a.review_edits(ctx);
            });
            o.shapes
                .iter()
                .filter_map(|s| {
                    if let eg::Shape::Text(t) = &s.shape {
                        Some((t.galley.job.text.clone(), t.visual_bounding_rect().center()))
                    } else {
                        None
                    }
                })
                .collect()
        }
        fn new(dims: Vec2) -> Self {
            let ctx = eg::Context::default();
            let mut f = FontDefinitions::default();
            f.font_data
                .insert("TC".into(), FontData::from_static(FONT).into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                f.families.get_mut(&family).unwrap().push("TC".into())
            }
            ctx.set_fonts(f);
            ctx.set_theme(eg::ThemePreference::Light);
            ctx.style_mut(|s| {
                s.text_styles
                    .insert(TextStyle::Small, FontId::proportional(13.));
                s.spacing.item_spacing = vec2(8., 8.);
                s.spacing.button_padding = vec2(10., 6.);
                s.spacing.interact_size.y = 30.;
                for key in [TextStyle::Body, TextStyle::Button] {
                    s.text_styles.insert(key, FontId::proportional(15.));
                }
            });

            let mut a = Studio::new();
            a.p.layers
                .push(lettering("山海工坊", &a.p.style, FONT).unwrap());
            a.desk.speed = 120;
            Self { ctx, a, dims }
        }
        fn click(&mut self, label: &str, partial: bool) {
            for _ in 0..3 {
                self.frame(vec![]);
            }
            let found = self.frame(vec![]);
            let target = found
                .iter()
                .find(|(s, _)| {
                    if partial {
                        s.starts_with(label)
                    } else {
                        s == label
                    }
                })
                .unwrap_or_else(|| panic!("no {label}, got {found:?}"))
                .1;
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

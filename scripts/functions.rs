/// Works through the program as a person would: every step is a click on a label, and
/// every file dialog reads or writes a real file. Each test names the features it covers,
/// numbered as in docs/功能清單.md.
#[cfg(test)]
mod full_menu_navigation_functions {
    use super::ui_smoke::Run;
    use super::*;
    use picked::{answer, left};
    use std::{fs, path::Path};

    struct Desk {
        r: Run,
        dir: tempfile::TempDir,
    }
    impl std::ops::Deref for Desk {
        type Target = Run;
        fn deref(&self) -> &Run {
            &self.r
        }
    }
    impl std::ops::DerefMut for Desk {
        fn deref_mut(&mut self) -> &mut Run {
            &mut self.r
        }
    }
    impl Desk {
        fn new() -> Self {
            Self::sized(vec2(1240., 800.))
        }
        fn sized(size: Vec2) -> Self {
            let mut r = Run::new(size);
            r.full = true;
            r.a.frames = 1;
            r.a.p.sync_colors();
            let mut d = Self {
                r,
                dir: tempfile::tempdir().unwrap(),
            };
            d.idle(3);
            d
        }
        fn idle(&mut self, n: usize) {
            for _ in 0..n {
                self.frame(vec![]);
            }
        }
        fn file(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }
        fn go(&mut self, label: &str) {
            self.click(label, false);
        }
        fn starts(&mut self, label: &str) {
            self.click(label, true);
        }
        fn menu(&mut self, menu: &str, entry: &str) {
            self.go(menu);
            self.go(entry);
            self.idle(2);
        }
        /// Clicks a label that opens file dialogs, with their answers.
        fn with(&mut self, label: &str, files: &[PathBuf]) {
            for f in files {
                answer(std::slice::from_ref(f));
            }
            self.go(label);
            self.idle(2);
            assert_eq!(
                left(),
                0,
                "{label} did not ask for a file · {}",
                self.status()
            );
        }
        /// Saves into the test folder under the suggested name and returns the content.
        fn save(&mut self, label: &str, name: &str) -> Vec<u8> {
            let _ = fs::remove_file(self.file(name));
            let dir = self.dir.path().to_path_buf();
            self.with(label, &[dir]);
            fs::read(self.file(name))
                .unwrap_or_else(|e| panic!("{label} {name} {e} · {}", self.status()))
        }
        /// An empty design, without the question about the old one.
        fn fresh(&mut self) {
            self.a.saved = self.a.p.clone();
            self.command(Key::N);
            assert!(self.a.p.layers.is_empty(), "{}", self.status());
        }
        fn status(&self) -> String {
            self.r.a.status.text.clone()
        }
        fn ok(&self) {
            assert!(self.r.a.status.tone != Tone::Fail, "{}", self.status());
        }
        fn key(&mut self, key: Key, modifiers: Modifiers) {
            self.r.modifiers = modifiers;
            for pressed in [true, false] {
                self.frame(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }]);
            }
            self.r.modifiers = Modifiers::default();
            self.idle(2);
        }
        fn command(&mut self, k: Key) {
            self.key(k, Modifiers::COMMAND);
        }
        fn type_in(&mut self, text: &str) {
            self.command(Key::A);
            self.frame(vec![Event::Text(text.into())]);
            self.idle(1);
        }
        /// Types a number into the field to the right of a label.
        fn set(&mut self, label: &str, value: &str) {
            // A fold that was just opened or closed is still moving.
            self.idle(12);
            let at = self
                .visible(label, true)
                .or_else(|| self.reveal(label, true))
                .or_else(|| self.reveal(label, false))
                .unwrap_or_else(|| panic!("no {label}, got {:?}", self.frame(vec![])));
            let shown = self.frame(vec![]);
            let field = shown
                .iter()
                .cloned()
                .filter(|(s, p)| {
                    (p.y - at.y).abs() < 7.
                        && p.x > at.x
                        && s.contains(|c: char| c.is_ascii_digit())
                })
                .min_by(|a, b| a.1.x.total_cmp(&b.1.x))
                .unwrap_or_else(|| panic!("no field beside {label} at {at:?} in {shown:?}"))
                .1;
            self.press(field);
            self.type_in(value);
            self.key(Key::Enter, Modifiers::default());
        }
        fn until(&mut self, what: &str, f: impl Fn(&mut Run) -> bool) {
            for _ in 0..1500 {
                self.frame(vec![]);
                if f(&mut self.r) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!(
                "{what} did not happen · {} · {:?}",
                self.status(),
                self.frame(vec![])
            );
        }
        fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
            let modifiers = self.r.modifiers;
            self.frame(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            }]);
        }
        fn right(&mut self, pos: Pos2) {
            self.frame(vec![Event::PointerMoved(pos)]);
            self.button(pos, PointerButton::Secondary, true);
            self.button(pos, PointerButton::Secondary, false);
            self.idle(2);
        }
        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.frame(vec![Event::PointerMoved(from)]);
            self.button(from, PointerButton::Primary, true);
            for k in 1..=5 {
                self.frame(vec![Event::PointerMoved(
                    from + (to - from) * k as f32 / 5.,
                )]);
            }
            self.button(to, PointerButton::Primary, false);
            self.idle(2);
        }
        /// Clickable things of icon size level with a label, from left to right.
        fn icons(&mut self, label: &str) -> Vec<Pos2> {
            let y = self
                .visible(label, false)
                .unwrap_or_else(|| panic!("no {label}"))
                .y;
            let mut v: Vec<_> = self.ctx.viewport(|v| {
                v.prev_pass
                    .widgets
                    .layers()
                    .flat_map(|(_, w)| w.iter())
                    .filter(|w| {
                        w.enabled
                            && w.sense.senses_click()
                            && w.rect.width() < 60.
                            && w.rect.height() < 60.
                            && (w.rect.center().y - y).abs() < 8.
                    })
                    .map(|w| w.rect.center())
                    .collect()
            });
            v.sort_by(|a, b| a.x.total_cmp(&b.x));
            v.dedup_by(|a, b| (a.x - b.x).abs() < 4.);
            v
        }
        /// Presses the n-th icon of the bar over the canvas.
        fn tool(&mut self, n: usize) {
            self.idle(2);
            let at = self.icons("移除")[n];
            self.press(at);
            self.idle(2);
        }
        fn output(&self) -> Vec<u8> {
            self.r.a.p.output("TEST").unwrap()
        }
    }
    fn square(size: i32, x: i32) -> Layer {
        Line {
            closed: true,
            knots: vec![
                [x - size, -size],
                [x + size, -size],
                [x + size, size],
                [x - size, size],
            ],
            ..Default::default()
        }
        .build()
        .unwrap()
    }
    fn picture(path: &Path) {
        image::RgbImage::from_fn(160, 120, |x, y| {
            image::Rgb(match (x / 40, y / 40) {
                (1, 1) => [200, 40, 40],
                (2, 1) => [30, 70, 180],
                _ => [255, 255, 255],
            })
        })
        .save(path)
        .unwrap();
    }
    const ART: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 20" width="40mm" height="20mm"><path fill="#c03030" d="M2 2H8V18H2Z"/><path fill="#3060c0" d="M22 2H28V18H22Z"/></svg>"##;
    fn load(path: &Path) -> Project {
        Project::load(path).unwrap_or_else(|e| panic!("{} {e:#}", path.display()))
    }

    /// 001 002 003 004 006 007
    #[test]
    fn full_menu_navigation_all_projects() {
        let mut d = Desk::new();
        // Save, change, undo, redo, open again.
        d.menu("檔案", "新建作品");
        assert!(!d.a.p.layers.is_empty(), "unsaved work asks first");
        d.key(Key::Escape, Modifiers::default());
        let file = d.file("作品 v1.2.stitch");
        answer(&[file.clone()]);
        d.command(Key::S);
        assert!(file.is_file() && !d.a.unsaved(), "{}", d.status());
        let first = d.a.p.clone();
        d.go("尺寸");
        d.go("物件");
        d.tool(3);
        assert!(d.a.unsaved());
        d.command(Key::Z);
        assert!(d.a.p == first);
        d.command(Key::Y);
        assert!(d.a.p != first);
        d.command(Key::Z);
        d.command(Key::N);
        assert!(d.a.p.layers.is_empty(), "{}", d.status());
        answer(&[file.clone()]);
        d.command(Key::O);
        assert!(d.a.p == first, "{}", d.status());
        // A template keeps the layout, not the names.
        d.a.p.rows.push(Row {
            name: "私人姓名".into(),
            ..Default::default()
        });
        let template = d.file("版型.stitchtemplate");
        answer(&[template.clone()]);
        d.menu("檔案", "另存範本…");
        assert_eq!(left(), 0);
        let t = load(&template);
        assert!(t.rows.is_empty() && t.layers.iter().all(|l| l.reusable));
        // Closing with changes asks, and can be cancelled.
        d.closing = true;
        d.idle(1);
        assert!(
            d.sent
                .iter()
                .any(|c| matches!(c, ViewportCommand::CancelClose))
        );
        d.go("繼續編輯");
        d.sent.clear();
        d.closing = true;
        d.idle(1);
        let file = d.file("closing.stitch");
        d.with("另存並繼續編輯", &[file]);
        assert!(!d.a.unsaved());
        d.closing = true;
        d.sent.clear();
        d.idle(1);
        assert!(
            !d.sent
                .iter()
                .any(|c| matches!(c, ViewportCommand::CancelClose))
        );
        // A damaged file leaves the work alone.
        let bad = d.file("bad.stitch");
        fs::write(&bad, b"broken").unwrap();
        let now = d.a.p.clone();
        answer(&[bad]);
        d.command(Key::O);
        assert!(
            d.a.p == now && d.status().contains("讀取失敗"),
            "{}",
            d.status()
        );
    }
    /// 005
    #[test]
    fn full_menu_navigation_all_backups() {
        let mut d = Desk::new();
        let dir = d.file("backup");
        fs::create_dir(&dir).unwrap();
        d.time = Some(1.);
        d.go("檔案");
        d.go("自動儲存");
        d.with("選擇備份資料夾並啟用", &[dir.clone()]);
        let count = || fs::read_dir(&dir).unwrap().count();
        assert_eq!(count(), 1, "{}", d.status());
        let saved = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        assert!(load(&saved) == d.a.p);
        // Nothing changed, nothing written. A change is written after ten minutes.
        d.time = Some(700.);
        d.idle(1);
        assert_eq!(count(), 1);
        d.a.p.hoop = [90., 50.];
        d.time = Some(900.);
        d.idle(1);
        assert_eq!(count(), 1);
        d.time = Some(1400.);
        d.idle(1);
        assert_eq!(count(), 2);
        d.key(Key::Escape, Modifiers::default());
        d.go("檔案");
        d.go("自存中");
        d.go("停止自動儲存");
        assert!(d.a.desk.recovery.is_none());
    }
    /// 019 020 021 022 023 024 025 026 028 029 030 031
    #[test]
    fn full_menu_navigation_all_lettering() {
        let mut d = Desk::new();
        d.fresh();
        d.go("文字");
        let at = d.visible("在這裡打字", false).unwrap();
        d.press(at);
        d.frame(vec![Event::Text("春\n山海工".into())]);
        assert!(d.a.work.draft);
        d.go("＋  加入文字物件");
        assert_eq!(d.a.p.layers.len(), 1, "{}", d.status());
        let mut last = d.output();
        let mut changed = |d: &mut Desk, what: &str| {
            if d.a.work.draft {
                d.a.ctl.overwrite = true;
                d.go("更新這段文字");
            }
            d.idle(2);
            d.ok();
            let now = d.output();
            assert!(now != last, "{what} changed nothing · {}", d.status());
            last = now;
        };
        d.set("字高", "15");
        changed(&mut d, "字高");
        d.set("字距", "2");
        changed(&mut d, "字距");
        for way in ["直排", "曲線", "橫排", "包針", "走針", "填繡"] {
            d.go(way);
            changed(&mut d, way);
        }
        d.go("對齊與文字路徑");
        for way in ["靠後", "靠前", "置中", "波浪", "直線"] {
            d.go(way);
            changed(&mut d, way);
        }
        d.set("弧角", "60");
        changed(&mut d, "弧角");
        d.go("直線");
        changed(&mut d, "直線");
        d.go("對齊與文字路徑");
        d.set("填繡間距", "0.6");
        changed(&mut d, "填繡間距");
        d.set("走向", "75");
        changed(&mut d, "走向");
        d.go("細部設定");
        d.set("拉力補償", "0.5");
        changed(&mut d, "拉力補償");
        d.go("自動 · 改手動");
        changed(&mut d, "針距");
        d.go("自動");
        changed(&mut d, "自動針距");
        d.go("底針");
        changed(&mut d, "底針");
        d.set("行長上限", "40");
        d.go("太長時怎麼縮");
        d.go("允許沿排版方向壓縮");
        d.go("更新這段文字");
        assert!(d.status().contains("字串過長"), "{}", d.status());
        d.go("允許沿排版方向壓縮");
        changed(&mut d, "壓縮");
        assert_eq!(d.a.p.layers.len(), 1);
        // Fonts: a second copy of the built-in one, a stitch font, and a file that is none.
        let (otf, bx, bad) = (d.file("Mine.otf"), d.file("demo.bx"), d.file("bad.ttf"));
        fs::write(&otf, FONT).unwrap();
        fs::write(&bx, include_bytes!("../tests/fixtures/synthetic.bx")).unwrap();
        fs::write(&bad, b"no font").unwrap();
        d.a.fonts.only(&[]);
        d.go("字型");
        d.with("外加字型", &[bad]);
        assert!(d.status().contains("無法讀取字型") && !d.a.p.custom);
        d.with("外加字型", &[otf]);
        assert!(d.a.p.custom && d.a.font_name == "Mine.otf");
        // A font of this computer is chosen by its picture, then by its weight.
        let (two, mine) = (d.file("Two.otf"), d.file("Heavy.otf"));
        let mut heavy = FONT.to_vec();
        let count = u16::from_be_bytes([heavy[4], heavy[5]]) as usize;
        let at = heavy[12..12 + count * 16]
            .chunks(16)
            .find(|r| r.starts_with(b"OS/2"))
            .map(|r| u32::from_be_bytes(r[8..12].try_into().unwrap()) as usize)
            .unwrap();
        heavy[at + 4..at + 6].copy_from_slice(&700u16.to_be_bytes());
        fs::write(&mine, heavy).unwrap();
        fs::write(&two, [FONT, b"two"].concat()).unwrap();
        d.a.fonts.only(&[&two, &mine]);
        d.a.own_font();
        d.idle(2);
        d.go("2 種粗細");
        assert!(d.status().contains("字型改為"), "{}", d.status());
        let plain = d.a.p.external_font;
        assert!(d.a.p.custom && plain.is_some() && !d.a.p.font_label.is_empty());
        d.go("粗體");
        assert!(d.a.p.custom && d.a.p.external_font != plain);
        d.until("font pictures", |r| {
            r.a.fonts.shots.values().any(|s| s.picture.is_some())
        });
        // Giving up the change also brings the former font back.
        d.go("放棄修改");
        assert!(!d.a.p.custom && !d.a.work.draft, "{}", d.status());
        d.go("檢查目前文字缺字");
        assert!(d.visible("字型檢查結果", false).is_some());
        d.a.bench.coverage = None;
        d.with("外加字型", &[bx]);
        d.a.text = "Hh".into();
        d.a.work.draft = true;
        d.a.ctl.overwrite = true;
        d.go("更新這段文字");
        d.ok();
        assert!(stats(&d.a.p.layers[0].points).stitches > 0);
        d.go("內建");
        assert!(!d.a.p.custom);
    }
    /// 032 033 034 035 036 038
    #[test]
    fn full_menu_navigation_all_pictures() {
        let mut d = Desk::new();
        let (svg, png, dst) = (d.file("art.svg"), d.file("art.png"), d.file("OLD.DST"));
        fs::write(&svg, ART).unwrap();
        picture(&png);
        let bytes = d.a.p.output("OLD").unwrap();
        fs::write(&dst, &bytes).unwrap();
        d.fresh();
        d.go("物件");
        d.with("匯入圖案或舊繡檔", &[svg]);
        d.ok();
        assert_eq!(d.a.p.layers.len(), 1);
        assert!(d.a.p.layers[0].source.is_some());
        // A photo opens the tracing window. Every style gives stitches.
        d.go("物件");
        d.with("匯入圖案或舊繡檔", &[png]);
        let ready = |r: &mut Run| {
            r.a.bench.tracing.is_none()
                && r.a
                    .ctl
                    .trace
                    .as_ref()
                    .is_some_and(|t| !t.1.points.is_empty())
        };
        d.until("first trace", ready);
        let mut seen: Vec<Vec<Point>> = vec![];
        for mode in ["邊線", "鉛筆", "墨線", "相片明暗繡", "色塊"] {
            d.go(mode);
            assert!(d.visible("參數已改，請重新描圖", false).is_some(), "{mode}");
            d.go("重新描圖");
            d.until(mode, ready);
            assert!(
                d.a.bench.preview_error.is_empty(),
                "{mode} {}",
                d.a.bench.preview_error
            );
            let now = d.a.ctl.trace.as_ref().unwrap().1.points.clone();
            assert!(
                !seen.contains(&now),
                "{mode} gives the same as another style"
            );
            seen.push(now);
        }
        d.go("裁切與調色");
        d.set("左", "20");
        d.set("亮度", "15");
        d.go("重新描圖");
        d.until("trimmed trace", ready);
        d.go("加入目前預覽");
        assert!(
            d.a.ctl.trace.is_none() && d.a.p.layers.len() == 2,
            "{}",
            d.status()
        );
        d.go("尺寸");
        d.go("用原圖重新描圖並新增");
        d.until("trace again", ready);
        d.go("加入目前預覽");
        assert_eq!(d.a.p.layers.len(), 3);
        // An old machine file stays byte for byte the same.
        d.go("物件");
        d.with("匯入圖案或舊繡檔", &[dst]);
        d.ok();
        assert_eq!(
            d.a.p.layers.last().unwrap().original.as_deref(),
            Some(&bytes[..])
        );
        d.a.chosen = 3;
        d.go("物件");
        assert_eq!(d.save("原始 DST 另存副本", "COPY.DST"), bytes);
    }
    /// 018 035 036 111 112
    #[test]
    fn full_menu_navigation_all_contours() {
        let mut d = Desk::new();
        d.a.p.layers = vec![Layer::svg("圖", ART.into()).unwrap()];
        d.a.p.sync_colors();
        d.a.chosen = 0;
        d.go("尺寸");
        d.go("輪廓與節點");
        d.go("沿輪廓加走線 · 含內孔");
        d.ok();
        assert_eq!(d.a.p.layers.len(), 2, "{}", d.status());
        d.command(Key::Z);
        d.a.chosen = 0;
        let before = d.output();
        d.go("切割圖形");
        d.a.bench.cut = [[-12., -20.], [-12., 20.]];
        let parts = d.a.p.layers[0].doc().unwrap().shapes.len();
        d.go("切成可獨立編輯的圖形");
        d.ok();
        assert!(
            d.a.p.layers[0].doc().unwrap().shapes.len() > parts,
            "{}",
            d.status()
        );
        d.command(Key::Z);
        assert_eq!(d.output(), before);
        d.go("簡化節點");
        d.ok();
        // Node numbers and the buttons beside them.
        d.go("用座標改節點");
        for act in ["插入中點", "移動", "設入柄", "設出柄", "刪節點"] {
            d.a.ctl.dx = 2.;
            d.a.ctl.dy = 1.;
            let old = d.a.p.layers[0].source.clone();
            d.go(act);
            d.ok();
            assert!(d.a.p.layers[0].source != old, "{act} · {}", d.status());
        }
        d.go("換成此線色");
        d.ok();
        // Dragging a node on the canvas is one step.
        d.go("在畫布編輯節點與控制柄");
        assert!(d.a.bench.nodes);
        d.idle(3);
        d.a.nav.fit = true;
        d.idle(3);
        let (old, steps) = (d.a.p.layers[0].source.clone(), d.a.history.len());
        let nodes = d.r.nodes();
        assert!(nodes.len() > 3, "{nodes:?}");
        d.a.ctl.overwrite = true;
        // The first ring is the origin of the canvas.
        d.drag(nodes[1], nodes[1] + vec2(-14., 10.));
        assert!(d.a.p.layers[0].source != old, "{}", d.status());
        assert_eq!(d.a.history.len(), steps + 1);
        // All twelve methods give their own stitches.
        d.a.p.layers = vec![Layer::svg("圖", ART.into()).unwrap()];
        d.a.p.sync_colors();
        d.go("針法");
        d.go("更多針法");
        let mut seen: Vec<Vec<Point>> = vec![];
        for (i, name) in stitch_design::atelier::MODES.iter().enumerate() {
            d.a.bench.ops.mode = i;
            d.a.ctl.overwrite = true;
            d.go("套用針法");
            d.ok();
            let now = d.a.p.layers[0].points.clone();
            assert!(
                !seen.contains(&now),
                "{name} equals another method · {}",
                d.status()
            );
            seen.push(now);
            expand(&d.a.p.planned(&d.a.p.layers).unwrap(), 4).unwrap();
        }
    }
    /// 051 052 053 054 055 056 057 058 059 060
    #[test]
    fn full_menu_navigation_all_lines() {
        let mut d = Desk::new();
        d.fresh();
        d.go("走線");
        d.go("＋  手畫走線");
        let mid = pos2(520., 380.);
        for at in [
            vec2(-120., 0.),
            vec2(0., -80.),
            vec2(120., 0.),
            vec2(60., 60.),
        ] {
            d.press(mid + at);
        }
        assert_eq!(d.a.desk.line.knots.len(), 4);
        d.right(mid);
        assert_eq!(d.a.desk.line.knots.len(), 3);
        d.go("吸附 1 mm");
        d.press(mid + vec2(63., 63.));
        let p = *d.a.desk.line.knots.last().unwrap();
        d.go("退一點");
        assert!(d.a.desk.snap == (p[0] % 10 == 0 && p[1] % 10 == 0), "{p:?}");
        let mut seen: Vec<Vec<Point>> = vec![];
        for mode in ["三針", "往返", "斜包針", "收尖", "分角", "斜接", "平針"] {
            d.go(mode);
            let now = d.a.desk.line.build().unwrap().points;
            assert!(!seen.contains(&now), "{mode}");
            seen.push(now);
        }
        for way in ["平滑曲線", "封閉路線"] {
            let old = d.a.desk.line.build().unwrap().points;
            d.go(way);
            assert_ne!(d.a.desk.line.build().unwrap().points, old, "{way}");
        }
        d.set("起訖鎖針", "2");
        d.set("鎖針距", "0.5");
        d.set("針距", "1.5");
        assert_eq!((d.a.desk.line.lock, d.a.desk.line.step), (2, 1.5));
        let preset = d.save("儲存針法", "Run.json");
        assert!(serde_json::from_slice::<serde_json::Value>(&preset).is_ok());
        let knots = d.a.desk.line.knots.clone();
        d.go("交換起訖");
        assert!(d.a.desk.line.knots.iter().eq(knots.iter().rev()));
        d.set("針距", "3");
        let file = d.file("Run.json");
        d.with("套用預設", &[file]);
        assert_eq!(d.a.desk.line.step, 1.5, "{}", d.status());
        d.go("刪除這一點");
        assert_eq!(d.a.desk.line.knots.len(), 2);
        d.press(mid + vec2(0., 90.));
        d.go("完成走線");
        d.ok();
        assert_eq!(d.a.p.layers.len(), 1);
        d.go("編輯原走線");
        d.go("往返");
        d.go("套用原走線");
        assert_eq!(d.a.p.layers.len(), 1);
        assert_eq!(d.a.p.layers[0].line.as_ref().unwrap().mode, 2);
        d.a.p.layers[0].modified = true;
        d.go("由原走線重建副本");
        d.go("完成走線");
        assert_eq!(d.a.p.layers.len(), 2);
        for (n, frame) in ["矩形框", "橢圓框"].into_iter().enumerate() {
            d.go(frame);
            d.go("完成走線");
            assert_eq!(d.a.p.layers.len(), 3 + n, "{}", d.status());
        }
        // Foam closes the ends of an open satin line.
        d.go("＋  手畫走線");
        d.press(mid + vec2(-150., 0.));
        d.press(mid + vec2(150., 0.));
        d.go("斜包針");
        d.go("泡棉試樣 · 自動封口");
        d.ok();
        assert!(d.a.desk.line.caps > 0, "{}", d.status());
        d.go("取消繪製");
        assert!(!d.a.desk.drawing && d.a.p.layers.len() == 4);
    }
    /// Settings stay on the same side on every page, follow the chosen object, and what opens
    /// at the lower edge comes into view.
    #[test]
    fn full_menu_navigation_all_sides() {
        let mut d = Desk::new();
        let art = |name: &str| Layer::svg(name, ART.into()).unwrap();
        d.a.p.layers = vec![art("甲"), art("乙")];
        d.a.p.sync_colors();
        d.a.chosen = 0;
        for (page, title) in [
            ("文字", "排版"),
            ("物件", "物件清單"),
            ("尺寸", "尺寸與方向"),
            ("針法", "間距與走向"),
            ("配線", "換色順序"),
            ("走線", "手畫一條線"),
            ("逐針", "逐針定位"),
            ("批次", "名單來源"),
        ] {
            d.go(page);
            let at = d.visible(title, false).unwrap_or_else(|| panic!("{page}"));
            assert!(at.x > d.dims.x * 0.65, "{page} {at:?}");
        }
        // A new text says nothing about the picture that is chosen.
        d.go("文字");
        assert!(d.visible("選取 圖案", true).is_none());
        d.go("針法");
        assert!(d.visible("選取 圖案", true).is_some());
        // Another picture from the list beside the canvas keeps the page.
        let mut d = Desk::sized(vec2(1480., 800.));
        d.a.p.layers = vec![art("甲"), art("乙")];
        d.a.p.sync_colors();
        d.a.work.pinned = true;
        d.go("針法");
        d.go("02  乙");
        assert_eq!((d.a.chosen, d.a.desk.design), (1, 2));
        d.go("尺寸");
        d.go("切割圖形");
        d.idle(40);
        assert!(d.visible("切成可獨立編輯的圖形", false).is_some());
    }
    /// Objects are framed, sized, moved and put in order on the open grid.
    #[test]
    fn full_menu_navigation_all_stitches_become_shapes() {
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut d = Desk::sized(size);
            let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 60 40' width='60mm' height='40mm'><path fill='#208040' d='M4 4H24V36H4Z'/><path fill='#c03030' d='M34 4H56V16H34Z'/></svg>";
            let full = Layer::svg("圖", svg.into()).unwrap();
            let data = encode(&full.points, "SAMPLE", 4).unwrap();
            let mut l = Layer::new("SAMPLE.DST", read(&data).unwrap().points);
            l.inks = full.inks.clone();
            l.original = Some(data);
            d.a.p.layers = vec![l];
            d.a.p.sync_colors();
            d.a.chosen = 0;
            let old = d.a.p.clone();
            // Bare stitches have nothing to set, so this page offers the way out.
            d.go("針法");
            d.idle(3);
            assert_eq!(d.a.desk.design, 3, "{size}");
            d.go("轉成可編輯圖形");
            for _ in 0..400 {
                d.idle(1);
                if d.visible("確認套用，可復原", false).is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            d.idle(2);
            assert!(d.a.p == old, "a trial changes nothing");
            d.go("確認套用，可復原");
            d.idle(3);
            assert_eq!(d.a.p.layers.len(), 2, "{size}");
            assert_eq!(d.a.selected(), [0, 1]);
            assert!(d.a.p.layers.iter().all(|l| l.source.is_some()));
            assert!(d.status().contains("已轉成 2 件圖形"), "{}", d.status());
            d.command(Key::Z);
            d.idle(3);
            assert!(d.a.p == old, "one step back brings the stitches back");
        }
    }
    #[test]
    fn full_menu_navigation_all_open_grid() {
        for size in [vec2(1000., 650.), vec2(1240., 800.)] {
            let mut d = Desk::sized(size);
            d.a.p.hoop = [200., 120.];
            let list = [
                (-700, 300),
                (600, 300),
                (-500, 300),
                (700, -300),
                (-200, -300),
            ];
            d.a.p.layers = list
                .iter()
                .map(|&(x, y)| {
                    let mut l = square(40, 0);
                    (l.x, l.y) = (x, y);
                    l
                })
                .collect();
            d.a.p.sync_colors();
            d.a.nav.fit = true;
            d.go("尺寸");
            d.idle(3);
            let spot = |d: &Desk, x: f32, y: f32| {
                let (mid, k) = d.a.board.view;
                mid + vec2(x, -y) * k / 10.
            };
            let (saved, steps) = (d.a.p.clone(), d.a.history.len());
            // A frame around three of them selects exactly these.
            let (a, b) = (spot(&d, -880., 480.), spot(&d, -100., -420.));
            d.drag(a, b);
            assert_eq!(d.a.selected(), [0, 2, 4], "{size}");
            assert!(d.a.p == saved && d.a.history.len() == steps);
            // With Shift, a click adds one and takes it away again.
            let at = on_object(&mut d, 1);
            for n in [4, 3] {
                d.r.modifiers = Modifiers::SHIFT;
                d.press(at);
                d.r.modifiers = Modifiers::default();
                d.idle(2);
                assert_eq!(d.a.selected().len(), n, "{size}");
            }
            // A click beside everything selects nothing, and Delete does nothing then.
            let free = spot(&d, 100., 0.);
            d.press(free);
            d.idle(2);
            assert!(d.a.selected().is_empty() && d.visible("計算走線", false).is_none());
            assert!(d.visible("點一下物件，或在空白處", true).is_some());
            d.key(Key::Delete, Modifiers::default());
            assert!(d.a.p == saved);
            // The size of the whole set is typed right below it.
            d.drag(a, b);
            let old = d.a.p.sewn_box(&[0, 2, 4]).unwrap();
            let wide = |b: [i32; 4]| (b[2] - b[0]) as f32 / 10.;
            let shown = format!("{:.1}", wide(old));
            let route = d.visible("計算走線", false).unwrap();
            let field = d
                .frame(vec![])
                .into_iter()
                .filter(|(s, p)| *s == shown && (p.y - route.y).abs() < 8.)
                .map(|v| v.1)
                .next()
                .unwrap();
            d.press(field);
            d.type_in("30");
            d.key(Key::Enter, Modifiers::default());
            d.ok();
            let now = d.a.p.sewn_box(&[0, 2, 4]).unwrap();
            assert!(
                (wide(now) - 30.).abs() < 0.6,
                "{} {}",
                wide(now),
                d.status()
            );
            assert_eq!(d.a.p.layers[1], saved.layers[1]);
            assert_eq!(d.a.history.len(), steps + 1);
            d.command(Key::Z);
            assert!(d.a.p == saved);
            // Arrow keys move it, and steps in a row are taken back together.
            for _ in 0..3 {
                d.key(Key::ArrowRight, Modifiers::default());
            }
            d.key(Key::ArrowUp, Modifiers::SHIFT);
            d.key(Key::ArrowUp, Modifiers::ALT);
            let moved = |d: &Desk, i: usize| {
                let (a, b) = (&d.a.p.layers[i], &saved.layers[i]);
                (a.x - b.x, a.y - b.y)
            };
            assert_eq!((moved(&d, 0), moved(&d, 1)), ((30, 101), (0, 0)));
            assert_eq!(d.a.history.len(), steps + 1);
            d.command(Key::Z);
            assert!(d.a.p == saved);
            // Dragging one of them moves all, and settles on the edge of a neighbour.
            d.drag(a, b);
            let at = on_object(&mut d, 2);
            let k = d.a.board.view.1;
            d.drag(at, at + vec2(0., 20. * k));
            let (x, y) = moved(&d, 2);
            assert!(x == 0 && y < -150, "{x} {y}");
            assert_eq!(moved(&d, 0), (x, y));
            d.command(Key::Z);
            assert!(d.a.p == saved);
            // The shortest order of all five, in one step.
            d.command(Key::A);
            let before = d.a.p.travel().unwrap().0;
            d.go("計算走線");
            let after = d.a.p.travel().unwrap().0;
            assert!(after < before * 0.9, "{before} {after} {}", d.status());
            assert!(
                d.a.jumps && d.status().starts_with("走線已重算"),
                "{}",
                d.status()
            );
            assert_eq!(d.a.selected().len(), 5);
            d.command(Key::Z);
            assert!(d.a.p == saved);
            // Far away the grid goes on, and one click leads back.
            d.a.pan = vec2(-30000., 20000.);
            d.idle(3);
            d.go("回到作品");
            d.idle(3);
            assert!(d.a.pan.length() < 10., "{:?}", d.a.pan);
        }
    }
    /// 061 062 063 064 065 066
    #[test]
    fn full_menu_navigation_all_connections() {
        let mut d = Desk::new();
        d.a.p.layers = vec![square(20, -100), square(20, 200), square(20, -200)];
        d.a.p.sync_colors();
        d.a.chosen = 1;
        d.go("走線");
        d.a.nav.connections = true;
        d.idle(2);
        let count = |d: &Desk| {
            let v = d.a.p.planned(&d.a.p.layers).unwrap();
            let of = |k| v.iter().filter(|p| p.op == k).count();
            (of(Kind::Trim), of(Kind::Sew))
        };
        d.go("剪線後移框");
        let trim = count(&d);
        d.go("跳針移框");
        let jump = count(&d);
        assert!(jump.0 < trim.0 && jump.1 == trim.1);
        // The jumps in a row show next to what the machine takes for a cut.
        let cut = d.a.p.trim;
        assert!(d.reveal("連跳 3 次", true).is_some());
        d.a.p.layers[1].x = -60;
        let few = format!("連跳 2 次，不到剪線用的 {cut} 次");
        assert!(d.reveal(&few, true).is_some());
        d.a.p.layers[1].x = 700;
        let many = format!("連跳 9 次，已達剪線用的 {cut} 次");
        assert!(d.reveal(&many, true).is_some());
        d.a.p.layers[1].x = 0;
        d.go("平針連接");
        let sew = count(&d);
        assert!(sew.1 > jump.1);
        d.go("按距離自動剪線");
        assert_eq!(count(&d).0, trim.0);
        d.set("剪線下限", "99");
        assert!(count(&d).0 < trim.0);
        d.go("同色物件依距離剪線");
        assert!(
            d.a.p.layers[1..]
                .iter()
                .all(|l| l.link == stitch_design::production::Link::Auto)
        );
        d.go("自動安排順序");
        d.go("同色內縮短移框");
        d.ok();
        assert!(d.status().starts_with("移框"), "{}", d.status());
        d.a.p.layers[1].color = true;
        d.a.p.layers[2].color = true;
        for (l, rgb) in
            d.a.p
                .layers
                .iter_mut()
                .zip([[200, 0, 0], [0, 0, 200], [200, 0, 0]])
        {
            l.inks = vec![Spool {
                rgb,
                ..Spool::new(0)
            }];
        }
        d.a.p.sync_colors();
        let changes = |d: &Desk| stats(&d.a.p.planned(&d.a.p.layers).unwrap()).changes;
        let old = changes(&d);
        d.go("按線色集中物件");
        d.ok();
        assert!(changes(&d) < old, "{}", d.status());
    }

    fn two_colors() -> Vec<Layer> {
        let mut v = vec![square(60, -120), square(60, 120)];
        v[1].color = true;
        for (l, rgb) in v.iter_mut().zip([[190, 40, 40], [20, 100, 90]]) {
            l.inks = vec![Spool {
                rgb,
                name: "線".into(),
                ..Spool::new(0)
            }];
        }
        v
    }
    /// 039 040 041 042 043 044 045 046 047 048 049 050
    #[test]
    fn full_menu_navigation_all_threads() {
        let mut d = Desk::new();
        d.a.p.layers = two_colors();
        d.a.p.sync_colors();
        d.go("配線");
        let slots = |d: &Desk| d.a.p.schedule(&d.a.p.layers);
        d.go("自動分配針位");
        assert_eq!(
            slots(&d).iter().map(|s| s.needle).collect::<Vec<_>>(),
            [1, 2]
        );
        d.go("配線表檔案");
        d.save("儲存配線表", "Palette.json");
        let saved = slots(&d);
        d.command(Key::Z);
        assert!(slots(&d).iter().all(|s| s.needle == 0));
        let file = d.file("Palette.json");
        d.with("載入配線表", &[file]);
        assert_eq!(slots(&d), saved, "{}", d.status());
        d.go("配線表檔案");
        d.go("色段明細與 CSV");
        let csv = d.save("另存顏色明細 CSV", "Threads.csv");
        assert!(String::from_utf8(csv).unwrap().lines().count() >= 3);
        d.go("色段明細與 CSV");
        d.go("物件換色");
        let name = format!("{} 前換色", d.a.p.layers[1].name);
        d.go(&name);
        assert_eq!(slots(&d).len(), 1);
        d.command(Key::Z);
        assert_eq!(slots(&d).len(), 2);
        d.go("物件換色");
        d.go("只亮顯選取色段");
        assert!(d.a.desk.isolate);
        d.go("只亮顯選取色段");
        d.go("品牌線卡與常用線庫");
        d.a.desk.slot = 0;
        d.go("收藏此線");
        d.a.desk.slot = 1;
        d.go("收藏此線");
        assert_eq!(d.a.desk.chart.len(), 2, "{}", d.status());
        d.save("另存線卡", "Chart.json");
        d.a.desk.chart.clear();
        let file = d.file("Chart.json");
        d.with("載入線卡", &[file]);
        assert_eq!(d.a.desk.chart.len(), 2, "{}", d.status());
        d.a.p.layers[0].inks[0].rgb = [22, 98, 88];
        d.a.desk.slot = 0;
        d.go("最近色");
        assert_eq!(slots(&d)[0].rgb, [20, 100, 90], "{}", d.status());
        // Needles that are already threaded.
        d.go("依機台現有針位配色");
        let sheet = d.save("另存 15 針機範例表", "Needles.csv");
        assert!(stitch_design::matching::rack(&sheet).is_ok());
        let file = d.file("Needles.csv");
        d.with("讀取針位表並預覽", &[file]);
        d.ok();
        assert!(d.a.bench.review.is_some());
        d.go("全選");
        d.go("套用勾選色段");
        let stock = stitch_design::matching::rack(&sheet).unwrap();
        assert!(
            slots(&d)
                .iter()
                .all(|s| stock.iter().any(|t| t.code == s.code))
        );
        d.go("依機台現有針位配色");
        d.go("品牌線卡 · 色差比對");
        d.starts("套用近似色");
        d.ok();
        assert!(!slots(&d)[0].brand.is_empty());
        d.go("整件比色與套用");
        d.go("全選");
        d.go("套用勾選色段");
        d.ok();
    }
    /// 067 068 069 070 071 072 073 074 075 076 077
    #[test]
    fn full_menu_navigation_all_needles() {
        let mut d = Desk::new();
        d.a.p.layers = two_colors();
        d.a.p.sync_colors();
        d.go("逐針");
        let total = d.a.p.planned(&d.a.p.layers).unwrap().len();
        d.a.locate(10, total);
        d.idle(2);
        let count = |d: &Desk, k: Kind| {
            d.a.p
                .layers
                .iter()
                .flat_map(|l| &l.points)
                .filter(|p| p.op == k)
                .count()
        };
        let sews = count(&d, Kind::Sew);
        d.go("插針");
        assert_eq!(count(&d, Kind::Sew), sews + 1);
        d.go("刪針");
        assert_eq!(count(&d, Kind::Sew), sews);
        d.go("剪線");
        assert_eq!(count(&d, Kind::Trim), 1);
        d.command(Key::Z);
        let colors = d.a.p.schedule(&d.a.p.layers).len();
        d.go("在此針後換色");
        assert_eq!(d.a.p.schedule(&d.a.p.layers).len(), colors + 1);
        d.command(Key::Z);
        // Moving one point on the canvas.
        let total = d.a.p.planned(&d.a.p.layers).unwrap().len();
        d.a.locate(12, total);
        d.idle(3);
        let (l, i) = (d.a.chosen, d.a.point);
        let old = d.a.p.layers[l].points[i];
        let here = d.r.circle().expect("the chosen point is marked");
        let steps = d.a.history.len();
        d.drag(here, here + vec2(0., -30.));
        let moved = d.a.p.layers[l].points[d.a.point];
        assert!(moved != old, "{} {old:?}", d.status());
        assert_eq!(d.a.history.len(), steps + 1, "one drag, one undo");
        d.command(Key::Z);
        assert_eq!(d.a.p.layers[l].points[i], old);
        for next in ["上一處", "下一處"] {
            if d.reveal(next, false).is_some() {
                d.go(next);
            }
        }
        d.time = Some(5.);
        d.a.progress = 0.;
        d.go("播放");
        d.time = Some(5.05);
        d.idle(1);
        assert!(d.a.play);
        d.go("暫停");
        assert!(!d.a.play);
    }
    /// A spot that picks an object, found below its size label.
    /// A place on the screen with a stitch of an object, away from its corners.
    fn on_object(d: &mut Desk, i: usize) -> Pos2 {
        d.idle(2);
        let l = &d.a.p.layers[i];
        let v: Vec<_> = l.points.iter().filter(|p| p.op == Kind::Sew).collect();
        let p = v[v.len() / 8];
        let (mid, k) = d.a.board.view;
        mid + vec2((p.x + l.x) as f32, -((p.y + l.y) as f32)) * k / 10.
    }
    fn zoned(d: &mut Desk) {
        d.a.p.hoop = [100., 60.];
        d.a.p.profile.inset = 0.;
    }
    /// 085 086 087 088 089 090 091 092 093 094 095 096 097 098 099 100 101 102
    #[test]
    fn full_menu_navigation_all_outputs() {
        let mut d = Desk::new();
        d.a.p.layers = two_colors();
        d.a.p.sync_colors();
        zoned(&mut d);
        d.go("輸出");
        d.go("機台設定");
        let base = d.output();
        for turn in ["左 90°", "180°", "右 90°"] {
            d.go(turn);
            assert!(d.output() != base, "{turn}");
        }
        d.go("原向");
        d.go("左右鏡射");
        assert!(d.a.p.profile.mirror_x);
        d.go("上下鏡射");
        assert!(d.a.p.profile.mirror_y);
        d.go("落針範圍置中");
        assert!(d.a.p.profile.center);
        d.go("重設定位");
        assert_eq!(d.output(), base, "reset gives the first file again");
        // A clamp zone across the design stops the output.
        d.a.bench.polygon = "-5,-5\n5,-5\n5,5\n-5,5".into();
        d.starts("夾具禁區");
        if d.visible("加入禁區", false).is_none() {
            d.starts("夾具禁區");
        }
        d.go("加入禁區");
        assert_eq!(d.a.p.profile.zones.len(), 1, "{}", d.status());
        d.go("複用");
        d.go("清空輸入");
        d.key(Key::Escape, Modifiers::default());
        assert!(d.visible("前往修正", false).is_some());
        d.go("機台設定");
        if d.visible("移除", false).is_none() {
            d.starts("夾具禁區");
        }
        d.go("移除");
        assert!(d.a.p.profile.zones.is_empty());
        d.key(Key::Escape, Modifiers::default());
        // The file itself, twice, and a name that is taken.
        d.go("我已核對原點與可繡範圍");
        let out = d.file("usb");
        fs::create_dir(&out).unwrap();
        d.with("輸出 A0000001.DST", &[out.clone()]);
        let file = out.join("A0000001.DST");
        assert_eq!(fs::read(&file).unwrap(), d.a.p.output("A0000001").unwrap());
        assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
        d.go("核對副本");
        assert!(d.status().contains("檔案相符"), "{}", d.status());
        if !d.a.confirmed {
            d.go("我已核對原點與可繡範圍");
        }
        d.with("輸出 A0000001.DST", &[out.clone()]);
        assert!(d.status().contains("未重複寫入"), "{}", d.status());
        fs::write(&file, b"another").unwrap();
        d.with("輸出 A0000001.DST", &[out.clone()]);
        assert!(d.a.status.tone == Tone::Fail && fs::read(&file).unwrap() == b"another");
        // Other formats.
        d.go("更多格式");
        d.with("核對現有 DST 副本", &[file]);
        assert!(d.a.status.tone == Tone::Fail);
        let pair = d.save("另存 DST 與可編輯原稿 ZIP", "A0000001.zip");
        let zip = d.file("A0000001.zip");
        assert!(stitch_design::transfer::open_pair(&zip).unwrap().layers == d.a.p.layers);
        assert!(!pair.is_empty());
        d.a.code = "A001".into();
        d.idle(2);
        if !d.a.confirmed {
            d.go("我已核對原點與可繡範圍");
        }
        d.go("按換色分檔與停機步驟");
        d.go("每色一檔");
        let stages = d.save("另存 2 份 DST 與順序表 ZIP", "Stages.zip");
        assert!(
            names(&stages)
                .iter()
                .filter(|n| n.ends_with(".DST"))
                .count()
                == 2,
            "{:?}",
            names(&stages)
        );
        let steps = d.save("另存停機步驟表 HTML", "A001-steps.html");
        assert!(String::from_utf8(steps).unwrap().contains("</html>"));
        for (label, name) in [
            ("顏色明細", "Threads.csv"),
            ("下針點明細", "Stitches.csv"),
            ("繡花樣張 · 可列印 HTML", "Design.html"),
        ] {
            assert!(d.save(label, name).len() > 100, "{label}");
        }
        assert!(
            String::from_utf8(fs::read(d.file("Design.html")).unwrap())
                .unwrap()
                .contains("<svg")
        );
    }
    fn names(zip: &[u8]) -> Vec<String> {
        let z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        z.file_names().map(|n| n.unwrap().into_owned()).collect()
    }
    /// A workbook with two sheets, the second one holding the names.
    fn workbook(path: &Path) {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let pack = "http://schemas.openxmlformats.org/package/2006";
        let cell = |t: &str| format!("<c t=\"inlineStr\"><is><t>{t}</t></is></c>");
        let row = |v: &[&str]| {
            format!(
                "<row>{}</row>",
                v.iter().map(|t| cell(t)).collect::<String>()
            )
        };
        let page = |rows: String| {
            format!("<worksheet xmlns=\"{main}\"><sheetData>{rows}</sheetData></worksheet>")
        };
        for (name, body) in [
            (
                "[Content_Types].xml",
                format!(
                    "<Types xmlns=\"{pack}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/></Types>"
                ),
            ),
            (
                "_rels/.rels",
                format!(
                    "<Relationships xmlns=\"{pack}/relationships\"><Relationship Id=\"r1\" Type=\"{rel}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
                ),
            ),
            (
                "xl/workbook.xml",
                format!(
                    "<workbook xmlns=\"{main}\" xmlns:r=\"{rel}\"><sheets><sheet name=\"說明\" sheetId=\"1\" r:id=\"r1\"/><sheet name=\"名單\" sheetId=\"2\" r:id=\"r2\"/></sheets></workbook>"
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                format!(
                    "<Relationships xmlns=\"{pack}/relationships\"><Relationship Id=\"r1\" Type=\"{rel}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"r2\" Type=\"{rel}/worksheet\" Target=\"worksheets/sheet2.xml\"/></Relationships>"
                ),
            ),
            ("xl/worksheets/sheet1.xml", page(row(&["讀我"]))),
            (
                "xl/worksheets/sheet2.xml",
                page(
                    row(&["姓名", "編號", "代碼"])
                        + &row(&["山", "7", "X001"])
                        + &row(&["海", "8", "X002"]),
                ),
            ),
        ] {
            z.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    /// 078 079 080 081 082 083 084 113 114 120
    #[test]
    fn full_menu_navigation_all_batches() {
        let mut d = Desk::new();
        d.fresh();
        d.go("批次");
        let book = d.file("names.xlsx");
        workbook(&book);
        d.with("匯入 CSV 或 Excel", &[book]);
        assert!(
            d.visible("選擇名單工作表", false).is_some(),
            "{}",
            d.status()
        );
        d.go("名單");
        assert_eq!(
            d.a.p
                .rows
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["山", "海"],
            "{}",
            d.status()
        );
        let csv = d.file("names.csv");
        fs::write(&csv, "\u{feff}姓名,編號,代碼\r\n山,001,B001\r\n海,002,B002\r\n\u{10FFFF},003,B003\r\n星,004,B004\r\n").unwrap();
        d.with("匯入 CSV 或 Excel", &[csv]);
        assert_eq!(d.a.p.rows.len(), 4, "{}", d.status());
        assert_eq!(d.a.p.rows[0].id, "001", "leading zeros stay");
        for r in &mut d.a.p.rows {
            r.hold = false;
            r.issue.clear();
            r.selected = true;
        }
        let idle = |r: &mut Run| r.a.ctl.job.is_none();
        d.go("檢查每一件");
        d.until("check", idle);
        assert!(
            workspace::problem(&d.a.p.rows[2]) && workspace::passed(&d.a.p.rows[0]),
            "{}",
            d.status()
        );
        d.starts("待修正");
        assert!(d.visible("B001", false).is_none() && d.visible("B003", false).is_some());
        d.starts("全部");
        d.go("樣張與報告");
        let report = d.save("另存本機檢查表", "Report.csv");
        assert!(String::from_utf8(report).unwrap().contains("B003"));
        let dir = d.dir.path().to_path_buf();
        d.with("逐件樣張與配線表 ZIP", &[dir]);
        d.until("proofs", idle);
        let zip = fs::read_dir(d.dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "zip"));
        assert!(
            names(&fs::read(zip.expect("proof archive")).unwrap()).len() >= 3,
            "{}",
            d.status()
        );
        // The exchange list for the whole order.
        d.go("整批換線與停機表");
        d.go("試算整批工單");
        d.until("orders", |r| r.visible("另存工單 ZIP", false).is_some());
        d.save("另存工單 ZIP", "Orders.zip");
        d.a.bench.order = None;
        d.idle(2);
        // Gallery, one person's own layout, one person as a design of its own.
        d.a.work.proof.gallery = true;
        d.a.work.proof.active = Some(0);
        d.idle(3);
        d.go("個別排版");
        assert!(d.a.p.rows[0].layout.is_some());
        let single = d.file("single.stitch");
        d.with("另存單件作品…", &[single.clone()]);
        assert_eq!(load(&single).layers.len(), 1, "{}", d.status());
        d.a.work.proof.gallery = false;
        d.a.work.proof.active = None;
        // Strict mode refuses the lot, otherwise the faulty name is left out.
        d.go("檢查每一件");
        d.until("check again", idle);
        d.a.strict = false;
        d.go("輸出");
        d.go("我已核對原點與可繡範圍");
        let (usb, local) = (d.file("usb"), d.file("local"));
        fs::create_dir(&usb).unwrap();
        fs::create_dir(&local).unwrap();
        answer(&[usb.clone()]);
        answer(&[local.clone()]);
        d.starts("輸出 3 筆");
        d.until("batch output", idle);
        assert_eq!(left(), 0);
        let mut made: Vec<_> = fs::read_dir(&usb)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        made.sort();
        assert_eq!(made, ["B001.DST", "B002.DST", "B004.DST"], "{}", d.status());
        assert_eq!(d.a.p.rows.iter().filter(|r| r.done).count(), 3);
        // Going on from the saved progress sends only what is missing.
        let progress = fs::read_dir(&local)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let kept = load(&progress);
        assert_eq!(kept.rows.iter().filter(|r| r.done).count(), 3);
        d.a.saved = d.a.p.clone();
        answer(&[progress]);
        d.command(Key::O);
        d.a.p.rows[2].name = "月".into();
        d.a.p.rows[2].issue.clear();
        d.go("批次");
        d.go("檢查每一件");
        d.until("check the rest", idle);
        d.go("輸出");
        d.go("我已核對原點與可繡範圍");
        let second = d.file("second");
        fs::create_dir(&second).unwrap();
        answer(&[usb.clone()]);
        answer(&[second]);
        d.starts("輸出 1 筆");
        d.until("second output", idle);
        assert_eq!(fs::read_dir(&usb).unwrap().count(), 4, "{}", d.status());
    }
    fn letter(path: &Path, shift: i32) {
        let v: Vec<_> = (0..12)
            .map(|i| Point::new(i * 6, (i % 2) * 50 + shift, Kind::Sew))
            .collect();
        fs::write(path, encode(&v, "LETTER", 4).unwrap()).unwrap();
    }
    fn old_picture() -> Vec<u8> {
        let mut raw = b"AS98\x1a".to_vec();
        for y in 0..48 {
            for x in 0..48 {
                raw.extend(
                    [if (12..36).contains(&x) && (10..30).contains(&y) {
                        20
                    } else {
                        255
                    }; 3],
                );
            }
        }
        raw.extend([0; 64]);
        raw
    }
    /// 027 037 103 104 105 106 109 110
    #[test]
    fn full_menu_navigation_all_old_files() {
        let mut d = Desk::new();
        let dst = d.a.p.output("WORK").unwrap();
        for (name, data) in [
            ("WORK.PXP", b"000020 AutoStitch PXP".to_vec()),
            ("WORK.PFD", old_picture()),
            ("WORK.DST", dst.clone()),
            ("A01.DST", dst.clone()),
        ] {
            fs::write(d.file(name), data).unwrap();
        }
        fs::create_dir(d.file("letters")).unwrap();
        for (k, name) in ["山", "U+6D77"].iter().enumerate() {
            letter(&d.file(&format!("letters/{name}.DST")), k as i32 * 5);
        }
        d.go("物件");
        d.go("舊檔與字庫轉入");
        let (pxp, pfd, work, other) = (
            d.file("WORK.PXP"),
            d.file("WORK.PFD"),
            d.file("WORK.DST"),
            d.file("A01.DST"),
        );
        // By shape.
        answer(&[pfd.clone()]);
        answer(&[work.clone(), other.clone()]);
        d.go("舊檔與 DST 圖形核對");
        d.until("comparison", |r| r.visible("加入目前作品", false).is_some());
        let n = d.a.p.layers.len();
        d.starts("已核對此作品");
        d.go("加入目前作品");
        assert_eq!(d.a.p.layers.len(), n + 1, "{}", d.status());
        d.go("物件");
        d.go("PFD 縮圖與備用描圖");
        d.with("查看縮圖與描圖預覽", &[pfd.clone()]);
        d.until("thumbnail trace", |r| {
            r.a.ctl.trace.is_some() && r.a.bench.tracing.is_none()
        });
        d.a.ctl.trace = None;
        d.idle(2);
        // By name.
        d.go("物件");
        let n = d.a.p.layers.len();
        answer(&[pxp.clone()]);
        d.with("配對舊檔與 DST", &[work.clone()]);
        assert_eq!(d.a.p.layers.len(), n + 1, "{}", d.status());
        d.go("物件");
        answer(&[pxp.clone(), work.clone()]);
        let zip = d.save("多檔配對與核對表 ZIP", "Review.zip");
        assert!(
            names(&zip).iter().any(|n| n.ends_with("Review.csv")),
            "{:?}",
            names(&zip)
        );
        d.go("不同檔名批次配對");
        d.save("另存配對表範例", "Pairs.csv");
        let table = d.file("mine.csv");
        fs::write(&table, "\u{feff}原始檔,DST\r\nWORK.PXP,A01.DST\r\n").unwrap();
        answer(&[table]);
        answer(&[pxp, other]);
        let zip = d.save("依配對表建立專案 ZIP", "Paired.zip");
        assert!(
            names(&zip).iter().any(|n| n.ends_with(".stitch")),
            "{:?}",
            names(&zip)
        );
        // Letters to a font, by file name and by table. Then both fonts in one.
        let letters = [d.file("letters/山.DST"), d.file("letters/U+6D77.DST")];
        answer(&letters);
        let font = d.save("多個 DST 轉字庫", "Alphabet.stitchfont");
        assert!(stitch_design::glyph::validate(&font));
        d.save("另存配字表範例", "Glyphs.csv");
        let table = d.file("glyphs.csv");
        fs::write(
            &table,
            "\u{feff}檔名,字元,基線mm,字寬%\r\n山.DST,山,0,100\r\nU+6D77.DST,星,0.5,90\r\n",
        )
        .unwrap();
        answer(&[table]);
        answer(&letters);
        let mapped = d.save("配字表與 DST 轉字庫", "Mapped.stitchfont");
        assert!(stitch_design::glyph::validate(&mapped));
        let (a, b) = (d.file("Alphabet.stitchfont"), d.file("Mapped.stitchfont"));
        d.with("合併兩份開放字庫", &[a, b]);
        d.go("山 · 主");
        d.starts("補充字庫「山」");
        let merged = d.save("另存合併字庫", "Merged.stitchfont");
        assert!(stitch_design::glyph::coverage(&merged, "山海星").is_ok());
        d.a.bench.merge = None;
        d.idle(2);
        // One sheet of letters.
        let mut pts = vec![];
        for k in 0..2 {
            pts.extend((0..12).map(|i| Point::new(k * 100 + i * 6, (i % 2) * 50, Kind::Sew)));
            pts.push(Point::new(k * 100 + 66, 50, Kind::Color));
        }
        pts.pop();
        d.a.p.layers = vec![Layer::new("字樣", pts)];
        d.a.p.sync_colors();
        d.a.chosen = 0;
        d.a.desk.multi.clear();
        d.go("整張字樣轉字庫");
        assert!(d.a.bench.review.is_some(), "{}", d.status());
        d.go("例如　山海工坊");
        d.type_in("山海");
        let font = d.save("建立 .stitchfont 字庫", "Sampler.stitchfont");
        // The new font writes text.
        let file = d.file("Sampler.stitchfont");
        assert!(stitch_design::glyph::validate(&font));
        d.a.bench.review = None;
        d.fresh();
        d.go("文字");
        d.go("字型");
        d.with("外加字型", &[file]);
        d.a.text = "海山".into();
        d.a.work.draft = true;
        d.go("＋  加入文字物件");
        d.ok();
        assert_eq!(d.a.p.layers.len(), 1, "{}", d.status());
        // A font made from named objects.
        d.go("物件");
        d.go("自建針跡字庫");
        d.a.p.layers[0].name = "春".into();
        let mine = d.save("匯出字庫", "My.stitchfont");
        assert!(stitch_design::glyph::validate(&mine));
    }
    /// 107 117 118 119 121 122 123 124 125
    #[test]
    fn full_menu_navigation_all_windows() {
        let mut d = Desk::new();
        // Work library: folder, search, favourite, open.
        let (one, two) = (d.file("甲.stitch"), d.file("乙.DST"));
        fs::write(&one, d.a.p.checked_package(false).unwrap()).unwrap();
        fs::write(&two, d.a.p.output("SECOND").unwrap()).unwrap();
        d.a.saved = d.a.p.clone();
        d.menu("檔案", "作品庫…");
        let dir = d.dir.path().to_path_buf();
        d.with("選擇資料夾…", &[dir]);
        d.until("cards", |r| {
            r.visible("甲.stitch", false).is_some() && r.visible("乙.DST", false).is_some()
        });
        d.go("收藏");
        d.go("資料夾");
        d.until("cards again", |r| r.visible("匯入", false).is_some());
        d.go("匯入");
        d.idle(3);
        assert!(d.a.p.layers[0].original.is_some(), "{}", d.status());
        // Several pieces in one hoop.
        d.a.p.layers = vec![square(40, 0)];
        d.a.p.hoop = [120., 120.];
        d.a.p.sync_colors();
        d.a.saved = d.a.p.clone();
        d.menu("檔案", "多件同框…");
        d.until("layout", |r| r.visible("套用 4 件", false).is_some());
        d.idle(30);
        d.until("checked layout", |r| {
            r.click("套用 4 件", false);
            !r.a.nest.open
        });
        assert_eq!(d.a.p.layers.len(), 4, "{}", d.status());
        d.command(Key::Z);
        assert_eq!(d.a.p.layers.len(), 1);
        // A quote that can be printed.
        d.menu("檔案", "估價與工單…");
        d.go("按千針計費");
        d.go("按件計費");
        let page = d.file("quote.html");
        d.with("另存可列印工單 · HTML", &[page.clone()]);
        assert!(
            fs::read_to_string(&page).unwrap().contains("應收"),
            "{}",
            d.status()
        );
        d.go("關閉");
        // Finished look: every mode and every export.
        d.go("預覽");
        d.until("preview", |r| r.visible("立體繡線", false).is_some());
        for mode in ["密度圖", "針跡", "成衣套圖", "立體繡線"] {
            d.go(mode);
            d.idle(5);
        }
        let photo = d.file("shirt.png");
        picture(&photo);
        d.go("成衣套圖");
        d.with("選擇照片…", &[photo]);
        d.go("立體繡線");
        for (label, name) in [("另存成品 PNG", "a.png"), ("透明背景 PNG", "b.png")] {
            d.until(label, |r| r.visible(label, false).is_some());
            let to = d.file(name);
            d.with(label, &[to.clone()]);
            d.until(name, |_| to.is_file());
            d.until("export end", |r| {
                r.visible("已另存", true).is_some() || !to.as_os_str().is_empty()
            });
            assert!(image::open(&to).is_ok(), "{name}");
        }
        d.go("返回編輯");
        // The names of fonts side by side.
        d.fresh();
        d.go("文字");
        d.a.text = "山海".into();
        d.a.work.draft = true;
        d.idle(2);
        let otf = d.file("Mine.otf");
        fs::write(&otf, FONT).unwrap();
        d.go("比較字型與試排");
        d.with("加入字型檔", &[otf]);
        d.until("font samples", |r| {
            r.visible("加入文字物件", false).is_some()
        });
        d.idle(20);
        d.go("加入文字物件");
        d.idle(3);
        assert_eq!(d.a.p.layers.len(), 1, "{}", d.status());
        d.menu("說明", "練習 · 30 筆校稿");
        if d.visible("捨棄並繼續", false).is_some() {
            d.go("捨棄並繼續");
        }
        assert_eq!(d.a.p.rows.len(), 30);
        d.menu("說明", "練習 · 山海弧字");
        if d.visible("捨棄並繼續", false).is_some() {
            d.go("捨棄並繼續");
        }
        assert!(d.a.p.rows.is_empty() && !d.a.p.layers.is_empty());
        d.menu("說明", "關於與隱私…");
        assert!(d.visible("GPL-3.0-only", true).is_some());
    }
    /// 008 009 010 011 012 013 014 015 016 017 018
    #[test]
    fn full_menu_navigation_all_arranging() {
        let mut d = Desk::new();
        d.a.p.layers = vec![square(20, -200), square(30, 0), square(40, 150)];
        d.a.p.layers[1].y = 100;
        d.a.p.sync_colors();
        d.a.chosen = 0;
        d.go("物件");
        d.command(Key::A);
        assert_eq!(d.a.selected().len(), 3);
        // Moving an object by hand is one step, and undo brings it back exactly.
        d.key(Key::Escape, Modifiers::default());
        d.a.desk.multi.clear();
        d.a.nav.fit = true;
        d.idle(3);
        let (old, steps) = (d.a.p.clone(), d.a.history.len());
        let at = on_object(&mut d, 1);
        d.drag(at, at + vec2(60., 25.));
        assert!(
            d.a.p.layers[1].x > 0 && d.a.p.layers[1].y < 100,
            "{}",
            d.status()
        );
        assert_eq!(d.a.history.len(), steps + 1);
        d.command(Key::Z);
        assert!(d.a.p == old);
        // All six ways to line up, from the menu in the toolbar.
        let before = d.a.p.clone();
        for n in 0..6 {
            d.a.p = before.clone();
            d.a.desk.multi = (0..3).collect();
            d.a.align(n);
            d.ok();
            assert!(d.a.p != before, "align {n}");
            let bx: Vec<_> = (0..3).map(|i| d.a.p.sewn_box(&[i]).unwrap()).collect();
            let at = |b: &[i32; 4]| [b[0], b[2], b[3], b[1], b[0] + b[2], b[1] + b[3]][n];
            assert!(
                bx.iter().all(|b| (at(b) - at(&bx[0])).abs() <= 2),
                "align {n} {bx:?}"
            );
        }
        d.a.p = before.clone();
        d.a.desk.multi = (0..3).collect();
        d.go("物件");
        d.command(Key::C);
        d.frame(vec![Event::Copy]);
        d.frame(vec![Event::Paste("Stitch Design · 物件".into())]);
        d.idle(2);
        assert_eq!(d.a.p.layers.len(), 6, "{}", d.status());
        d.key(Key::Delete, Modifiers::default());
        assert_eq!(d.a.p.layers.len(), 3, "{}", d.status());
        d.go("選取…");
        d.go("全部");
        assert_eq!(d.a.selected().len(), 3);
        // Sizes: numbers, trial, and the tools that fit a design into a field.
        d.a.desk.multi.clear();
        d.a.chosen = 2;
        d.go("尺寸");
        d.set("寬", "20");
        d.go("先看針數變化");
        d.until("trial", |r| r.visible("確認套用，可復原", false).is_some());
        d.go("確認套用，可復原");
        let b = d.a.p.sewn_box(&[2]).unwrap();
        assert!((b[2] - b[0] - 200).abs() <= 4, "{b:?}");
        d.a.p.layers = vec![square(40, 0)];
        d.a.p.sync_colors();
        d.go("放入指定範圍");
        d.set("四邊各留", "5");
        d.go("取繡框尺寸");
        d.go("試算放入範圍");
        d.until("fit", |r| r.visible("確認套用，可復原", false).is_some());
        d.go("確認套用，可復原");
        d.ok();
        for what in ["比較原角與左轉 90°", "比較 12 個角度", "逐度細找"] {
            d.go(what);
            d.until(what, |r| r.visible("確認套用，可復原", false).is_some());
            d.key(Key::Escape, Modifiers::default());
            assert!(d.a.bench.review.is_none(), "{what}");
        }
        d.go("重算向量與走線");
        d.go("按來源重算，針跡自動分針");
        d.set("寬", "30");
        d.go("套用尺寸與角度");
        d.ok();
    }
    /// 036 111 112 115 126 127 128
    #[test]
    fn full_menu_navigation_all_special_work() {
        let mut d = Desk::new();
        d.a.p.layers = vec![square(150, 0)];
        d.a.p.sync_colors();
        d.a.chosen = 0;
        d.go("尺寸");
        d.go("閉合線製作貼布");
        d.go("預覽貼布與裁片");
        d.until("applique", |r| {
            r.visible("確認套用，可復原", false).is_some()
        });
        let cut = d.save("另存裁片 SVG", "Cut.svg");
        assert!(String::from_utf8(cut).unwrap().contains("<svg"));
        d.go("確認套用，可復原");
        assert_eq!(d.a.p.layers.len(), 3);
        d.command(Key::Z);
        d.go("亮片定位輔助");
        d.go("試找無重疊間距");
        d.ok();
        for (label, name) in [
            ("輸出座標與重疊檢查 CSV", "Mounted.csv"),
            ("1:1 亮片紙樣 SVG", "Placement.svg"),
            ("目前單線設計座標 CSV", "Positions.csv"),
        ] {
            assert!(d.save(label, name).len() > 60, "{label}");
        }
        d.go("亮片定位輔助");
        // Two colours in one object become two objects.
        let mut pts: Vec<_> = (0..20)
            .map(|i| Point::new(i * 5, (i % 2) * 40, Kind::Sew))
            .collect();
        pts.push(Point::new(95, 40, Kind::Color));
        pts.extend((0..20).map(|i| Point::new(100 + i * 5, (i % 2) * 40, Kind::Sew)));
        d.a.p.layers = vec![Layer::new("兩色", pts)];
        d.a.p.sync_colors();
        d.a.chosen = 0;
        let old = stats(&d.a.p.planned(&d.a.p.layers).unwrap()).stitches;
        d.go("按色段拆成獨立物件");
        assert_eq!(d.a.p.layers.len(), 2, "{}", d.status());
        assert_eq!(stats(&d.a.p.planned(&d.a.p.layers).unwrap()).stitches, old);
    }

    /// 009 010 011 012 013 014 015 016: every button of the two bars on the canvas and the
    /// menu of the object list.
    #[test]
    fn full_menu_navigation_all_object_tools() {
        let mut d = Desk::new();
        d.a.p.layers = vec![square(20, -150), square(30, 0), square(40, 150)];
        for (i, l) in d.a.p.layers.iter_mut().enumerate() {
            l.name = format!("方塊{i}");
            l.reusable = i == 9;
        }
        d.a.p.sync_colors();
        d.a.chosen = 1;
        d.go("物件");
        d.idle(3);
        let start = d.a.p.clone();
        let order = |d: &Desk| {
            d.a.p
                .layers
                .iter()
                .map(|l| l.name.clone())
                .collect::<Vec<_>>()
        };
        d.tool(0);
        assert_eq!(d.a.p.layers.len(), 4, "{}", d.status());
        d.command(Key::Z);
        d.a.chosen = 1;
        d.tool(1);
        assert_eq!(order(&d), ["方塊1", "方塊0", "方塊2"]);
        d.command(Key::Z);
        d.a.chosen = 1;
        d.tool(2);
        assert_eq!(order(&d), ["方塊0", "方塊2", "方塊1"]);
        d.command(Key::Z);
        for n in 3..8 {
            d.a.p = start.clone();
            d.a.chosen = 2;
            d.tool(n);
            d.ok();
            assert!(d.a.p != start, "tool {n}");
            assert!(
                d.a.p.layers[..2] == start.layers[..2],
                "tool {n} changed another object"
            );
            if n == 7 {
                let b = d.a.p.sewn_box(&[2]).unwrap();
                assert!(
                    (b[0] + b[2]).abs() <= 2 && (b[1] + b[3]).abs() <= 2,
                    "{b:?}"
                );
            }
        }
        d.a.p = start.clone();
        d.a.chosen = 2;
        d.tool(8);
        assert!(d.a.p.layers[2].locked);
        d.key(Key::Delete, Modifiers::default());
        assert_eq!(d.a.p.layers.len(), 3, "a locked object stays");
        // The icons that need an unlocked object are off now, so unlock comes fourth.
        d.tool(3);
        assert!(!d.a.p.layers[2].locked);
        let sewn = d.output();
        d.tool(9);
        assert!(d.a.p.layers[2].hidden);
        assert_eq!(d.output(), sewn, "a hidden object is still sewn");
        d.tool(9);
        d.command(Key::A);
        d.tool(8);
        let g = d.a.p.layers[0].group;
        assert!(
            g != 0 && d.a.p.layers.iter().all(|l| l.group == g),
            "{}",
            d.status()
        );
        d.tool(8);
        assert!(d.a.p.layers.iter().all(|l| l.group == 0));
        d.tool(9);
        d.idle(2);
        d.key(Key::Escape, Modifiers::default());
        // The list: rename, order, lock and hide by the right button.
        d.a.p = start.clone();
        d.a.desk.multi.clear();
        d.a.chosen = 0;
        d.go("物件");
        let menu = |d: &mut Desk, name: &str, entry: &str| {
            let at = d.reveal(name, true).unwrap();
            d.right(at);
            d.go(entry);
            d.idle(2);
        };
        menu(&mut d, "01  方塊0", "移到最後");
        assert_eq!(order(&d), ["方塊1", "方塊2", "方塊0"]);
        menu(&mut d, "03  方塊0", "移到最前");
        assert_eq!(order(&d), ["方塊0", "方塊1", "方塊2"]);
        menu(&mut d, "02  方塊1", "鎖定物件");
        assert!(d.a.p.layers[1].locked);
        menu(&mut d, "02  方塊1", "解除鎖定");
        menu(&mut d, "02  方塊1", "僅在畫布隱藏 · 仍輸出");
        assert!(d.a.p.layers[1].hidden);
        d.go("全部顯示");
        assert!(!d.a.p.layers[1].hidden);
        menu(&mut d, "02  方塊1", "重新命名");
        let at = d.visible("重新命名第 2 件", false).unwrap();
        d.press(at + vec2(60., 24.));
        d.type_in("新名");
        d.go("確定");
        assert_eq!(d.a.p.layers[1].name, "新名");
        // Zoom and the other view buttons.
        d.a.nav.fit = true;
        d.idle(3);
        d.command(Key::Plus);
        assert!(d.a.zoom > 1.1);
        d.command(Key::Minus);
        assert!((d.a.zoom - 1.).abs() < 0.01);
        let bar = d.icons("100%");
        let (grid, hop) = (d.a.ctl.draw_grid, d.a.jumps);
        d.press(bar[0]);
        assert!(std::mem::take(&mut d.a.board.hand));
        d.press(bar[1]);
        d.press(bar[2]);
        d.press(bar[3]);
        assert!(d.a.ctl.draw_grid != grid && d.a.jumps != hop && d.a.ctl.light.is_some());
        d.right(bar[3]);
        assert!(d.a.ctl.light.is_none());
        d.press(bar[6]);
        assert!(d.a.zoom > 1.1);
    }
    /// 017 070 071 072 073 116: stitches of an old file without its source.
    #[test]
    fn full_menu_navigation_all_repairs() {
        let mut d = Desk::new();
        let mut v: Vec<_> = (0..60)
            .map(|i| Point::new(i * 4, (i % 2) * 40, Kind::Sew))
            .collect();
        v.push(Point::new(236, 40, Kind::Trim));
        v.push(Point::new(0, -60, Kind::Jump));
        for y in 0..12 {
            v.extend((0..=6).map(|x| {
                Point::new(
                    (if y % 2 == 0 { x } else { 6 - x }) * 20,
                    -60 - y * 5,
                    Kind::Sew,
                )
            }));
        }
        let file = d.file("OLD.DST");
        let bytes = encode(&v, "OLD", 4).unwrap();
        fs::write(&file, &bytes).unwrap();
        d.fresh();
        d.go("物件");
        d.with("匯入圖案或舊繡檔", &[file]);
        d.go("尺寸");
        if d.visible("重建落針段", false).is_none() {
            d.go("重建 DST");
        }
        let original = d.a.p.layers[0].points.clone();
        d.go("找下一段包針");
        assert!(d.status().contains("候選包針"), "{}", d.status());
        d.set("目標", "0.5");
        let svg = d.save("另存推估輪廓 SVG", "Outline.svg");
        assert!(String::from_utf8(svg).unwrap().contains("<path"));
        d.go("替換此段包針");
        assert!(d.a.p.layers[0].points != original, "{}", d.status());
        d.command(Key::Z);
        assert!(d.a.p.layers[0].points == original);
        d.go("找下一段包針");
        d.go("建立走線副本");
        d.ok();
        assert!(d.a.desk.drawing, "{}", d.status());
        d.go("完成走線");
        assert_eq!(d.a.p.layers.len(), 2);
        assert!(d.a.p.layers[0].points == original);
        d.a.p.layers.truncate(1);
        d.a.chosen = 0;
        d.a.p.sync_colors();
        d.go("尺寸");
        d.go("重建 DST");
        d.go("找下一段包針");
        d.go("原段編輯");
        d.ok();
        assert!(d.a.desk.patch.is_some(), "{}", d.status());
        d.go("取消繪製");
        d.go("尺寸");
        d.go("重建 DST");
        // The filled rows at the end of the file.
        d.a.bench.run = 2;
        d.idle(2);
        d.go("重建往返填繡");
        d.set("列距", "0.4");
        d.go("預覽填繡重排");
        assert!(d.a.bench.review.is_some(), "{}", d.status());
        d.key(Key::Escape, Modifiers::default());
        for all in ["多段包針一起重排", "多段填繡一起重排"] {
            d.go(all);
            assert!(d.a.bench.review.is_some(), "{all} {}", d.status());
            d.key(Key::Escape, Modifiers::default());
        }
        // Changed by hand, the file can be put back as it came.
        d.a.p.layers[0].points[3].x += 5;
        d.a.p.layers[0].modified = true;
        d.go("預覽還原原始 DST");
        d.go("確認套用，可復原");
        assert!(d.a.p.layers[0].points == original);
    }
    /// 086 087 088 089 090 091: every setting of the machine reaches the project.
    #[test]
    fn full_menu_navigation_all_machine_settings() {
        let mut d = Desk::new();
        d.go("輸出");
        d.go("機台設定");
        d.go("橢圓框");
        assert!(d.a.p.profile.oval);
        d.go("矩形框");
        d.go("安全內縮與框中心");
        d.set("內縮", "4");
        assert_eq!(d.a.p.profile.inset, 4.);
        d.go("安全內縮與框中心");
        d.set("每次剪線的連跳", "5");
        assert_eq!(d.a.p.trim, 5);
        d.go("備線與工時校正");
        for (k, v) in [
            ("布厚", "1.5"),
            ("耗損", "12"),
            ("線尾", "30"),
            ("準備", "100"),
            ("換件", "40"),
            ("效率", "80"),
        ] {
            d.set(k, v);
        }
        let c = &d.a.p.profile;
        assert_eq!(
            (
                c.fabric_mm,
                c.waste,
                c.tail_mm,
                c.setup_secs,
                c.exchange_secs,
                c.efficiency
            ),
            (1.5, 12., 30., 100., 40., 80.)
        );
        d.go("備線與工時校正");
        d.go("針距提示及時間估算");
        for (k, v) in [
            ("最短針距", "0.5"),
            ("最長針距", "9"),
            ("跳針距離", "8"),
            ("高速", "700"),
            ("慢速", "300"),
            ("剪線延時", "6"),
            ("換色延時", "9"),
        ] {
            d.set(k, v);
        }
        let c = &d.a.p.profile;
        assert_eq!(
            (c.min_stitch, c.max_stitch, c.jump, c.speed, c.slow),
            (0.5, 9., 8., 700, 300)
        );
        assert_eq!((c.trim_secs, c.change_secs), (6., 9.));
        d.go("針距提示及時間估算");
        d.go("樣張資料");
        d.set("色段上限", "12");
        d.set("連繡估算", "25");
        assert_eq!((d.a.p.profile.max_colors, d.a.p.profile.copies), (12, 25));
        d.go("檢查漏配與針位衝突");
        d.key(Key::Escape, Modifiers::default());
        assert!(d.a.p.profile.require_needles);
        assert!(
            d.visible("還有色段未指定針位", true).is_some(),
            "the output waits for the needles"
        );
        d.a.p.profile.title = "樣張".into();
        // All of it is kept in the saved project.
        let file = d.file("machine.stitch");
        answer(&[file.clone()]);
        d.command(Key::S);
        assert!(load(&file).profile == d.a.p.profile);
    }
    /// 006 007 119 124: snapshots, favourites and moving pictures.
    #[test]
    fn full_menu_navigation_all_copies() {
        let mut d = Desk::new();
        let dir = recovery::directory().unwrap();
        fs::create_dir_all(&dir).unwrap();
        let snap = dir.join("Recovery-functions.stitch");
        fs::write(&snap, d.a.p.checked_package(false).unwrap()).unwrap();
        d.a.saved = d.a.p.clone();
        answer(&[snap.clone()]);
        d.menu("檔案", "從復原資料夾開啟副本…");
        assert_eq!(left(), 0, "{}", d.status());
        assert!(
            d.a.unsaved() && d.a.work.path.is_none(),
            "a copy needs a new name"
        );
        d.a.work.restored = false;
        d.a.saved = d.a.p.clone();
        // The same snapshot from the library.
        d.menu("檔案", "作品庫…");
        d.go("異常復原");
        d.until("snapshot card", |r| {
            r.visible("Recovery-functions.stitch", false).is_some()
        });
        d.go("復原副本");
        d.idle(3);
        assert!(d.a.unsaved() && snap.is_file(), "{}", d.status());
        fs::remove_file(&snap).unwrap();
        let _ = fs::remove_dir(&dir);
        d.a.work.restored = false;
        d.a.saved = d.a.p.clone();
        // A favourite stays when the folder is closed.
        let one = d.file("最愛.stitch");
        fs::write(&one, d.a.p.checked_package(false).unwrap()).unwrap();
        d.menu("檔案", "作品庫…");
        let dir = d.dir.path().to_path_buf();
        d.with("選擇資料夾…", &[dir]);
        d.until("card", |r| r.visible("最愛.stitch", false).is_some());
        let row = d.visible("最愛.stitch", false).unwrap();
        let star = d
            .frame(vec![])
            .into_iter()
            .filter(|(s, _)| s == "收藏")
            .map(|v| v.1)
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap();
        assert!((star.y - row.y).abs() < 60.);
        d.press(star);
        assert!(d.visible("已收藏", false).is_some());
        d.go("收藏");
        d.until("favourites", |r| r.visible("最愛.stitch", false).is_some());
        d.go("最近使用");
        d.go("在此裝置保留最近使用紀錄");
        d.go("清除紀錄");
        d.key(Key::Escape, Modifiers::default());
        // The sewing as a film, in both formats.
        d.go("預覽");
        d.until("preview", |r| r.visible("立體繡線", false).is_some());
        d.go("立體繡線");
        d.set("繡製時間", "2");
        for (label, name) in [("匯出 GIF", "film.gif"), ("匯出 MP4", "film.mp4")] {
            d.until(label, |r| r.visible(label, false).is_some());
            d.until("thread", |r| r.visible("正在", true).is_none());
            for _ in 0..40 {
                d.idle(1);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let to = d.file(name);
            d.with(label, &[to.clone()]);
            d.until(name, |r| to.is_file() && !r.a.status.text.contains("正在"));
            let data = fs::read(&to).unwrap();
            assert!(
                data.starts_with(b"GIF89a") || &data[4..8] == b"ftyp",
                "{name}"
            );
        }
    }
    /// 040 045 080 081 082: thread cards by the right button, and the tools of the proofs.
    #[test]
    fn full_menu_navigation_all_proof_tools() {
        let mut d = Desk::new();
        d.a.p.layers = two_colors();
        d.a.p.sync_colors();
        d.go("配線");
        d.go("品牌線卡與常用線庫");
        for (n, code) in [(0, "K1"), (1, "K2")] {
            d.a.desk.slot = n;
            d.a.p.layers[n].inks[0].code = code.into();
            d.a.p.layers[n].inks[0].brand = "牌".into();
            d.go("收藏此線");
        }
        let codes = |d: &Desk| {
            d.a.desk
                .chart
                .iter()
                .map(|s| s.code.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(codes(&d), ["K1", "K2"]);
        for (entry, want) in [
            ("往後", vec!["K2", "K1"]),
            ("往前", vec!["K1", "K2"]),
            ("刪除收藏", vec!["K2"]),
        ] {
            let at = d
                .frame(vec![])
                .into_iter()
                .zip(d.clipped.clone())
                .filter(|((s, _), out)| !out && s.starts_with("牌 K1"))
                .map(|v| v.0.1)
                .max_by(|a, b| a.y.total_cmp(&b.y));
            let at = at
                .or_else(|| d.reveal("牌 K1", true))
                .expect("the card of K1");
            d.right(at);
            d.go(entry);
            d.idle(2);
            assert_eq!(codes(&d), want, "{entry}");
        }
        // Ten names, two of them wrong.
        d.fresh();
        d.go("批次");
        d.a.p.rows = (0..10)
            .map(|i| Row {
                code: format!("P{i:03}"),
                name: if i % 5 == 4 {
                    "\u{10FFFF}".into()
                } else {
                    "山海".into()
                },
                selected: true,
                ..Default::default()
            })
            .collect();
        d.go("檢查每一件");
        d.until("check", |r| r.a.ctl.job.is_none());
        d.go("只勾選通過的");
        assert_eq!(d.a.p.rows.iter().filter(|r| r.selected).count(), 8);
        d.go("下一筆待修");
        assert_eq!(d.a.work.proof.active, Some(4));
        d.go("調整這 8 筆…");
        d.go("字高");
        d.go("套用調整");
        assert!(d.status().contains("已調整 8 筆"), "{}", d.status());
        d.go("姓名後加編號");
        d.go("姓名繡線與針位");
        d.idle(2);
        // One name after another in the gallery.
        d.a.work.proof.gallery = true;
        d.until("thumbnails", |r| r.visible("正在試排…", false).is_none());
        d.go("檢查每一件");
        d.until("second check", |r| r.a.ctl.job.is_none());
        d.go("下一筆待修");
    }

    /// 029 036: the stitch page shows how each shape is sewn and keeps to its colour.
    #[test]
    fn full_menu_navigation_all_stitch_settings() {
        let mut d = Desk::new();
        let mut l = Layer::svg("圖", ART.into()).unwrap();
        let style = stitch_design::model::Style {
            spacing: 0.7,
            angle: 30,
            pull: 0.4,
            ..Default::default()
        };
        l = l
            .digitize(1, &Default::default(), &style, [48, 96, 192])
            .unwrap();
        d.a.p.layers = vec![l, square(30, 250)];
        d.a.p.sync_colors();
        d.a.chosen = 0;
        d.go("針法");
        d.idle(3);
        assert_eq!(d.a.ctl.swatch, [192, 48, 48]);
        d.a.ctl.shape = 1;
        d.idle(2);
        let s = d.a.bench.style.clone();
        assert_eq!((s.spacing, s.angle, s.pull), (0.7, 30, 0.4));
        assert_eq!(d.a.ctl.swatch, [48, 96, 192]);
        assert!(d.reveal("0.70 mm", false).is_some());
        assert!(
            d.reveal("-30°", false).is_some(),
            "left is positive: {:?}",
            d.frame(vec![])
        );
        // Applying without a change is no change, and adds no stop.
        let stops = |d: &Desk| stats(&d.a.p.planned(&d.a.p.layers).unwrap()).changes;
        let (old, n) = (d.output(), stops(&d));
        d.go("套用針法");
        d.ok();
        assert_eq!((d.output(), stops(&d)), (old, n), "{}", d.status());
        // Turning to the left is a positive number here.
        d.set("走向", "45");
        assert_eq!(d.a.bench.style.angle, -45);
        d.go("套用針法");
        d.ok();
        let m = d.a.p.layers[0].method(1).unwrap();
        assert_eq!((m.style.angle, m.style.spacing), (-45, 0.7));
        assert_eq!(stops(&d), n);
        let other = d.a.p.layers[0].method(0).unwrap();
        assert_eq!(other.style.angle, 0, "the other shape stays");
        // A new size keeps the gap between rows unless it is switched off.
        assert!(d.a.bench.density);
    }

    /// 018 029 111 112: direction, end points and cuts on the canvas.
    #[test]
    fn full_menu_navigation_all_canvas_tools() {
        let art = || {
            let mut d = Desk::new();
            d.a.p.hoop = [60., 40.];
            d.a.p.layers = vec![Layer::svg("圖", ART.into()).unwrap()];
            d.a.p.sync_colors();
            d.a.chosen = 0;
            d.go("尺寸");
            d.a.nav.fit = true;
            d.idle(3);
            d
        };
        let grips = |d: &mut Desk, r: f32| -> Vec<Pos2> {
            d.idle(2);
            d.rings.iter().filter(|g| g.1 == r).map(|g| g.0).collect()
        };
        let angle = |d: &Desk, i| d.a.p.layers[0].method(i).unwrap().style.angle;
        let mut d = art();
        let start = d.output();
        // 走向: the handle turns the rows, and one undo brings everything back.
        d.tool(8);
        assert_eq!(d.a.desk.design, 2, "the stitch page opens beside it");
        let h = grips(&mut d, 7.);
        assert_eq!(h.len(), 2);
        let mid = h[0] + (h[1] - h[0]) * 0.5;
        let steps = d.a.history.len();
        d.drag(h[1], mid + vec2(60., -60.));
        d.ok();
        assert_eq!((angle(&d, 0), angle(&d, 1)), (-45, 0), "{}", d.status());
        assert_eq!(d.a.history.len(), steps + 1);
        assert_eq!(d.a.bench.style.angle, -45, "the page shows the new angle");
        d.command(Key::Z);
        assert_eq!(d.output(), start);
        // A line drawn anywhere gives the direction. Shift keeps to steps of 15°.
        d.r.modifiers = Modifiers::SHIFT;
        d.drag(mid + vec2(-3., 40.), mid + vec2(3., -60.));
        d.r.modifiers = Modifiers::default();
        assert_eq!(angle(&d, 0), 90, "{}", d.status());
        // The point in the middle bends the rows, a right click straightens them.
        let bow = grips(&mut d, 4.5);
        assert_eq!(bow.len(), 1);
        d.drag(bow[0], bow[0] + vec2(30., 0.));
        d.ok();
        assert!(d.a.p.layers[0].method(0).unwrap().curved);
        let bent = grips(&mut d, 7.);
        assert_eq!(bent.len(), 3);
        d.right(bent[1]);
        assert!(!d.a.p.layers[0].method(0).unwrap().curved);
        let bow = grips(&mut d, 4.5);
        d.drag(bow[0], bow[0] + vec2(30., 0.));
        d.go("拉直");
        assert!(!d.a.p.layers[0].method(0).unwrap().curved);
        // Escape gives up a drag first and then closes the tool.
        let old = d.output();
        let h = grips(&mut d, 7.);
        d.frame(vec![Event::PointerMoved(h[0])]);
        d.button(h[0], PointerButton::Primary, true);
        for k in 1..6 {
            d.frame(vec![Event::PointerMoved(h[0] + vec2(12. * k as f32, 0.))]);
        }
        assert_ne!(d.output(), old, "stitches follow while dragging");
        d.key(Key::Escape, Modifiers::default());
        d.button(h[0] + vec2(60., 0.), PointerButton::Primary, false);
        d.idle(2);
        assert_eq!(d.output(), old);
        assert!(d.a.bench.aid.tool != aid::Tool::Off);
        d.key(Key::Escape, Modifiers::default());
        assert!(d.a.bench.aid.tool == aid::Tool::Off);

        // A locked object says why nothing opens.
        d.a.p.layers[0].locked = true;
        d.a.take(aid::Tool::Aim);
        assert!(d.a.bench.aid.tool == aid::Tool::Off && d.status().contains("鎖定"));

        // 起收針: dragging moves the first and the last needle point.
        let mut d = art();
        d.tool(9);
        let sewn = |d: &Desk, last: bool| {
            let v = &d.a.p.layers[0].points;
            let cut = v.iter().position(|p| p.op == Kind::Color).unwrap();
            let mut v = v[..cut].iter().filter(|p| p.op == Kind::Sew);
            let p = if last { v.next_back() } else { v.next() }.unwrap();
            (p.x, p.y)
        };
        d.tool(8);
        let h = grips(&mut d, 7.);
        let mid = h[0] + (h[1] - h[0]) * 0.5;
        d.tool(9);
        for (name, last) in [("起", false), ("收", true)] {
            for side in [-1_f32, 1.] {
                let at = d.visible(name, false).unwrap();
                d.drag(at, mid + vec2(0., 150. * side));
                d.ok();
                let (_, y) = sewn(&d, last);
                assert!(y as f32 * side < -45., "{name} {side} {y} · {}", d.status());
            }
        }
        // Another shape shows its own ends.
        // The handle stands 24 points beyond the half width of 3 mm.
        let mm = ((h[1].x - h[0].x) / 2. - 24.) / 3.;
        d.press(mid + vec2(20. * mm, 0.));
        assert_eq!(d.a.ctl.shape, 1, "{}", d.status());
        let at = d.visible("收", false).unwrap();
        assert!(at.x > mid.x + 16. * mm, "{at:?} {mid:?}");
        d.press(mid);
        assert_eq!(d.a.ctl.shape, 0);
        d.go("恢復自動");
        let m = d.a.p.layers[0].faces().unwrap();
        assert!(m[0].start.is_none() && m[0].end.is_none());
        d.go("完成");

        // 切割: a line across one shape leaves the other alone.
        d.tool(10);
        d.drag(mid - vec2(70., 0.), mid - vec2(50., 0.));
        assert!(d.status().contains("沒有切開"), "{}", d.status());
        assert_eq!(d.a.p.layers[0].doc().unwrap().shapes.len(), 2);
        let steps = d.a.history.len();
        d.drag(mid - vec2(70., 0.), mid + vec2(70., 0.));
        d.ok();
        assert_eq!(d.a.p.layers[0].doc().unwrap().shapes.len(), 3);
        assert_eq!(d.a.history.len(), steps + 1);
        // Each piece can be picked and given its own direction.
        d.tool(8);
        d.press(mid + vec2(0., 30.));
        let lower = d.a.ctl.shape;
        d.press(mid - vec2(0., 30.));
        assert_ne!(d.a.ctl.shape, lower);
        let h = grips(&mut d, 7.);
        let own = h[0] + (h[1] - h[0]) * 0.5;
        d.drag(h[1], own + vec2(60., 60.));
        let (i, other) = (d.a.ctl.shape, lower);
        assert_eq!((angle(&d, i), angle(&d, other)), (45, 0));
        d.command(Key::Z);
        d.command(Key::Z);
        assert_eq!(d.a.p.layers[0].doc().unwrap().shapes.len(), 2);

        // 文字: the direction keeps the text editable, the other tools ask first.
        let mut d = Desk::new();
        d.a.p.layers = vec![lettering("山", &d.a.p.style, TC).unwrap()];
        d.a.p.sync_colors();
        d.a.chosen = 0;
        d.idle(3);
        d.tool(8);
        let h = grips(&mut d, 7.);
        let mid = h[0] + (h[1] - h[0]) * 0.5;
        d.drag(h[1], mid + vec2(70., 0.));
        d.ok();
        let (text, style) = d.a.p.layers[0].recipe.clone().unwrap();
        assert_eq!((text.as_str(), style.angle), ("山", 0), "{}", d.status());
        d.tool(10);
        let old = d.output();
        d.drag(mid - vec2(120., 0.), mid + vec2(120., 0.));
        assert_eq!(d.output(), old, "not before it is agreed to");
        d.go("同意");
        d.drag(mid - vec2(120., 0.), mid + vec2(120., 0.));
        d.ok();
        assert!(d.a.p.layers[0].recipe.is_none(), "{}", d.status());
        assert_ne!(d.output(), old);
    }
}

//! Desktop actions after the native file picker returns.
use super::*;
use std::fs;
use stitch_design::transfer::{bundle, open_pair, source_for, verify_copy};

#[test]
fn lettering_edit_save_reopen_and_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("春日.校服.v1.2.stitch");
    let mut app = Studio::new();
    app.text = "春日".into();
    app.add_text();
    app.p.sync_colors();
    assert_eq!(app.p.layers.len(), 1);
    app.save_to(&path, false);
    assert!(!app.unsaved());
    app.p.layers[0].y += 20;
    app.save_to(&path, false);
    assert!(!app.unsaved());

    let mut opened = Studio::new();
    opened.open_loaded(Project::load(&path));
    assert!(opened.p == app.p);
    assert!(!opened.unsaved());
    let invalid = dir.path().join("損壞.stitch");
    fs::write(&invalid, b"not an archive")?;
    opened.open_loaded(Project::load(&invalid));
    assert_eq!(opened.status.tone, Tone::Fail);
    assert!(opened.p == app.p);
    check_delivery(&mut opened, dir.path(), &path)?;
    Ok(())
}

fn check_delivery(app: &mut Studio, dir: &std::path::Path, source: &std::path::Path) -> Result<()> {
    let code = app.code.clone();
    let dst = dir.join(format!("{code}.DST"));
    app.export_to(dir);
    assert_eq!(app.status.tone, Tone::Done, "{}", &*app.status);
    assert_eq!(app.work.delivery.as_ref(), Some(&dst));
    app.check_dst(&dst);
    assert_eq!(app.status.tone, Tone::Done);
    let bytes = fs::read(&dst)?;
    println!("{}", verify_copy(&app.p, &code, &bytes)?);
    assert!(source_for(&dst, source)? == app.p);
    let zip = dir.join("原稿.zip");
    fs::write(&zip, bundle(&app.p, &code)?)?;
    assert_eq!(open_pair(&zip)?.output(&code)?, bytes);
    app.export_to(dir);
    assert!(app.status.contains("未重複寫入"));
    app.p.layers[0].x += 10;
    assert_ne!(app.p.output(&code)?, bytes);
    app.export_to(dir);
    assert_eq!(app.status.tone, Tone::Fail);
    assert!(app.work.delivery.is_none());
    assert_eq!(fs::read(&dst)?, bytes);
    Ok(())
}

#[test]
fn object_shortcuts_ignore_external_text() {
    let mut app = Studio::new();
    app.text = "山".into();
    app.add_text();
    let ctx = eg::Context::default();
    let mut send = |event| {
        let output = ctx.run(
            eg::RawInput {
                events: vec![event],
                ..Default::default()
            },
            |ctx| app.object_clipboard(ctx),
        );
        (app.p.layers.len(), output.platform_output.commands)
    };
    let (_, commands) = send(Event::Copy);
    let eg::OutputCommand::CopyText(label) = &commands[0] else {
        panic!()
    };
    assert_eq!(send(Event::Paste("一般文字".into())).0, 1);
    assert_eq!(send(Event::Paste(label.clone())).0, 2);
    assert_eq!(send(Event::Cut).0, 1);
    assert_eq!(send(Event::Paste(label.clone())).0, 2);
}

#[test]
#[ignore = "requires a snapshot from the manual two-arrow crash scenario"]
fn recovered_desktop_delivery() -> Result<()> {
    let path = PathBuf::from(std::env::var("STITCH_QA_RECOVERED")?);
    let mut app = Studio::new();
    app.open_loaded(Project::load(&path));
    assert_eq!(app.p.layers.len(), 2);
    assert_eq!((app.p.layers[1].x, app.p.layers[1].y), (10, -10));
    let dir = tempfile::tempdir()?;
    check_delivery(&mut app, dir.path(), &path)
}

#[test]
fn command_released_in_same_frame_still_undoes() {
    let mut app = Studio::new();
    app.add_text();
    assert_eq!(app.p.layers.len(), 1);
    let ctx = eg::Context::default();
    setup(&ctx);
    let raw = RawInput {
        events: [true, false]
            .into_iter()
            .map(|pressed| Event::Key {
                key: Key::Z,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers {
                    command: pressed,
                    ..Default::default()
                },
            })
            .collect(),
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| app.top(ctx));
    assert!(app.p.layers.is_empty());
}

#[test]
fn shift_command_z_only_redoes() {
    let mut app = Studio::new();
    app.add_text();
    app.add_text();
    let ctx = eg::Context::default();
    setup(&ctx);
    for (shift, count) in [(true, 2), (false, 1), (true, 2)] {
        let raw = RawInput {
            events: [true, false]
                .into_iter()
                .map(|pressed| Event::Key {
                    key: Key::Z,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers {
                        command: true,
                        shift,
                        ..Default::default()
                    },
                })
                .collect(),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| app.top(ctx));
        assert_eq!(app.p.layers.len(), count);
    }
}

#[test]
fn color_to_needle_and_middle_pan_do_not_edit() {
    let mut app = Studio::new();
    app.add_text();
    app.p.sync_colors();
    let points = app.flow(false);
    let v = points.as_ref().as_ref().unwrap();
    app.switch_page(3, None);
    app.switch_page(2, None);
    let slot = app.work.inspect_slot.take().unwrap();
    app.inspect_color(v, slot);
    assert_eq!(v[app.ctl.hotspot.unwrap()].op, Kind::Sew);
    assert!(!app.ctl.automatic);
    let before = app.p.clone();
    let ctx = eg::Context::default();
    setup(&ctx);
    let a = pos2(295., 210.);
    let b = a + vec2(60., 20.);
    let middle = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Middle,
        pressed,
        modifiers: Modifiers::default(),
    };
    for events in [
        vec![],
        vec![Event::PointerMoved(a), middle(a, true)],
        vec![Event::PointerMoved(b)],
        vec![middle(b, false)],
    ] {
        let raw = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600., 480.))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| app.canvas(ui, v));
        });
    }
    assert!(app.p == before);
    assert_eq!(app.pan, b - a);
}

#[test]
fn batch_progress_reopen_does_not_duplicate_files() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let output = tmp.path().join("機台");
    fs::create_dir(&output)?;
    let p = Project {
        rows: (0..30)
            .map(|i| Row {
                code: format!("B{i:07}"),
                name: if i < 2 { String::new() } else { "山".into() },
                selected: true,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let send = |p, strict, tag: &str| -> Result<Project> {
        let saved = tmp.path().join(format!("{tag}.stitch"));
        let job = Job::start(p, None, strict, Some((output.clone(), saved.clone())));
        loop {
            if let Update::Finished(p, _) =
                job.rx.recv_timeout(std::time::Duration::from_secs(20))?
            {
                let loaded = Project::load(&saved)?;
                assert_eq!(
                    p.rows.iter().filter(|r| r.done).count(),
                    loaded.rows.iter().filter(|r| r.done).count()
                );
                return Ok(loaded);
            }
        }
    };
    let stopped = send(p, true, "整批暫停")?;
    assert_eq!(fs::read_dir(&output)?.count(), 0);
    let progress = send(stopped, false, "略過異常")?;
    assert_eq!(progress.rows.iter().filter(|r| r.done).count(), 28);
    assert_eq!(fs::read_dir(&output)?.count(), 28);
    let resumed = send(progress, false, "續送")?;
    assert_eq!(resumed.rows.iter().filter(|r| r.done).count(), 28);
    assert_eq!(fs::read_dir(&output)?.count(), 28);
    Ok(())
}

#[test]
fn opening_a_batch_preserves_validation_and_starts_an_independent_history() -> Result<()> {
    let mut app = Studio::new();
    app.open_example(false);
    let before = app.revision;
    let batch = Project::from_package(include_bytes!("../assets/examples/batch.stitch"))?;
    let reports: Vec<_> = batch.rows.iter().map(|r| r.issue.clone()).collect();
    assert_eq!(reports.iter().filter(|s| !s.is_empty()).count(), 30);
    app.open_loaded(Ok(batch));
    app.finish_edits(before, false);
    assert!(
        !app.unsaved(),
        "opening a validated roster must not change it"
    );
    assert!(app.p.rows.iter().map(|r| &r.issue).eq(reports.iter()));
    assert!(app.history.is_empty() && app.redo.is_empty());
    // A real edit still invalidates old checks, retaining held and completed rows.
    let before = app.revision;
    app.checkpoint();
    app.p.hoop[0] += 1.;
    app.finish_edits(before, false);
    assert!(app.unsaved());
    assert!(
        app.p
            .rows
            .iter()
            .zip(reports)
            .all(|(r, s)| if r.hold || r.done {
                r.issue == s
            } else {
                r.issue.is_empty()
            })
    );
    assert_eq!(app.history.len(), 1);
    app.open_loaded(Err(anyhow::anyhow!("broken")));
    assert!(app.unsaved() && app.history.len() == 1);
    Ok(())
}

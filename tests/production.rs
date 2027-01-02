use stitch_design::{dst::*, model::*, production::*, sheet};
fn line(start: i32) -> Layer {
    Line {
        knots: vec![[start, 0], [start + 100, 0]],
        ..Default::default()
    }
    .build()
    .unwrap()
}
fn project() -> Project {
    let mut p = Project {
        layers: vec![line(0), line(140)],
        ..Default::default()
    };
    p.layers[1].color = true;
    p.sync_colors();
    p
}
#[test]
fn run_and_locks() {
    let mut pen = Line {
        knots: vec![[0, 0], [100, 0]],
        step: 2.,
        ..Default::default()
    };
    for (mode, expected) in [6, 16, 11, 6].into_iter().enumerate() {
        pen.mode = mode;
        let l = pen.build().unwrap();
        assert_eq!(stats(&l.points).stitches, expected);
        let bytes = encode(&l.points, "LINE", 4).unwrap();
        assert_eq!(read(&bytes).unwrap().points, expand(&l.points, 4).unwrap());
    }
    pen.mode = 0;
    pen.lock = 2;
    assert_eq!(stats(&pen.build().unwrap().points).stitches, 14);
    pen.knots.clear();
    assert!(pen.build().is_err());
}
#[test]
fn smooth_and_preset() {
    let mut pen = Line {
        knots: vec![[0, 0], [60, 50], [200, 0]],
        ..Default::default()
    };
    let a = pen.build().unwrap();
    pen.smooth = true;
    let b = pen.build().unwrap();
    assert_ne!(a.points, b.points);
    for [x, y] in &pen.knots {
        assert!(b.points.contains(&Point::new(*x, *y, Kind::Sew)));
    }
    let data = pen.preset().unwrap();
    let mut other = Line {
        knots: vec![[0, 1], [80, 33]],
        ..Default::default()
    };
    other.apply_preset(&data).unwrap();
    assert!(other.smooth);
    assert_eq!(other.knots, vec![[0, 1], [80, 33]]);
    for oval in [false, true] {
        let shape = Line::border(&a, 20, oval).unwrap();
        assert!(shape.closed);
        let v = shape.build().unwrap().points;
        assert_eq!(v[1], *v.last().unwrap());
    }
}
#[test]
fn policy_preserves_original() {
    let mut p = project();
    p.layers[1].color = false;
    p.layers[1].link = Link::Auto;
    let stat = |p: &Project| stats(&read(&p.output("TEST1").unwrap()).unwrap().points);
    // One cut between the objects and one before the frame goes home.
    assert_eq!(stat(&p).fours, 2);
    p.profile.min_trim = 5.;
    assert_eq!(stat(&p).fours, 1);
    p.layers[1].link = Link::Sew;
    assert!(stat(&p).stitches > 10);
    p.layers[1].color = true;
    assert_eq!(stat(&p).changes, 1);
    assert_eq!(stat(&p).fours, 2);
    p.layers[1].color = false;
    p.layers[1].original = Some(vec![]);
    assert_eq!(stat(&p).fours, 2);
}
#[test]
fn mirror_offset_and_preview() {
    let mut p = project();
    let original = p.output("M1").unwrap();
    p.profile.angle = 1;
    p.profile.center = true;
    p.profile.offset = [10, 0];
    let v = expand(&p.planned(&p.layers).unwrap(), p.trim).unwrap();
    let b = p.output("M1").unwrap();
    assert_ne!(b, original);
    assert_eq!(v, read(&b).unwrap().points);
    assert_eq!(stats(&v).end, (0, 0));
    assert_eq!(v.iter().find(|p| p.op == Kind::Sew).unwrap().y, -120);
    p.profile.mirror_x = true;
    assert_eq!(
        p.planned(&p.layers)
            .unwrap()
            .iter()
            .find(|p| p.op == Kind::Sew)
            .unwrap()
            .y,
        120
    );
    p.profile.offset[0] = 600;
    assert!(p.output("M1").is_err());
}
#[test]
fn thread_ownership_and_limits() {
    let mut p = project();
    let before = p.schedule(&p.layers);
    p.move_order(&[1, 0]).unwrap();
    assert_eq!(
        p.schedule(&p.layers),
        vec![before[1].clone(), before[0].clone()]
    );
    assert!(p.move_order(&[1, 1]).is_err());
    p.profile.require_needles = true;
    assert!(p.output("ID1").is_err());
    p.layers[0].inks[0].needle = 1;
    p.layers[1].inks[0].needle = 1;
    assert!(p.output("ID1").is_err());
    p.layers[1].inks[0].needle = 2;
    let raw = p.output("ID1").unwrap();
    p.layers[1].inks[0].rgb = [12, 34, 56];
    assert_eq!(raw, p.output("ID1").unwrap());
    p.profile.max_colors = 1;
    assert!(p.output("ID1").is_err());
}
#[test]
fn palette_and_sheet() {
    let mut p = project();
    let mut t = p.schedule(&p.layers);
    t[1].needle = 5;
    t[1].name = "<script>x</script>".into();
    t[1].code = "=1+1".into();
    t[1].material = "聚酯".into();
    let data = serde_json::to_vec(&t).unwrap();
    let chart = palette(&data).unwrap();
    assert_eq!(chart[1].needle, 0);
    assert_eq!(nearest(t[1].rgb, &chart), Some(1));
    assert!(palette(b"[]").is_err());
    p.profile.author = "<iframe>".into();
    let v = read(&p.output("SHEET").unwrap()).unwrap().points;
    let info = sheet::inspect(&v, 4, &p.profile);
    assert_eq!(info.sections.len(), 2);
    assert_eq!(info.sections[0].groups, 1);
    assert_eq!(
        info.sections.iter().map(|s| s.stitches).sum::<usize>(),
        stats(&v).stitches
    );
    let html =
        String::from_utf8(sheet::card(&v, &t, "SHEET", &p.profile, 4, p.hoop).unwrap()).unwrap();
    assert!(html.contains("聚酯") && !html.contains("<script>") && !html.contains("<iframe>"));
    let csv = String::from_utf8(sheet::thread_csv(&t, &info).unwrap()).unwrap();
    assert!(csv.contains("'=1+1"));
    let rows = String::from_utf8(sheet::stitch_csv(&v).unwrap()).unwrap();
    assert_eq!(rows.lines().count(), v.len() + 1);
}
#[test]
fn keep_profile_but_strip_personal_data() {
    let mut p = project();
    p.profile.author = "不應外流".into();
    p.layers[0].reusable = true;
    p.profile.angle = 3;
    p.batch_spool = Some(Spool::new(2));
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("圖樣.stitch");
    p.save(&save, false).unwrap();
    let copy = Project::load(&save).unwrap();
    assert_eq!(p.output("ONE").unwrap(), copy.output("ONE").unwrap());
    assert_eq!(copy.profile, p.profile);
    let share = dir.path().join("範本.stitchtemplate");
    p.save(&share, true).unwrap();
    let q = Project::load(&share).unwrap();
    assert_eq!(q.profile.angle, 3);
    assert!(
        q.layers[0].inks.is_empty()
            && q.profile.author.is_empty()
            && q.batch_spool.is_none()
            && q.layers[0].line.is_none()
    );
}
#[test]
fn name_order_and_constraints() {
    let mut p = project();
    let row = Row {
        name: "山".into(),
        code: "NAME".into(),
        ..Default::default()
    };
    let a = p.compose(&row, FONT).unwrap().0;
    assert_eq!(stats(&read(&a).unwrap().points).changes, 2);
    p.profile.batch_change = false;
    let b = p.compose(&row, FONT).unwrap().0;
    assert_eq!(stats(&read(&b).unwrap().points).changes, 1);
    p.profile.angle = 1;
    assert_ne!(p.compose(&row, FONT).unwrap().0, b);
    p.profile.max_colors = 1;
    assert!(p.compose(&row, FONT).is_err());
}

#[test]
fn source_lookup_tracks_expanded_moves() {
    let mut p = project();
    p.layers[0].x = 300;
    let v = expand(&route(&p.layers, &p.profile).unwrap(), p.trim).unwrap();
    // The moves to the first needle point belong to the object, trims and the way home to none.
    let lead = v.iter().take_while(|p| p.op == Kind::Jump).count();
    assert!((0..lead).all(|i| p.source_at(i) == Some((0, 0))));
    assert_eq!(p.source_at(lead), Some((0, 1)));
    let n = p.layers[0].points.len() + lead - 1;
    assert!((n..n + p.trim).all(|i| p.source_at(i).is_none()));
    assert!(p.source_at(v.len() - 1).is_none());
    for (i, a) in v.iter().enumerate().filter(|(_, p)| p.op == Kind::Sew) {
        let (j, k) = p.source_at(i).unwrap();
        let l = &p.layers[j];
        let b = l.points[k];
        assert_eq!((b.x + l.x, b.y + l.y), (a.x, a.y));
    }
}

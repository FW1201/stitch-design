use std::io::{Cursor, Read};
use stitch_design::{batch::*, dst::*, matching::*, model::*, production::*, repair::*, sheet};

fn band(y: i32) -> Layer {
    let mut v = vec![Point::new(-100, 0, Kind::Jump)];
    v.extend((0..51).map(|i| Point::new(-100 + i * 4, (i % 2) * 12, Kind::Sew)));
    let mut l = Layer::new("筆畫", v);
    l.y = y;
    l
}

#[test]
fn near_columns_use_world_coordinates_and_keep_original_indices() {
    let mut p = Project {
        layers: vec![band(26), band(10), band(26)],
        ..Default::default()
    };
    p.layers[0].locked = true;
    p.layers[2].hidden = true;
    let rs = candidates(&p.layers[1].points);
    let scan = |p: &Project| p.column_clearance(1, &rs, &[true]).unwrap();
    assert!(scan(&p).pairs.is_empty());
    p.layers[1] = p.layers[1]
        .refit_parts(&[(rs[0].clone(), [0., 1.])], Recipe::Width(0.2))
        .unwrap();
    let c = scan(&p);
    assert_eq!(c.pairs, vec![(0, 1, 0.2)]);
    assert_eq!(c.neighbors[0].layer, 0);
    assert_eq!(c.neighbors[0].range, rs[0]);
    assert!(
        p.column_clearance(1, &rs, &[false])
            .unwrap()
            .pairs
            .is_empty()
    );
    p.layers[0].x = 240;
    assert!(scan(&p).pairs.is_empty());
    p.layers[0].x = 0;
    p.layers[0].y = 24;
    assert_eq!(scan(&p).pairs[0].2, 0.);
    for t in &mut p.layers[0].points {
        (t.x, t.y) = (t.y, -t.x);
    }
    assert_eq!(scan(&p).pairs[0].2, 0.);
    assert!(p.column_clearance(1, &rs, &[]).is_err());
}

fn batch_project() -> Project {
    let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    let mut p = Project {
        layers: vec![band(0)],
        print_id: false,
        batch_spool: Some(Spool {
            needle: 4,
            ..stock[1].clone()
        }),
        ..Default::default()
    };
    p.layers[0].inks = vec![stock[0].clone()];
    p.sync_colors();
    p.profile.batch_change = true;
    p.rows = ["#EE1122", "#3344DD", "#EE1122", "#3344DD"]
        .iter()
        .enumerate()
        .map(|(i, c)| Row {
            code: format!("JOB{i}"),
            name: "山".into(),
            name_rgb: c.to_string(),
            selected: true,
            ..Default::default()
        })
        .collect();
    p
}
fn settings() -> OrderOptions {
    OrderOptions {
        stock: Some(rack(THREAD_SAMPLE.as_bytes()).unwrap()),
        rules: RackRules {
            fixed: true,
            material: true,
            weight: true,
        },
        stops: vec![(1, 0)],
        split: true,
        ..Default::default()
    }
}

#[test]
fn fixed_name_colors_group_orders_and_stop_at_actual_color_changes() {
    let mut p = batch_project();
    p.profile.title = "<demo &>".into();
    let before = p.clone();
    let mut opts = settings();
    opts.split = false;
    assert!(p.work_order(FONT, true, &opts, |_| Ok(())).is_err());
    opts.split = true;
    let pack = p.work_order(FONT, true, &opts, |_| Ok(())).unwrap();
    assert_eq!(pack.original_cost, Some((4, 4)));
    assert_eq!(pack.rounds.len(), 2);
    assert_eq!(pack.rounds[0].rows, vec![1, 3]);
    assert_eq!(pack.rounds[1].rows, vec![0, 2]);
    assert_eq!(
        pack.rounds[1].rack.swaps[0].old.as_ref().unwrap().rgb,
        [51, 68, 221]
    );
    let mut archive = zip::ZipArchive::new(Cursor::new(pack.zip)).unwrap();
    let mut get = |name: &str| {
        let mut v = vec![];
        archive.by_name(name).unwrap().read_to_end(&mut v).unwrap();
        v
    };
    let order = String::from_utf8(get("Setup/Batches.csv")).unwrap();
    assert!(order.contains("1,3,JOB1,1,Setup/001/Needles.csv"));
    for (i, r) in pack.rounds.iter().enumerate() {
        assert_eq!(
            rack(&get(&format!("Setup/{:03}/Needles.csv", i + 1))).unwrap(),
            r.rack.stock
        );
        assert!(get(&format!("Setup/{:03}/Changes.csv", i + 1)).len() > 10);
    }
    for job in &pack.previews {
        let row = &p.rows[job.line - 2];
        let points = read(&p.compose(row, FONT).unwrap().0).unwrap().points;
        let step = &job.stops[0];
        assert_eq!(
            step.cumulative,
            sheet::inspect(&points, p.trim, &p.profile).sections[0].stitches
        );
        assert_eq!(step.needle, 4);
        assert_eq!(step.rgb, row.name_rgb);
        let html = String::from_utf8(get(&format!("{}-steps.html", row.code))).unwrap();
        assert!(html.contains("下一步：針 4") && html.contains("&lt;demo &amp;&gt;"));
        assert!(html.contains(&format!("至 {} 針", step.cumulative)));
    }
    assert!(p == before);
}

#[test]
fn sixteen_colors_split_and_invalid_rows_have_no_stale_steps() {
    let mut p = batch_project();
    let mut opts = settings();
    opts.rules.fixed = false;
    p.rows = (1..=16)
        .map(|i| Row {
            code: format!("J{i}"),
            name_rgb: format!("#8800{i:02X}"),
            ..p.rows[0].clone()
        })
        .collect();
    p.rows.push(Row {
        name_rgb: "無效".into(),
        code: "BAD".into(),
        line: 42,
        ..p.rows[0].clone()
    });
    let err = p.work_order(FONT, true, &opts, |_| Ok(())).err().unwrap();
    assert!(err.to_string().contains("第 42 列"));
    let pack = p.work_order(FONT, false, &opts, |_| Ok(())).unwrap();
    assert_eq!((pack.count, pack.skipped, pack.rounds.len()), (16, 1, 2));
    assert!(pack.rounds.iter().all(|r| r.rack.stock.len() <= 15));
    assert!(pack.skipped_rows[0].contains("42"));
    let mut z = zip::ZipArchive::new(Cursor::new(pack.zip)).unwrap();
    assert!(z.by_name("BAD-steps.html").is_err());
    assert!(
        p.work_order(FONT, false, &opts, |_| anyhow::bail!("cancel"))
            .is_err()
    );
    opts.stops = vec![(2, 0)];
    assert!(
        p.work_order(FONT, true, &opts, |_| Ok(()))
            .err()
            .unwrap()
            .to_string()
            .contains("第 2 列")
    );
    p.profile.batch_change = false;
    assert!(p.compose(&p.rows[0], FONT).is_err());
}
#[test]
fn name_rgb_import_roundtrip_and_legacy_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("colors.csv");
    std::fs::write(&file, "姓名,代碼,姓名線色\n海,T1,#aB1223\n山,T2,\n").unwrap();
    let mut p = batch_project();
    p.rows = import(&file).unwrap();
    assert_eq!(
        p.name_thread(&p.rows[0]).unwrap().unwrap().rgb,
        [171, 18, 35]
    );
    assert_eq!(p.name_thread(&p.rows[1]).unwrap(), p.batch_spool);
    let path = dir.path().join("colors.stitch");
    p.save(&path, false).unwrap();
    assert!(Project::load(&path).unwrap().rows == p.rows);
}

#[test]
fn fine_window_wraps_at_max_radius_and_keeps_fractional_center() {
    let mut p = batch_project();
    p.layers[0].y = 289;
    let turns = p
        .search_angles(&[0], [40., 25.], 179.5, 4, true, true, true, Some(15))
        .unwrap();
    assert_eq!(turns.len(), 31);
    assert!(turns.iter().any(|f| f.centered));
    assert!(turns.iter().any(|f| f.angle == -165.5));
    assert!(
        turns
            .iter()
            .all(|f| f.size[0] <= 40.01 && f.size[1] <= 25.01)
    );
}

#[test]
fn invalid_quad_reports_the_problem_and_keeps_the_last_score() {
    let dir = tempfile::tempdir().unwrap();
    let file = |n: &str| dir.path().join(n);
    std::fs::write(file("old.pxp"), b"000020 AutoStitch PXP").unwrap();
    std::fs::write(file("a.dst"), batch_project().output("BAND").unwrap()).unwrap();
    image::GrayImage::from_fn(120, 90, |x, y| {
        image::Luma([if (30..90).contains(&x) && (16..42).contains(&y) {
            10
        } else {
            240
        }])
    })
    .save(file("a.png"))
    .unwrap();
    let photo = Photo::open(file("a.png")).unwrap();
    let mut cmp = Comparison::scan(file("old.pxp"), vec![file("a.dst")]).unwrap();
    let q = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    let opts = PhotoOptions {
        quad: Some(q),
        aspect: 1.5,
        ..Default::default()
    };
    cmp.apply_photo(&photo, &opts).unwrap();
    let mask = cmp.mask.clone();
    let score = cmp.choices[0].score;
    for (quad, why) in [
        ([q[0], q[1], q[3], q[2]], "交叉"),
        ([q[0], q[0], q[2], q[3]], "過近"),
        ([[-0.1, 0.], q[1], q[2], q[3]], "超出"),
    ] {
        let err = cmp
            .apply_photo(
                &photo,
                &PhotoOptions {
                    quad: Some(quad),
                    ..opts
                },
            )
            .unwrap_err();
        assert!(err.to_string().contains(why));
        assert_eq!(cmp.mask, mask);
        assert_eq!(cmp.choices[0].score, score);
    }
    assert!(
        cmp.apply_photo(
            &photo,
            &PhotoOptions {
                aspect: 21.,
                ..opts
            }
        )
        .is_err()
    );
    cmp.apply_photo(&photo, &opts).unwrap();
    assert!(cmp.confirm(0).is_ok());
}
#[test]
fn per_row_rack_constraints_cannot_split_one_impossible_job() {
    let mut p = batch_project();
    let mut opts = settings();
    let mut name = p.layers[0].inks[0].clone();
    name.material = "棉".into();
    p.batch_spool = Some(name);
    p.rows.truncate(1);
    p.rows[0].name_rgb = "#106659".into();
    assert!(p.work_order(FONT, true, &opts, |_| Ok(())).is_err());
    opts.rules.material = false;
    let pack = p.work_order(FONT, true, &opts, |_| Ok(())).unwrap();
    assert_eq!(pack.plan.unwrap().swaps.len(), 0);
}

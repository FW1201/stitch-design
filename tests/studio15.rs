use std::io::{Cursor, Read};
use stitch_design::{batch::*, dst::*, matching::*, model::*, production::*, repair::*, sheet};

fn project() -> Project {
    let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    let mut shape = Line {
        closed: true,
        knots: vec![[-310, -40], [310, -40], [310, 40], [-310, 40]],
        ..Default::default()
    }
    .build()
    .unwrap();
    shape.inks = vec![stock[0].clone()];
    let mut p = Project {
        layers: vec![shape],
        print_id: false,
        batch_spool: Some(Spool {
            needle: 4,
            ..stock[1].clone()
        }),
        ..Default::default()
    };
    p.sync_colors();
    p.profile.batch_change = true;
    p.rows = ["#1234DD", "#DD3412", "#1234DD", "#DD3412"]
        .into_iter()
        .enumerate()
        .map(|(i, c)| Row {
            code: format!("B{i}"),
            line: 20 + i,
            name: "月".into(),
            name_rgb: c.into(),
            selected: true,
            ..Default::default()
        })
        .collect();
    p
}
fn settings() -> OrderOptions {
    let mut stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    stock.push(Spool {
        needle: 4,
        rgb: [221, 52, 18],
        ..stock[1].clone()
    });
    OrderOptions {
        stock: Some(stock),
        split: true,
        stops: vec![(1, 0)],
        rules: RackRules {
            fixed: true,
            weight: true,
            material: true,
        },
        ..Default::default()
    }
}

#[test]
fn tenths_wrap_around_and_come_from_the_source() {
    let mut p = project();
    let old = p.clone();
    let turns = p
        .refine_tenths(&[0], [76., 30.], 179.8, 4, true, true, false)
        .unwrap();
    assert_eq!(turns.len(), 21);
    let mut angles = turns
        .iter()
        .map(|f| (f.angle * 10.).round() as i32)
        .collect::<Vec<_>>();
    angles.sort();
    assert_eq!(
        angles,
        (-1800..=-1792).chain(1788..=1799).collect::<Vec<_>>()
    );
    for t in turns {
        assert!(t.size[0] <= 76. && t.size[1] <= 30.);
        assert_eq!(
            t.project.layers[0].points,
            p.search_angles(&[0], [76., 30.], t.angle, 4, true, true, false, Some(0))
                .unwrap()[0]
                .project
                .layers[0]
                .points
        );
    }
    assert!(p == old);
    assert!(
        p.refine_tenths(&[0], [76., 30.], f64::NAN, 4, true, true, false)
            .is_err()
    );
    p.layers[0].locked = true;
    assert!(
        p.refine_tenths(&[0], [76., 30.], 0., 4, true, true, false)
            .is_err()
    );
}
#[test]
fn clearance_includes_exact_threshold_and_contact() {
    let mut pts = vec![
        Point::new(0, 0, Kind::Sew),
        Point::new(100, 0, Kind::Sew),
        Point::new(30, 5, Kind::Sew),
        Point::new(90, 5, Kind::Sew),
    ];
    let scan = |v: &[Point], gap| close_columns_at(v, &[0..2, 2..4], &[false, true], gap);
    assert_eq!(scan(&pts, 5).unwrap(), vec![(0, 1, 0.5)]);
    assert!(scan(&pts, 4).unwrap().is_empty());
    assert!(scan(&pts, 11).is_err());
    assert!(scan(&pts, -1).is_err());
    pts[3].y = -5;
    assert_eq!(scan(&pts, 0).unwrap(), vec![(0, 1, 0.)]);
}
#[test]
fn threshold_applies_to_visible_neighbors_in_canvas_space() {
    let mut v = vec![Point::new(-100, 0, Kind::Jump)];
    v.extend((0..51).map(|i| Point::new(-100 + i * 4, (i % 2) * 12, Kind::Sew)));
    let l = Layer::new("上", v);
    let ranges = candidates(&l.points);
    let mut p = Project {
        layers: vec![l.clone(), l],
        ..Default::default()
    };
    p.layers[1].locked = true;
    p.layers[1].y = 22;
    let test = |p: &Project, gap| {
        p.column_clearance_at(0, &ranges, &[true], gap)
            .unwrap()
            .pairs
    };
    assert_eq!(test(&p, 10), [(0, 1, 1.)]);
    assert!(test(&p, 5).is_empty());
    p.layers[1].hidden = true;
    assert!(test(&p, 10).is_empty());
}
#[test]
fn already_loaded_wins_unless_original_sequence_is_requested() {
    let p = project();
    let original = p.clone();
    let mut opts = settings();
    let get = |o: &OrderOptions| p.work_order(FONT, true, o, |_| Ok(())).unwrap();
    let pack = get(&opts);
    assert_eq!(pack.arrangement, "已裝線優先");
    assert_eq!(pack.original_cost, Some((4, 4)));
    assert_eq!(pack.rounds[0].rows, [1, 3]);
    assert_eq!(pack.rounds[1].rows, [0, 2]);
    assert!(pack.rounds[0].rack.swaps.is_empty());
    assert_eq!(pack.rounds[1].rack.swaps.len(), 1);
    opts.keep_order = true;
    let kept = get(&opts);
    assert_eq!(kept.arrangement, "名單順序");
    assert_eq!(kept.rounds.len(), 4);
    assert_eq!(
        kept.previews.iter().map(|j| j.line).collect::<Vec<_>>(),
        [20, 21, 22, 23]
    );
    assert!(p == original);
}
#[test]
fn incompatible_loaded_thread_does_not_count_as_a_free_change() {
    let p = project();
    let mut opts = settings();
    opts.stock.as_mut().unwrap()[3].material = "棉".into();
    let pack = p.work_order(FONT, true, &opts, |_| Ok(())).unwrap();
    assert_eq!(pack.arrangement, "同色集中");
    assert_eq!(
        pack.rounds
            .iter()
            .map(|r| r.rack.swaps.len())
            .sum::<usize>(),
        2
    );
}
#[test]
fn stop_schedule_uses_actual_rounds_skips_errors_and_resets_each_job() {
    let mut p = project();
    p.rows[2].name_rgb = "bad".into();
    let pack = p.work_order(FONT, false, &settings(), |_| Ok(())).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(pack.zip)).unwrap();
    let mut csv = String::new();
    zip.by_name("StopSchedule.csv")
        .unwrap()
        .read_to_string(&mut csv)
        .unwrap();
    let records = csv::Reader::from_reader(csv.as_bytes())
        .records()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(records.len(), 3);
    assert_eq!(pack.skipped, 1);
    for (row, job) in records.iter().zip(pack.previews) {
        let step = &job.stops[0];
        let points = read(&p.compose(&p.rows[job.line - 20], FONT).unwrap().0)
            .unwrap()
            .points;
        let n = sheet::inspect(&points, p.trim, &p.profile).sections[0].stitches;
        assert_eq!(step.cumulative, n);
        assert_eq!(
            row.iter().collect::<Vec<_>>(),
            [
                job.round.unwrap().to_string(),
                job.line.to_string(),
                job.code,
                "1".into(),
                sheet::TASKS[0].0.into(),
                n.to_string(),
                "4".into(),
                step.rgb.clone()
            ]
        );
    }
}
#[test]
fn no_stop_schedule_without_stops_and_blank_round_without_rack() {
    let p = project();
    let mut opts = OrderOptions::default();
    let zip = |o: &OrderOptions| {
        zip::ZipArchive::new(Cursor::new(
            p.work_order(FONT, true, o, |_| Ok(())).unwrap().zip,
        ))
        .unwrap()
    };
    assert!(zip(&opts).by_name("StopSchedule.csv").is_err());
    opts.stops = vec![(1, 0)];
    let mut csv = String::new();
    zip(&opts)
        .by_name("StopSchedule.csv")
        .unwrap()
        .read_to_string(&mut csv)
        .unwrap();
    assert!(csv.lines().nth(1).unwrap().starts_with(",20,B0,1,"));
}

use std::io::{Cursor, Read};
use stitch_design::{
    batch::*, dst::*, fabric::*, matching::*, model::*, production::*, repair::*, sheet,
};
fn rect() -> Layer {
    Line {
        closed: true,
        knots: vec![[-310, -40], [310, -40], [310, 40], [-310, 40]],
        ..Default::default()
    }
    .build()
    .unwrap()
}
fn project(l: Layer) -> Project {
    let mut p = Project {
        layers: vec![l],
        ..Default::default()
    };
    p.sync_colors();
    p
}
fn bands(y: i32) -> Layer {
    let mut points = vec![];
    for h in [0, y] {
        points.push(Point::new(-100, h, Kind::Jump));
        points.extend((0..51).map(|i| Point::new(-100 + i * 4, h + (i % 2) * 12, Kind::Sew)));
    }
    Layer::new("雙段", points)
}
#[test]
fn search_respects_window_and_wrap() {
    let p = project(rect());
    for a in [30., 179.5, -179.5] {
        let results = p
            .search_angles(&[0], [80., 60.], a, 4, true, false, false, Some(7))
            .unwrap();
        assert_eq!(results.len(), 15);
        for f in results {
            assert!(((f.angle - a + 180.).rem_euclid(360.) - 180.).abs() <= 7.);
            f.project.output("FIT").unwrap();
        }
    }
    let v = p
        .search_angles(&[0], [80., 60.], 30., 4, true, false, false, Some(0))
        .unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].angle, 30.);
    assert!(
        p.search_angles(&[0], [80., 60.], 0., 4, true, false, false, Some(16))
            .is_err()
    );
    assert_eq!(
        p.fit_angles(&[0], [80., 60.], 0., 4, true, false, false)
            .unwrap()
            .len(),
        12
    );
}
#[test]
fn clearance_checks_both_selections() {
    let l = bands(17);
    let rs = candidates(&l.points);
    let parts = rs.iter().map(|r| (r.clone(), [0., 1.])).collect::<Vec<_>>();
    assert!(
        close_columns(&l.points, &rs, &[true, true])
            .unwrap()
            .is_empty()
    );
    let q = l.refit_parts(&parts, Recipe::Width(0.2)).unwrap();
    for selected in [[true, false], [false, true], [true, true]] {
        let v = close_columns(&q.points, &rs, &selected).unwrap();
        assert_eq!(v.len(), 1);
        assert!(v[0].2 <= 0.2);
    }
    assert!(
        close_columns(&q.points, &rs, &[false, false])
            .unwrap()
            .is_empty()
    );
    assert!(close_columns(&q.points, &rs, &[false]).is_err());
    let cross = [(-10, 0), (10, 0), (0, 10), (0, -10)].map(|(x, y)| Point::new(x, y, Kind::Sew));
    assert_eq!(
        close_columns(&cross, &[0..2, 2..4], &[true, false]).unwrap(),
        vec![(0, 1, 0.)]
    );
    let small = l.refit_parts(&parts, Recipe::Width(0.1)).unwrap();
    assert!(
        close_columns(&small.points, &rs, &[true, true])
            .unwrap()
            .is_empty()
    );
}
#[test]
fn rectify_maps_four_corners_and_rejects_bowties() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("grid.png");
    image::GrayImage::from_fn(512, 512, |x, y| image::Luma([((x + y) / 4) as u8]))
        .save(&path)
        .unwrap();
    let input = std::fs::read(&path).unwrap();
    let photo = Photo::open(path.clone()).unwrap();
    let q = [[0.25, 0.1], [0.75, 0.1], [0.9, 0.9], [0.1, 0.9]];
    let mut opts = PhotoOptions {
        quad: Some(q),
        aspect: 2.,
        ..Default::default()
    };
    let image = photo.rectified(&opts).unwrap();
    assert_eq!(image.dimensions(), (512, 256));
    let src = photo.view(0.);
    for ([x, y], (u, v)) in q.into_iter().zip([(0, 0), (511, 0), (511, 255), (0, 255)]) {
        assert_eq!(
            image.get_pixel(u, v),
            src.get_pixel((x * 511.).round() as u32, (y * 511.).round() as u32)
        );
    }
    // A midpoint of the destination samples above the midpoint of the trapezoid.
    assert!(image.get_pixel(256, 128)[0] < 125);
    for bad in [
        [q[0], q[1], q[3], q[2]],
        [q[0]; 4],
        [[f32::NAN, 0.], q[1], q[2], q[3]],
    ] {
        opts.quad = Some(bad);
        assert!(photo.rectified(&opts).is_err());
    }
    assert_eq!(input, std::fs::read(path).unwrap());
}
fn order() -> Project {
    let (mut p, _) = Applique::default().make(&project(rect()), 0).unwrap();
    let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    for (l, t) in p.layers.iter_mut().zip(&stock) {
        l.inks = vec![t.clone()];
    }
    p.sync_colors();
    p.print_id = false;
    p.profile.batch_change = true;
    p.batch_spool = Some(Spool {
        needle: 0,
        rgb: [225, 0, 0],
        code: "red".into(),
        ..stock[0].clone()
    });
    for i in 0..4 {
        p.rows.push(Row {
            name: "山".into(),
            code: format!("T{i}"),
            selected: i != 3,
            hold: i == 2,
            ..Default::default()
        });
    }
    p
}
#[test]
fn one_rack_and_individual_stops_keep_rows_and_dst() {
    let p = order();
    let old = p.compose(&p.rows[0], FONT).unwrap().0;
    let opts = OrderOptions {
        stock: Some(rack(THREAD_SAMPLE.as_bytes()).unwrap()),
        stops: sheet::applique_stops(&p.layers),
        ..Default::default()
    };
    assert!(p.work_order(FONT, true, &opts, |_| Ok(())).is_err());
    let pack = p.work_order(FONT, false, &opts, |_| Ok(())).unwrap();
    assert_eq!((pack.count, pack.skipped), (2, 1));
    let plan = pack.plan.unwrap();
    assert_eq!(plan.swaps.len(), 1);
    assert_eq!(plan.swaps[0].new.rgb, [225, 0, 0]);
    assert_eq!(plan.swaps[0].new.code, "red");
    let mut archive = zip::ZipArchive::new(Cursor::new(pack.zip)).unwrap();
    let mut bytes = vec![];
    archive
        .by_name("Setup/Needles.csv")
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(rack(&bytes).unwrap(), plan.stock);
    for i in 0..2 {
        let mut html = String::new();
        archive
            .by_name(&format!("T{i}-steps.html"))
            .unwrap()
            .read_to_string(&mut html)
            .unwrap();
        assert!(html.contains("放上裁片") && html.contains("修剪多餘布邊"));
    }
    assert!(archive.by_name("T2-steps.html").is_err() && archive.by_name("T3.html").is_err());
    assert!(p.rows.iter().all(|r| !r.done));
    assert_eq!(p.compose(&p.rows[0], FONT).unwrap().0, old);
    let mut p = p;
    p.profile.require_needles = true;
    assert!(p.compose(&p.rows[0], FONT).is_err());
    assert!(p.work_order(FONT, false, &opts, |_| Ok(())).is_ok());
    assert!(p.compose(&p.rows[0], FONT).is_err());
}
#[test]
fn invalid_stop_or_cancel_never_yields_zip() {
    let p = order();
    assert!(
        p.work_order(
            FONT,
            false,
            &OrderOptions {
                stops: vec![(99, 2)],
                ..Default::default()
            },
            |_| Ok(())
        )
        .is_err()
    );
    assert!(
        p.work_order(FONT, false, &OrderOptions::default(), |_| anyhow::bail!(
            "cancel"
        ))
        .is_err()
    );
}
#[test]
#[ignore = "requires local operator samples"]
fn local_spacing_scan() {
    let mut counts = [0usize; 5];
    for entry in std::fs::read_dir(std::env::var_os("STITCH_LOCAL_SAMPLES").unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_file()
            || path.is_symlink()
            || !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".dst")
        {
            continue;
        }
        let raw = std::fs::read(&path).unwrap();
        let l = Layer::new("sample", read(&raw).unwrap().points);
        let runs = candidates(&l.points);
        counts[0] += 1;
        counts[1] += runs.len();
        if runs.is_empty() {
            continue;
        }
        let recipe = Recipe::Width(0.2);
        let mut parts = vec![];
        for r in &runs {
            for (a, s) in split_to_fit(&l.points[r.clone()], recipe) {
                parts.push((a.start + r.start..a.end + r.start, s));
            }
        }
        let q = l.refit_parts(&parts, recipe).unwrap();
        let selected = vec![true; runs.len()];
        let before = close_columns(&l.points, &runs, &selected).unwrap();
        let after = close_columns(&q.points, &runs, &selected).unwrap();
        counts[2] += before.len();
        counts[3] += after.len();
        counts[4] += after
            .iter()
            .filter(|v| !before.iter().any(|w| (v.0, v.1) == (w.0, w.1)))
            .count();
        assert_eq!(raw, std::fs::read(path).unwrap());
    }
    assert!(counts[0] > 0);
    println!("spacing files / runs / before / after / new {counts:?}");
}

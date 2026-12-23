use stitch_design::{dst::*, fabric::*, glyph, matching::*, model::*, production::*};
fn row(angle: f64) -> Vec<Point> {
    let (s, c) = (libm::sin(angle), libm::cos(angle));
    (0..11)
        .flat_map(|i| {
            (0..=10).map(move |j| {
                let x = ((if i % 2 == 0 { j } else { 10 - j }) * 20 - 100) as f64;
                let y = (i * 5 - 25) as f64;
                Point::new(
                    (x * c - y * s).round() as i32,
                    (x * s + y * c).round() as i32,
                    Kind::Sew,
                )
            })
        })
        .collect()
}
fn project(layers: Vec<Layer>) -> Project {
    let mut p = Project {
        layers,
        ..Default::default()
    };
    p.sync_colors();
    p
}
fn rect(x: i32, a: i32, b: i32) -> Layer {
    let mut l = Line {
        closed: true,
        knots: vec![[-a, -b], [a, -b], [a, b], [-a, b]],
        ..Default::default()
    }
    .build()
    .unwrap();
    l.x = x;
    l
}
#[test]
fn mixed_rows_boundaries_and_atomic_edit() {
    let mut pts = vec![
        Point::new(-100, -25, Kind::Jump),
        Point::new(-100, -23, Kind::Sew),
        Point::new(-100, -25, Kind::Sew),
    ];
    pts.extend(row(0.));
    pts.push(Point::new(100, 25, Kind::Sew));
    pts.push(Point::new(100, 25, Kind::Trim));
    pts.push(Point::new(100, 25, Kind::Color));
    pts.push(Point::new(-100, -25, Kind::Jump));
    pts.extend(row(0.));
    let ranges = fills(&pts);
    assert_eq!(ranges, [3..124, 128..249]);
    let mut l = Layer::new("mix", pts.clone());
    let next = l.refit_fills(&ranges, 0.3, 2., true).unwrap();
    assert_eq!(next.points[..3], pts[..3]);
    let after = fills(&next.points);
    assert_eq!(after.len(), 2);
    assert_eq!(next.points[after[0].end..after[1].start], pts[124..128]);
    let partial = l.refit_fills(&ranges[..1], 0.3, 2., true).unwrap();
    assert!(partial.points.ends_with(&pts[124..]));
    assert!(
        l.refit_fills(&[ranges[0].clone(), ranges[0].clone()], 0.4, 2., false)
            .is_err()
    );
    assert!(
        l.refit_fills(&[ranges[0].clone(), 120..140], 0.4, 2., false)
            .is_err()
    );
    assert_eq!(l.points, pts);
    let mut p = project(vec![l.clone()]);
    p.pivot_shape(&[0], [1.5, 2.], 0., true, true, 4).unwrap();
    let v = &p.layers[0].points;
    let rs = fills(v);
    assert_eq!(rs.len(), 2);
    for r in rs {
        assert_eq!(Rows::detect(&v[r]).unwrap().count(), 21);
    }
    let data = p.output("MIX10").unwrap();
    let s = stats(&read(&data).unwrap().points);
    assert_eq!((s.changes, s.fours), (1, 1));
    l.locked = true;
    assert!(l.refit_fills(&ranges, 0.4, 2., true).is_err());
}
#[test]
fn diagonals_and_width_only() {
    for deg in [13., 33., 57., 113., 151., 197., 257., 335.] {
        let pts = row(f64::to_radians(deg));
        let r = Rows::detect(&pts).unwrap_or_else(|e| panic!("{deg}: {e}"));
        assert_eq!(fills(&pts).len(), 1);
        let changed = r
            .rebuild(0.4, 2., false)
            .unwrap_or_else(|e| panic!("{deg}: {e:#}"));
        assert_eq!(changed.first(), pts.first());
        assert_eq!(changed.last(), pts.last());
    }
    let mut points = vec![Point::new(-100, -25, Kind::Jump)];
    points.extend(row(0.));
    let mut p = project(vec![Layer::new("fill", points)]);
    p.pivot_shape(&[0], [2., 1.], 0., true, true, 4).unwrap();
    let r = Rows::detect(&p.layers[0].points[1..]).unwrap();
    assert!(r.step <= 2.1);
    assert_eq!(r.count(), 11);
}
#[test]
fn holes_share_origin_and_stage_count() {
    let p = project(vec![
        rect(15, 200, 100),
        rect(-75, 35, 40),
        rect(95, 40, 40),
    ]);
    let spec = Applique {
        allowance: 0.5,
        ..Default::default()
    };
    let (q, svg) = spec.make_set(&p, &[0, 1, 2]).unwrap();
    let text = String::from_utf8(svg).unwrap();
    assert_eq!(text.matches("<polygon").count(), 3);
    assert!(text.contains("width=\"41mm\""));
    assert_eq!(q.layers.len(), 9);
    assert_eq!(q.schedule(&q.layers).len(), 3);
    assert_eq!(q.sewn_box(&[1]).unwrap(), [-110, -40, -40, 40]);
    assert_eq!(q.sewn_box(&[4]).unwrap(), [-116, -46, -34, 46]);
    assert!(q.stages("PATCH").is_ok());
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("holes.stitch");
    q.save(&path, false).unwrap();
    let out = q.output("HOLE10").unwrap();
    assert_eq!(out, Project::load(&path).unwrap().output("HOLE10").unwrap());
    assert_eq!(stats(&read(&out).unwrap().points).changes, 2);
}
#[test]
fn unsafe_holes_do_not_replace_original() {
    for hole in [
        rect(0, 20, 20),
        rect(61, 20, 20),
        rect(75, 20, 20),
        rect(180, 30, 30),
        rect(230, 30, 30),
        rect(130, 10, 10),
    ] {
        let p = project(vec![rect(0, 200, 100), rect(0, 40, 40), hole]);
        assert!(Applique::default().make_set(&p, &[0, 1, 2]).is_err());
    }
    let mut p = project(vec![rect(0, 200, 100), rect(0, 40, 40)]);
    p.layers[1].locked = true;
    assert!(Applique::default().make_set(&p, &[0, 1]).is_err());
    assert!(Applique::default().make_set(&p, &[1, 0]).is_err());
    assert!(Applique::default().make_set(&p, &[]).is_err());
}
#[test]
fn distinct_colors_are_optimal_and_repeatable() {
    use zigzag_core::formats::{delta_e2000, rgb_to_lab};
    let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    let mut src = vec![
        stock[0].clone(),
        stock[0].clone(),
        stock[1].clone(),
        stock[0].clone(),
    ];
    src[0].rgb[0] += 3;
    src[3] = src[0].clone();
    let (v, d) = distinct_rack(&src, &stock).unwrap();
    assert_eq!(v[0], v[3]);
    assert_ne!(v[0].needle, v[1].needle);
    assert_ne!(v[1].needle, v[2].needle);
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 2, 0],
        [1, 0, 2],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let alt: f64 = order
            .iter()
            .enumerate()
            .map(|(i, &j)| delta_e2000(rgb_to_lab(src[i].rgb), rgb_to_lab(stock[j].rgb)))
            .sum();
        assert!(d[..3].iter().sum::<f64>() <= alt + 1e-8);
    }
    assert!(distinct_rack(&src, &stock[..2]).is_err());
    let full: Vec<_> = (0..15)
        .map(|i| {
            let mut v = Spool::new(i);
            v.needle = i as u8 + 1;
            v
        })
        .collect();
    assert_eq!(distinct_rack(&full, &full).unwrap().0, full);
}
#[test]
fn split_two_letters_drops_only_travel() {
    let mut points = row(0.);
    let end = points.len();
    points.push(Point::new(-100, -25, Kind::Jump));
    points.extend(row(0.));
    let r = 0..points.len();
    let parts = glyph::split_at(&points, r.clone(), end).unwrap();
    assert_eq!(parts, [0..end, end + 1..points.len()]);
    let l = Layer::new("two", points.clone());
    assert!(glyph::validate(
        &glyph::from_groups(&l, "甲乙", &parts).unwrap()
    ));
    assert!(glyph::split_at(&points, r.clone(), 1).is_err());
    points[end].op = Kind::Color;
    assert!(glyph::split_at(&points, r, end).is_err());
}
#[test]
fn rotate_only_thumbnail() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("old.PFD");
    let dst = temp.path().join("turn.DST");
    let l = Line {
        knots: vec![[-60, -60], [-60, 60], [60, 60], [60, 0], [12, 0]],
        ..Default::default()
    }
    .build()
    .unwrap();
    let raw = encode(&l.points, "TURN", 4).unwrap();
    let mask = silhouette(&read(&raw).unwrap().points).unwrap();
    let mut img = b"AS98\x1a".to_vec();
    for i in 0..48 * 48 {
        img.extend(
            [if mask[48 * (i % 48) + 47 - i / 48] {
                0
            } else {
                255
            }; 3],
        );
    }
    img.push(1);
    std::fs::write(&file, img).unwrap();
    std::fs::write(&dst, &raw).unwrap();
    let cmp = Comparison::scan(file, vec![dst]).unwrap();
    let c = &cmp.choices[0];
    assert_eq!(c.quarter_turns, 1);
    assert!(c.score.unwrap().0 > 90.);
    assert_eq!(cmp.confirm(0).unwrap().original.unwrap(), raw);
}

#[test]
fn fit_rotated_group_and_fail_safely() {
    let mut p = project(vec![rect(-60, 35, 40), rect(60, 35, 40)]);
    for angle in [0., 15., 90., 143., -30.] {
        let (q, z) = p
            .fit_sewn(&[0, 1], [24., 16.], angle, 4, true, true)
            .unwrap();
        let [x, y, u, v] = q.sewn_box(&[0, 1]).unwrap();
        assert!(u - x <= 240 && v - y <= 160);
        assert!(u - x >= 235 || v - y >= 155);
        assert!((0.2..=3.).contains(&z));
    }
    assert!(p.fit_sewn(&[0, 1], [1., 1.], 0., 4, true, true).is_err());
    p.layers[1].locked = true;
    assert!(p.fit_sewn(&[0, 1], [24., 16.], 90., 4, true, true).is_err());
}

use std::fs;
use stitch_design::{dst::*, fabric::*, glyph, matching::*, model::*, production::*};
fn rows(n: usize) -> Vec<Point> {
    (0..n)
        .flat_map(|i| {
            (0..=8).map(move |j| {
                Point::new(
                    (if i % 2 == 0 { j } else { 8 - j }) * 25 - 100,
                    i as i32 * 5 - 30,
                    Kind::Sew,
                )
            })
        })
        .collect()
}
fn project(layer: Layer) -> Project {
    let mut p = Project {
        layers: vec![layer],
        ..Default::default()
    };
    p.sync_colors();
    p
}
fn closed() -> Layer {
    Line {
        closed: true,
        knots: vec![[-150, -80], [150, -80], [150, 80], [-150, 80]],
        ..Default::default()
    }
    .build()
    .unwrap()
}
#[test]
fn all_anchors_and_atomic_rotation() {
    let p = project(closed());
    let anchor = |b: [i32; 4], i: usize| {
        [
            b[0] + (b[2] - b[0]) * (i % 3) as i32 / 2,
            b[3] - (b[3] - b[1]) * (i / 3) as i32 / 2,
        ]
    };
    for i in 0..9 {
        let mut q = p.clone();
        q.pivot_shape(&[0], [1.2, 1.5], 0., true, false, i).unwrap();
        assert_eq!(
            anchor(p.sewn_box(&[0]).unwrap(), i),
            anchor(q.sewn_box(&[0]).unwrap(), i)
        );
    }
    let mut q = p.clone();
    q.pivot_shape(&[0], [1.; 2], 90., false, false, 0).unwrap();
    assert_eq!(q.sewn_box(&[0]).unwrap(), [-150, 80, 10, 380]);
    q.pivot_shape(&[0], [1.; 2], -90., false, false, 6).unwrap();
    assert_eq!(q.sewn_box(&[0]).unwrap(), p.sewn_box(&[0]).unwrap());
    q.layers[0].locked = true;
    let copy = q.clone();
    assert!(q.pivot_shape(&[0], [1.5; 2], 30., true, true, 2).is_err());
    assert!(q == copy);
}
#[test]
fn fill_replacement_preserves_ends_and_control_events() {
    for n in [12, 13] {
        let v = rows(n);
        let r = Rows::detect(&v).unwrap();
        assert_eq!(r.count(), n);
        for stagger in [true, false] {
            let next = r.rebuild(0.32, 2., stagger).unwrap();
            assert!(next.len() > v.len());
            assert_eq!((next.first(), next.last()), (v.first(), v.last()));
            let shape = Rows::detect(&next).unwrap();
            assert_eq!(shape.count() % 2, n % 2);
            assert!((shape.pitch - 0.32).abs() < 0.025);
            assert!(shape.step <= 2.1);
        }
        let mut broken = v.clone();
        broken[5].op = Kind::Color;
        assert!(Rows::detect(&broken).is_err());
        broken[5] = broken[6];
        assert!(Rows::detect(&broken).is_err());
        assert!(r.rebuild(f32::NAN, 2., true).is_err());
    }
}
#[test]
fn mixed_fill_and_satin_preserve_order() {
    let mut pts: Vec<_> = (0..21)
        .map(|i| Point::new(i * 4, 30 * (i % 2), Kind::Sew))
        .collect();
    pts.push(Point::new(80, 0, Kind::Trim));
    pts.push(Point::new(80, 0, Kind::Color));
    pts.push(Point::new(-100, -30, Kind::Jump));
    pts.extend(rows(13));
    let mut p = project(Layer::new("sample", pts));
    p.pivot_shape(&[0], [1.5, 2.], 0., true, true, 4).unwrap();
    let layer = &p.layers[0];
    let ranges = layer.runs_for_edit();
    assert_eq!(ranges.len(), 2);
    assert!(ranges[0].len() > 21);
    let r = Rows::detect(&layer.points[ranges[1].clone()]).unwrap();
    assert_eq!(r.count(), 25);
    assert_eq!(r.pitch, 0.5);
    let s = stats(&read(&p.output("ROW09").unwrap()).unwrap().points);
    assert_eq!((s.changes, s.fours), (1, 1));
}
#[test]
fn applique_triplet_is_editable_and_registered() {
    let mut l = closed();
    l.x = 50;
    l.y = -10;
    let p = project(l);
    let (q, svg) = Applique {
        allowance: 1.,
        triple: true,
        ..Default::default()
    }
    .make(&p, 0)
    .unwrap();
    assert!(
        String::from_utf8(svg)
            .unwrap()
            .contains("width=\"32mm\" height=\"18mm\"")
    );
    assert_eq!(q.layers.len(), 3);
    assert!(
        q.layers
            .iter()
            .all(|l| l.line.as_ref().unwrap().closed && l.x == 50 && l.y == -10)
    );
    assert_eq!(q.layers[1].line.as_ref().unwrap().mode, 1);
    assert_eq!(q.layers[2].line.as_ref().unwrap().mode, 3);
    assert_eq!(q.schedule(&q.layers).len(), 3);
    assert!(q.stages("TEST").is_ok());
    let path = tempfile::tempdir().unwrap();
    let f = path.path().join("demo.stitch");
    q.save(&f, false).unwrap();
    assert_eq!(
        q.output("ROW").unwrap(),
        Project::load(&f).unwrap().output("ROW").unwrap()
    );
}
#[test]
fn rejects_impossible_contours() {
    let mut p = project(closed());
    assert!(
        Applique {
            inset: 2.,
            ..Default::default()
        }
        .make(&p, 0)
        .is_err()
    );
    p.hoop = [10., 10.];
    assert!(Applique::default().make(&p, 0).is_err());
    p.hoop = [100., 60.];
    p.layers[0].line.as_mut().unwrap().knots.swap(0, 1);
    assert!(Applique::default().make(&p, 0).is_err());
    p.layers[0] = closed();
    p.layers[0].line.as_mut().unwrap().closed = false;
    assert!(Applique::default().make(&p, 0).is_err());
}
#[test]
fn needle_table_matches_and_detects_conflicts() {
    let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    let mut p = project(closed());
    p.layers[0].inks[0] = stock[1].clone();
    p.layers[0].inks[0].needle = 1;
    let (matched, d) = rack_match(&p, &stock).unwrap();
    assert_eq!(matched, [stock[1].clone()]);
    assert_eq!(d, [0.]);
    assert!(check_rack(&p.layers[0].inks, &stock).is_err());
    check_rack(&matched, &stock).unwrap();
    for problem in ["1", "16", "0"] {
        assert!(
            rack(
                THREAD_SAMPLE
                    .replace("2,範例", &format!("{problem},範例"))
                    .as_bytes()
            )
            .is_err()
        );
    }
    assert!(rack(THREAD_SAMPLE.replace("#106659", "=#106659").as_bytes()).is_err());
}
#[test]
fn grouped_strokes_keep_internal_cuts() {
    let mut raw = rows(4);
    let end = raw.len();
    raw.push(Point::new(-100, -15, Kind::Trim));
    raw.extend(rows(4));
    let l = Layer::new("字", raw);
    let r = glyph::sections(&l.points, 4);
    assert_eq!(r.len(), 2);
    let merged = std::iter::once(0..l.points.len()).collect::<Vec<_>>();
    let font = glyph::from_groups(&l, "林", &merged).unwrap();
    assert!(glyph::validate(&font));
    assert!(String::from_utf8(font).unwrap().contains("Trim"));
    let mut l = l;
    l.points[end].op = Kind::Color;
    assert!(glyph::from_groups(&l, "林", &merged).is_err());
}
fn reference(dir: &std::path::Path) -> std::path::PathBuf {
    let mut raw = b"AS98\x1a".to_vec();
    for y in 0..48 {
        for x in 0..48 {
            raw.extend(
                [if (2..46).contains(&x) && (20..28).contains(&y) {
                    16
                } else {
                    255
                }; 3],
            )
        }
    }
    raw.push(0);
    let path = dir.join("sim.PFD");
    fs::write(&path, raw).unwrap();
    path
}
#[test]
fn ranking_and_changed_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let old = reference(root);
    let a = root.join("a.dst");
    let b = root.join("b.dst");
    fs::write(&a, project(closed()).output("TEST").unwrap()).unwrap();
    fs::write(&b, encode(&rows(8), "R", 4).unwrap()).unwrap();
    let c = Comparison::scan(old.clone(), vec![a.clone(), b.clone()]).unwrap();
    assert_eq!(c.choices[0].file, "b.dst");
    assert_eq!(
        c.confirm(0).unwrap().original.unwrap(),
        fs::read(&b).unwrap()
    );
    fs::write(&b, b"changed").unwrap();
    assert!(c.confirm(0).is_err());
    fs::write(&old, b"000020 AutoStitch PXP").unwrap();
    let v = Comparison::scan(old.clone(), vec![a, b]).unwrap();
    assert_eq!(v.skipped, 1);
    assert!(v.choices[0].score.is_none());
    fs::write(old, b"changed").unwrap();
    assert!(v.confirm(0).is_err());
}

#[test]
fn fill_axes_and_negative_coordinates() {
    for exchange in [true, false] {
        for sign in [1, -1] {
            for n in 4..=25 {
                let mut pts = rows(n);
                for p in &mut pts {
                    p.x *= sign;
                    if exchange {
                        std::mem::swap(&mut p.x, &mut p.y);
                    }
                    p.x -= 75;
                    p.y -= 45;
                }
                let original = Rows::detect(&pts).unwrap();
                for pitch in [0.25, 0.4, 0.7, 1.] {
                    let rebuilt = original.rebuild(pitch, 2.5, true).unwrap();
                    assert_eq!(rebuilt.first(), pts.first());
                    assert_eq!(rebuilt.last(), pts.last());
                    let target = Rows::detect(&rebuilt).unwrap();
                    assert_eq!(target.count() % 2, n % 2);
                    let mut routed = vec![Point::new(rebuilt[0].x, rebuilt[0].y, Kind::Jump)];
                    routed.extend_from_slice(&rebuilt);
                    let encoded = encode(&routed, "AXIS", 4).unwrap();
                    assert_eq!(
                        stats(&read(&encoded).unwrap().points).stitches,
                        rebuilt.len()
                    );
                }
            }
        }
    }
}
#[test]
fn matching_flips_only_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("mock.PFD");
    let path = dir.path().join("TEST.DST");
    let raw = vec![
        Point::new(-50, 50, Kind::Sew),
        Point::new(50, 50, Kind::Sew),
        Point::new(-50, 50, Kind::Jump),
        Point::new(-50, 50, Kind::Sew),
        Point::new(-50, -50, Kind::Sew),
    ];
    let data = encode(&raw, "SHAPE", 4).unwrap();
    let decoded = read(&data).unwrap();
    let mask = silhouette(&decoded.points).unwrap();
    let mut img = b"AS98\x1a".to_vec();
    for row in mask.as_chunks::<48>().0.iter().rev() {
        for v in row {
            img.extend([if *v { 0 } else { 255 }; 3]);
        }
    }
    img.push(1);
    fs::write(&source, img).unwrap();
    fs::write(&path, &data).unwrap();
    let c = Comparison::scan(source, vec![path]).unwrap();
    assert!(c.choices[0].score.unwrap().1);
    assert_eq!(c.confirm(0).unwrap().original.unwrap(), data);
}
#[test]
fn curved_patch_limits_and_lock() {
    let mut layer = Line {
        knots: vec![[-130, 0], [0, 100], [130, 0], [0, -100]],
        smooth: true,
        closed: true,
        ..Default::default()
    }
    .build()
    .unwrap();
    let mut p = project(layer.clone());
    let (q, svg) = Applique::default().make(&p, 0).unwrap();
    assert!(std::str::from_utf8(&svg).unwrap().contains("<polygon"));
    assert_eq!(
        stats(&read(&q.output("OVAL").unwrap()).unwrap().points).changes,
        2
    );
    layer.locked = true;
    p.layers[0] = layer;
    assert!(Applique::default().make(&p, 0).is_err());
    p.layers[0].locked = false;
    p.layers[0].modified = true;
    assert!(Applique::default().make(&p, 0).is_err());
}

//! Settings of single shapes, directions, end points and cuts.
use stitch_design::{atelier::*, dst::*, model::*, steer::*};
use zigzag_core::geom::P;
const BOX: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='40mm' height='30mm' viewBox='0 0 40 30'><path d='M0 0H40V30H0Z' fill='#217fa8'/></svg>";
const PAIR: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='60mm' height='30mm' viewBox='0 0 60 30'><path d='M0 0H25V30H0Z' fill='#217fa8'/><path d='M35 0H60V30H35Z' fill='#c03030'/></svg>";
fn art(svg: &str) -> Layer {
    Layer::svg("圖", svg.into()).unwrap()
}
fn set(l: &Layer, i: usize, change: impl Fn(&mut Method)) -> Layer {
    let mut m = l.method(i).unwrap();
    change(&mut m);
    l.digitize(i, &m.ops, &m.style, m.ink).unwrap()
}
/// The direction most of the sewn length runs in, degrees 0 to 180, to the left from level.
fn lean(l: &Layer) -> f64 {
    let (mut c, mut s) = (0., 0.);
    for w in l
        .points
        .windows(2)
        .filter(|w| w[1].op == Kind::Sew && w[0].op == Kind::Sew)
    {
        let (x, y) = ((w[1].x - w[0].x) as f64, (w[1].y - w[0].y) as f64);
        let (len, a) = (x.hypot(y), 2. * y.atan2(x));
        if len > 15. {
            c += len * a.cos();
            s += len * a.sin();
        }
    }
    (s.atan2(c).to_degrees() / 2.).rem_euclid(180.)
}
fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(180.);
    d.min(180. - d)
}
#[test]
fn settings_come_back_as_they_were_given() {
    for (mode, name) in MODES.iter().enumerate() {
        let l = art(BOX);
        let mut ops = Digitize {
            mode,
            fabric: 2,
            split: 5.,
            minimum: 0.3,
            short: false,
            tile: 4.,
            ..Default::default()
        };
        if mode == 11 {
            // Foam is a dense satin without underlay, and reads back as that.
            ops.short = true;
        }
        let style = Style {
            spacing: 1.2,
            angle: 25,
            pull: 0.3,
            length: 2.2,
            ..Default::default()
        };
        let a = l.digitize(0, &ops, &style, [1, 2, 3]).unwrap();
        let m = a.method(0).unwrap();
        assert_eq!(m.ops.mode, if mode == 11 { 1 } else { mode }, "{mode}");
        assert_eq!((m.ink, m.ops.fabric, m.ops.split), ([1, 2, 3], 2, 5.));
        assert_eq!((m.ops.minimum, m.ops.short), (0.3, ops.short));
        assert_eq!(
            (m.style.angle, m.style.pull, m.style.length),
            (25, 0.3, 2.2)
        );
        let gap = if mode == 11 { 0.84 } else { 1.2 };
        assert!(
            (m.style.spacing - gap).abs() < 0.002,
            "{mode} {}",
            m.style.spacing
        );
        assert_eq!(m.style.underlay, mode != 11);
        // Applying what the page shows changes nothing.
        let b = a.digitize(0, &m.ops, &m.style, m.ink).unwrap();
        assert_eq!(b.points, a.points, "{name}");
        assert_eq!(b.inks.len(), a.inks.len());
    }
}
#[test]
fn a_turned_shape_keeps_its_direction() {
    let mut p = Project {
        layers: vec![set(&art(BOX), 0, |m| m.style.angle = 0)],
        ..Default::default()
    };
    p.sync_colors();
    p.pivot_shape(&[0], [1.; 2], 30., true, false, 4).unwrap();
    assert!(apart(lean(&p.layers[0]), 30.) < 1.);
    let m = p.layers[0].method(0).unwrap();
    assert_eq!(m.style.angle, -30);
    let again = set(&p.layers[0], 0, |_| ());
    assert_eq!(again.points, p.layers[0].points);
    // A direction between whole degrees stays what it is.
    p.pivot_shape(&[0], [1.; 2], 7.3, true, false, 4).unwrap();
    assert_eq!(set(&p.layers[0], 0, |_| ()).points, p.layers[0].points);
}
#[test]
fn threads_stop_the_machine_only_where_they_differ() {
    let mut p = Project {
        layers: vec![art(BOX), art(BOX), art(BOX)],
        ..Default::default()
    };
    p.sync_colors();
    let parts = |p: &Project| p.schedule(&p.layers).len();
    assert_eq!(parts(&p), 1);
    let same = set(&p.layers[1], 0, |m| m.style.angle = 40);
    p.replace(1, same);
    assert_eq!(parts(&p), 1);
    // Another colour stops before and after it: the next object keeps its own.
    let other = set(&p.layers[1], 0, |m| m.ink = [200, 10, 10]);
    p.replace(1, other);
    let seen: Vec<_> = p.schedule(&p.layers).iter().map(|s| s.rgb).collect();
    assert_eq!(seen.len(), 3);
    assert_eq!((seen[0], seen[1]), (seen[2], [200, 10, 10]));
    p.output("A").unwrap();
    // Changed back, the stop before it goes away.
    let back = set(&p.layers[1], 0, |m| m.ink = seen[0]);
    p.replace(1, back);
    assert!(!p.layers[1].color);
    // A stop set by hand between equal threads stays.
    p.layers[2].color = true;
    let l = set(&p.layers[2], 0, |m| m.style.spacing = 0.5);
    p.replace(2, l);
    assert!(p.layers[2].color);
}
#[test]
fn a_chosen_thread_survives_new_stitches() {
    let mut p = Project {
        layers: vec![art(PAIR)],
        ..Default::default()
    };
    p.sync_colors();
    let mut slots = p.schedule(&p.layers);
    assert_eq!(slots.len(), 2);
    // Both colours are swapped, which only the order can tell apart.
    let (a, b) = (slots[0].rgb, slots[1].rgb);
    (slots[0].rgb, slots[1].rgb) = (b, a);
    (slots[0].code, slots[1].code) = ("1147".into(), "1076".into());
    (slots[0].needle, slots[1].needle) = (4, 9);
    p.put_schedule(&slots).unwrap();
    let m = p.layers[0].method(1).unwrap();
    assert_eq!(m.ink, slots[1].rgb);
    let l = set(&p.layers[0], 1, |m| m.style.angle = 50);
    p.replace(0, l);
    assert_eq!(p.schedule(&p.layers), slots);
}
#[test]
fn a_fade_can_be_applied_again_and_taken_back() {
    let plain = art(BOX);
    let fade = set(&plain, 0, |m| m.ops.mode = 9);
    assert_eq!(fade.doc().unwrap().shapes.len(), 2);
    for i in 0..2 {
        let m = fade.method(i).unwrap();
        assert_eq!((m.ops.mode, m.ops.second), (9, [234, 127, 53]));
        let twice = set(&fade, i, |m| m.style.angle = 20);
        assert_eq!((twice.doc().unwrap().shapes.len(), twice.parts()), (2, 2));
        let solid = set(&fade, i, |m| m.ops.mode = 0);
        assert_eq!((solid.doc().unwrap().shapes.len(), solid.parts()), (1, 1));
    }
}
#[test]
fn rows_follow_a_drawn_line() {
    let l = art(BOX);
    for (to, want) in [
        (P::new(100., 0.), 0.),
        (P::new(100., -100.), 45.),
        (P::new(0., 80.), 90.),
        (P::new(100., 57.735), 150.),
    ] {
        let a = l.steer(0, false, &[P::new(0., 0.), to]).unwrap();
        assert!(apart(lean(&a), want) < 1.5, "{want} {}", lean(&a));
        assert!(a.faces().unwrap()[0].guide.is_empty());
    }
    // Three points bend the rows, and the curve turns with the object.
    let arc = [P::new(-180., 0.), P::new(0., -90.), P::new(180., 0.)];
    let bent = l.steer(0, false, &arc).unwrap();
    let f = &bent.faces().unwrap()[0];
    assert_eq!(f.guide.len(), 3);
    assert!(f.guide.iter().zip(arc).all(|(a, b)| a.dist(b) < 0.2));
    assert!(bent.method(0).unwrap().curved);
    let side = |l: &Layer, left: bool| {
        let mut part = l.clone();
        part.points.retain(|p| (p.x < 0) == left && p.x.abs() > 60);
        lean(&part)
    };
    assert!(side(&bent, true) > 8. && side(&bent, true) < 60.);
    assert!(side(&bent, false) > 120. && side(&bent, false) < 172.);
    let mut p = Project {
        layers: vec![bent.clone()],
        ..Default::default()
    };
    p.pivot_shape(&[0], [1.; 2], 90., true, false, 4).unwrap();
    let f = &p.layers[0].faces().unwrap()[0];
    assert!(f.guide[1].dist(P::new(-90., 0.)) < 0.5, "{:?}", f.guide);
    // The page keeps the curve until another angle is typed.
    assert!(set(&bent, 0, |_| ()).method(0).unwrap().curved);
    assert!(
        !set(&bent, 0, |m| m.style.angle += 20)
            .method(0)
            .unwrap()
            .curved
    );
    // Stitches that follow the outline have nothing to steer.
    let ring = set(&l, 0, |m| m.ops.mode = 4);
    assert!(!ring.faces().unwrap()[0].aims);
    assert!(ring.steer(0, false, &arc).is_err());
    assert!(l.steer(0, false, &[P::new(0., 0.); 2]).is_err());
}
#[test]
fn sewing_starts_and_ends_where_asked() {
    for mode in [0, 1, 2, 4] {
        let l = set(&art(BOX), 0, |m| m.ops.mode = mode);
        let f = &l.faces().unwrap()[0];
        for (a, b) in [
            (P::new(-200., -150.), P::new(200., 150.)),
            (P::new(200., 150.), P::new(-200., -150.)),
        ] {
            let n = l.ends(0, f.along(a), f.along(b)).unwrap();
            let sew: Vec<_> = n.points.iter().filter(|p| p.op == Kind::Sew).collect();
            let gap = |p: &Point, q: P| P::new(p.x as f64, -p.y as f64).dist(q);
            let (x, y) = (gap(sew[0], a), gap(sew[sew.len() - 1], b));
            assert!(x < 25. && y < 25., "{} {x:.0} {y:.0}", MODES[mode]);
            let m = n.faces().unwrap();
            assert!(m[0].start.is_some() && m[0].end.is_some());
            let auto = n.ends(0, None, None).unwrap();
            assert_eq!(auto.points, l.points);
        }
        assert!(l.trip(0).is_some());
    }
}
#[test]
fn a_line_cuts_what_it_crosses() {
    let l = art(PAIR);
    let both = l.cut(P::new(-400., 0.), P::new(400., 0.)).unwrap();
    assert_eq!(both.doc().unwrap().shapes.len(), 4);
    assert_eq!(both.parts(), 2);
    let one = l.cut(P::new(-400., 0.), P::new(0., 0.)).unwrap();
    assert_eq!(one.doc().unwrap().shapes.len(), 3);
    for (a, b) in [
        (P::new(-400., -400.), P::new(400., -400.)),
        (P::new(-400., 0.), P::new(-200., 0.)),
    ] {
        let e = format!("{:#}", l.cut(a, b).unwrap_err());
        assert!(e.contains("沒有切開") && !e.is_ascii(), "{e}");
        assert!(!e.contains("draw"), "{e}");
    }
    let f = &l.faces().unwrap()[0];
    assert_eq!(f.crossings(P::new(-400., 0.), P::new(0., 0.)).len(), 2);
    assert!(f.holds(P::new(-200., 0.), 1.) && !f.holds(P::new(0., 0.), 1.));
}

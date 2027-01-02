//! Many small changes have to end where one large change does.
use stitch_design::{dst::*, model::*, production::*};
fn project(l: Layer) -> Project {
    let mut p = Project {
        hoop: [300., 300.],
        layers: vec![l],
        ..Default::default()
    };
    p.sync_colors();
    p
}
fn line(mode: usize) -> Layer {
    Line {
        knots: vec![[-37, 11], [52, -23], [71, 64], [150, 90]],
        mode,
        width: 3.,
        lock: 2,
        ..Default::default()
    }
    .build()
    .unwrap()
}
fn stitches() -> Layer {
    let mut pts = vec![Point::new(-55, -10, Kind::Jump)];
    pts.extend((0..40).map(|i| Point::new(i * 9 - 55, (i % 2) * 70 - 10, Kind::Sew)));
    pts.push(Point::new(296, 60, Kind::Trim));
    Layer::new("x", pts)
}
fn turn(p: &mut Project, by: f64, times: usize, redraw: bool) {
    for _ in 0..times {
        p.reshape(&[0], [1.; 2], by, redraw, true).unwrap();
    }
}
/// Furthest needle point between two projects with the same stitches.
fn gap(a: &Project, b: &Project) -> f64 {
    let (a, b) = (&a.layers[0], &b.layers[0]);
    assert_eq!(a.points.len(), b.points.len());
    a.points
        .iter()
        .zip(&b.points)
        .map(|(p, q)| {
            libm::hypot(
                (p.x + a.x - q.x - b.x) as f64,
                (p.y + a.y - q.y - b.y) as f64,
            )
        })
        .fold(0., f64::max)
}
#[test]
fn a_full_circle_ends_where_it_began() {
    for l in [line(0), line(3), stitches()] {
        for (by, times) in [(1., 360), (15., 24), (-7.5, 48), (0.1, 3600)] {
            for redraw in [true, false] {
                let mut p = project(l.clone());
                let old = p.clone();
                turn(&mut p, by, times, redraw);
                let (a, b) = (&p.layers[0], &old.layers[0]);
                assert_eq!(a.points, b.points, "{by} {redraw}");
                assert_eq!((a.x, a.y), (b.x, b.y));
                assert_eq!((a.modified, a.spin), (false, 0.));
                assert_eq!(p.output("A").unwrap(), old.output("A").unwrap());
            }
        }
    }
}
#[test]
fn small_turns_add_up_to_one_turn() {
    for l in [line(0), stitches()] {
        let (mut a, mut b) = (project(l.clone()), project(l));
        turn(&mut a, 1., 45, true);
        turn(&mut b, 45., 1, true);
        // One unit of rounding for the needle point, one for the place of the object.
        assert!(gap(&a, &b) <= 1.5, "{}", gap(&a, &b));
        assert!((a.layers[0].spin - 45.).abs() < 1e-6);
    }
}
#[test]
fn halving_and_doubling_gives_the_original_back() {
    for keep in [true, false] {
        let mut p = project(stitches());
        let old = p.layers[0].clone();
        p.reshape(&[0], [0.5; 2], 20., true, keep).unwrap();
        p.reshape(&[0], [2.; 2], 0., true, keep).unwrap();
        p.reshape(&[0], [1.; 2], -20., true, keep).unwrap();
        assert_eq!(p.layers[0].points, old.points);
        assert_eq!((p.layers[0].x, p.layers[0].y), (old.x, old.y));
    }
}
#[test]
fn an_edit_between_two_turns_is_kept() {
    let mut p = project(stitches());
    turn(&mut p, 10., 1, true);
    p.layers[0].points[5].x += 7;
    let mut want = p.clone();
    want.layers[0].turn = None;
    turn(&mut p, 10., 1, true);
    turn(&mut want, 10., 1, true);
    assert!(gap(&p, &want) <= 2.);
    // Moving the object is no edit of its shape.
    let mut p = project(stitches());
    let old = p.layers[0].points.clone();
    turn(&mut p, 33., 1, true);
    p.layers[0].x += 40;
    turn(&mut p, -33., 1, true);
    assert_eq!(p.layers[0].points, old);
    assert_eq!((p.layers[0].x, p.layers[0].y), (40, 0));
}
#[test]
fn objects_turned_together_keep_their_places() {
    let mut p = project(line(0));
    let mut b = stitches();
    (b.x, b.y) = (210, -130);
    p.layers.push(b);
    p.sync_colors();
    let old = p.clone();
    for _ in 0..72 {
        p.reshape(&[0, 1], [1.; 2], 5., true, true).unwrap();
    }
    for (a, b) in p.layers.iter().zip(&old.layers) {
        assert_eq!((&a.points, a.x, a.y), (&b.points, b.x, b.y));
    }
    // One of them alone turns around its own middle, not around the middle of both.
    p.reshape(&[0, 1], [1.; 2], 30., true, true).unwrap();
    let [x, y, u, v] = p.sewn_box(&[1]).unwrap();
    let at = p.pivot_of(&[1]).unwrap();
    assert_eq!(at, [(x + u) as f64 / 2., (y + v) as f64 / 2.]);
}
#[test]
fn a_fixed_corner_stays_over_many_turns() {
    let mut p = project(stitches());
    let old = p.clone();
    for _ in 0..4 {
        for side in [1., -1.] {
            for _ in 0..30 {
                p.pivot_shape(&[0], [1.; 2], 3. * side, true, true, 4)
                    .unwrap();
            }
        }
    }
    assert!(gap(&p, &old) < 1e-9);
    let [x, _, _, v] = p.sewn_box(&[0]).unwrap();
    p.pivot_shape(&[0], [1.5; 2], 0., true, true, 0).unwrap();
    let [a, _, _, b] = p.sewn_box(&[0]).unwrap();
    assert!((a - x).abs() <= 1 && (b - v).abs() <= 1);
}
#[test]
fn a_long_slanted_stitch_is_split_instead_of_refused() {
    let l = Layer::new(
        "x",
        vec![
            Point::new(0, 0, Kind::Jump),
            Point::new(0, 0, Kind::Sew),
            Point::new(115, 115, Kind::Sew),
            Point::new(0, 0, Kind::Sew),
        ],
    );
    for redraw in [true, false] {
        let mut p = project(l.clone());
        turn(&mut p, 45., 1, redraw);
        assert_eq!(stats(&p.layers[0].points).stitches, 5);
        turn(&mut p, -45., 1, redraw);
        assert_eq!(p.layers[0].points, l.points);
    }
}
#[test]
fn a_turned_file_opens_again_and_turns_back() {
    let mut p = project(stitches());
    let old = p.layers[0].points.clone();
    turn(&mut p, 12.5, 3, true);
    let mut q = Project::from_package(&p.package(false).unwrap()).unwrap();
    assert!(q == p);
    turn(&mut q, -37.5, 1, true);
    assert_eq!(q.layers[0].points, old);
}
#[test]
fn text_keeps_its_angle_and_its_middle() {
    let mut p = project(lettering("山A", &Style::default(), FONT).unwrap());
    let old = p.layers[0].clone();
    turn(&mut p, 10., 36, true);
    let l = &p.layers[0];
    assert_eq!((l.x, l.y, l.spin), (old.x, old.y, 0.));
    turn(&mut p, 40., 1, true);
    let l = &p.layers[0];
    let again = l
        .reletter("山B", &l.recipe.as_ref().unwrap().1, FONT)
        .unwrap();
    assert_eq!(again.spin, 40.);
}

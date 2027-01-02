//! The way between objects: cut first, go straight to the next needle point, cut before going home.
use stitch_design::{dst::*, model::*, production::*};
fn bar(x: i32, y: i32) -> Layer {
    let mut v = vec![Point::new(x, y, Kind::Jump)];
    v.extend((0..5).map(|i| Point::new(x + 20 * i, y, Kind::Sew)));
    Layer::new("bar", v)
}
fn project(layers: Vec<Layer>) -> Project {
    let mut p = Project {
        hoop: [300., 300.],
        layers,
        ..Default::default()
    };
    p.sync_colors();
    p
}
fn way(p: &Project) -> Vec<Point> {
    p.planned(&p.layers).unwrap()
}
fn sewn(v: &[Point]) -> Vec<(i32, i32)> {
    let needle = v.iter().filter(|p| p.op == Kind::Sew);
    needle.map(|p| (p.x, p.y)).collect()
}
fn imported(points: &[Point], name: &str) -> Layer {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, encode(points, "OLD", 4).unwrap()).unwrap();
    Layer::import(&path, 50., 4, false).unwrap()
}
/// Each cut happens at the last needle point, and the next command is the move to the next one.
fn clean(v: &[Point]) {
    let mut at = (0, 0);
    for (i, p) in v.iter().enumerate() {
        if p.op == Kind::Trim {
            assert_eq!((p.x, p.y), at, "cut away from the last needle point");
            let next = v[i + 1..].iter().find(|p| p.op != Kind::Color);
            if let Some(n) = next {
                let needle = v[i + 1..].iter().find(|p| p.op == Kind::Sew).unwrap();
                assert_eq!(n.op, Kind::Jump);
                assert_eq!((n.x, n.y), (needle.x, needle.y), "detour after a cut");
            }
        }
        if p.op == Kind::Sew {
            at = (p.x, p.y);
        }
    }
    assert_eq!(v.last().unwrap().op, Kind::Trim, "no cut at the end");
}
#[test]
fn no_detour_after_a_cut() {
    for (x, y) in [(0, 0), (150, -90)] {
        let mut set = vec![bar(-300, 200), bar(300, 200), bar(300, -200)];
        for l in &mut set {
            (l.x, l.y) = (x, y);
        }
        set[2].color = true;
        let p = project(set);
        let v = way(&p);
        clean(&v);
        assert_eq!(v.iter().filter(|p| p.op == Kind::Trim).count(), 3);
        assert_eq!(v.iter().filter(|p| p.op == Kind::Color).count(), 1);
        assert_eq!(
            read(&p.output("A").unwrap())
                .unwrap()
                .points
                .last()
                .map(|p| (p.x, p.y)),
            Some((0, 0))
        );
    }
}
#[test]
fn distance_decides_over_the_cut() {
    for (gap, cuts) in [(29, 1), (30, 2), (31, 2)] {
        let mut b = bar(80 + gap, 0);
        b.link = Link::Auto;
        let p = project(vec![bar(0, 0), b]);
        let v = way(&p);
        assert_eq!(v.iter().filter(|p| p.op == Kind::Trim).count(), cuts);
    }
}
#[test]
fn an_imported_file_is_cut_where_it_ends() {
    let src = &bar(500, 300).points;
    let old = imported(src, "A.DST");
    // Alone it leaves byte for byte as it came.
    let p = project(vec![old.clone()]);
    assert_eq!(p.output("OLD").unwrap(), old.original.clone().unwrap());
    let mut all = vec![old.clone(), old.clone(), bar(0, 0)];
    all[2].link = Link::Sew;
    let p = project(all);
    let v = way(&p);
    clean(&v);
    assert_eq!(v.iter().filter(|p| p.op == Kind::Trim).count(), 3);
    assert_eq!(sewn(&v)[..10], [sewn(src), sewn(src)].concat());
    // A cut that the file holds already is not made twice.
    let mut cut = src.clone();
    cut.push(Point::new(580, 300, Kind::Trim));
    let p = project(vec![imported(&cut, "B.DST"), bar(0, 0)]);
    let v = expand(&way(&p), 4).unwrap();
    assert_eq!(stats(&v).fours, 2);
    // Moved, it still ends with a cut.
    let mut p = project(vec![old]);
    p.layers[0].x = -400;
    clean(&way(&p));
}
#[test]
fn colours_of_an_imported_file_survive() {
    let mut two = bar(0, 0).points;
    two.push(Point::new(80, 0, Kind::Color));
    two.extend(bar(200, 0).points);
    two.push(Point::new(280, 0, Kind::Color));
    let old = imported(&two, "C.DST");
    assert_eq!(old.parts(), 3);
    let p = project(vec![old, bar(0, 50)]);
    let v = way(&p);
    assert_eq!(v.iter().filter(|p| p.op == Kind::Color).count(), 2);
    p.output("C").unwrap();
}
#[test]
fn an_object_without_a_leading_move_can_be_sewn_anywhere() {
    let mut l = bar(900, 0);
    l.points.remove(0);
    for set in [vec![l.clone()], vec![bar(0, 0), l]] {
        let p = project(set);
        p.output("A").unwrap();
        clean(&way(&p));
    }
}
#[test]
fn jumps_in_a_row_are_counted_as_written() {
    for (gap, n) in [(0, 0), (100, 1), (121, 1), (122, 2), (600, 5)] {
        let mut b = bar(80 + gap, 0);
        b.link = Link::Jump;
        let p = project(vec![bar(0, 0), b]);
        let v = expand(&way(&p), p.trim).unwrap();
        let sewn = |p: &Point| p.op == Kind::Sew;
        let from = v.iter().position(|p| sewn(p) && p.x == 80).unwrap();
        let row = v[from + 1..].iter().take_while(|p| !sewn(p)).count();
        assert_eq!((p.hops(1), row), (n, n), "{gap}");
    }
}
#[test]
fn close_letters_can_stay_connected() {
    let style = Style {
        mode: 2,
        ..Default::default()
    };
    let l = lettering("山海工坊", &style, FONT).unwrap();
    let mut p = project(vec![l, bar(0, -250)]);
    let cuts = |p: &Project| way(p).iter().filter(|p| p.op == Kind::Trim).count();
    let (all, needle) = (cuts(&p), sewn(&way(&p)));
    p.profile.near = 3.;
    assert!(cuts(&p) < all);
    assert_eq!(sewn(&way(&p)), needle);
    // The looked-up source still fits every needle point.
    let v = expand(&route(&p.layers, &p.profile).unwrap(), p.trim).unwrap();
    for (i, a) in v.iter().enumerate().filter(|(_, p)| p.op == Kind::Sew) {
        let (j, k) = p.source_at(i).unwrap();
        let b = p.layers[j].points[k];
        assert_eq!((b.x, b.y), (a.x - p.layers[j].x, a.y - p.layers[j].y));
    }
    assert_eq!(p.view_mask().len(), v.len() - home(&v));
}
/// Moves back to the middle that the file writer adds.
fn home(v: &[Point]) -> usize {
    let last = v.iter().rposition(|p| p.op == Kind::Sew).unwrap();
    v[last..]
        .iter()
        .filter(|p| p.op == Kind::Jump && (p.x, p.y) != (v[last].x, v[last].y))
        .count()
}

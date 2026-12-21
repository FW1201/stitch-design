use std::{
    fs,
    io::{Cursor, Read},
};
use stitch_design::{artwork, dst::*, glyph, migration, model::*, production::*, repair::*};
fn column() -> Vec<Point> {
    (0..=20)
        .map(|i| Point::new(4 * i, 30 * (i % 2), Kind::Sew))
        .collect()
}
fn dst() -> Vec<u8> {
    encode(&column(), "BAR", 4).unwrap()
}
#[test]
fn resize_and_patch() {
    let v = column();
    let mut l = Layer::new("包針", v.clone());
    l.original = Some(dst());
    l.points.extend([
        Point::new(80, 0, Kind::Trim),
        Point::new(80, 0, Kind::Color),
        Point::new(80, 10, Kind::Jump),
        Point::new(90, 10, Kind::Sew),
    ]);
    let mut project = Project {
        layers: vec![l.clone()],
        ..Default::default()
    };
    let new = respace(&v, 0.4).unwrap();
    assert_eq!(new.len(), 41);
    for points in [&v[..], &v[..20]] {
        for space in [0.4, 1.2] {
            let r = respace(points, space).unwrap();
            assert_eq!(r.first(), points.first());
            assert_eq!(r.last(), points.last());
            assert_eq!(r.len() % 2, points.len() % 2);
        }
    }
    let q = project
        .checked_patch(0, l.patch(0..v.len(), &new).unwrap())
        .unwrap();
    assert_eq!(&q.layers[0].points[new.len()..], &l.points[v.len()..]);
    assert_eq!(q.layers[0].original, l.original);
    let out = read(&q.output("REPAIR").unwrap()).unwrap();
    assert_eq!(
        (stats(&out.points).changes, stats(&out.points).fours),
        (1, 1)
    );
    project.transform_density(&[0], 1, 2., true, true).unwrap();
    let pts = &project.layers[0].points;
    assert_eq!(pts.iter().take_while(|p| p.op == Kind::Sew).count(), 41);
    assert!((rails(&pts[..41]).unwrap() - 0.8).abs() < 0.03);
    let svg = String::from_utf8(outline(&v).unwrap()).unwrap();
    assert!(
        !Layer::svg("針段", svg)
            .unwrap()
            .doc()
            .unwrap()
            .shapes
            .is_empty()
    );
}
#[test]
fn reject_unsafe_replacement() {
    let mut v = column();
    let mut l = Layer::new("a", v.clone());
    l.x = 20;
    l.y = 5;
    let mut line = l.recover_line(0).unwrap();
    line.mode = 1;
    line.step = 4.;
    let new = l.patch_line(0..v.len(), &line).unwrap();
    assert_eq!(new.points.len(), 61);
    assert_eq!(new.x, 20);
    let mut p = Project {
        layers: vec![l.clone()],
        ..Default::default()
    };
    p.profile
        .zones
        .push(vec![[30, 1], [30, 38], [60, 38], [60, 1]]);
    assert!(p.checked_patch(0, new).is_err());
    line.knots[0][0] += 1;
    assert!(l.patch_line(0..v.len(), &line).is_err());
    v[6].op = Kind::Jump;
    assert!(l.patch(0..v.len(), &v).is_err() && rails(&v).is_err());
    v[6] = v[5];
    assert!(respace(&v, 0.4).is_err());
    l.locked = true;
    assert!(l.patch(0..v.len(), &v).is_err());
}
#[test]
fn vector_text() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="80"><text x="10" y="60" font-family="Missing" font-size="50">山海</text></svg>"#;
    let layer = artwork::vector("字", svg.into()).unwrap();
    assert!(!layer.source.as_ref().unwrap().contains("<text"));
    assert!(!layer.doc().unwrap().shapes.is_empty());
    assert!(artwork::vector("字", svg.replace("山海", "\u{10ffff}")).is_err());
}
#[test]
fn embedded_image() {
    let svg = include_str!("fixtures/embedded.svg");
    let png = artwork::render(svg).unwrap();
    let img = image::load_from_memory(&png).unwrap().into_rgba8();
    assert_eq!(img.get_pixel(480, 480).0, [170, 34, 17, 255]);
    for bad in [
        "file:",
        "https:",
        "data:image/jpeg;base64,",
        "data:image/svg+xml;base64,",
    ] {
        assert!(artwork::render(&svg.replace("data:image/png;base64,", bad)).is_err())
    }
}
#[test]
fn bx_cap_and_baseline() {
    let font = include_bytes!("fixtures/synthetic.bx");
    assert!(glyph::validate(font));
    let s = Style {
        height: 10.,
        ..Default::default()
    };
    let l = lettering("Hh", &s, font).unwrap();
    let ink: Vec<_> = l.points.iter().filter(|p| p.op == Kind::Sew).collect();
    assert_eq!(ink.len(), 10);
    assert_eq!(ink[0].y, ink[5].y);
    assert_eq!(ink[1].y - ink[0].y, 100);
    assert_eq!(ink[6].y - ink[5].y, 60);
    assert!(glyph::coverage(font, "Hh海海").unwrap().contains("缺 1 字"));
    encode(&l.points, "SAMPLE", 4).unwrap();
}
#[test]
fn glyph_table() {
    let d = tempfile::tempdir().unwrap();
    let files = [d.path().join("1.DST")];
    let table = d.path().join("a.csv");
    fs::write(&files[0], dst()).unwrap();
    let header = "檔名,字元,基線mm,字寬%\n";
    fs::write(&table, format!("{header}1.DST,山,0,100\n1.DST,U+6D77,1,50")).unwrap();
    let font = migration::from_table(&table, &files).unwrap();
    let s = Style {
        height: 6.,
        ..Default::default()
    };
    let a = lettering("山", &s, &font).unwrap();
    let b = lettering("海", &s, &font).unwrap();
    let size = |l: &Layer| stats(&l.points).size().0;
    assert_eq!(size(&a), size(&b) * 2.);
    assert_eq!(a.points.last().unwrap().y + 10, b.points.last().unwrap().y);
    assert!(
        glyph::coverage(&font, "山海田田")
            .unwrap()
            .contains("缺 1 字")
    );
    for bad in [
        "1.DST,山,0,100\n1.DST,山,0,99",
        "../1.DST,海,0,90",
        "1.DST,山,NaN,90",
        "1.DST,山,0,301",
    ] {
        fs::write(&table, format!("{header}{bad}")).unwrap();
        assert!(migration::from_table(&table, &files).is_err());
    }
}
#[test]
fn migration_review() {
    let d = tempfile::tempdir().unwrap();
    let paths = ["A.PFD", "a.dst", "=B.PXP", "C.PFD", "C.dst"].map(|v| d.path().join(v));
    fs::write(&paths[0], b"AS98").unwrap();
    fs::write(&paths[1], dst()).unwrap();
    fs::write(&paths[2], b"000020 AutoStitch PXP").unwrap();
    let mut embedded = b"AS98".to_vec();
    embedded.extend(dst());
    fs::write(&paths[3], embedded).unwrap();
    fs::write(&paths[4], encode(&column(), "OTHER", 4).unwrap()).unwrap();
    let bytes = migration::archive(&paths).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 2);
    let mut report = String::new();
    zip.by_name("Review.csv")
        .unwrap()
        .read_to_string(&mut report)
        .unwrap();
    assert!(report.contains("'=B.PXP") && report.contains("不一致"));
    let mut bytes = vec![];
    zip.by_name("Import001.stitch")
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    let path = d.path().join("copy.stitch");
    fs::write(&path, bytes).unwrap();
    assert_eq!(
        Project::load(&path).unwrap().layers[0].original,
        Some(dst())
    );
}
#[test]
fn paper_and_foam() {
    let line = Line {
        knots: vec![[0, 0], [180, 0]],
        mode: 3,
        ..Default::default()
    };
    let foam = line.foam().unwrap();
    assert!(foam.caps > 0);
    let mut p = Project {
        layers: vec![foam.build().unwrap()],
        ..Default::default()
    };
    let sheet = String::from_utf8(p.placement_sheet(0, 5., 3.).unwrap()).unwrap();
    assert_eq!(sheet.matches("<circle").count(), 8);
    assert!(p.placement_sheet(0, 2., 3.).is_err());
    p.profile
        .zones
        .push(vec![[48, 13], [52, 13], [52, 33], [48, 33]]);
    assert!(p.output("FOAM").is_ok());
    assert!(p.placement_sheet(0, 5., 3.).is_err());
    p.profile.oval = true;
    assert!(p.profile.disc_clearance([30., 30.], 10., 10., 1.5).is_err());
    let mut closed = line;
    closed.closed = true;
    assert!(closed.foam().is_err());
}
#[test]
fn find_inside_mixed_sequences() {
    let mut pts = vec![Point::new(0, 0, Kind::Jump), Point::new(0, 0, Kind::Sew)];
    pts.extend(column());
    pts.extend([
        Point::new(80, 0, Kind::Sew),
        Point::new(80, 0, Kind::Color),
        Point::new(0, 0, Kind::Jump),
    ]);
    pts.extend(column());
    let ranges = candidates(&pts);
    assert_eq!(ranges, vec![2..23, 26..47]);
    for r in ranges {
        rails(&pts[r]).unwrap();
    }
    for n in 0..pts.len() {
        for r in candidates(&pts[..n]) {
            assert!(rails(&pts[r]).is_ok())
        }
    }
    let mut v = column();
    v[10].op = Kind::Trim;
    assert!(candidates(&v).iter().all(|r| !r.contains(&10)));
}

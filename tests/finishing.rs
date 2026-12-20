use std::fs;
use stitch_design::{artwork::*, dst::*, model::*, production::*, transfer::*, zones::*};
use zigzag_core::trace;
fn sample() -> Project {
    let l = Line {
        knots: vec![[0, 0], [100, 0], [100, 80], [200, 80]],
        ..Default::default()
    }
    .build()
    .unwrap();
    Project {
        layers: vec![l],
        ..Default::default()
    }
}
fn poly() -> Vec<[i32; 2]> {
    parse_polygon("4,-1;6,-1;6,2;4,1").unwrap()
}
#[test]
fn exclusions() {
    for invalid in [
        "1,1;2,2;3,3",
        "1,2;4,4;1,4;4,2",
        "1,2;3,4",
        "0,0;4,0;2,0;1,1",
        "NaN,1;1,1;2,4",
        "0.22,4;2,1;4,1",
    ] {
        assert!(parse_polygon(invalid).is_err(), "{invalid}")
    }
    let mut s = Profile {
        zones: vec![poly()],
        ..Default::default()
    };
    for op in [Kind::Jump, Kind::Sew] {
        assert!(!s.inside(&[Point::new(90, 0, op)], [50., 50.]));
    }
    let mid = Point::new(10, 60, Kind::Jump);
    assert!(!s.inside(&[mid, Point::new(100, 0, Kind::Jump)], [50., 50.]));
    assert!(s.inside(&[mid, Point::new(100, 60, Kind::Jump), mid], [50., 50.]));
    assert!(!s.inside(&[Point::new(40, -10, Kind::Jump)], [50., 50.]));
    s.zones[0] = parse_polygon("-1,-2;3,-1;3,2;-1,2").unwrap();
    assert!(!s.inside(&[], [50., 50.]));
}
#[test]
fn exclusion_batch_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.stitch");
    let mut p = sample();
    p.profile.zones.push(poly());
    p.save(&file, false).unwrap();
    let mut q = Project::load(&file).unwrap();
    assert_eq!(q.profile.zones, p.profile.zones);
    assert!(q.output("TEST").unwrap_err().to_string().contains("禁區"));
    assert!(
        q.compose(
            &Row {
                name: "山".into(),
                code: "ART".into(),
                ..Default::default()
            },
            FONT
        )
        .unwrap_err()
        .to_string()
        .contains("禁區")
    );
    q.profile.mirror_x = true;
    q.output("TEST").unwrap();
}
#[test]
fn resized_stitch_only() {
    let v = [
        Point::new(0, 0, Kind::Sew),
        Point::new(110, 0, Kind::Sew),
        Point::new(110, 0, Kind::Color),
        Point::new(110, 0, Kind::Trim),
        Point::new(10, 30, Kind::Jump),
        Point::new(40, 30, Kind::Sew),
    ];
    let mut p = Project {
        layers: vec![Layer::new("a", v.to_vec())],
        ..Default::default()
    };
    p.profile.max_stitch = 4.;
    p.transform_set(&[0], 1, 3., true).unwrap();
    let after = &p.layers[0].points;
    assert_eq!(stats(after).changes, 1);
    assert_eq!(after.iter().filter(|p| p.op == Kind::Trim).count(), 1);
    assert!(stats(after).stitches > 6);
    p.output("RESIZE").unwrap();
    let v = [0, 1, 2, 7, 7].map(|x| Point::new(x, 0, Kind::Sew));
    let q = stitch_design::finishing::restep(&v, 4., true).unwrap();
    assert_eq!(q.len(), 3);
}
#[test]
fn four_corner_modes() {
    let mut line = Line {
        knots: vec![[0, 0], [100, 0], [100, 100], [170, 70], [100, 100]],
        mode: 3,
        step: 1.5,
        ..Default::default()
    };
    let mut options = vec![];
    for i in 0..4 {
        line.corner = i;
        let s = line.build().unwrap();
        assert!(!options.contains(&s.points));
        options.push(s.points.clone());
        encode(&s.points, "ANGLE", 4).unwrap();
    }
    line.caps = 2;
    assert!(line.build().unwrap().points.len() > options[3].len());
    line.closed = true;
    assert!(line.build().is_err());
}
#[test]
fn manual_runs_and_zip() {
    let dir = tempfile::tempdir().unwrap();
    let p = sample();
    let target = dir.path().join("原稿.zip");
    fs::write(&target, bundle(&p, "COPY").unwrap()).unwrap();
    assert!(open_pair(&target).unwrap().layers[0].line.is_some());
    let mut l = p.layers[0].clone();
    l.x = 10;
    l.points.extend([
        Point::new(20, 0, Kind::Jump),
        Point::new(20, 0, Kind::Sew),
        Point::new(35, 10, Kind::Sew),
    ]);
    assert_eq!(l.runs_for_edit().len(), 2);
    assert_eq!(l.recover_line(1).unwrap().knots, [[30, 0], [45, 10]]);
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    use std::io::Write;
    z.start_file("COPY.DST", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(&p.output("OTHER").unwrap()).unwrap();
    z.start_file("COPY.stitch", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(&p.package(false).unwrap()).unwrap();
    fs::write(&target, z.finish().unwrap().into_inner()).unwrap();
    assert!(open_pair(&target).is_err());
}
#[test]
fn legacy_and_alphabet() {
    let dir = tempfile::tempdir().unwrap();
    let dst = dir.path().join("U+5C71.dst");
    let dst2 = dir.path().join("海.dst");
    let data = sample().output("GLYPH").unwrap();
    fs::write(&dst, &data).unwrap();
    fs::write(&dst2, &data).unwrap();
    let font = alphabet(&[dst.clone(), dst2]).unwrap();
    lettering("山海", &Style::default(), &font).unwrap();
    assert!(alphabet(&[dst.clone(), dst.clone()]).is_err());
    for h in [&b"AS98"[..], b"000020 AutoStitch PXP"] {
        let path = dir.path().join("old");
        fs::write(&path, h).unwrap();
        let a = handoff(&path, &dst).unwrap();
        assert_eq!(a.original.unwrap(), data);
        assert!(a.note.contains("人工配對"));
        assert_eq!(fs::read(&path).unwrap(), h);
    }
}
#[test]
fn stages_registered() {
    let mut p = sample();
    for x in [12, 21] {
        let mut l = p.layers[0].clone();
        l.x = x;
        l.color = true;
        p.layers.push(l)
    }
    p.profile.center = true;
    p.profile.angle = 1;
    p.profile.offset = [4, 2];
    let all = read(&p.output("STAGE").unwrap()).unwrap().points;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(p.stages("STAGE").unwrap())).unwrap();
    let mut parts = vec![];
    for i in 1..=3 {
        use std::io::Read;
        let mut bytes = vec![];
        z.by_name(&format!("STAGE{i}.DST"))
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let v = read(&bytes).unwrap().points;
        assert_eq!(stats(&v).changes, 0);
        assert_eq!(stats(&v).end, (0, 0));
        parts.extend(v.into_iter().filter(|p| p.op == Kind::Sew));
    }
    assert_eq!(
        parts,
        all.into_iter()
            .filter(|p| p.op == Kind::Sew)
            .collect::<Vec<_>>()
    );
    assert!(p.stages("TOOLONG8").is_err());
}
#[test]
fn mounted() {
    let mut p = sample();
    p.profile.center = true;
    p.profile.angle = 1;
    p.profile.mirror_x = true;
    let csv = String::from_utf8(p.mounted_positions(0, 2., 3.).unwrap()).unwrap();
    assert!(csv.contains("1,4.00,10.00,0.00,3.0,—"));
    assert!(csv.contains("2,4.00,8.00,2.00,3.0,重疊"));
}
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="38mm" height="24mm" viewBox="0 0 380 240"><defs><linearGradient id="g"><stop stop-color="#cc3300"/><stop offset="1" stop-color="#081122"/></linearGradient><clipPath id="c"><circle cx="190" cy="120" r="90"/></clipPath></defs><path fill="white" d="M0 0h380v240H0z"/><path clip-path="url(#c)" fill="url(#g)" d="M10 10h360v220H10z"/></svg>"##;
#[test]
fn image_effects() {
    assert!(complex(SVG).unwrap());
    assert!(
        render(r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="a.png"/></svg>"#).is_err()
    );
    let png = render(SVG).unwrap();
    let a = image::load_from_memory(&png).unwrap().into_rgba8();
    assert_eq!(a.get_pixel(70, 70).0, [255; 4]);
    assert_ne!(a.get_pixel(410, 280), a.get_pixel(540, 280));
    let opts = trace::TraceOptions {
        width_mm: 40.,
        colors: 3,
        ..Default::default()
    };
    for mode in 0..=4 {
        let e = ImageMode {
            mode,
            trim: [2, 3, 2, 3],
            ..Default::default()
        };
        let l = e.convert("設計", &png, &opts).unwrap();
        assert!(l.raster.is_some());
        let data = encode(&l.points, "TRACE", 4).unwrap();
        assert!(stats(&read(&data).unwrap().points).stitches > 10);
    }
}

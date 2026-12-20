use stitch_design::{dst::*, glyph, model::*, transfer::*};
#[test]
fn modes_and_glyphs() {
    let mut s = Style::default();
    let mut layers = vec![];
    for (i, c) in ["山", "海", "田"].iter().enumerate() {
        s.mode = i;
        let l = lettering(c, &s, FONT).unwrap();
        assert!(stats(&l.points).stitches > 5);
        layers.push(l);
    }
    let library = glyph::library(&layers).unwrap();
    assert!(glyph::validate(&library));
    s.vertical = true;
    let l = lettering("山海", &s, &library).unwrap();
    assert!(encode(&l.points, "AB", 4).is_ok());
    assert!(lettering("日", &s, &library).is_err());
    let z = lettering("繁體", &s, FONT).unwrap();
    let (w, h) = stats(&z.points).size();
    assert!(h > w);
    s.width = 15.;
    s.fit_width = false;
    assert!(lettering("山海", &s, FONT).is_err());
}
#[test]
fn image_trace() {
    let dir = tempfile::tempdir().unwrap();
    let img = image::RgbImage::from_fn(100, 100, |x, y| {
        image::Rgb(if x > 20 && x < 80 && y > 20 && y < 80 {
            [0u8, 40, 120]
        } else {
            [255, 255, 255]
        })
    });
    for ext in ["png", "jpg"] {
        let path = dir.path().join(format!("合成圖.{ext}"));
        img.save(&path).unwrap();
        let l = Layer::import(&path, 25., 2, true).unwrap();
        assert!(stats(&l.points).stitches > 20);
    }
}
#[test]
fn same_name_different_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut target = Folder(dir.path());
    let a = encode(&[Point::new(10, 10, Kind::Sew)], "TEST", 4).unwrap();
    let b = encode(&[Point::new(10, 20, Kind::Sew)], "TEST", 4).unwrap();
    assert!(target.deliver("TEST", &a).unwrap());
    assert!(target.deliver("TEST", &b).is_err());
    assert_eq!(std::fs::read(dir.path().join("TEST.DST")).unwrap(), a);
}
#[test]
fn raw_jumps_and_trim() {
    let mut p = vec![Point::new(2, 4, Kind::Sew)];
    p.extend([Point::new(2, 4, Kind::Jump); 4]);
    let b = encode(&p, "RAW", 4).unwrap();
    assert_eq!(b, encode(&p, "RAW", 2).unwrap());
    p.push(Point::new(2, 4, Kind::Trim));
    for n in 1..=9 {
        let d = encode(&p, "RAW", n).unwrap();
        assert_eq!(d.len(), b.len() + n * 3);
        assert_eq!(read(&d).unwrap().reported[0], 4);
    }
}
#[test]
fn before_write_and_resume() {
    use stitch_design::batch;
    let d = tempfile::tempdir().unwrap();
    let mut dest = Folder(d.path());
    let mut p = Project::default();
    for i in 1..=2 {
        p.rows.push(Row {
            name: "海".into(),
            id: "=2+2".into(),
            code: format!("A{i}"),
            selected: true,
            ..Default::default()
        })
    }
    std::fs::write(d.path().join("A2.DST"), "different").unwrap();
    assert_eq!(p.batch(FONT, true, Some(&mut dest)).unwrap(), (0, 1));
    assert!(!d.path().join("A1.DST").exists());
    assert_eq!(p.batch(FONT, false, Some(&mut dest)).unwrap(), (1, 1));
    p.rows[1].code = "A3".into();
    assert_eq!(p.batch(FONT, true, Some(&mut dest)).unwrap(), (1, 0));
    let path = d.path().join("report.csv");
    batch::report(&p.rows, &path).unwrap();
    assert!(std::fs::read_to_string(path).unwrap().contains("'=2+2"));
}
#[test]
fn golden_dst() {
    use Kind::*;
    let p = Point::new;
    let b = encode(
        &[p(1, 1, Sew), p(1, 1, Trim), p(1, 1, Color), p(0, 0, Sew)],
        "TRIAL",
        4,
    )
    .unwrap();
    let mut expected=b"LA:TRIAL           \rST:      4\rCO:  2\r+X:    1\r-X:    0\r+Y:    1\r-Y:    0\rAX:+    0\rAY:+    0\rMX:+    0\rMY:+    0\rPD:******\r\x1a".to_vec();
    expected.resize(512, 32);
    expected.extend([
        129, 0, 3, 0, 0, 131, 0, 0, 131, 0, 0, 131, 0, 0, 131, 0, 0, 195, 66, 0, 3, 0, 0, 243,
    ]);
    assert_eq!(b, expected);
}

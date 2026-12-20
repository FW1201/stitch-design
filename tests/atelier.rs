use stitch_design::{atelier::*, dst::*, glyph, model::*, production::*, sheet};
fn art() -> Layer {
    Layer::svg("名牌",r#"<svg xmlns="http://www.w3.org/2000/svg" width="30mm" height="20mm" viewBox="0 0 30 20"><path fill="teal" fill-rule="evenodd" d="M1 1 H29 V19 H1Z M12 7 H18 V13 H12Z"/></svg>"#.into()).unwrap()
}
#[test]
fn stitches() {
    let l = art();
    let mut errors = vec![];
    for (mode, k) in MODES.iter().enumerate() {
        let r = l.digitize(
            0,
            &Digitize {
                mode,
                ..Default::default()
            },
            &Style::default(),
            [10, 72, 136],
        );
        match r {
            Ok(n) => {
                let a = stats(&n.points);
                println!(
                    "{k} {} stitches {} parts {:?}",
                    a.stitches,
                    n.parts(),
                    n.inks.iter().map(|s| s.hex()).collect::<Vec<_>>()
                );
                if let Err(e) = encode(&n.points, "SAMPLE", 4) {
                    errors.push(format!("{k}: {e}"))
                }
            }
            Err(e) => errors.push(format!("{k}: {e:#}")),
        }
    }
    assert!(errors.is_empty(), "{errors:?}");
}
#[test]
fn editing() {
    let l = art();
    let doc = l.doc().unwrap();
    println!(
        "offset {:?}, anchor {:?}, bounds {:?}",
        doc.offset,
        doc.edit_path(0).unwrap()[0].anchors[0].p,
        stats(&l.points).bounds
    );
    let a = l.offset_outline(0, 1., 2.).unwrap();
    assert!(stats(&a.points).size().0 > stats(&l.points).size().0);
    assert!(a.doc().unwrap().edit_path(0).unwrap().len() >= 2);
    let b = l.slice(0, [[-30., 0.], [30., 0.]]).unwrap();
    assert_eq!(b.doc().unwrap().shapes.len(), 2);
    assert!(l.slice(0, [[0., 30.], [1., 32.]]).is_err());
}
#[test]
fn grouped() {
    let mut p = Project::default();
    let mut a = art();
    a.x = -200;
    let mut b = a.clone();
    b.x = 200;
    p.layers = vec![a, b];
    p.transform_set(&[0, 1], 2, 1., true).unwrap();
    assert_eq!(p.layers[1].y - p.layers[0].y, 400);
    let w = stats(&p.layers[0].points).size().0;
    p.transform_set(&[0, 1], 1, 0.75, true).unwrap();
    assert!((stats(&p.layers[0].points).size().0 - w * 0.75).abs() < 1.);
    p.layers[1].locked = true;
    let first = p.layers[0].points.clone();
    assert!(p.transform_set(&[0, 1], 1, 0.5, true).is_err());
    assert_eq!(first, p.layers[0].points);
}
#[test]
fn library() {
    let mut l = art();
    l.name = "字".into();
    let bytes = glyph::library(&[l]).unwrap();
    for f in [FONT, &bytes] {
        let a = lettering(
            "字字\n字字",
            &Style {
                arc: 60.,
                ..Default::default()
            },
            f,
        )
        .unwrap();
        assert!(stats(&a.points).size().1 > 15.);
    }
    let lines = zigzag_core::formats::thread_library::lines();
    let mut n = 0;
    for (i, t) in lines.iter().enumerate() {
        let c = catalog(i).unwrap();
        println!("{} {}", t.title, c.len());
        n += c.len();
        assert!(c.iter().all(Spool::valid));
        assert_eq!(nearest(c[0].rgb, &c), Some(0));
    }
    assert!(n > 100);
    println!("total {n}");
}
#[test]
fn legacy() {
    let data = encode(&art().points, "BADGE", 4).unwrap();
    for prefix in [b"AS98".as_slice(), b",\0\0\x0020 AutoStitch PXP"] {
        let mut blob = prefix.to_vec();
        assert!(embedded(&blob).is_err());
        blob.extend(&data);
        assert_eq!(embedded(&blob).unwrap(), data);
        blob.extend(&data);
        assert!(embedded(&blob).is_err());
    }
}

fn row(code: &str) -> Row {
    Row {
        code: code.into(),
        name: "山海".into(),
        selected: true,
        ..Default::default()
    }
}
#[test]
fn batch_proofs() {
    use std::io::Read;
    let mut p = Project::default();
    p.rows.push(row("ART1"));
    p.rows.push(row("ART2"));
    p.rows[1].hold = true;
    assert!(p.proofs(FONT, true, |_| Ok(())).is_err());
    let (bytes, n, bad) = p.proofs(FONT, false, |_| Ok(())).unwrap();
    assert_eq!((n, bad), (1, 1));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(z.len(), 3);
    let mut html = String::new();
    z.by_name("ART1.html")
        .unwrap()
        .read_to_string(&mut html)
        .unwrap();
    assert!(html.contains("山海") && html.contains("width:50mm") && html.contains("100%"));
    assert!(z.by_name("ART1.csv").is_ok());
    assert!(z.by_name("Index.csv").is_ok());
    assert!(!p.rows[0].done);
    p.rows[1] = row("ART1");
    assert!(p.proofs(FONT, false, |_| Ok(())).is_err());
}
#[test]
fn frame_and_consumables() {
    let mut p = Project::default();
    p.layers.push(art());
    p.sync_colors();
    let v = read(&p.output("SAMPLE").unwrap()).unwrap().points;
    let basic = sheet::inspect(&v, p.trim, &p.profile);
    let c = &mut p.profile;
    c.fabric_mm = 0.5;
    c.tail_mm = 20.;
    c.waste = 5.;
    c.efficiency = 80.;
    c.setup_secs = 60.;
    c.copies = 8;
    c.exchange_secs = 15.;
    let info = sheet::inspect(&v, p.trim, c);
    assert!(info.supply > basic.supply && info.seconds > basic.seconds);
    assert!((info.total_seconds - 165. - 8. * info.seconds).abs() < 1e-6);
    assert!(c.inside(&v, [32., 21.]));
    c.oval = true;
    assert!(!c.inside(&v, [32., 21.]));
    c.frame_center = [900, 900];
    assert!(p.output("SAMPLE").is_err());
    assert!(p.compose(&row("ART"), FONT).is_err());
}
#[test]
fn preserved_islands() {
    let mut p = Project::default();
    for x in [250, 80, -150, 100, 280] {
        let mut l = art();
        l.x = x;
        p.layers.push(l)
    }
    p.layers[2].locked = true;
    p.layers[3].hidden = true;
    let (before, after) = p.arrange(true).unwrap();
    assert!(before > 0. && after > 0.);
    assert_eq!(p.layers[2].x, -150);
    let out = p.output("ORDER").unwrap();
    assert!(p.view_mask().contains(&false));
    for l in &mut p.layers {
        l.hidden = false
    }
    assert_eq!(out, p.output("ORDER").unwrap());
}
#[test]
fn split() {
    let l = art()
        .digitize(
            0,
            &Digitize {
                mode: 9,
                ..Default::default()
            },
            &Style::default(),
            [40, 79, 134],
        )
        .unwrap();
    let parts = l.split_runs().unwrap();
    assert_eq!(parts.len(), 2);
    assert_ne!(parts[0].inks, parts[1].inks);
    assert_eq!(
        parts
            .iter()
            .map(|l| stats(&l.points).stitches)
            .sum::<usize>(),
        stats(&l.points).stitches
    );
}

#[test]
fn paired_copy() {
    use stitch_design::transfer::{bundle, source_for, verify_copy};
    let mut p = Project::default();
    p.layers.push(art());
    p.rows.push(row("PRIVATE"));
    let bytes = bundle(&p, "PATCH").unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    z.extract(dir.path()).unwrap();
    let dst = dir.path().join("PATCH.DST");
    let path = dir.path().join("PATCH.stitch");
    let q = source_for(&dst, &path).unwrap();
    assert!(q.rows.is_empty());
    assert!(q.layers[0].source.is_some());
    let bytes = std::fs::read(dst).unwrap();
    assert!(verify_copy(&p, "PATCH", &bytes).is_ok());
    p.profile.offset = [10, 15];
    assert!(verify_copy(&p, "PATCH", &bytes).is_err());
}
#[test]
fn sequin_positions() {
    let l = Line {
        knots: vec![[0, 0], [100, 0]],
        ..Default::default()
    }
    .build()
    .unwrap();
    let csv = String::from_utf8(placements(&l, 2.5).unwrap()).unwrap();
    assert!(csv.contains("10.00,0.00,10.00"));
    assert_eq!(csv.lines().count(), 6)
}
#[test]
fn migration_and_lock() {
    let mut p = Project::default();
    p.layers.push(art());
    let original = p.output("ORDER").unwrap();
    let dir = tempfile::tempdir().unwrap();
    for v in 1..=3 {
        p.version = v;
        let path = dir.path().join(format!("v{v}.stitch"));
        p.save(&path, false).unwrap();
        let q = Project::load(&path).unwrap();
        assert_eq!(q.version, 3);
        assert_eq!(q.output("ORDER").unwrap(), original);
    }
}

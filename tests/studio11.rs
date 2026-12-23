use stitch_design::{dst::*, fabric::*, glyph, matching::*, model::*, production::*, repair::*};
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

fn encode_band(pts: &[Point], code: &str) -> Vec<u8> {
    let mut path = vec![Point::new(pts[0].x, pts[0].y, Kind::Jump)];
    path.extend_from_slice(pts);
    encode(&path, code, 4).unwrap()
}
fn band(n: i32) -> Vec<Point> {
    (0..n)
        .map(|i| Point::new(i * 4 - 160, 30 * (i % 2), Kind::Sew))
        .collect()
}
#[test]
fn gradation_both_ways_and_parity() {
    for n in [80, 81, 82, 83] {
        let orig = band(n);
        for (a, b) in [(0.4, 1.2), (1.2, 0.4), (0.4, 0.8), (0.7, 0.7)] {
            let q = graduated(&orig, a, b).unwrap();
            let last = q.len() - 1;
            assert_eq!(q.len() % 2, orig.len() % 2);
            assert_eq!(&q[..2], &orig[..2]);
            assert_eq!(&q[last - 1..], &orig[orig.len() - 2..]);
            if a == b {
                assert_eq!(q, respace(&orig, a).unwrap());
            } else {
                assert_eq!((q[2].x - q[0].x) < (q[last].x - q[last - 2].x), a < b);
            }
        }
        assert!(graduated(&orig, 0., 0.6).is_err());
        assert!(graduated(&orig, 0.5, f32::NAN).is_err());
    }
}
#[test]
fn gradation_keeps_control_records() {
    let mut pts = band(81);
    pts.extend([
        Point::new(160, 0, Kind::Trim),
        Point::new(160, 0, Kind::Color),
        Point::new(-160, 0, Kind::Jump),
    ]);
    pts.extend(band(80));
    let l = Layer::new("dual", pts);
    let ranges = candidates(&l.points);
    let q = l.refit_gradient(&ranges, 0.4, 0.8).unwrap();
    let events = |p: &Layer| {
        p.points
            .iter()
            .filter(|x| x.op != Kind::Sew)
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(events(&l), events(&q));
    let v = read(&encode_band(&q.points, "GRAD")).unwrap();
    let st = stats(&v.points);
    assert_eq!((st.fours, st.changes), (1, 1));
    assert!(l.refit_gradient(&[0..82, 84..164], 0.4, 0.8).is_err());
}
#[test]
fn frame_uses_output_direction_and_oval() {
    let mut p = project(vec![rect(0, 60, 135)]);
    p.hoop = [60., 40.];
    p.profile.oval = true;
    let (q, _) = p.fit_frame(&[0], [60., 30.], 0., 4, true, false).unwrap();
    let [x, y, u, v] = q.sewn_box(&[0]).unwrap();
    assert!(u - x > 490 && v - y < 230);
    assert!(q.output("FIT").is_ok());
    p.profile.angle = 1;
    let (r, _) = p.fit_frame(&[0], [60., 30.], 0., 4, true, false).unwrap();
    let [x, y, u, v] = r.sewn_box(&[0]).unwrap();
    assert!(v - y > 490 && u - x < 230);
    assert!(r.output("FIT").is_ok());
    p.profile.zones = vec![vec![[-10, -10], [10, -10], [10, 10], [-10, 10]]];
    assert!(p.fit_frame(&[0], [60., 30.], 0., 4, true, false).is_err());
    assert!(p.fit_frame(&[0], [0., 30.], 0., 4, true, false).is_err());
}
#[test]
fn ancestry_does_not_depend_on_order_or_winding() {
    let mut p = project(vec![
        rect(0, 240, 180),
        rect(0, 45, 34),
        rect(0, 180, 130),
        rect(0, 105, 80),
    ]);
    p.layers[3].line.as_mut().unwrap().knots.reverse();
    let ids = [0, 1, 2, 3];
    let spec = Applique {
        allowance: 0.5,
        ..Default::default()
    };
    assert!(spec.make_set(&p, &ids).is_err());
    let (q, svg) = spec.make_contours(&p, &ids, true).unwrap();
    let s = String::from_utf8(svg).unwrap();
    assert!(s.find("hole-1").unwrap() < s.find("piece-3").unwrap());
    assert!(s.find("piece-3").unwrap() < s.find("hole-2").unwrap());
    assert_eq!(q.sewn_box(&[5]).unwrap(), [-51, -40, 51, 40]);
    assert_eq!(q.sewn_box(&[7]).unwrap(), [-99, -74, 99, 74]);
    assert_eq!(q.schedule(&q.layers).len(), 3);
    assert!(q.stages("NEST").is_ok());
    p.layers[3] = rect(0, 175, 128);
    assert!(spec.make_contours(&p, &ids, true).is_err());
}
#[test]
fn photo_reference_invalidates_on_change() {
    let dir = tempfile::tempdir().unwrap();
    let file = |s: &str| dir.path().join(s);
    let raw = encode_band(&band(81), "TURN");
    let pts = read(&raw).unwrap().points;
    let mask = silhouette(&pts).unwrap();
    std::fs::write(file("old.pxp"), b"000020 AutoStitch PXP").unwrap();
    std::fs::write(file("x.dst"), &raw).unwrap();
    std::fs::write(
        file("a.dst"),
        project(vec![rect(0, 90, 90)]).output("OTHER").unwrap(),
    )
    .unwrap();
    let mut cmp = Comparison::scan(file("old.pxp"), vec![file("a.dst"), file("x.dst")]).unwrap();
    assert!(cmp.mask.is_none());
    for dark in [true, false] {
        let pic = image::GrayImage::from_fn(48, 48, |x, y| {
            image::Luma([if mask[(48 * y + x) as usize] == dark {
                255
            } else {
                0
            }])
        });
        pic.save(file("shot.png")).unwrap();
        cmp.use_photo(file("shot.png"), dark, 128).unwrap();
        assert_eq!(cmp.choices[0].file, "x.dst");
        assert_eq!(
            cmp.confirm(0).unwrap().original.as_deref(),
            Some(raw.as_slice())
        );
        std::fs::write(file("shot.png"), b"changed").unwrap();
        assert!(cmp.confirm(0).is_err());
        cmp.use_original();
        assert!(cmp.mask.is_none() && cmp.choices[0].score.is_none());
        assert_eq!(cmp.choices[0].file, "a.dst");
    }
}
#[test]
fn rack_constraints_refuse_impossible_assignment() {
    let mut stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    stock[1].material = "人造絲".into();
    stock[1].weight = "30".into();
    let mut slots = stock.clone();
    slots[1].rgb = slots[0].rgb;
    let mut rules = RackRules {
        material: true,
        weight: true,
        fixed: true,
    };
    for distinct in [true, false] {
        assert_eq!(rules.suggest(&slots, &stock, distinct).unwrap().0, stock);
    }
    slots[0].needle = 2;
    assert!(rules.suggest(&slots, &stock, true).is_err());
    assert!(rules.suggest(&slots, &stock, false).is_err());
    rules.fixed = false;
    assert_eq!(rules.suggest(&slots, &stock, true).unwrap().0, stock);
    slots[1].weight = "50".into();
    assert!(rules.suggest(&slots, &stock, true).is_err());
    slots[1].weight.clear();
    assert!(rules.suggest(&slots, &stock, true).is_ok());
}
#[test]
fn font_merge_preserves_selected_metrics() {
    let make = |name: &str, w: i32| {
        let mut l = rect(0, w, 40);
        l.name = name.into();
        l
    };
    let a = glyph::library(&[make("V", 34), make("I", 12)]).unwrap();
    let b = glyph::library(&[make("V", 42), make("L", 24)]).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&b[5..]).unwrap();
    json["widths"] = serde_json::json!({"V":82});
    json["baseline"]["V"] = serde_json::json!(1.5);
    let mut extra = b"STF2\n".to_vec();
    extra.extend(serde_json::to_vec(&json).unwrap());
    let mut m = glyph::FontMerge::inspect(&a, &extra).unwrap();
    assert_eq!(m.conflicts, vec![('V', false)]);
    assert_eq!(m.additions, 1);
    let main = m.export().unwrap();
    m.conflicts[0].1 = true;
    let swapped = m.export().unwrap();
    let x: serde_json::Value = serde_json::from_slice(&swapped[5..]).unwrap();
    assert_eq!(x["widths"]["V"], 82.0);
    assert_eq!(x["baseline"]["V"], 1.5);
    assert_ne!(main, swapped);
    assert!(glyph::layout("VIL", &Style::default(), &swapped).is_ok());
    assert!(glyph::FontMerge::inspect(b"invalid", &extra).is_err());
}

#[test]
#[ignore = "requires local operator samples"]
fn local_gradient_scan() {
    let mut counts = [0usize; 9];
    let mut rows = Vec::new();
    let events = |pts: &[Point]| {
        pts.iter()
            .filter(|p| p.op != Kind::Sew)
            .copied()
            .collect::<Vec<_>>()
    };
    for entry in std::fs::read_dir(std::env::var_os("STITCH_LOCAL_SAMPLES").unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_symlink()
            || !path.is_file()
            || !path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".dst")
        {
            continue;
        }
        let raw = std::fs::read(&path).unwrap();
        let l = Layer::import(&path, 50., 1, false).unwrap();
        assert_eq!(l.original.as_deref(), Some(raw.as_slice()));
        let ranges = candidates(&l.points);
        counts[0] += 1;
        counts[1] += ranges.len();
        let eligible = ranges
            .into_iter()
            .filter(|r| graduated(&l.points[r.clone()], 0.4, 1.2).is_ok())
            .collect::<Vec<_>>();
        counts[2] += eligible.len();
        if !eligible.is_empty() {
            let q = l.refit_gradient(&eligible, 0.4, 1.2).unwrap();
            assert_eq!(events(&l.points), events(&q.points));
            assert_eq!(l.points.first(), q.points.first());
            assert_eq!(l.points.last(), q.points.last());
            counts[3] += 1;
            let orig = stats(&l.points);
            let p = project(vec![l]);
            let status = |out: anyhow::Result<Vec<u8>>| {
                out.map_or_else(|e| e.to_string(), |_| "通過".to_owned())
            };
            let original_check = status(p.output("ORIG"));
            counts[4] += usize::from(original_check == "通過");
            let changed = project(vec![q.clone()]);
            let edit_check = status(changed.output("EDIT"));
            let mut notes = "未找到倍率".to_owned();
            let mut stitches = None;
            if let Ok(rebuilt) = p.checked_patch(0, q) {
                let bytes = rebuilt.output("EDIT").unwrap();
                let pts = read(&bytes).unwrap().points;
                let s = stats(&pts);
                assert_eq!(s.end, (0, 0));
                assert_eq!((s.changes, s.fours), (orig.changes, orig.fours));
                assert_eq!(
                    pts,
                    expand(&rebuilt.planned(&rebuilt.layers).unwrap(), rebuilt.trim).unwrap()
                );
                counts[5] += 1;
            }
            if let Ok((sized, result)) = changed.fit_frame(&[0], [90., 50.], 0., 4, true, false) {
                notes = result;
                let bytes = sized.output("FIT").unwrap();
                let s = stats(&read(&bytes).unwrap().points);
                assert_eq!(s.end, (0, 0));
                assert_eq!((s.changes, s.fours), (orig.changes, orig.fours));
                counts[6] += 1;
                counts[7] += s.fours;
                counts[8] += s.changes;
                stitches = Some(s.stitches);
            }
            rows.push(serde_json::json!({
                "crc": crc32fast::hash(&raw),
                "runs":candidates(&p.layers[0].points).len(),
                "eligible":eligible.len(),"original":orig.stitches,
                "before":original_check,"after":edit_check,"fit":notes,
                "fitted":stitches,"edited":stats(&changed.layers[0].points).stitches
            }));
        }
        assert_eq!(raw, std::fs::read(path).unwrap());
    }
    assert!(counts[0] > 0);
    if std::env::var_os("STITCH_PRIVATE_REPORT").is_some() {
        std::fs::create_dir_all(".local").unwrap();
        let f = std::fs::File::create_new(".local/gradient11.json").unwrap();
        serde_json::to_writer(f, &rows).unwrap();
    }
    println!(
        "gradient files / candidates / eligible / rebuilt files / default original / default edited / fitted / trims / changes: {counts:?}"
    );
}

#[test]
fn fixed_duplicate_needles_can_share_a_free_segment() {
    let stock = rack(THREAD_SAMPLE.as_bytes()).unwrap();
    let mut slots = vec![stock[0].clone(); 3];
    slots[0].needle = 0;
    slots[2].needle = stock[1].needle;
    let rules = RackRules {
        fixed: true,
        ..Default::default()
    };
    let (proposed, _) = rules.suggest(&slots, &stock[..2], true).unwrap();
    assert_eq!(proposed[0], stock[0]);
    assert_eq!(proposed[1], stock[0]);
    assert_eq!(proposed[2], stock[1]);
    slots[2].rgb = stock[1].rgb;
    slots[2].needle = stock[0].needle;
    assert!(rules.suggest(&slots, &stock, true).is_err());
}

#[test]
fn reference_jpeg_alpha_and_invalid_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str| dir.path().join(name);
    let raw = encode_band(&band(81), "MATCH");
    std::fs::write(file("test.pxp"), b"000020 AutoStitch PXP").unwrap();
    std::fs::write(file("a.dst"), &raw).unwrap();
    let mut cmp = Comparison::scan(file("test.pxp"), vec![file("a.dst")]).unwrap();
    let image = image::GrayImage::from_fn(160, 80, |x, y| {
        image::Luma([if x > 12 && x < 150 && y > 30 && y < 44 {
            0
        } else {
            255
        }])
    });
    image.save(file("ref.jpg")).unwrap();
    cmp.use_photo(file("ref.jpg"), false, 128).unwrap();
    assert!(cmp.confirm(0).is_ok());
    let mask = cmp.mask.clone();
    for (name, w, h) in [
        ("tiny.png", 3, 30),
        ("blank.png", 160, 80),
        ("wide.png", 4097, 12),
    ] {
        image::RgbaImage::new(w, h).save(file(name)).unwrap();
        assert!(cmp.use_photo(file(name), false, 128).is_err());
        assert_eq!(cmp.mask, mask);
    }
    assert_eq!(cmp.photo_name().unwrap(), "ref.jpg");
    std::fs::write(file("a.dst"), encode_band(&band(79), "MATCH")).unwrap();
    assert!(cmp.confirm(0).is_err());
}

#[test]
fn nested_contours_stop_at_thirteen_and_keep_all_levels() {
    let p = project(
        (0..14)
            .map(|i| rect(0, 260 - i * 18, 260 - i * 18))
            .collect(),
    );
    let ids = (0..14).collect::<Vec<_>>();
    let spec = Applique {
        width: 1.,
        inset: 0.2,
        allowance: 0.2,
        ..Default::default()
    };
    let (next, data) = spec.make_contours(&p, &ids[..13], true).unwrap();
    let svg = String::from_utf8(data).unwrap();
    assert_eq!(svg.matches("id=\"piece-").count(), 7);
    assert_eq!(svg.matches("id=\"hole-").count(), 6);
    assert!(svg.contains("data-depth=\"12\""));
    assert_eq!(next.layers.len(), 40);
    assert_eq!(
        next.layers.last().unwrap().points,
        p.layers.last().unwrap().points
    );
    assert!(spec.make_contours(&p, &ids, true).is_err());
}

#[test]
fn disjoint_alphabets_and_repeated_merge() {
    let make = |c: &str| {
        let mut l = rect(0, 34, 40);
        l.name = c.into();
        glyph::library(&[l]).unwrap()
    };
    let a = make("山");
    let b = make("海");
    let m = glyph::FontMerge::inspect(&a, &b).unwrap();
    assert!(m.conflicts.is_empty());
    let together = m.export().unwrap();
    let repeat = glyph::FontMerge::inspect(&together, &b).unwrap();
    assert_eq!(repeat.conflicts, vec![('海', false)]);
    assert_eq!(repeat.export().unwrap(), together);
    assert!(glyph::layout("山海", &Style::default(), &together).is_ok());
}

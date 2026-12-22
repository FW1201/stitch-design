use std::{
    fs,
    io::{Cursor, Read},
};
use stitch_design::{artwork, dst::*, glyph, migration, model::*, production::*, repair::*};

fn bar(x: i32) -> Vec<Point> {
    (0..21)
        .map(|i| Point::new(x + 4 * i, 30 * (i % 2), Kind::Sew))
        .collect()
}
fn project() -> Project {
    let mut p = Project::default();
    for i in 0..4 {
        let mut l = Line {
            knots: vec![[0, 0], [90, 0], [110, 15]],
            ..Default::default()
        }
        .build()
        .unwrap();
        l.y = i * 45;
        l.color = i != 0;
        p.layers.push(l);
    }
    p.sync_colors();
    p
}
#[test]
fn mixed_density_and_manual_columns() {
    let mut raw = vec![Point::new(-5, 0, Kind::Sew)];
    raw.extend(bar(0));
    raw.extend([
        Point::new(80, 0, Kind::Trim),
        Point::new(80, 0, Kind::Color),
        Point::new(100, 0, Kind::Jump),
    ]);
    raw.extend(bar(100));
    let intervals = candidates(&raw);
    assert_eq!(intervals, [1..22, 25..46]);
    let mut l = Layer::new("兩段", raw.clone());
    let first = l.refit_columns(&intervals[..1], 0.4).unwrap();
    assert_eq!(first.points[0], raw[0]);
    assert_eq!(&first.points[42..], &raw[22..]);
    let next = l.refit_columns(&intervals, 0.4).unwrap();
    assert_eq!(next.points.len(), 86);
    assert_eq!(&next.points[42..45], &raw[22..25]);
    assert!(l.refit_columns(&[1..22, 19..39], 0.4).is_err());
    assert_eq!(l.points, raw);
    let mut p = Project {
        layers: vec![l.clone()],
        ..Default::default()
    };
    p.profile.max_stitch = 10.;
    p.reshape(&[0], [2., 1.], 0., true, true).unwrap();
    let q = &p.layers[0].points;
    assert_eq!(q.len(), 86);
    // Fixed endpoints give rail lengths 16.0 + 14.4 mm over 20 + 19 intervals.
    assert!((rails(&q[1..42]).unwrap() - 30.4 / 39.).abs() < 1e-6);
    assert!(
        q[1..42]
            .windows(3)
            .all(|v| (7..=8).contains(&(v[2].x - v[0].x)))
    );
    assert_eq!(
        q.iter()
            .filter(|p| p.op != Kind::Sew)
            .map(|p| p.op)
            .collect::<Vec<_>>(),
        [Kind::Trim, Kind::Color, Kind::Jump]
    );
    l.locked = true;
    assert!(l.refit_columns(&intervals, 0.4).is_err());
}
#[test]
fn original_requires_unchanged_color_count() {
    let bytes = encode(&bar(0), "BAR", 4).unwrap();
    let old = read(&bytes).unwrap();
    let mut l = Layer::new("來源", old.points.clone());
    l.original = Some(bytes);
    l.x = 75;
    l.inks = vec![Spool::new(5)];
    l.points[4].y += 3;
    l.modified = true;
    let clean = l.restore_dst().unwrap();
    assert_eq!(clean.points, old.points);
    assert_eq!(clean.inks, l.inks);
    assert_eq!(clean.x, 75);
    l.points[4].op = Kind::Color;
    assert!(l.restore_dst().is_err());
}
#[test]
fn color_card_inheritance() {
    let mut p = project();
    p.layers[1].color = false;
    p.layers[2].inks[0].needle = 7;
    p.sync_colors();
    let before = p.schedule(&p.layers);
    let (mut slots, de) = p.match_brand(0).unwrap();
    assert_eq!(slots.len(), 3);
    assert!(de.iter().all(|v| v.is_finite()));
    assert_eq!(slots[1].needle, 7);
    slots[2] = before[2].clone();
    p.put_schedule(&slots).unwrap();
    assert_eq!(p.schedule(&p.layers), slots);
    assert_eq!(p.layers[0].inks, p.layers[1].inks);
    let saved = p.clone();
    assert!(p.put_schedule(&slots[..2]).is_err());
    assert!(p == saved);
}
#[test]
fn sampler_map_and_typeset() {
    let mut v = bar(10);
    v.extend([Point::new(90, 0, Kind::Jump); 4]);
    v.push(Point::new(130, 0, Kind::Jump));
    v.extend(bar(130));
    v.push(Point::new(210, 0, Kind::Color));
    v.extend(bar(250));
    let l = Layer::new("三字", v);
    assert_eq!(glyph::sections(&l.points, 0).len(), 2);
    assert_eq!(glyph::sections(&l.points, 4).len(), 3);
    assert_eq!(glyph::sections(&l.points, 5).len(), 2);
    for text in ["山", "山海海", "山 海"] {
        assert!(glyph::from_sampler(&l, text, 4).is_err());
    }
    let font = glyph::from_sampler(&l, "山海月", 4).unwrap();
    assert!(glyph::validate(&font));
    let s = Style {
        height: 6.,
        ..Default::default()
    };
    let l = lettering("月海", &s, &font).unwrap();
    assert_eq!(stats(&l.points).stitches, 42);
    assert!(lettering("花", &s, &font).is_err());
}
#[test]
fn legacy_thumbnail() {
    let mut b = b"AS98\x1a".to_vec();
    b.extend(vec![255; 48 * 48 * 3]);
    b.extend(b"metadata");
    assert!(migration::thumbnail(&b, false).is_err());
    b[5..8].fill(32);
    for flip in [true, false] {
        let png = migration::thumbnail(&b, flip).unwrap();
        let pic = image::load_from_memory(&png).unwrap().into_rgb8();
        assert_eq!(pic.get_pixel(0, if flip { 47 } else { 0 }).0, [32; 3]);
    }
    b[6] = 111;
    assert!(migration::thumbnail(&b, false).is_err());
    assert!(migration::thumbnail(&b[..130], false).is_err());
}
#[test]
fn explicit_pairs_require_selected_files_and_no_ambiguity() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    let old = p.join("原稿.PXP");
    let dst = p.join("B2.DST");
    let csv = p.join("Pairs.csv");
    let label = b"000020 AutoStitch PXP";
    let data = encode(&bar(0), "BAR", 4).unwrap();
    fs::write(&old, label).unwrap();
    fs::write(&dst, &data).unwrap();
    let files = vec![old.clone(), dst.clone()];
    let map = "原始檔,DST\r\n原稿.PXP,B2.DST\r\n";
    fs::write(&csv, map).unwrap();
    let z = migration::paired(&files, Some(&csv)).unwrap();
    let mut z = zip::ZipArchive::new(Cursor::new(z)).unwrap();
    assert!(z.by_name("Import001.stitch").is_ok());
    for invalid in [map.replace("B2", "../B2"), format!("{map}原稿.PXP,B2.DST")] {
        fs::write(&csv, invalid).unwrap();
        assert!(migration::paired(&files, Some(&csv)).is_err());
    }
    fs::write(&csv, map).unwrap();
    fs::write(&old, [&label[..], &data, &data].concat()).unwrap();
    assert!(artwork::handoff(&old, &dst).is_err());
    let z = migration::paired(&files, Some(&csv)).unwrap();
    let z = zip::ZipArchive::new(Cursor::new(z)).unwrap();
    assert_eq!(z.len(), 1);
}
#[test]
fn custom_stage_files_registered() {
    let mut p = project();
    p.profile.center = true;
    p.profile.angle = 1;
    p.profile.offset = [12, 23];
    let all = read(&p.output("FULL").unwrap()).unwrap().points;
    let mut z = zip::ZipArchive::new(Cursor::new(p.separate("JOB", &[1, 3]).unwrap())).unwrap();
    let mut result = Vec::new();
    for (index, count) in [(1, 0), (2, 1), (3, 0)] {
        let mut raw = vec![];
        z.by_name(&format!("JOB{index}.DST"))
            .unwrap()
            .read_to_end(&mut raw)
            .unwrap();
        let part = read(&raw).unwrap().points;
        assert_eq!(stats(&part).changes, count);
        assert_eq!(stats(&part).end, (0, 0));
        result.extend(part.into_iter().filter(|s| s.op == Kind::Sew));
    }
    assert_eq!(
        result,
        all.into_iter()
            .filter(|s| s.op == Kind::Sew)
            .collect::<Vec<_>>()
    );
    for bad in [vec![], vec![0], vec![2, 2], vec![3, 2], vec![4]] {
        assert!(p.separate("JOB", &bad).is_err());
    }
    assert!(p.separate("LONGCODE", &[1]).is_err());
    assert!(p.separate("LPT", &[1]).is_err());
}
#[test]
fn foam_and_placement() {
    let mut p = project();
    let next = p.foam_lines(&[0, 2]).unwrap();
    assert!(next.layers[0].line.as_ref().unwrap().caps > 0);
    assert_eq!(next.layers[2].y, p.layers[2].y);
    assert!(next.layers[1] == p.layers[1]);
    assert_eq!(next.schedule(&next.layers), p.schedule(&p.layers));
    p.layers[2].locked = true;
    assert!(p.foam_lines(&[0, 2]).is_err());
    assert_eq!(p.layers[0].line.as_ref().unwrap().mode, 0);
    let (pitch, count) = p.clear_pitch(&[0], 1.5, 3.).unwrap();
    assert!(pitch >= 3. && count >= 2);
    p.placement_set(&[0], pitch, 3.).unwrap();
}

#[test]
#[ignore = "requires the operator's private comparison set"]
fn local_read_only_validation() {
    let root = std::env::var_os("STITCH_LOCAL_SAMPLES").unwrap();
    fn walk(dir: &std::path::Path, c: &mut [usize; 4]) {
        for f in fs::read_dir(dir).unwrap() {
            let file = f.unwrap().path();
            if file.is_symlink() {
                continue;
            }
            if file.is_dir() {
                walk(&file, c);
                continue;
            }
            let name = file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            let ext = name.rsplit('.').next().unwrap_or_default();
            if !matches!(ext, "pxp" | "pfd" | "dst") {
                continue;
            }
            let b = fs::read(&file).unwrap();
            if ext == "dst" {
                c[0] += 1;
                let d = read(&b).unwrap();
                let layer = Layer::new("test", d.points.clone());
                let mut p = Project {
                    layers: vec![layer],
                    ..Default::default()
                };
                p.profile.max_stitch = 10.;
                let events = |v: &[Point]| {
                    v.iter()
                        .filter(|pt| pt.op != Kind::Sew)
                        .map(|pt| pt.op)
                        .collect::<Vec<_>>()
                };
                for (scale, angle) in [
                    ([1.1, 1.1], 0.),
                    ([0.8, 0.8], 0.),
                    ([1.25, 0.9], 15.),
                    ([1., 1.], 90.),
                    ([-1., 1.], 0.),
                ] {
                    let mut copy = p.clone();
                    copy.reshape(&[0], scale, angle, true, true).unwrap();
                    let commands = &copy.layers[0].points;
                    assert_eq!(events(&d.points), events(commands));
                    let out = read(&encode(commands, "LOCAL", 4).unwrap()).unwrap();
                    assert_eq!(stats(&out.points).end, (0, 0));
                    assert_eq!(stats(&out.points).changes, stats(&d.points).changes);
                    assert_eq!(stats(&out.points).fours, stats(&d.points).fours);
                    assert_eq!(out.reported[2..], stats(&out.points).bounds);
                    let plan = copy.planned(&copy.layers).unwrap();
                    let routed = read(&encode(&plan, "ROUTED", 4).unwrap()).unwrap();
                    assert_eq!(stats(&routed.points).end, (0, 0));
                    assert_eq!(stats(&routed.points).changes, stats(&d.points).changes);
                    if angle == 90. || scale[0] < 0. {
                        copy.reshape(&[0], scale, -angle, true, true).unwrap();
                        assert_eq!(copy.layers[0].points, d.points);
                    }
                }
                c[3] += candidates(&d.points).len();
            } else {
                artwork::legacy_label(&b).unwrap();
                if ext == "pfd" {
                    let png = migration::thumbnail(&b, false).unwrap();
                    let options = zigzag_core::trace::TraceOptions {
                        width_mm: 30.,
                        colors: 3,
                        remove_background: true,
                        ..Default::default()
                    };
                    let l = artwork::ImageMode::default()
                        .convert("draft", &png, &options)
                        .unwrap();
                    assert!(stats(&l.points).stitches > 0);
                    c[1] += 1;
                } else {
                    c[2] += 1;
                }
            }
            assert!(fs::read(file).unwrap() == b);
        }
    }
    let mut counter = [0; 4];
    let root = std::path::Path::new(&root);
    walk(root, &mut counter);
    let mut sources = Vec::new();
    let mut dst = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_file() || path.is_symlink() {
            continue;
        }
        let name = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        if name.ends_with(".dst") {
            dst.push(path)
        } else if name.ends_with(".pfd") || name.ends_with(".pxp") {
            sources.push(path)
        }
    }
    for old in sources {
        let result = stitch_design::matching::Comparison::scan(old, dst.clone()).unwrap();
        println!(
            "candidate scans {}, thumbnail present {}",
            result.choices.len(),
            result.mask.is_some()
        );
    }
    assert!(counter[0] > 0, "no DST files in sample folder");
    println!(
        "local DST {}, AS98 thumbnail {}, PXP labels {}, candidate runs {}",
        counter[0], counter[1], counter[2], counter[3]
    );
}

#[test]
fn fill_underlay_tie_at_three_mm() {
    // Intel formerly inserted an extra midpoint on the left of 山.
    let l = lettering("山", &Style::default(), FONT).unwrap();
    assert_eq!(stats(&l.points).stitches, 195);
    assert_eq!(
        crc32fast::hash(&serde_json::to_vec(&l.points).unwrap()),
        650676040
    );
    let copy = Layer::svg("山", l.source.unwrap()).unwrap();
    assert_eq!(copy.points, l.points);
    let plain = Style {
        underlay: false,
        ..Default::default()
    };
    assert!(
        !lettering("山", &plain, FONT)
            .unwrap()
            .source
            .unwrap()
            .contains("_us=")
    );
}

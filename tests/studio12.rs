use stitch_design::{dst::*, fabric::*, matching::*, model::*, production::*, repair::*, sheet::*};
fn project(layers: Vec<Layer>) -> Project {
    let mut p = Project {
        layers,
        ..Default::default()
    };
    p.sync_colors();
    p
}
fn rect(x: i32, y: i32, a: i32, b: i32) -> Layer {
    let mut l = Line {
        closed: true,
        knots: vec![[-a, -b], [a, -b], [a, b], [-a, b]],
        ..Default::default()
    }
    .build()
    .unwrap();
    l.x = x;
    l.y = y;
    l
}
/// Two rails, `tall` apart, turned by `deg`.
fn column(n: i32, tall: f64, deg: f64) -> Vec<Point> {
    let (s, c) = deg.to_radians().sin_cos();
    (0..n)
        .map(|i| {
            let (x, y) = (i as f64 * 2., if i % 2 == 1 { tall } else { 0. });
            let at = |v: f64| v.round() as i32;
            Point::new(at(x * c - y * s), at(x * s + y * c), Kind::Sew)
        })
        .collect()
}
fn events(pts: &[Point]) -> Vec<Point> {
    pts.iter().filter(|p| p.op != Kind::Sew).copied().collect()
}
fn mean_width(v: &[Point]) -> f64 {
    let d = |q: &[Point]| ((q[1].x - q[0].x) as f64).hypot((q[1].y - q[0].y) as f64);
    v.windows(2).map(d).sum::<f64>() / (v.len() - 1) as f64 / 10.
}

#[test]
fn thin_strip_fits_best_on_the_diagonal() {
    let mut p = project(vec![rect(0, 0, 200, 10)]);
    p.hoop = [60., 60.];
    let all = p
        .fit_angles(&[0], [60., 60.], 0., 4, true, true, false)
        .unwrap();
    assert_eq!(all.len(), 12);
    assert_eq!(all[0].angle, 45., "rises to the right on a tie");
    assert!(all.windows(2).all(|q| q[0].zoom >= q[1].zoom - 0.001));
    let level = all.iter().find(|f| f.angle == 0.).unwrap();
    assert!(all[0].zoom > level.zoom * 1.25);
    for f in &all {
        assert!(f.size.iter().all(|&v| v <= 60.));
        let [x, y, u, v] = f.project.sewn_box(&[0]).unwrap();
        assert_eq!(f.size, [(u - x) as f64 / 10., (v - y) as f64 / 10.]);
        f.project.output("TURN").unwrap();
    }
    // At least as large as the older two-way comparison for the same angle.
    let (two, _) = p.fit_frame(&[0], [60., 60.], 0., 4, true, true).unwrap();
    let [x, _, u, _] = two.sewn_box(&[0]).unwrap();
    assert!(level.size[0] >= (u - x) as f64 / 10. - 0.3);
}
#[test]
fn centring_follows_the_output_direction() {
    for angle in 0..4 {
        for (mirror_x, mirror_y) in [(false, false), (true, false), (false, true)] {
            let mut p = project(vec![rect(200, -120, 150, 80), rect(0, 0, 8, 8)]);
            p.hoop = [100., 60.];
            p.profile.angle = angle;
            p.profile.mirror_x = mirror_x;
            p.profile.mirror_y = mirror_y;
            p.profile.offset = [15, -10];
            p.profile.frame_center = [20, 12];
            let kept = p
                .fit_angles(&[0], [100., 60.], 0., 4, true, true, false)
                .unwrap();
            let moved = p
                .fit_angles(&[0], [100., 60.], 0., 4, true, true, true)
                .unwrap();
            assert!(moved[0].zoom > kept[0].zoom && moved[0].centered);
            let best = &moved[0].project;
            assert_eq!(best.layers[1], p.layers[1], "other objects stay");
            let mut one = best.clone();
            one.layers.truncate(1);
            let pts = one.planned(&one.layers).unwrap();
            let sewn: Vec<_> = pts.iter().filter(|q| q.op == Kind::Sew).collect();
            let mid = |f: fn(&Point) -> i32| {
                (sewn.iter().map(|q| f(q)).min().unwrap()
                    + sewn.iter().map(|q| f(q)).max().unwrap()) as f64
                    / 2.
            };
            assert!((mid(|q| q.x) - 20.).abs() <= 1.5, "{angle} {mirror_x}");
            assert!((mid(|q| q.y) - 12.).abs() <= 1.5, "{angle} {mirror_y}");
        }
    }
}
#[test]
fn angle_search_respects_clamps_and_locks() {
    let mut p = project(vec![rect(0, 0, 120, 20)]);
    p.hoop = [60., 60.];
    // Clamps to the left and right leave the upright direction as the best one.
    p.profile.zones = vec![
        vec![[-290, -290], [-90, -290], [-90, 290], [-290, 290]],
        vec![[90, -290], [290, -290], [290, 290], [90, 290]],
    ];
    let all = p
        .fit_angles(&[0], [60., 60.], 0., 4, true, true, true)
        .unwrap();
    assert_eq!(all[0].angle, 90.);
    assert!(all.iter().all(|f| f.project.output("CLAMP").is_ok()));
    assert!(
        p.fit_angles(&[0], [0., 60.], 0., 4, true, true, true)
            .is_err()
    );
    p.layers[0].locked = true;
    assert!(
        p.fit_angles(&[0], [60., 60.], 0., 4, true, true, true)
            .is_err()
    );
}

#[test]
fn widening_keeps_ends_and_reaches_the_asked_width() {
    for deg in [0., 17., 45., 90., 200.] {
        for n in [40, 41] {
            let run = column(n, 15., deg);
            for mm in [-0.3_f32, -0.1, 0., 0.1, 0.2, 0.5, 1.] {
                let out = widen(&run, mm).unwrap();
                assert_eq!(out.len(), run.len());
                assert_eq!((out[0], out[n as usize - 1]), (run[0], run[n as usize - 1]));
                let inner = |v: &[Point]| mean_width(&v[2..v.len() - 2]);
                let gain = inner(&out) - inner(&run);
                assert!((gain - 2. * mm as f64).abs() <= 0.04, "{deg} {mm} {gain}");
            }
            assert_eq!(widen(&run, 0.).unwrap(), run);
        }
    }
    let run = column(40, 15., 0.);
    assert!(widen(&run, 1.2).is_err() && widen(&run, f32::NAN).is_err());
    // 0.6 mm wide, so 0.3 mm less on each side leaves nothing.
    assert!(widen(&column(40, 6., 0.), -0.3).is_err());
    // A crossing longer than one DST record is refused.
    assert!(widen(&column(40, 118., 0.), 0.5).is_err());
}
/// A narrow stroke with a tight right-angled corner in the middle.
fn corner() -> Vec<Point> {
    let mut mid: Vec<([f64; 2], [f64; 2])> = (0..70)
        .map(|i| ([-150. + i as f64 * 1.9, 40.], [0., 1.]))
        .collect();
    let [x, y] = mid[69].0;
    for i in 1..=15 {
        let (s, c) = (i as f64 * 6.).to_radians().sin_cos();
        mid.push(([x + 12. * s, y - 12. + 12. * c], [s, c]));
    }
    let [x, y] = mid.last().unwrap().0;
    mid.extend((1..60).map(|i| ([x, y - i as f64 * 1.9], [1., 0.])));
    mid.iter()
        .enumerate()
        .map(|(i, (p, n))| {
            let side = if i % 2 == 0 { -6. } else { 6. };
            let at = |k: usize| (p[k] + n[k] * side).round() as i32;
            Point::new(at(0), at(1), Kind::Sew)
        })
        .collect()
}
#[test]
fn split_keeps_order_ends_and_the_gradient() {
    let run = corner();
    let whole = Recipe::Pitch(0.4, 1.2);
    assert_eq!(candidates(&run), vec![0..144]);
    assert!(whole.apply(&run).is_err());
    let parts = split_to_fit(&run, whole);
    assert!(parts.len() > 1, "{parts:?}");
    let kept: usize = parts.iter().map(|p| p.0.len()).sum();
    assert!(kept * 10 >= run.len() * 9, "{kept} of {}", run.len());
    // The pitch runs on across the cuts instead of starting over.
    let pitch: Vec<f64> = parts
        .iter()
        .map(|(r, share)| rails(&whole.part(*share).apply(&run[r.clone()]).unwrap()).unwrap())
        .collect();
    assert!(pitch.windows(2).all(|q| q[0] < q[1]), "{pitch:?}");
    let straight = column(80, 15., 0.);
    assert_eq!(
        split_to_fit(&straight, whole),
        vec![(0..80, [0., 1.])],
        "a usable stretch is never cut"
    );
    for recipe in [
        whole,
        Recipe::Pitch(1.6, 0.3),
        Recipe::Pitch(0.8, 0.8),
        Recipe::Width(-0.3),
    ] {
        let parts = split_to_fit(&run, recipe);
        assert!(parts.windows(2).all(|q| q[0].0.end <= q[1].0.start));
        for (r, share) in &parts {
            let part = recipe.part(*share);
            let out = part.apply(&run[r.clone()]).unwrap();
            assert_eq!(out.first(), run[r.clone()].first());
            assert_eq!(out.last(), run[r.clone()].last());
        }
    }
    let (Recipe::Pitch(a, b), Recipe::Pitch(c, d)) = (
        Recipe::Pitch(0.4, 1.2).part([0., 0.5]),
        Recipe::Pitch(0.4, 1.2).part([0.5, 1.]),
    ) else {
        unreachable!()
    };
    assert!((a, d) == (0.4, 1.2) && (b - 0.8).abs() < 1e-6 && (c - 0.8).abs() < 1e-6);
    assert!(split_to_fit(&run[..6], whole).is_empty());
}
#[test]
fn parts_leave_control_records_alone() {
    let mut pts = column(40, 15., 0.);
    pts.extend([
        Point::new(78, 15, Kind::Trim),
        Point::new(78, 15, Kind::Color),
        Point::new(-40, -30, Kind::Jump),
    ]);
    pts.extend(column(41, 15., 0.).into_iter().map(|p| Point {
        x: p.x - 40,
        y: p.y - 30,
        ..p
    }));
    let l = Layer::new("dual", pts);
    let parts: Vec<Part> = candidates(&l.points)
        .into_iter()
        .map(|r| (r, [0., 1.]))
        .collect();
    assert_eq!(parts.len(), 2);
    let wide = l.refit_parts(&parts, Recipe::Width(0.2)).unwrap();
    assert_eq!(events(&l.points), events(&wide.points));
    assert_eq!(wide.points.len(), l.points.len());
    assert!(wide.modified && wide.note.contains("加寬 2 段"));
    let ranges: Vec<_> = parts.iter().map(|p| p.0.clone()).collect();
    assert_eq!(
        l.refit_parts(&parts, Recipe::Pitch(0.4, 0.8))
            .unwrap()
            .points,
        l.refit_gradient(&ranges, 0.4, 0.8).unwrap().points,
        "whole stretches match the older command"
    );
    let mut locked = l.clone();
    locked.locked = true;
    assert!(locked.refit_parts(&parts, Recipe::Width(0.2)).is_err());
    assert!(l.refit_parts(&[], Recipe::Width(0.2)).is_err());
}

fn picture(w: u32, h: u32, ink: impl Fn(f32, f32) -> bool) -> image::GrayImage {
    image::GrayImage::from_fn(w, h, |x, y| {
        image::Luma([if ink(x as f32, y as f32) { 20 } else { 240 }])
    })
}
/// An L, so that every orientation looks different.
fn shape(x: f32, y: f32) -> bool {
    (100. ..=130.).contains(&x) && (80. ..=220.).contains(&y)
        || (100. ..=300.).contains(&x) && (190. ..=220.).contains(&y)
}
#[test]
fn crop_and_straighten_recover_a_tilted_photo() {
    let dir = tempfile::tempdir().unwrap();
    let file = |s: &str| dir.path().join(s);
    std::fs::write(file("old.pxp"), b"000020 AutoStitch PXP").unwrap();
    std::fs::write(
        file("a.dst"),
        project(vec![rect(0, 0, 90, 90)]).output("OTHER").unwrap(),
    )
    .unwrap();
    let mut cmp = Comparison::scan(file("old.pxp"), vec![file("a.dst")]).unwrap();
    picture(400, 300, shape).save(file("clean.png")).unwrap();
    cmp.use_photo(file("clean.png"), false, 150).unwrap();
    let clean = cmp.mask.clone().unwrap();
    // The same drawing, 12 degrees askew, below a dark toolbar.
    let (s, c) = 12f32.to_radians().sin_cos();
    let askew = |x: f32, y: f32| {
        let (dx, dy) = (x - 199.5, y - 149.5);
        y < 24. || shape(dx * c + dy * s + 199.5, dy * c - dx * s + 149.5)
    };
    picture(400, 300, askew).save(file("askew.png")).unwrap();
    let photo = Photo::open(file("askew.png")).unwrap();
    let likeness = |cmp: &Comparison| {
        let mask = cmp.mask.as_ref().unwrap();
        let both = clean.iter().zip(mask).filter(|(a, b)| **a && **b).count();
        let any = clean.iter().zip(mask).filter(|(a, b)| **a || **b).count();
        both as f32 / any as f32
    };
    cmp.apply_photo(&photo, &PhotoOptions::default()).unwrap();
    let before = likeness(&cmp);
    let options = PhotoOptions {
        turn: 12.,
        crop: [0.15, 0.2, 0.85, 0.85],
        ..Default::default()
    };
    cmp.apply_photo(&photo, &options).unwrap();
    let after = likeness(&cmp);
    assert!(after > 0.85 && before < 0.5, "{before} → {after}");
    assert!(cmp.confirm(0).is_ok());
    let kept = cmp.mask.clone();
    for bad in [
        PhotoOptions {
            crop: [0.5, 0.5, 0.5, 0.9],
            ..options
        },
        PhotoOptions {
            crop: [0., 0., 1.2, 1.],
            ..options
        },
        PhotoOptions {
            turn: 60.,
            ..options
        },
        PhotoOptions {
            crop: [0.9, 0.9, 1., 1.],
            ..options
        },
    ] {
        assert!(cmp.apply_photo(&photo, &bad).is_err());
        assert_eq!(cmp.mask, kept);
    }
    std::fs::write(file("askew.png"), b"changed").unwrap();
    assert!(cmp.confirm(0).is_err(), "a changed picture is refused");
}

fn spool(needle: u8, rgb: [u8; 3], material: &str) -> Spool {
    Spool {
        needle,
        brand: "範例".into(),
        code: format!("T{needle}"),
        name: String::new(),
        rgb,
        material: material.into(),
        weight: "40".into(),
    }
}
#[test]
fn rethreading_changes_as_few_needles_as_possible() {
    use zigzag_core::formats::{delta_e2000, rgb_to_lab};
    let near = |a: &Spool, b: &Spool| delta_e2000(rgb_to_lab(a.rgb), rgb_to_lab(b.rgb));
    // Small pseudo-random racks, checked against every possible assignment.
    let mut seed = 7u32;
    let mut dice = |n: u32| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) % n
    };
    for round in 0..120 {
        let mut colour = || [0, 1, 2].map(|_| (dice(4) * 60) as u8);
        let stock: Vec<_> = (1..=4).map(|n| spool(n, colour(), "聚酯")).collect();
        let slots: Vec<_> = (0..4).map(|_| spool(0, colour(), "聚酯")).collect();
        let plan = rethread(&slots, &stock, RackRules::default(), 20.).unwrap();
        let mut distinct: Vec<&Spool> = vec![];
        for s in &slots {
            if !distinct.iter().any(|d| d.rgb == s.rgb) {
                distinct.push(s);
            }
        }
        fn keep(
            rest: &[&Spool],
            stock: &[Spool],
            used: u8,
            ok: &dyn Fn(&Spool, &Spool) -> bool,
        ) -> usize {
            let Some((first, rest)) = rest.split_first() else {
                return 0;
            };
            (0..stock.len())
                .filter(|&k| used & (1 << k) == 0 && ok(first, &stock[k]))
                .map(|k| 1 + keep(rest, stock, used | (1 << k), ok))
                .max()
                .unwrap_or(0)
                .max(keep(rest, stock, used, ok))
        }
        let most = keep(&distinct, &stock, 0, &|a, b| near(a, b) <= 20.);
        assert_eq!(plan.swaps.len(), distinct.len() - most, "round {round}");
        assert!(plan.delta.iter().all(|&d| d <= 20.), "round {round}");
        check_rack(&plan.threads, &plan.stock).unwrap();
        for (a, x) in slots.iter().zip(&plan.threads) {
            for (b, y) in slots.iter().zip(&plan.threads) {
                assert_eq!(a.rgb == b.rgb, x.needle == y.needle, "round {round}");
            }
        }
        // Empty needles come first, so nothing is taken off while one is free.
        assert!(plan.swaps.iter().all(|s| s.old.is_none()));
        assert_eq!(plan.stock.len(), stock.len() + plan.swaps.len());
    }
}
#[test]
fn rethreading_honours_rules_and_writes_a_readable_table() {
    let full: Vec<_> = (1..=15).map(|n| spool(n, [n * 16, 0, 0], "聚酯")).collect();
    let mut slots = vec![spool(0, [0, 200, 40], "聚酯"), full[2].clone()];
    slots[0].code.clear();
    slots[1].needle = 0;
    let rules = RackRules {
        material: true,
        ..Default::default()
    };
    let plan = rethread(&slots, &full, rules, 5.).unwrap();
    assert_eq!((plan.swaps.len(), plan.stock.len()), (1, 15));
    let swap = &plan.swaps[0];
    assert_eq!(swap.new.code, "00C828");
    assert!(swap.old.is_some() && swap.needle != 3);
    assert_eq!(plan.threads[1], full[2]);
    let table = rack_csv(&plan.stock).unwrap();
    assert_eq!(rack(&table).unwrap(), plan.stock);
    // Another material counts as another thread.
    slots[1].material = "人造絲".into();
    let count = |s: &[Spool], r| rethread(s, &full, r, 5.).unwrap().swaps.len();
    assert_eq!(count(&slots, rules), 2);
    // A fixed needle is rethreaded in place, or left alone if it already fits.
    let rules = RackRules {
        fixed: true,
        ..Default::default()
    };
    slots[0].needle = 9;
    let plan = rethread(&slots[..1], &full, rules, 5.).unwrap();
    assert_eq!((plan.swaps.len(), plan.swaps[0].needle), (1, 9));
    assert_eq!(count(&full, rules), 0);
    // An unpinned segment of the same thread shares the fixed needle.
    let mut pair = [slots[0].clone(), slots[0].clone()];
    pair[1].needle = 0;
    let plan = rethread(&pair, &full, rules, 5.).unwrap();
    assert_eq!(plan.threads[0], plan.threads[1]);
    let clash = [slots[0].clone(), spool(9, [9, 9, 99], "聚酯")];
    assert!(rethread(&clash, &full, rules, 5.).is_err());
    let many: Vec<_> = (0..16).map(|i| spool(0, [i * 15, 90, 200], "")).collect();
    assert!(rethread(&many, &full, RackRules::default(), 0.).is_err());
    let mut odd = full.clone();
    odd[0].name = "=1+1".into();
    assert!(rack_csv(&odd).is_err(), "formula text is never written");
}

#[test]
fn stop_sheet_lists_every_stage_once() {
    let base = project(vec![rect(0, 0, 200, 120), rect(0, 0, 60, 40)]);
    let (p, _) = Applique::default().make_set(&base, &[0, 1]).unwrap();
    let hints = applique_stops(&p.layers);
    assert_eq!(hints, vec![(1, 1), (2, 2)]);
    let v = expand(&p.planned(&p.layers).unwrap(), p.trim).unwrap();
    let mut slots = p.schedule(&p.layers);
    slots[1].needle = 4;
    slots[2].name = "<b>紅</b>".into();
    let html =
        String::from_utf8(steps(&v, &slots, "PATCH", p.trim, &p.profile, &hints).unwrap()).unwrap();
    assert_eq!(html.matches("<section>").count(), 3);
    assert!(html.contains("第 1、2 色段結束後"));
    assert!(html.contains("放上裁片並對齊定位線") && html.contains("下一步：針 4"));
    assert!(html.contains("&lt;b&gt;") && !html.contains("<b>紅"));
    let total = stats(&v).stitches;
    assert!(html.contains(&format!("至 {total} 針。")), "counts add up");
    for bad in [
        vec![],
        vec![(3, 0)],
        vec![(0, 0)],
        vec![(2, 0), (1, 0)],
        vec![(1, 99)],
    ] {
        assert!(steps(&v, &slots, "PATCH", p.trim, &p.profile, &bad).is_err());
    }
    // Other objects before the patch move the stops along.
    let mut q = p.clone();
    q.layers.insert(0, rect(0, 0, 20, 20));
    q.layers[1].color = true;
    q.sync_colors();
    assert_eq!(applique_stops(&q.layers), vec![(2, 1), (3, 2)]);
    assert!(applique_stops(&base.layers).is_empty());
}

#[test]
#[ignore = "requires local operator samples"]
fn local_split_and_width_scan() {
    let mut files = 0;
    for recipe in [
        Recipe::Pitch(0.4, 1.2),
        Recipe::Pitch(0.4, 0.4),
        Recipe::Width(0.2),
        Recipe::Width(-0.1),
    ] {
        let mut n = [0usize; 6];
        for entry in std::fs::read_dir(std::env::var_os("STITCH_LOCAL_SAMPLES").unwrap()).unwrap() {
            let path = entry.unwrap().path();
            let name = path.to_string_lossy().to_ascii_lowercase();
            if path.is_symlink() || !path.is_file() || !name.ends_with(".dst") {
                continue;
            }
            files += 1;
            let raw = std::fs::read(&path).unwrap();
            let l = Layer::import(&path, 50., 1, false).unwrap();
            let mut parts: Vec<Part> = vec![];
            for r in candidates(&l.points) {
                let run = &l.points[r.clone()];
                n[0] += 1;
                n[1] += run.len();
                n[2] += if recipe.apply(run).is_ok() {
                    run.len()
                } else {
                    0
                };
                for (q, share) in split_to_fit(run, recipe) {
                    n[3] += q.len();
                    parts.push((r.start + q.start..r.start + q.end, share));
                }
            }
            if !parts.is_empty() {
                let q = l.refit_parts(&parts, recipe).unwrap();
                assert_eq!(events(&l.points), events(&q.points));
                assert_eq!(l.points.first(), q.points.first());
                assert_eq!(l.points.last(), q.points.last());
                let before = stats(&l.points);
                let mut p = project(vec![l]);
                p.hoop = [300., 300.];
                n[4] += 1;
                let changed = p.checked_patch(0, q).unwrap();
                let back = read(&changed.output("EDIT").unwrap()).unwrap().points;
                let after = stats(&back);
                assert_eq!((after.end, after.changes), ((0, 0), before.changes));
                assert_eq!(after.fours, before.fours);
                n[5] += 1;
            }
            assert_eq!(raw, std::fs::read(path).unwrap());
        }
        println!("{recipe:?} columns / stitches / whole / after split / files / re-read: {n:?}");
    }
    assert!(files > 0);
}

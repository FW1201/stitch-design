//! Synthetic exercises for angle search, satin width, tilted photos, rethreading and stops.
use anyhow::Result;
use std::path::Path;
use stitch_design::{
    dst::*, fabric::*, matching::*, model::*, production::*, repair::*, sheet, transfer::save_new,
};
fn rect(x: i32, y: i32, a: i32, b: i32) -> Result<Layer> {
    let mut l = Line {
        closed: true,
        knots: vec![[-a, -b], [a, -b], [a, b], [-a, b]],
        ..Default::default()
    }
    .build()?;
    (l.x, l.y) = (x, y);
    Ok(l)
}
/// A narrow satin stroke: straight, a tight corner, then straight again.
fn stroke() -> Vec<Point> {
    let (half, step) = (6., 1.9);
    let mut mid = vec![];
    for i in 0..70 {
        mid.push(([-150. + i as f64 * step, 40.], [0., 1.]));
    }
    let turn = mid.last().unwrap().0;
    for i in 1..=15 {
        let a = (i as f64 * 6.).to_radians();
        let (s, c) = (libm::sin(a), libm::cos(a));
        mid.push(([turn[0] + 12. * s, turn[1] - 12. + 12. * c], [s, c]));
    }
    let turn = mid.last().unwrap().0;
    for i in 1..60 {
        mid.push(([turn[0], turn[1] - i as f64 * step], [1., 0.]));
    }
    mid.iter()
        .enumerate()
        .map(|(i, (p, n))| {
            let side = if i % 2 == 0 { -half } else { half };
            Point::new(
                (p[0] + n[0] * side).round() as i32,
                (p[1] + n[1] * side).round() as i32,
                Kind::Sew,
            )
        })
        .collect()
}
fn main() -> Result<()> {
    let root = Path::new("work/Studio12");
    std::fs::create_dir_all(root)?;
    let save = |name: &str, p: &Project| -> Result<()> {
        let path = root.join(format!("{name}.stitch"));
        p.save(&path, false)?;
        let bytes = p.output("VERIFY")?;
        assert_eq!(bytes, Project::load(&path)?.output("VERIFY")?);
        let s = stats(&read(&bytes)?.points);
        println!("{name} · {} 針 · {} 換色", s.stitches, s.changes);
        Ok(())
    };

    // 018: a label as long as the hoop is wide, placed low.
    let mut p = Project {
        layers: vec![rect(10, -150, 380, 40)?],
        hoop: [80., 80.],
        ..Default::default()
    };
    p.sync_colors();
    save("01 長條標籤", &p)?;
    let turns = p.fit_angles(&[0], [80., 80.], 0., 4, true, true, true)?;
    for f in &turns {
        println!(
            "  {:>5.1}° {:.1}% {:.1} × {:.1} mm {}",
            f.angle,
            f.zoom * 100.,
            f.size[0],
            f.size[1],
            if f.centered { "置中" } else { "原位" }
        );
    }
    save("02 挑選角度", &turns[0].project)?;
    save_new(
        &root.join("ANGLE12.DST"),
        &turns[0].project.output("ANGLE12")?,
    )?;

    // 037: a corner that a denser start cannot follow.
    let mut pts = stroke();
    pts.insert(
        0,
        Point {
            op: Kind::Jump,
            ..pts[0]
        },
    );
    let data = encode(&pts, "STROKE", 4)?;
    let mut l = Layer::new("窄筆畫", read(&data)?.points);
    l.original = Some(data.clone());
    p = Project {
        layers: vec![l],
        ..Default::default()
    };
    p.sync_colors();
    save("03 窄筆畫包針", &p)?;
    save_new(&root.join("STROKE.DST"), &data)?;
    let l = &p.layers[0];
    let cut = |recipe: Recipe| -> Vec<Part> {
        candidates(&l.points)
            .into_iter()
            .flat_map(|r| {
                split_to_fit(&l.points[r.clone()], recipe)
                    .into_iter()
                    .map(move |(q, share)| (r.start + q.start..r.start + q.end, share))
            })
            .collect()
    };
    for (name, file, recipe) in [
        ("04 每側加寬", "WIDE12", Recipe::Width(0.15)),
        ("05 拆段漸變", "SPLIT12", Recipe::Pitch(0.4, 1.2)),
    ] {
        let parts = cut(recipe);
        assert_eq!(parts.len(), if file == "SPLIT12" { 3 } else { 1 });
        let q = p.checked_patch(0, l.refit_parts(&parts, recipe)?)?;
        save(name, &q)?;
        save_new(&root.join(format!("{file}.DST")), &q.output(file)?)?;
    }

    // 109: a tilted snapshot with a toolbar along the top.
    let mask = silhouette(&l.points)?;
    let (s, c) = (libm::sin(9f64.to_radians()), libm::cos(9f64.to_radians()));
    let pic = image::GrayImage::from_fn(480, 360, |x, y| {
        if y < 40 {
            return image::Luma([if x % 60 < 34 && (12..28).contains(&y) {
                70
            } else {
                40
            }]);
        }
        let (dx, dy) = (x as f64 - 239.5, y as f64 - 199.5);
        let (u, v) = ((dx * c + dy * s) / 5. + 24., (dy * c - dx * s) / 5. + 24.);
        let on = (0. ..48.).contains(&u)
            && (0. ..48.).contains(&v)
            && mask[v as usize * 48 + u as usize];
        image::Luma([if on { 30 } else { 228 }])
    });
    let mut bytes = std::io::Cursor::new(vec![]);
    pic.write_to(&mut bytes, image::ImageFormat::Png)?;
    save_new(&root.join("傾斜翻拍.png"), bytes.get_ref())?;
    save_new(
        &root.join("示範檔頭.PXP"),
        b"000020 AutoStitch PXP synthetic label only",
    )?;
    let other = Project {
        layers: vec![rect(0, 0, 110, 90)?],
        ..Default::default()
    };
    save_new(&root.join("FRAME12.DST"), &other.output("FRAME12")?)?;
    let mut cmp = Comparison::scan(
        root.join("示範檔頭.PXP"),
        vec![root.join("FRAME12.DST"), root.join("STROKE.DST")],
    )?;
    let photo = Photo::open(root.join("傾斜翻拍.png"))?;
    cmp.apply_photo(
        &photo,
        &PhotoOptions {
            turn: 9.,
            crop: [0.15, 0.24, 0.85, 0.96],
            ..Default::default()
        },
    )?;
    assert_eq!(cmp.choices[0].file, "STROKE.DST");

    // 110: five colours, a machine threaded for another job.
    let table = "\u{feff}針位,品牌,線號,色名,RGB,材質,粗細\r\n\
        1,範例,W01,米白,#F4EFE2,聚酯,40\r\n\
        2,範例,G12,松綠,#176653,聚酯,40\r\n\
        3,範例,R05,磚紅,#B4452F,聚酯,40\r\n\
        4,範例,K01,墨黑,#1A1C1E,聚酯,40\r\n\
        5,範例,Y08,杏黃,#FFC763,聚酯,40\r\n\
        6,範例,P03,藕紫,#8A6A9C,聚酯,40\r\n";
    save_new(&root.join("Needles.csv"), table.as_bytes())?;
    let stock = rack(table.as_bytes())?;
    p.layers.clear();
    for (i, (name, rgb)) in [
        ("米白", [242, 238, 226]),
        ("海藍", [22, 98, 163]),
        ("松綠", [26, 104, 84]),
        ("天藍", [120, 190, 226]),
        ("杏黃", [250, 196, 96]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut l = rect(i as i32 * 90 - 180, 0, 36, 60)?;
        l.inks = vec![Spool {
            needle: 0,
            brand: "設計".into(),
            code: format!("S{}", i + 1),
            name: name.into(),
            rgb,
            material: "聚酯".into(),
            weight: "40".into(),
        }];
        l.color = i > 0;
        p.layers.push(l);
    }
    p.sync_colors();
    save("06 五色換線", &p)?;
    let plan = rethread(&p.schedule(&p.layers), &stock, RackRules::default(), 8.)?;
    for s in &plan.swaps {
        println!("  針 {} → {} {}", s.needle, s.new.code, s.new.name);
    }
    assert_eq!(plan.swaps.len(), 2);
    save_new(&root.join("Needles-new.csv"), &rack_csv(&plan.stock)?)?;

    // 113: a patch with one window, stopped twice.
    p.layers = vec![rect(0, 0, 230, 150)?, rect(0, 0, 90, 60)?];
    p.sync_colors();
    let (mut q, _) = Applique::default().make_set(&p, &[0, 1])?;
    for l in &mut q.layers {
        let stage = ["定位", "固定", "包邊"]
            .iter()
            .position(|s| l.name.contains(s));
        for ink in &mut l.inks {
            ink.needle = stage.map_or(0, |i| i as u8 + 1);
        }
    }
    q.sync_colors();
    save("07 貼布停機", &q)?;
    save_new(&root.join("PATCH12.DST"), &q.output("PATCH12")?)?;
    let points = expand(&q.planned(&q.layers)?, q.trim)?;
    let stops = sheet::applique_stops(&q.layers);
    assert_eq!(stops, [(1, 1), (2, 2)]);
    let html = sheet::steps(
        &points,
        &q.schedule(&q.layers),
        "PATCH12",
        q.trim,
        &q.profile,
        &stops,
    )?;
    save_new(&root.join("PATCH12-steps.html"), &html)?;
    Ok(())
}

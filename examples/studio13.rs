//! Synthetic fine-angle, clearance, perspective and work order exercises.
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
    let root = Path::new("work/Studio13");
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

    let mut p = Project {
        layers: vec![rect(0, 0, 360, 45)?],
        hoop: [80., 60.],
        ..Default::default()
    };
    p.sync_colors();
    save("01 方向標籤", &p)?;
    let list = p.search_angles(&[0], [80., 60.], 30., 4, true, true, false, Some(7))?;
    let f = &list[0];
    println!("angle {} zoom {:.1}%", f.angle, 100. * f.zoom);
    save("02 細找方向", &f.project)?;
    save_new(&root.join("FINE13.DST"), &f.project.output("FINE13")?)?;
    let mut points = vec![];
    for y in [-15, 2] {
        points.push(Point::new(-100, y, Kind::Jump));
        points.extend((0..51).map(|i| Point::new(-100 + i * 4, y + (i % 2) * 12, Kind::Sew)));
    }
    let raw = encode(&points, "PAIR13", 4)?;
    let mut l = Layer::new("相鄰筆畫", read(&raw)?.points);
    l.original = Some(raw);
    let runs = candidates(&l.points);
    let parts = runs
        .iter()
        .map(|r| (r.clone(), [0., 1.]))
        .collect::<Vec<_>>();
    let wide = l.refit_parts(&parts, Recipe::Width(0.2))?;
    println!(
        "warnings {:?}",
        close_columns(&wide.points, &runs, &[true, true])?
    );
    let adjusted = l.refit_parts(&parts, Recipe::Width(0.1))?;
    p = Project {
        layers: vec![l],
        ..Default::default()
    };
    p.sync_colors();
    save("03 相鄰筆畫", &p)?;
    let q = p.checked_patch(0, adjusted)?;
    save("04 保留間距", &q)?;
    save_new(&root.join("CLEAR13.DST"), &q.output("CLEAR13")?)?;
    let mut pts = stroke();
    pts.insert(
        0,
        Point {
            op: Kind::Jump,
            ..pts[0]
        },
    );
    let raw = encode(&pts, "QUAD13", 4)?;
    save_new(&root.join("QUAD13.DST"), &raw)?;
    let mut l = Layer::new("轉角", read(&raw)?.points);
    l.original = Some(raw);
    p.layers = vec![l];
    p.sync_colors();
    save("05 彎角筆畫", &p)?;
    // Trapezoidal card with a dark bent stroke on a light interior.
    let mut image = image::GrayImage::from_pixel(420, 300, image::Luma([184]));
    for y in 30..=270 {
        let t = (y - 30) as f64 / 240.;
        let x0 = 105. - 63. * t;
        let w = 210. + 126. * t;
        let v = t * 336. / w;
        for x in x0.ceil() as u32..=(x0 + w).floor() as u32 {
            let u = (x as f64 - x0) / w;
            let ink = ((0.14..0.84).contains(&u) && (0.17..0.25).contains(&v))
                || ((0.78..0.84).contains(&u) && (0.20..0.83).contains(&v));
            image.put_pixel(x, y, image::Luma([if ink { 0 } else { 255 }]));
        }
    }
    let mut data = std::io::Cursor::new(vec![]);
    image.write_to(&mut data, image::ImageFormat::Png)?;
    save_new(&root.join("斜拍字卡.png"), data.get_ref())?;
    save_new(
        &root.join("示範檔頭.PXP"),
        b"000020 AutoStitch PXP synthetic label only",
    )?;
    let mut cmp = Comparison::scan(
        root.join("示範檔頭.PXP"),
        vec![root.join("QUAD13.DST"), root.join("FINE13.DST")],
    )?;
    cmp.apply_photo(
        &Photo::open(root.join("斜拍字卡.png"))?,
        &PhotoOptions {
            quad: Some([[0.25, 0.1], [0.75, 0.1], [0.9, 0.9], [0.1, 0.9]]),
            aspect: 1.5,
            ..Default::default()
        },
    )?;
    assert_eq!(cmp.choices[0].file, "QUAD13.DST");
    let mut base = Project {
        layers: vec![rect(0, 0, 260, 145)?],
        ..Default::default()
    };
    base.sync_colors();
    let (mut p, _) = Applique::default().make(&base, 0)?;
    let stock = rack(THREAD_SAMPLE.as_bytes())?;
    save_new(&root.join("Needles.csv"), THREAD_SAMPLE.as_bytes())?;
    for (i, l) in p.layers.iter_mut().enumerate() {
        let mut spool = stock[i].clone();
        spool.needle = 0;
        l.inks = vec![spool];
    }
    p.sync_colors();
    p.profile.batch_change = true;
    p.batch_spool = Some(Spool {
        code: "R13".into(),
        name: "珊瑚紅".into(),
        rgb: [215, 60, 55],
        needle: 0,
        ..stock[0].clone()
    });
    p.print_id = false;
    p.rows = ["山", "海"]
        .iter()
        .enumerate()
        .map(|(i, s)| Row {
            name: s.to_string(),
            code: format!("JOB{}", i + 1),
            selected: true,
            ..Default::default()
        })
        .collect();
    save("06 貼布工單", &p)?;
    let opts = stitch_design::batch::OrderOptions {
        stock: Some(stock),
        limit: 8.,
        stops: sheet::applique_stops(&p.layers),
        ..Default::default()
    };
    let pack = p.work_order(FONT, true, &opts, |_| Ok(()))?;
    assert_eq!(pack.count, 2);
    let plan = pack.plan.unwrap();
    assert_eq!(plan.swaps.len(), 1);
    assert_eq!(plan.swaps[0].new.code, "R13");
    save_new(&root.join("Orders.zip"), &pack.zip)?;
    Ok(())
}

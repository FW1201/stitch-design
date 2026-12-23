//! Synthetic exercises for hoop fit, graduated satin, cutouts and material constraints.
use anyhow::Result;
use std::path::Path;
use stitch_design::{dst::*, fabric::*, matching::*, model::*, production::*, transfer::save_new};
fn rect(x: i32, a: i32, b: i32) -> Result<Layer> {
    let mut l = Line {
        closed: true,
        knots: vec![[-a, -b], [a, -b], [a, b], [-a, b]],
        ..Default::default()
    }
    .build()?;
    l.x = x;
    Ok(l)
}
fn main() -> Result<()> {
    let root = Path::new("work/Studio11");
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
        layers: vec![rect(0, 60, 135)?],
        hoop: [60., 40.],
        ..Default::default()
    };
    p.profile.oval = true;
    p.sync_colors();
    save("01 直式標籤", &p)?;
    let (f, notes) = p.fit_frame(&[0], [60., 30.], 0., 4, true, true)?;
    println!("{notes}");
    save("02 框內轉向", &f)?;
    save_new(&root.join("FRAME11.DST"), &f.output("FRAME11")?)?;
    let mut pts = vec![];
    for y in [-48, 18] {
        pts.push(Point::new(-160, y, Kind::Jump));
        for i in 0..81 {
            pts.push(Point::new(-160 + i * 4, y + 30 * (i % 2), Kind::Sew));
        }
        if y < 0 {
            pts.push(Point::new(160, y, Kind::Trim));
        }
    }
    let data = encode(&pts, "BANDS", 4)?;
    let mut l = Layer::new("雙段包針", read(&data)?.points);
    l.original = Some(data.clone());
    p = Project {
        layers: vec![l],
        ..Default::default()
    };
    p.sync_colors();
    save("03 雙段包針", &p)?;
    save_new(&root.join("BANDS.DST"), &data)?;
    let ranges = stitch_design::repair::candidates(&p.layers[0].points);
    assert_eq!(ranges.len(), 2);
    let q = p.checked_patch(0, p.layers[0].refit_gradient(&ranges, 0.4, 1.2)?)?;
    save("04 包針漸變", &q)?;
    save_new(&root.join("RAMP11.DST"), &q.output("RAMP11")?)?;
    let mask = silhouette(&p.layers[0].points)?;
    let pic = image::GrayImage::from_fn(48, 48, |x, y| {
        image::Luma([if mask[(y * 48 + x) as usize] { 0 } else { 255 }])
    });
    let mut bytes = std::io::Cursor::new(vec![]);
    pic.write_to(&mut bytes, image::ImageFormat::Png)?;
    save_new(&root.join("原稿輪廓.png"), bytes.get_ref())?;
    save_new(
        &root.join("示範檔頭.PXP"),
        b"000020 AutoStitch PXP synthetic label only",
    )?;
    p.layers = vec![
        rect(0, 240, 180)?,
        rect(0, 180, 130)?,
        rect(0, 105, 80)?,
        rect(0, 45, 34)?,
    ];
    p.sync_colors();
    save("05 巢狀輪廓", &p)?;
    let (q, cut) = Applique::default().make_contours(&p, &[0, 1, 2, 3], true)?;
    save("06 孔中裁片", &q)?;
    save_new(&root.join("分層裁片.svg"), &cut)?;
    save_new(&root.join("INSERT.DST"), &q.output("INSERT")?)?;
    q.stages("CUT")?;
    let mut cmp = Comparison::scan(
        root.join("示範檔頭.PXP"),
        vec![root.join("BANDS.DST"), root.join("INSERT.DST")],
    )?;
    cmp.use_photo(root.join("原稿輪廓.png"), false, 150)?;
    assert_eq!(cmp.choices[0].file, "BANDS.DST");
    let table = THREAD_SAMPLE.replace("杏黃,#FFC763,聚酯,40", "松綠,#176653,人造絲,30");
    save_new(&root.join("Needles.csv"), table.as_bytes())?;
    let stock = rack(table.as_bytes())?;
    p.layers.clear();
    for (i, s) in stock.iter().enumerate() {
        let mut l = rect(i as i32 * 100 - 100, 40, 60)?;
        let mut ink = s.clone();
        ink.needle = 0;
        ink.code = format!("S{}", i + 1);
        if i == 1 {
            ink.rgb = stock[0].rgb;
        }
        l.inks = vec![ink];
        l.color = i > 0;
        p.layers.push(l);
    }
    p.sync_colors();
    save("07 同色異線", &p)?;
    let letter = |name: &str, knots| -> Result<Layer> {
        let mut l = Line {
            knots,
            ..Default::default()
        }
        .build()?;
        l.name = name.into();
        Ok(l)
    };
    for (file, letters) in [
        (
            "主字庫",
            vec![
                letter("V", vec![[-40, 50], [0, -50], [40, 50]])?,
                letter("I", vec![[0, 50], [0, -50]])?,
            ],
        ),
        (
            "補充字庫",
            vec![
                letter("V", vec![[-50, 50], [-12, -50], [12, -50], [50, 50]])?,
                letter("L", vec![[0, 50], [0, -50], [50, -50]])?,
            ],
        ),
    ] {
        save_new(
            &root.join(format!("{file}.stitchfont")),
            &stitch_design::glyph::library(&letters)?,
        )?;
    }
    Ok(())
}

//! Synthetic exercises for multi-run fills, registration, and needle allocation.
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
    let root = Path::new("work/Studio10");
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
        layers: vec![rect(0, 220, 110)?, rect(-105, 34, 42)?, rect(105, 34, 42)?],
        ..Default::default()
    };
    p.sync_colors();
    save("01 雙孔名牌", &p)?;
    let (q, svg) = Applique::default().make_set(&p, &[0, 1, 2])?;
    save("02 雙孔貼布", &q)?;
    save_new(&root.join("雙孔裁片.svg"), &svg)?;
    save_new(&root.join("HOLE10.DST"), &q.output("HOLE10")?)?;
    q.stages("TAG")?;
    let mut pts = vec![];
    for (x, y) in [(-210, -60), (20, 10)] {
        pts.push(Point::new(x, y, Kind::Jump));
        pts.push(Point::new(x, y + 2, Kind::Sew));
        for j in 0..11 {
            for i in 0..=9 {
                pts.push(Point::new(
                    x + (if j % 2 == 0 { i } else { 9 - i }) * 20,
                    y + j * 5,
                    Kind::Sew,
                ));
            }
        }
        pts.push(Point::new(x + 180, y + 50, Kind::Sew));
    }
    let raw = encode(&pts, "DUO", 4)?;
    let mut l = Layer::new("兩段填繡", read(&raw)?.points);
    l.original = Some(raw.clone());
    let ranges = fills(&l.points);
    assert_eq!(ranges.len(), 2);
    p.layers = vec![l];
    p.sync_colors();
    save("03 混合填繡", &p)?;
    let q = p.checked_patch(0, p.layers[0].refit_fills(&ranges, 0.4, 2., true)?)?;
    save("04 兩段重排", &q)?;
    save_new(&root.join("ROWS10.DST"), &q.output("ROWS10")?)?;
    let (f, _) = p.fit_sewn(&[0], [46., 22.], 12., 4, true, true)?;
    save("05 旋轉放入", &f)?;
    let mask = silhouette(&p.layers[0].points)?;
    let mut img = b"AS98\x1a".to_vec();
    for i in 0..48 * 48 {
        img.extend(
            [if mask[48 * (i % 48) + 47 - i / 48] {
                0
            } else {
                255
            }; 3],
        );
    }
    img.extend(b"synthetic");
    let old = root.join("側放縮圖.PFD");
    save_new(&old, &img)?;
    save_new(&root.join("DUO.DST"), &raw)?;
    let c = Comparison::scan(
        old,
        ["DUO.DST", "HOLE10.DST"].map(|f| root.join(f)).to_vec(),
    )?;
    assert_eq!(c.choices[0].file, "DUO.DST");
    let stock = rack(THREAD_SAMPLE.as_bytes())?;
    p.layers.clear();
    for i in 0..3 {
        let mut l = rect((i - 1) * 110, 42, 65)?;
        l.color = i > 0;
        let mut ink = stock[if i == 2 { 1 } else { 0 }].clone();
        ink.needle = 0;
        ink.code = format!("A{}", i + 1);
        ink.rgb[1] += i as u8;
        l.inks = vec![ink];
        p.layers.push(l);
    }
    p.sync_colors();
    save("06 相近線色", &p)?;
    save_new(&root.join("Needles.csv"), THREAD_SAMPLE.as_bytes())?;
    Ok(())
}

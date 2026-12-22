//! Reproducible practice files, with a simulated thumbnail only.
use anyhow::Result;
use std::path::Path;
use stitch_design::{dst::*, fabric::*, matching::*, model::*, production::*, transfer::save_new};
fn main() -> Result<()> {
    let root = Path::new("work/Studio09");
    std::fs::create_dir_all(root)?;
    let save = |name: &str, p: &Project| -> Result<()> {
        let path = root.join(format!("{name}.stitch"));
        p.save(&path, false)?;
        let a = p.output("VERIFY")?;
        let b = Project::load(&path)?.output("VERIFY")?;
        assert_eq!(a, b);
        println!("{name} · {} 落針", stats(&read(&a)?.points).stitches);
        Ok(())
    };
    let mut v = vec![Point::new(-150, -40, Kind::Jump)];
    for j in 0..=16 {
        for i in 0..=12 {
            v.push(Point::new(
                (if j % 2 == 0 { i } else { 12 - i }) * 25 - 150,
                j * 5 - 40,
                Kind::Sew,
            ));
        }
    }
    let bytes = encode(&v, "GRID", 4)?;
    let mut layer = Layer::new("往返填繡", read(&bytes)?.points);
    layer.original = Some(bytes.clone());
    let mut p = Project {
        layers: vec![layer],
        ..Default::default()
    };
    p.sync_colors();
    save("01 往返填繡", &p)?;
    let span = p.layers[0].runs_for_edit()[0].clone();
    let rows = Rows::detect(&p.layers[0].points[span.clone()])?;
    let next = rows.rebuild(0.4, 2., true)?;
    let q = p.checked_patch(0, p.layers[0].patch(span, &next)?)?;
    save("02 錯針重排", &q)?;
    let line = Line {
        closed: true,
        knots: vec![
            [-150, -70],
            [110, -70],
            [150, -30],
            [150, 30],
            [110, 70],
            [-150, 70],
        ],
        ..Default::default()
    };
    p.layers = vec![line.build()?];
    p.sync_colors();
    save("03 閉合名牌", &p)?;
    let (a, svg) = Applique::default().make(&p, 0)?;
    save("04 貼布三段", &a)?;
    a.stages("DEMO")?;
    save_new(&root.join("名牌裁片.svg"), &svg)?;
    p.layers.clear();
    let mut stock = rack(THREAD_SAMPLE.as_bytes())?;
    for (i, item) in stock.iter_mut().enumerate() {
        let mut l = Line {
            knots: vec![[-120, -20], [0, 20], [120, -20]],
            width: 2.5,
            mode: 3,
            step: 0.5,
            ..Default::default()
        }
        .build()?;
        l.y = (i as i32 - 1) * 80;
        l.color = i > 0;
        item.needle = 0;
        item.code = format!("OLD{}", i + 1);
        item.rgb[1] = item.rgb[1].saturating_sub(15);
        l.inks = vec![item.clone()];
        p.layers.push(l);
    }
    p.sync_colors();
    save("05 三色山線", &p)?;
    save_new(&root.join("Needles.csv"), THREAD_SAMPLE.as_bytes())?;
    let mut raw = b"AS98\x1a".to_vec();
    for y in 0..48 {
        for x in 0..48 {
            raw.extend(
                [if (2..46).contains(&x) && (18..30).contains(&y) {
                    16
                } else {
                    255
                }; 3],
            )
        }
    }
    raw.extend(b"Synthetic thumbnail only");
    let old = root.join("示範縮圖.PFD");
    save_new(&old, &raw)?;
    let mut files = vec![];
    for (name, data) in [
        ("GRID.DST", bytes),
        ("PEAKS.DST", p.output("PEAKS")?),
        ("EDGE.DST", a.output("EDGE")?),
    ] {
        let f = root.join(name);
        save_new(&f, &data)?;
        files.push(f);
    }
    let board = Comparison::scan(old, files)?;
    assert_eq!(board.choices[0].file, "GRID.DST");
    Ok(())
}

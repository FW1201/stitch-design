//! Synthetic projects for practising 0.8 without customer data.
use anyhow::Result;
use std::path::Path;
use stitch_design::{dst::*, glyph, model::*, production::*, repair, transfer::save_new};

fn main() -> Result<()> {
    let root = Path::new("work/Studio08");
    std::fs::create_dir_all(root)?;
    let save = |name: &str, p: &Project| -> Result<()> {
        let path = root.join(format!("{name}.stitch"));
        p.save(&path, false)?;
        assert_eq!(
            Project::load(&path)?.output("PRACTICE")?,
            p.output("PRACTICE")?
        );
        println!(
            "{name} · {} 落針",
            stats(&read(&p.output("PRACTICE")?)?.points).stitches
        );
        Ok(())
    };
    let mut p = Project::default();
    let mut raw = Vec::new();
    for x in [-180, 20] {
        raw.push(Point::new(x, -25, Kind::Jump));
        raw.extend((0..=40).map(|i| Point::new(x + 4 * i, 50 * (i % 2) - 25, Kind::Sew)));
        raw.push(Point::new(x + 160, -25, Kind::Trim));
    }
    let bytes = encode(&raw, "BANDS", 4)?;
    let mut l = Layer::new("雙緞帶", read(&bytes)?.points);
    l.original = Some(bytes);
    let spans = repair::candidates(&l.points);
    assert_eq!(spans.len(), 2);
    p.layers = vec![l];
    p.sync_colors();
    save("01 雙緞帶", &p)?;
    let rebuilt = p.checked_patch(0, p.layers[0].refit_columns(&spans, 0.6)?)?;
    save("02 重排後的緞帶", &rebuilt)?;
    save_new(&root.join("BANDS08.DST"), &rebuilt.output("BANDS08")?)?;

    p.layers.clear();
    for i in 0..4 {
        let mut l = Line {
            knots: vec![[-150, 0], [70, 0], [150, 25]],
            ..Default::default()
        }
        .build()?;
        l.y = i * 75 - 120;
        l.name = format!("第 {} 線", i + 1);
        l.color = i != 0;
        l.inks = vec![Spool::new((i + 1) as usize)];
        p.layers.push(l);
    }
    p.sync_colors();
    save("03 四色走線", &p)?;
    p.separate("DEMO", &[1, 3])?;
    p.foam_lines(&[0, 2])?;

    let mut v = lettering("山", &Style::default(), FONT)?.points;
    let last = v.last().unwrap();
    v.push(Point::new(last.x, last.y, Kind::Color));
    v.extend(
        lettering("海", &Style::default(), FONT)?
            .points
            .into_iter()
            .map(|mut pt| {
                pt.x += 200;
                pt
            }),
    );
    let l = Layer::new("山海 · 依換色分字", v);
    let font = glyph::from_sampler(&l, "山海", 0)?;
    assert!(glyph::validate(&font));
    p.layers = vec![l];
    p.sync_colors();
    save("04 山海字樣", &p)?;
    save_new(&root.join("山海.stitchfont"), &font)?;
    Ok(())
}

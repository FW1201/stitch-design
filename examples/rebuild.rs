//! Synthetic practice set. The DST is only used to compare builds.
use anyhow::Result;
use std::path::Path;
use stitch_design::{artwork, dst::*, model::*, production::*, repair, transfer::save_new};
fn main() -> Result<()> {
    let root = Path::new("work/Studio06");
    std::fs::create_dir_all(root)?;
    let save = |s: &str, b: &[u8]| save_new(&root.join(s), b);
    let save_project = |s: &str, p: &Project| -> Result<()> {
        let f = root.join(format!("{s}.stitch"));
        p.save(&f, false)?;
        let b = p.output("DEMO")?;
        assert_eq!(Project::load(&f)?.output("DEMO")?, b);
        println!("{s} · {} 落針", stats(&read(&b)?.points).stitches);
        Ok(())
    };
    let stitches: Vec<_> = (0..=100)
        .map(|i| Point::new(i * 4 - 200, (i % 2) * 50 - 25, Kind::Sew))
        .collect();
    let mut v = vec![Point::new(-200, -25, Kind::Jump)];
    v.extend_from_slice(&stitches);
    let bytes = encode(&v, "COLUMN", 4)?;
    let mut l = Layer::new("緞帶 · 0.8 mm", read(&bytes)?.points);
    l.original = Some(bytes);
    let mut p = Project {
        layers: vec![l],
        ..Default::default()
    };
    p.sync_colors();
    save_project("包針間距", &p)?;
    let l = &p.layers[0];
    let patch = l.patch(
        l.runs_for_edit()[0].clone(),
        &repair::respace(&stitches, 0.6)?,
    )?;
    let rebuilt = p.checked_patch(0, patch)?;
    save_project("包針重排", &rebuilt)?;
    save("REPAIR06.DST", &rebuilt.output("REPAIR06")?)?;
    save("推估輪廓.svg", &repair::outline(&stitches)?)?;
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64mm" height="20mm" viewBox="0 0 320 100"><text x="18" y="74" font-size="64" fill="#167d87">山海小徑</text><circle cx="290" cy="20" r="12" fill="#f7a542"/></svg>"##;
    save("向量文字.svg", svg.as_bytes())?;
    p.layers = vec![artwork::vector("山海小徑", svg.into())?];
    p.sync_colors();
    save_project("向量文字", &p)?;
    let line = Line {
        knots: vec![[-200, -35], [0, 35], [200, -35]],
        width: 2.,
        mode: 3,
        ..Default::default()
    };
    p.layers = vec![line.foam()?.build()?];
    p.sync_colors();
    save_project("泡棉試樣", &p)?;
    save("亮片紙樣.svg", &p.placement_sheet(0, 5., 3.)?)?;
    save("亮片定位.csv", &p.mounted_positions(0, 5., 3.)?)?;
    Ok(())
}

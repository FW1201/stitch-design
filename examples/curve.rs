//! Reproducible offline project for the three-panel workbench.
use std::path::Path;
use stitch_design::{
    dst::{read, stats},
    model::*,
};
fn main() -> anyhow::Result<()> {
    let dir = Path::new(if std::env::args().any(|a| a == "--release-check") {
        "work/optimized"
    } else {
        "work"
    });
    std::fs::create_dir_all(dir)?;
    let path = dir.join("山海弧字.stitch");
    let mut p = Project::default();
    let mut mountain=Layer::svg("雙峰",r#"<svg xmlns="http://www.w3.org/2000/svg" width="35mm" height="13mm" viewBox="0 0 35 13"><path fill="teal" d="M0 12L10 2L16 8L22 0L35 12L29 12L22 6L16 12L10 7L5 12Z"/></svg>"#.into())?;
    mountain.y = 110;
    mountain.reusable = true;
    p.layers.push(mountain);
    p.style.arc = -60.;
    p.style.y = -95;
    p.style.height = 13.;
    p.style.gap = 3.;
    let mut name = lettering("山海工坊", &p.style, FONT)?;
    name.color = true;
    p.layers.push(name);
    p.threads = vec![([81, 218, 189], "01".into()), ([250, 190, 98], "02".into())];
    let bytes = p.output("HILL0001")?;
    let s = stats(&read(&bytes)?.points);
    assert_eq!(s.changes, 1);
    println!("{} stitches, {:?} mm", s.stitches, s.size());
    p.save(&path, false)?;
    let copy = Project::load(&path)?;
    assert_eq!(copy.output("HILL0001")?, bytes);
    assert!(copy.layers[1].recipe.is_some());
    if std::env::args().nth(1).as_deref() == Some("--proof") {
        stitch_design::transfer::save_new(&dir.join("HILL0001.DST"), &bytes)?;
    }
    Ok(())
}

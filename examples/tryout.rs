//! Optional end-to-end smoke test using the synthetic workbook.
use std::path::Path;
use stitch_design::{batch, model::*, transfer::Simulator};
fn main() -> anyhow::Result<()> {
    let dir = Path::new("work");
    let mut p = Project::default();
    let mut logo=Layer::svg("山形圖徽",r#"<svg xmlns="http://www.w3.org/2000/svg" width="18mm" height="15mm" viewBox="0 0 18 15"><path fill="teal" d="M0 14L6 3L9 8L12 1L18 14Z"/></svg>"#.into())?;
    logo.x = -340;
    p.layers.push(logo);
    p.style.x = 110;
    p.style.width = 61.;
    p.style.height = 12.;
    let mut text = lettering("山海工坊", &p.style, FONT)?;
    text.color = true;
    p.layers.push(text);
    p.save(&dir.join("山海工坊.stitch"), false)?;
    let design = Project::load(&dir.join("山海工坊.stitch"))?;
    assert_eq!(design.output("DEMO0001")?, p.output("DEMO0001")?);
    p.layers.pop();
    p.rows = batch::import(&dir.join("30筆試用名單.xlsx"))?;
    assert_eq!(p.rows.len(), 30);
    assert_eq!(p.rows[0].id, "0001");
    assert!(p.rows[29].hold);
    let mut sim = Simulator::default();
    assert_eq!(p.batch(FONT, true, Some(&mut sim))?, (0, 2));
    assert_eq!(p.batch(FONT, false, None)?, (28, 2));
    p.save(&dir.join("批次練習.stitch"), false)?;
    p.save(&dir.join("排版設定.stitchtemplate"), true)?;
    let blank = Project::load(&dir.join("排版設定.stitchtemplate"))?;
    assert!(blank.layers.is_empty() && blank.rows.is_empty());
    assert_eq!(p.batch(FONT, false, Some(&mut sim))?, (28, 2));
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("進度.stitch");
    p.save(&path, false)?;
    let mut reopened = Project::load(&path)?;
    reopened.rows[28].name = "夏雲".into();
    reopened.rows[29].id = "0030".into();
    reopened.rows[29].hold = false;
    assert_eq!(reopened.batch(FONT, true, Some(&mut sim))?, (2, 0));
    assert_eq!(sim.0.len(), 30);
    println!("XLSX · 28 + 2 = 30 · template empty · 2-layer design round-trip OK");
    Ok(())
}

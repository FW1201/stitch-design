//! Synthetic offline practice set. No customer artwork or commercial thread catalog.
use std::path::Path;
use stitch_design::{dst::*, model::*, production::*, sheet, transfer::save_new};
fn main() -> anyhow::Result<()> {
    let out = Path::new("work/Studio03");
    std::fs::create_dir_all(out)?;
    let mut p = Project::default();
    let mut a=Layer::svg("雙峰",r#"<svg xmlns="http://www.w3.org/2000/svg" width="35mm" height="13mm" viewBox="0 0 35 13"><path fill="teal" d="M0 12L10 2L16 8L22 0L35 12L29 12L22 6L16 12L10 7L5 12Z"/></svg>"#.into())?;
    a.y = 105;
    a.reusable = true;
    p.layers.push(a);
    p.style.height = 12.;
    p.style.gap = 3.;
    p.style.arc = -55.;
    p.style.y = -66;
    let mut name = lettering("山海工坊", &p.style, FONT)?;
    name.color = true;
    p.layers.push(name);
    let path = Line {
        knots: vec![
            [-328, -158],
            [-160, -208],
            [0, -222],
            [160, -208],
            [328, -158],
        ],
        step: 2.,
        mode: 1,
        lock: 1,
        smooth: true,
        ..Default::default()
    };
    let mut c = path.build()?;
    c.color = true;
    p.layers.push(c);
    let mut chart: Vec<_> = (0..16).map(Spool::new).collect();
    for (i, s) in chart.iter_mut().enumerate() {
        s.code = format!("D{:03}", i + 1);
        s.brand = "練習色".into();
        s.material = "示範".into();
    }
    save_new(
        &out.join("常用線卡.json"),
        &serde_json::to_vec_pretty(&chart)?,
    )?;
    save_new(&out.join("三針曲線.json"), &path.preset()?)?;
    for (i, s) in [0, 1, 2].iter().enumerate() {
        let mut t = chart[*s].clone();
        t.needle = (i + 1) as u8;
        p.layers[i].inks = vec![t];
    }
    p.sync_colors();
    p.profile.title = "山海工坊 · 配線練習".into();
    p.profile.author = "Stitch Design".into();
    p.profile.require_needles = true;
    p.profile.notes = "虛構線號。請核對針位、布料、繡框與剪線設定。".into();
    let project = out.join("三色走線練習.stitch");
    p.save(&project, false)?;
    let code = "STUDIO03";
    let bytes = p.output(code)?;
    let v = read(&bytes)?.points;
    assert_eq!(Project::load(&project)?.output(code)?, bytes);
    let t = p.schedule(&p.layers);
    let info = sheet::inspect(&v, p.trim, &p.profile);
    assert_eq!(info.sections.len(), 3);
    save_new(
        &out.join("繡花樣張.html"),
        &sheet::card(&v, &t, code, &p.profile, p.trim, p.hoop)?,
    )?;
    save_new(&out.join("顏色明細.csv"), &sheet::thread_csv(&t, &info)?)?;
    save_new(&out.join("下針點明細.csv"), &sheet::stitch_csv(&v)?)?;
    save_new(&out.join("配線表.json"), &serde_json::to_vec_pretty(&t)?)?;
    save_new(&out.join("STUDIO03.DST"), &bytes)?;
    println!(
        "{} records, {} stitches, {} color changes",
        v.len(),
        stats(&v).stitches,
        stats(&v).changes
    );
    Ok(())
}

//! Offline synthetic demonstrations for testing the production workflow.
use anyhow::Result;
use std::path::Path;
use stitch_design::{atelier::*, dst::*, model::*, production::*, sheet, transfer::save_new};
fn main() -> Result<()> {
    let out = Path::new("work/Studio04");
    std::fs::create_dir_all(out)?;
    let a=Layer::svg("雙環練習",r#"<svg xmlns="http://www.w3.org/2000/svg" width="38mm" height="20mm" viewBox="0 0 38 20"><path fill="teal" fill-rule="evenodd" d="M1 10 Q4 1 10 1 Q15 1 19 6 Q23 1 28 1 Q35 1 37 10 Q34 19 28 19 Q23 19 19 14 Q15 19 10 19 Q4 19 1 10Z M7 10 Q10 3 15 10 Q10 17 7 10Z M23 10 Q28 3 31 10 Q28 17 23 10Z"/></svg>"#.into())?;
    let mut p = Project::default();
    p.profile.oval = true;
    p.profile.inset = 2.;
    p.profile.fabric_mm = 0.4;
    p.profile.waste = 10.;
    p.profile.efficiency = 85.;
    p.profile.tail_mm = 20.;
    p.profile.title = "雙環練習".into();
    p.profile.notes = "虛構配線，請依實際機台試繡。".into();
    for (mode, label) in [(0, "輪廓"), (9, "漸層"), (10, "貼布"), (8, "小花樣")] {
        let mut l = a.digitize(
            0,
            &Digitize {
                mode,
                ..Default::default()
            },
            &p.style,
            [20, 165, 167],
        )?;
        for (i, ink) in l.inks.iter_mut().enumerate() {
            ink.needle = (i + 1) as u8;
            ink.code = format!("D{:03}", i + 1);
            ink.name = format!("{label} {}", i + 1);
        }
        p.layers = vec![l];
        p.sync_colors();
        let code = format!("DEMO{mode:02}");
        let bytes = p.output(&code)?;
        let file = out.join(format!("{label}.stitch"));
        p.save(&file, false)?;
        assert_eq!(Project::load(&file)?.output(&code)?, bytes);
        let v = read(&bytes)?.points;
        save_new(
            &out.join(format!("{label}.html")),
            &sheet::card(
                &v,
                &p.schedule(&p.layers),
                &code,
                &p.profile,
                p.trim,
                p.hoop,
            )?,
        )?;
        if mode == 9 {
            save_new(&out.join("DEMO09.DST"), &bytes)?;
        }
        println!("{label} {} {}", stats(&v).stitches, stats(&v).changes);
    }
    p.layers.clear();
    p.sync_colors();
    p.rows = ["山海", "溪谷", "晨星", "夏雲"]
        .into_iter()
        .enumerate()
        .map(|(i, n)| Row {
            name: n.into(),
            code: format!("ART{:03}", i + 1),
            selected: true,
            ..Default::default()
        })
        .collect();
    p.profile.title = "工單練習".into();
    p.save(&out.join("四筆工單.stitch"), false)?;
    let (bytes, n, bad) = p.proofs(FONT, true, |_| Ok(()))?;
    assert_eq!((n, bad), (4, 0));
    save_new(&out.join("逐件樣張.zip"), &bytes)?;
    let guide = Line {
        knots: vec![[-200, 0], [0, -70], [200, 0]],
        smooth: true,
        ..Default::default()
    }
    .build()?;
    save_new(&out.join("亮片定位.csv"), &placements(&guide, 4.)?)?;
    Ok(())
}

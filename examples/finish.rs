//! All artwork is synthetic, including the invalid frame used for preflight.
use anyhow::Result;
use std::path::Path;
use stitch_design::{artwork::*, dst::*, model::*, production::*, transfer::save_new, zones::*};
fn main() -> Result<()> {
    let out = Path::new("work/Studio05");
    std::fs::create_dir_all(out)?;
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="36mm" viewBox="0 0 360 216"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="#21C0B4"/><stop offset="1" stop-color="#16325A"/></linearGradient><clipPath id="c"><circle cx="180" cy="108" r="100"/></clipPath></defs><rect width="360" height="216" fill="white"/><g clip-path="url(#c)"><circle cx="207" cy="66" r="30" fill="#FFA554"/><path fill="url(#g)" d="M30 160L142 44L245 154L287 89L340 168V216H30Z"/><path fill="#F6F8F9" d="M112 76L142 44L179 84L146 73L133 83L125 72Z"/></g></svg>"##;
    save_new(&out.join("山景.svg"), svg.as_bytes())?;
    let png = render(svg)?;
    save_new(&out.join("山景.png"), &png)?;
    for (mode, label) in [(0, "分色"), (1, "邊線"), (4, "明暗")] {
        let opts = zigzag_core::trace::TraceOptions {
            width_mm: 60.,
            colors: 4,
            remove_background: false,
            ..Default::default()
        };
        let layer = ImageMode {
            mode,
            ..Default::default()
        }
        .convert(label, &png, &opts)?;
        let mut p = Project {
            layers: vec![layer],
            ..Default::default()
        };
        p.sync_colors();
        let f = out.join(format!("山景{label}.stitch"));
        p.save(&f, false)?;
        let b = p.output("HILLS")?;
        assert_eq!(Project::load(&f)?.output("HILLS")?, b);
        println!("{label} {} stitches", stats(&read(&b)?.points).stitches);
    }
    let mut p = Project::default();
    for i in 0..4 {
        let mut l = Line {
            knots: vec![[-250, 0], [-110, 0], [-60, 45], [0, 0], [180, 0], [230, 36]],
            width: 2.4,
            mode: 3,
            step: 1.1,
            corner: i,
            caps: 2,
            ..Default::default()
        }
        .build()?;
        l.name = ["自動", "收尖", "分角", "斜接"][i as usize].into();
        l.y = 120 - i as i32 * 90;
        l.color = i != 0;
        p.layers.push(l);
    }
    p.sync_colors();
    p.profile
        .zones
        .push(parse_polygon("32,10;42,10;42,20;32,20")?);
    p.save(&out.join("轉角比較.stitch"), false)?;
    let b = p.output("TURN05")?;
    save_new(&out.join("TURN05.DST"), &b)?;
    println!("TURN05 {} stitches", stats(&read(&b)?.points).stitches);
    save_new(&out.join("亮片檢查.csv"), &p.mounted_positions(0, 2.5, 3.)?)?;
    p.profile
        .zones
        .push(parse_polygon("-22,11;-20,11;-20,13;-22,13")?);
    assert!(p.output("BAD").is_err());
    p.save(&out.join("禁區攔截.stitch"), false)?;
    Ok(())
}

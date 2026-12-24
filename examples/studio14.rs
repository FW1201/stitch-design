//! Synthetic projects for cross-object clearance and multiple rack setups.
use anyhow::Result;
use std::path::Path;
use stitch_design::{
    batch::OrderOptions, dst::*, fabric::Applique, matching::*, model::*, production::*, repair::*,
    sheet, transfer::save_new,
};
fn main() -> Result<()> {
    let root = Path::new("work/Studio14");
    std::fs::create_dir_all(root)?;
    let mut points = vec![Point::new(-100, 0, Kind::Jump)];
    points.extend((0..51).map(|i| Point::new(-100 + i * 4, (i % 2) * 12, Kind::Sew)));
    let raw = encode(&points, "BAND14", 4)?;
    let mut a = Layer::new("上筆畫", read(&raw)?.points);
    a.original = Some(raw);
    let mut b = a.clone();
    a.y = 2;
    b.y = -14;
    b.name = "下筆畫".into();
    b.locked = true;
    let mut p = Project {
        layers: vec![a, b],
        ..Default::default()
    };
    p.sync_colors();
    p.save(&root.join("跨物件筆畫.stitch"), false)?;
    let spans = candidates(&p.layers[0].points);
    let wider = p.layers[0].refit_parts(&[(spans[0].clone(), [0., 1.])], Recipe::Width(0.2))?;
    let q = p.checked_patch(0, wider)?;
    assert_eq!(q.column_clearance(0, &spans, &[true])?.pairs.len(), 1);
    let narrow = p.layers[0].refit_parts(&[(spans[0].clone(), [0., 1.])], Recipe::Width(0.1))?;
    let q = p.checked_patch(0, narrow)?;
    assert!(q.column_clearance(0, &spans, &[true])?.pairs.is_empty());
    save_new(&root.join("BAND14.DST"), &q.output("BAND14")?)?;
    p.layers = vec![
        Line {
            closed: true,
            knots: vec![[-260, -145], [260, -145], [260, 145], [-260, 145]],
            ..Default::default()
        }
        .build()?,
    ];
    p.sync_colors();
    let (mut p, _) = Applique::default().make(&p, 0)?;
    let stock = rack(THREAD_SAMPLE.as_bytes())?;
    for (l, t) in p.layers.iter_mut().zip(&stock) {
        l.inks = vec![t.clone()];
    }
    p.sync_colors();
    p.profile.batch_change = true;
    p.print_id = false;
    p.batch_spool = Some(Spool {
        needle: 4,
        ..stock[0].clone()
    });
    save_new(&root.join("Needles.csv"), THREAD_SAMPLE.as_bytes())?;
    let rows = root.join("Colors.csv");
    save_new(&rows,"﻿姓名,代碼,姓名線色\r\n山,JOB1,#D73C37\r\n海,JOB2,#4361D2\r\n星,JOB3,#D73C37\r\n月,JOB4,#4361D2\r\n".as_bytes())?;
    p.rows = stitch_design::batch::import(&rows)?;
    p.save(&root.join("逐件配線.stitch"), false)?;
    let opts = OrderOptions {
        stock: Some(stock),
        rules: RackRules {
            fixed: true,
            ..Default::default()
        },
        limit: 8.,
        split: true,
        keep_order: false,
        stops: sheet::applique_stops(&p.layers),
    };
    let pack = p.work_order(FONT, true, &opts, |_| Ok(()))?;
    assert_eq!(pack.original_cost, Some((4, 4)));
    assert_eq!(pack.rounds.len(), 2);
    save_new(&root.join("Orders.zip"), &pack.zip)?;
    save_new(&root.join("JOB1.DST"), &p.compose(&p.rows[0], FONT)?.0)?;
    Ok(())
}

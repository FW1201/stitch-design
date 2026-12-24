//! Deterministic small-angle and already-threaded rack exercises.
use anyhow::Result;
use std::path::Path;
use stitch_design::{
    batch::OrderOptions, fabric::Applique, matching::*, model::*, production::*, sheet,
    transfer::save_new,
};

fn main() -> Result<()> {
    let root = Path::new("work/Studio15");
    std::fs::create_dir_all(root)?;
    let line = Line {
        closed: true,
        knots: vec![[-310, -40], [295, -40], [310, 0], [295, 40], [-310, 40]],
        ..Default::default()
    }
    .build()?;
    let mut p = Project {
        layers: vec![line],
        ..Default::default()
    };
    p.sync_colors();
    p.save(&root.join("窄框箭頭.stitch"), false)?;
    let turns = p.refine_tenths(&[0], [77., 25.], 12., 4, true, true, false)?;
    assert_eq!(turns.len(), 21);
    save_new(
        &root.join("TURN15.DST"),
        &turns[0].project.output("TURN15")?,
    )?;

    let (mut p, _) = Applique::default().make(&p, 0)?;
    let mut stock = rack(THREAD_SAMPLE.as_bytes())?;
    for (layer, spool) in p.layers.iter_mut().zip(&stock) {
        layer.inks = vec![spool.clone()];
    }
    let red = Spool {
        needle: 4,
        rgb: [215, 60, 55],
        code: "T04".into(),
        name: "磚紅".into(),
        ..stock[0].clone()
    };
    p.batch_spool = Some(red.clone());
    stock.push(red);
    p.sync_colors();
    p.profile.batch_change = true;
    p.print_id = false;
    save_new(&root.join("Loaded.csv"), &rack_csv(&stock)?)?;
    let names = root.join("Labels.csv");
    save_new(&names,"\u{feff}姓名,代碼,姓名線色\r\n山,A01,#4361D2\r\n海,A02,#D73C37\r\n星,A03,#4361D2\r\n月,A04,#D73C37\r\n".as_bytes())?;
    p.rows = stitch_design::batch::import(&names)?;
    p.save(&root.join("沿用已裝線.stitch"), false)?;
    let opts = OrderOptions {
        stock: Some(stock),
        rules: RackRules {
            fixed: true,
            ..Default::default()
        },
        split: true,
        limit: 8.,
        stops: sheet::applique_stops(&p.layers),
        ..Default::default()
    };
    let pack = p.work_order(FONT, true, &opts, |_| Ok(()))?;
    assert_eq!(pack.original_cost, Some((4, 4)));
    assert_eq!(pack.arrangement, "已裝線優先");
    assert_eq!(pack.rounds[0].rows, [1, 3]);
    assert!(pack.rounds[0].rack.swaps.is_empty());
    assert_eq!(pack.rounds[1].rack.swaps.len(), 1);
    assert_eq!(pack.previews[0].stops.len(), 2);
    save_new(&root.join("Orders.zip"), &pack.zip)?;
    save_new(&root.join("A02.DST"), &p.compose(&p.rows[1], FONT)?.0)?;
    Ok(())
}

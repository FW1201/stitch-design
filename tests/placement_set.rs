use stitch_design::{model::*, production::*};

fn pair() -> Project {
    let a = Line {
        knots: vec![[0, 0], [150, 0]],
        ..Default::default()
    }
    .build()
    .unwrap();
    let mut b = a.clone();
    b.y = 20;
    Project {
        layers: vec![a, b],
        ..Default::default()
    }
}

#[test]
fn collisions_across_guides_block_only_the_sheet() {
    let mut p = pair();
    let each = p.mounted_positions(0, 5., 3.).unwrap();
    assert_eq!(each, p.mounted_set(&[0], 5., 3.).unwrap());
    assert_eq!(
        csv::Reader::from_reader(each.as_slice())
            .headers()
            .unwrap()
            .len(),
        6
    );
    for i in 0..2 {
        assert!(p.placement_sheet(i, 5., 3.).is_ok());
    }
    let raw = p.mounted_set(&[0, 1], 5., 3.).unwrap();
    let rows = csv::Reader::from_reader(raw.as_slice())
        .records()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(rows.len(), 8);
    assert_eq!(&rows[4][5], "重疊");
    assert_eq!(&rows[4][6], "2");
    assert_eq!(&rows[4][8], "1");
    assert!(p.placement_set(&[0, 1], 5., 3.).is_err());
    p.layers[1].y = 30;
    p.profile.mirror_x = true;
    p.profile.angle = 1;
    let sheet = String::from_utf8(p.placement_set(&[0, 1], 5., 3.).unwrap()).unwrap();
    assert_eq!(sheet.matches("<circle").count(), 16);
}
#[test]
fn no_missing_or_stale_guides() {
    let mut p = pair();
    for set in [&[][..], &[0, 0], &[1, 0], &[0, 2]] {
        assert!(p.mounted_set(set, 5., 3.).is_err());
    }
    p.layers[1].modified = true;
    assert!(p.mounted_set(&[0, 1], 5., 3.).is_err());
}

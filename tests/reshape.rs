use stitch_design::{dst::*, model::*};
fn triangle() -> Layer {
    Layer::new(
        "三角",
        vec![
            Point::new(10, 20, Kind::Jump),
            Point::new(10, 20, Kind::Sew),
            Point::new(90, 20, Kind::Sew),
            Point::new(10, 60, Kind::Sew),
        ],
    )
}
#[test]
fn actual_mm_and_rotation() {
    let mut p = Project {
        layers: vec![triangle()],
        ..Default::default()
    };
    let profile = p.profile.clone();
    assert_eq!(p.sewn_box(&[0]).unwrap(), [10, 20, 90, 60]);
    p.reshape(&[0], [1.25, 0.5], 0., false, false).unwrap();
    assert_eq!(p.sewn_box(&[0]).unwrap(), [0, 30, 100, 50]);
    p.reshape(&[0], [1., 1.], 90., true, false).unwrap();
    assert_eq!(p.sewn_box(&[0]).unwrap(), [40, -10, 60, 90]);
    assert!(p.profile == profile);
    p.reshape(&[0], [-1., 1.], -90., false, false).unwrap();
    assert_eq!(p.sewn_box(&[0]).unwrap(), [0, 30, 100, 50]);
    p.reshape(&[0], [1., 1.], 37., true, false).unwrap();
    let bytes = p.output("TEST").unwrap();
    assert_eq!(stats(&read(&bytes).unwrap().points).end, (0, 0));
}
#[test]
fn invalid_group_is_atomic() {
    let mut p = Project {
        layers: vec![triangle(), triangle()],
        ..Default::default()
    };
    p.layers[1].locked = true;
    let old = p.clone();
    for (ids, scale, deg) in [
        (&[0, 1][..], 1., 15.),
        (&[0], 0., 0.),
        (&[0], f64::NAN, 1.),
        (&[0], 1., 361.),
        (&[0, 0], 1., 45.),
        (&[2], 1., 30.),
    ] {
        assert!(p.reshape(ids, [scale, 1.], deg, true, false).is_err());
        assert!(p == old)
    }
}
#[test]
fn lettering_remains_editable_after_reopen() {
    let style = Style::default();
    let mut p = Project {
        layers: vec![lettering("山海", &style, FONT).unwrap()],
        ..Default::default()
    };
    p.sync_colors();
    p.layers[0].inks[0].needle = 5;
    p.reshape(&[0], [1.3, 0.9], 90., true, false).unwrap();
    p.reshape(&[0], [-1., 1.], 0., true, false).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ABC.stitch");
    p.save(&path, false).unwrap();
    let mut loaded = Project::load(&path).unwrap();
    let orig = &loaded.layers[0];
    let next = orig.reletter("山海工坊", &style, FONT).unwrap();
    assert_eq!(next.text_transform, Some([0., 1.3, 0.9, 0.]));
    assert_eq!(next.recipe.as_ref().unwrap().0, "山海工坊");
    assert_eq!(next.inks[0].needle, 5);
    loaded.layers[0] = next;
    let [l, b, r, t] = loaded.sewn_box(&[0]).unwrap();
    assert!((t - b) > 2 * (r - l));
    loaded.hoop = [200., 200.];
    loaded.output("REFLOW").unwrap();
}

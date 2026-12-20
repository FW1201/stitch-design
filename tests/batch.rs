use stitch_design::{batch, model::*, transfer::*};
#[test]
fn workflow() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("test.csv");
    let mut csv = String::from("姓名,學號\n");
    for i in 0..30 {
        csv.push_str(&format!("{},00{i}\n", if i < 28 { "山" } else { "" }))
    }
    std::fs::write(&path, csv).unwrap();
    let mut p = Project {
        rows: batch::import(&path).unwrap(),
        ..Default::default()
    };
    assert_eq!(p.rows[0].id, "000");
    let mut dest = Simulator::default();
    assert_eq!(p.batch(FONT, true, Some(&mut dest)).unwrap(), (0, 2));
    assert_eq!(p.batch(FONT, false, Some(&mut dest)).unwrap(), (28, 2));
    let project = t.path().join("list.stitch");
    p.save(&project, false).unwrap();
    let mut q = Project::load(&project).unwrap();
    for r in &mut q.rows[28..] {
        r.name = "川".into()
    }
    assert_eq!(q.batch(FONT, true, Some(&mut dest)).unwrap(), (2, 0));
    assert_eq!(dest.0.len(), 30);
}

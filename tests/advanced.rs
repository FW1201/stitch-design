use std::time::Duration;
use stitch_design::{batch, dst::*, edit::*, jobs::*, model::*, transfer::*};
#[test]
fn paths_and_reflow() {
    let mut s = Style::default();
    let l = lettering("山海工坊", &s, FONT).unwrap();
    s.arc = 130.;
    let curved = lettering("山海工坊", &s, FONT).unwrap();
    assert_ne!(l.points, curved.points);
    assert!(stats(&curved.points).size().1 > stats(&l.points).size().1);
    s.path = "M0 15 C25 -12 55 42 80 15".into();
    let wave = lettering("山海工坊", &s, FONT).unwrap();
    assert_ne!(wave.points, curved.points);
    assert!(encode(&wave.points, "CURVE", 4).is_ok());
    s.path = "M0 0 L0 0".into();
    assert!(lettering("山", &s, FONT).is_err());
}
#[test]
fn isolated_vector_changes() {
    let layer=Layer::svg("圖形",r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="20mm" viewBox="0 0 20 20"><path id="box" d="M0 0L18 0L18 18L0 18Z" fill="teal"/></svg>"#.into()).unwrap();
    let moved = layer.edited(0, 0, 1, Edit::Shift(-5., 0.)).unwrap();
    assert_ne!(layer.points, moved.points);
    let extra = moved.edited(0, 0, 1, Edit::Split).unwrap();
    assert_eq!(
        extra.doc().unwrap().edit_path(0).unwrap()[0].anchors.len(),
        5
    );
    let back = extra.edited(0, 0, 2, Edit::Delete).unwrap();
    assert_eq!(
        back.doc().unwrap().edit_path(0).unwrap()[0].anchors.len(),
        4
    );
    assert!(back.edited(999, 0, 1, Edit::Split).is_err());
}
fn mock() -> Project {
    Project {
        rows: (0..6)
            .map(|i| Row {
                selected: true,
                name: "海".into(),
                code: format!("D{i}"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
#[test]
fn interrupted_send_resume() {
    let mut p = mock();
    let mut target = Simulator::default();
    let z = p.batch_with(FONT, true, Some(&mut target), |_, i, sent| {
        anyhow::ensure!(!(i == 1 && sent), "模擬拔除");
        Ok(())
    });
    assert!(z.is_err());
    assert_eq!(target.0.len(), 2);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("progress.stitch");
    p.save(&path, false).unwrap();
    let mut next = Project::load(&path).unwrap();
    assert_eq!(next.batch(FONT, true, Some(&mut target)).unwrap(), (4, 0));
    assert_eq!(target.0.len(), 6);
}
#[test]
fn recovery_and_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let disk = tempfile::tempdir().unwrap();
    let path = dir.path().join("進度.stitch");
    let out = Some((disk.path().to_path_buf(), path.clone()));
    let j = Job::start(mock(), None, true, out.clone());
    loop {
        if let Update::Finished(v, s) = j.rx.recv_timeout(Duration::from_secs(30)).unwrap() {
            assert!(v.rows.iter().all(|r| r.done), "{s}");
            break;
        }
    }
    assert!(Project::load(&path).unwrap().rows.iter().all(|r| r.done));
    let j = Job::start(mock(), None, true, None);
    j.stop();
    loop {
        if let Update::Finished(_, s) = j.rx.recv_timeout(Duration::from_secs(30)).unwrap() {
            assert!(s.contains("取消"), "{s}");
            break;
        }
    }
}
#[test]
fn traditional_csv_and_individual_fit() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("名單.csv");
    let (bytes, _, _) = encoding_rs::BIG5.encode("姓名,學號\n山海,0007\n");
    std::fs::write(&file, bytes).unwrap();
    let mut rows = batch::import(&file).unwrap();
    assert_eq!(rows[0].id, "0007");
    assert_eq!(rows[0].line, 2);
    let mut p = mock();
    let a = p.compose(&rows[0], FONT).unwrap().0;
    rows[0].layout = Some(Style {
        height: 8.,
        ..Default::default()
    });
    assert_ne!(a, p.compose(&rows[0], FONT).unwrap().0);
    p.rows = rows;
    p.threads.push(([1, 2, 3], "私人線號".into()));
    p.layers
        .push(lettering("姓名樣本", &p.style, FONT).unwrap());
    let t = dir.path().join("公版.stitchtemplate");
    p.save(&t, true).unwrap();
    let empty = Project::load(&t).unwrap();
    assert!(empty.threads.is_empty() && empty.layers.is_empty() && empty.rows.is_empty());
    let old = dir.path().join("舊版.stitch");
    p.save(&old, false).unwrap();
    let q = Project::load(&old).unwrap();
    assert_eq!(q.layers[0].recipe.as_ref().unwrap().0, "姓名樣本");
    assert_eq!(q.rows[0].layout.as_ref().unwrap().height, 8.);
}
#[test]
fn density_and_jump_positions() {
    let mut v = vec![Point::new(-1, 1, Kind::Sew); 13];
    v.extend([Point::new(-1, 1, Kind::Jump); 4]);
    let notes = warnings(&v, 4, 12);
    assert!(
        notes
            .iter()
            .any(|a| a.record == 13 && a.reason.contains("偏密"))
    );
    assert!(
        notes
            .iter()
            .any(|a| a.record == 17 && a.reason.contains("連跳"))
    );
}

#[test]
fn reusable_art_and_redigitizing() {
    let mut p = mock();
    let mut l=Layer::svg("私人來源.svg",r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="20mm" viewBox="0 0 20 20"><path id="art" d="M0 0L18 0L18 18L0 18Z" fill="teal"/></svg>"#.into()).unwrap();
    let change = l
        .digitize(
            0,
            &Default::default(),
            &Style {
                spacing: 0.8,
                angle: 80,
                ..Default::default()
            },
            [86, 145, 166],
        )
        .unwrap();
    assert_ne!(change.points, l.points);
    l.reusable = true;
    p.layers.push(l);
    p.layers
        .push(lettering("不可傳出", &p.style, FONT).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("樣板.stitchtemplate");
    p.save(&path, true).unwrap();
    let q = Project::load(&path).unwrap();
    assert_eq!(q.layers.len(), 1);
    assert_eq!(q.layers[0].points, p.layers[0].points);
    assert!(q.layers[0].source.is_none());
    assert_eq!(q.layers[0].name, "共用圖案");
    assert_eq!(q.rows.len(), 0);
}

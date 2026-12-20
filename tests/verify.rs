use stitch_design::{dst::*, model::*, transfer::*};
#[test]
fn text_logo() {
    let mut p = Project::default();
    let name = lettering("繁體字 01", &p.style, FONT).unwrap();
    println!("{} {:?}", name.points.len(), stats(&name.points));
    assert!(name.points.len() > 100);
    let mut art=Layer::svg("demo","<svg xmlns='http://www.w3.org/2000/svg' width='10mm' height='10mm' viewBox='0 0 10 10'><circle cx='5' cy='5' r='4'/></svg>".into()).unwrap();
    art.color = true;
    art.x = -400;
    p.layers = vec![name, art];
    let b = p.output("A0001").unwrap();
    let info = read(&b).unwrap();
    assert_eq!(info.reported[1], 2);
    assert_eq!(stats(&info.points).end, (0, 0));
    let other = zigzag_core::formats::read::read_stitch_file(&b, "dst").unwrap();
    assert_eq!(other.blocks.len(), 2);
    let d = tempfile::tempdir().unwrap();
    let mut sink = Folder(d.path());
    assert!(sink.deliver("A0001", &b).unwrap());
    assert!(!sink.deliver("A0001", &b).unwrap());
    let path = d.path().join("a.stitch");
    p.save(&path, false).unwrap();
    assert_eq!(Project::load(&path).unwrap().output("A0001").unwrap(), b);
    let t = d.path().join("a.stitchtemplate");
    p.save(&t, true).unwrap();
    assert!(Project::load(&t).unwrap().layers.is_empty());
}
#[test]
fn guarded() {
    use Kind::*;
    let a = Point::new;
    assert!(encode(&[a(122, 0, Sew)], "A", 4).is_err());
    assert!(encode(&[a(0, 1, Sew)], "../A", 4).is_err());
    let pts = [a(400, 1, Jump), a(401, 1, Sew), a(401, 1, Trim)];
    let mut data = encode(&pts, "A", 4).unwrap();
    let info = read(&data).unwrap();
    let s = stats(&info.points);
    assert_eq!(s.fours, 1);
    assert_eq!(s.longest, 8);
    assert!(!s.fits(80., 80.));
    assert!(s.fits(81., 80.));
    assert_eq!(info.reported[0], 10);
    assert!(read(&data[..data.len() - 1]).is_err());
    data[512] = 3;
    assert!(read(&data).is_err());
}

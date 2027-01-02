use std::{
    fs,
    path::PathBuf,
    thread::JoinHandle,
    time::{Duration, Instant},
};
use stitch_design::{model::Project, transfer::store};

const PERIOD: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Backup {
    next: Option<Instant>,
    path: Option<PathBuf>,
    writer: Option<JoinHandle<anyhow::Result<PathBuf>>>,
}

pub(super) fn directory() -> Option<PathBuf> {
    if cfg!(test) {
        // Tests keep away from the real snapshots and preferences.
        let name = format!("stitch-design-test-{}/Recovery", std::process::id());
        return Some(std::env::temp_dir().join(name));
    }
    let root = if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    };
    Some(root.join("Stitch Design/Recovery"))
}

impl Backup {
    fn finish(&mut self) {
        if let Some(writer) = self.writer.take() {
            match writer.join() {
                Ok(Ok(path)) => self.path = Some(path),
                Ok(Err(e)) => eprintln!("復原檔寫入失敗：{e}"),
                Err(_) => eprintln!("復原檔寫入中斷"),
            }
        }
    }

    pub fn clear(&mut self) {
        self.finish();
        if let Some(path) = self.path.take()
            && let Err(e) = fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("復原檔清理失敗：{e}");
            self.path = Some(path);
        }
    }

    fn write(&mut self, dir: PathBuf, project: &Project) -> anyhow::Result<()> {
        self.finish();
        let previous = self.path.clone();
        let snapshot = project.clone();
        self.writer = Some(std::thread::Builder::new().spawn(move || {
            let data = snapshot.checked_package(false)?;
            if let Some(path) = previous {
                store(&path, &data, true)?;
                return Ok(path);
            }
            // Never publish an empty .stitch, even if the first snapshot fails.
            fs::create_dir_all(&dir)?;
            let tmp = tempfile::Builder::new()
                .prefix("Recovery-")
                .suffix(".part")
                .tempfile_in(&dir)?;
            let path = tmp.path().with_extension("stitch");
            store(&path, &data, false)?;
            Ok(path)
        })?);
        Ok(())
    }

    pub fn tick(&mut self, ctx: &eframe::egui::Context, project: &Project, saved: &Project) {
        let now = Instant::now();
        let next = *self.next.get_or_insert(now + PERIOD);
        if now < next {
            ctx.request_repaint_after(next - now);
            return;
        }
        self.next = Some(now + PERIOD);
        ctx.request_repaint_after(PERIOD);
        if self.writer.as_ref().is_some_and(|w| !w.is_finished()) {
            return;
        }
        if project == saved {
            self.clear();
        } else if let Some(dir) = directory()
            && let Err(e) = self.write(dir, project)
        {
            eprintln!("無法建立復原檔：{e}");
        }
    }
}

#[test]
fn independent_sessions_keep_last_readable_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Backup::default();
    let mut b = Backup::default();
    let mut p = Project::default();
    p.profile.title = "復原測試".into();
    for session in [&mut a, &mut b] {
        session.write(dir.path().into(), &p).unwrap();
    }
    a.finish();
    let path = a.path.clone().unwrap();
    p.trim = 0;
    a.write(dir.path().into(), &p).unwrap();
    a.finish();
    b.clear();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    let restored = Project::load(&path).unwrap();
    assert_eq!(restored.profile.title, "復原測試");
    assert_eq!(restored.trim, 4);
    a.clear();
    assert!(!path.exists());
}

#[test]
fn failed_first_snapshot_is_not_advertised() {
    let dir = tempfile::tempdir().unwrap();
    let mut backup = Backup::default();
    let p = Project {
        trim: 0,
        ..Default::default()
    };
    backup.write(dir.path().into(), &p).unwrap();
    backup.finish();
    assert!(backup.path.is_none());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

pub(super) fn is_snapshot(path: &std::path::Path) -> bool {
    let (Some(dir), Some(parent)) = (directory(), path.parent()) else {
        return false;
    };
    parent == dir || matches!((parent.canonicalize(),dir.canonicalize()),(Ok(a),Ok(b)) if a==b)
}

#[test]
fn interrupted_writer_session_preserves_original() {
    use std::process::Command;
    const CHILD: &str = "STITCH_TEST_CRASH_DIR";
    if let Some(dir) = std::env::var_os(CHILD) {
        let mut backup = Backup::default();
        let mut project = Project::default();
        project.profile.title = "中斷時的副本".into();
        backup.write(dir.into(), &project).unwrap();
        backup.finish();
        assert!(backup.path.is_some());
        // Exit without running application shutdown or cleaning the snapshot.
        std::process::exit(17);
    }
    let tmp = tempfile::tempdir().unwrap();
    let original = tmp.path().join("原稿.v4.stitch");
    let data = Project::default().checked_package(false).unwrap();
    store(&original, &data, false).unwrap();
    let dir = tmp.path().join("Recovery");
    let code = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "recovery::interrupted_writer_session_preserves_original",
        ])
        .env(CHILD, &dir)
        .status()
        .unwrap()
        .code();
    assert_eq!(code, Some(17));
    let path = fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
    let snapshot = fs::read(&path).unwrap();
    let mut app = super::Studio::new();
    app.open_loaded(Project::load(&path));
    app.mark_restored();
    let copy = tmp.path().join("另存.驗收.stitch");
    app.save_to(&copy, false);
    assert!(!app.unsaved());
    assert_eq!(Project::load(&copy).unwrap().profile.title, "中斷時的副本");
    assert_eq!(fs::read(path).unwrap(), snapshot);
    assert_eq!(fs::read(original).unwrap(), data);
}

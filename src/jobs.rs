use crate::{
    model::{FONT, Project},
    transfer::Folder,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
};
pub enum Update {
    Progress(usize, bool),
    Finished(Box<Project>, String),
}
pub struct Job {
    pub rx: Receiver<Update>,
    cancel: Arc<AtomicBool>,
}
/// Create an independent recovery file before starting a physical export.
/// Each replacement is staged on the same filesystem as the recovery file.
fn snapshot(p: &Project, path: &Path, first: bool) -> Result<()> {
    if first {
        return p.save(path, false);
    }
    let mut file = tempfile::NamedTempFile::new_in(path.parent().context("復原路徑無效")?)?;
    let bytes = p.package(false)?;
    file.write_all(&bytes)?;
    file.as_file().sync_all()?;
    ensure!(fs::read(file.path())? == bytes, "復原檔回讀失敗");
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}
impl Job {
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
    pub fn start(
        mut p: Project,
        font: Option<Vec<u8>>,
        strict: bool,
        output: Option<(PathBuf, PathBuf)>,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (tx, rx) = channel();
        thread::spawn(move || {
            let result = (|| -> Result<(usize, usize)> {
                if let Some((dir, file)) = &output {
                    ensure!(
                        file.parent().and_then(|p| p.canonicalize().ok())
                            != dir.canonicalize().ok(),
                        "進度檔請存入不同的本機資料夾"
                    );
                    snapshot(&p, file, true)?;
                }
                let mut folder = output.as_ref().map(|(dir, _)| Folder(dir));
                let mut last = 0;
                let r = p.batch_with(
                    font.as_deref().unwrap_or(FONT),
                    strict,
                    folder
                        .as_mut()
                        .map(|t| t as &mut dyn crate::transfer::Transport),
                    |project, i, done| {
                        if done && let Some((_, file)) = &output {
                            snapshot(project, file, false)?;
                        }
                        if done || last != i + 1 {
                            let _ = tx.send(Update::Progress(i + 1, done));
                            last = i + 1
                        }
                        ensure!(!flag.load(Ordering::Relaxed), "已取消，已完成項目仍保留");
                        Ok(())
                    },
                );
                if let Some((_, file)) = &output {
                    snapshot(&p, file, false)?;
                }
                r
            })();
            let status = match result {
                Ok((n, m)) => format!(
                    "{} {n} 筆　·　異常 {m} 筆",
                    if output.is_some() {
                        "已送出並儲存進度"
                    } else {
                        "預檢通過"
                    }
                ),
                Err(e) => format!("批次停止 · {e:#}"),
            };
            let _ = tx.send(Update::Finished(Box::new(p), status));
        });
        Self { rx, cancel }
    }
}

impl Job {
    pub fn proofs(p: Project, font: Option<Vec<u8>>, strict: bool, picked: PathBuf) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (tx, rx) = channel();
        thread::spawn(move || {
            let result = p
                .proofs(font.as_deref().unwrap_or(FONT), strict, |i| {
                    ensure!(!flag.load(Ordering::Relaxed), "已取消樣張");
                    let _ = tx.send(Update::Progress(i, false));
                    Ok(())
                })
                .and_then(|(data, n, bad)| {
                    ensure!(!flag.load(Ordering::Relaxed), "已取消樣張");
                    crate::transfer::save_picked(&picked, "zip", &data)?;
                    Ok(format!("已另存 {n} 份樣張，略過 {bad} 筆。送出進度不變。"))
                });
            let _ = tx.send(Update::Finished(
                Box::new(p),
                result.unwrap_or_else(|e| format!("樣張未完成 · {e:#}")),
            ));
        });
        Self { rx, cancel }
    }
}

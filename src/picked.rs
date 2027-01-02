//! Stands in for the system file dialogs in tests. Each dialog takes the next prepared
//! answer and checks that the real dialog would have offered it.
use std::{
    cell::RefCell,
    collections::VecDeque,
    path::{Path, PathBuf},
};
thread_local!(static NEXT: RefCell<VecDeque<Vec<PathBuf>>> = const { RefCell::new(VecDeque::new()) });

/// Prepares one answer. For a save dialog, a folder keeps the suggested name.
// Called by scripts/functions.rs, which is only added to the staged test copy.
#[allow(dead_code)]
pub fn answer(paths: &[PathBuf]) {
    NEXT.with_borrow_mut(|n| n.push_back(paths.to_vec()));
}
/// How many prepared answers no dialog has asked for.
// Called by scripts/functions.rs, which is only added to the staged test copy.
#[allow(dead_code)]
pub fn left() -> usize {
    NEXT.with_borrow(VecDeque::len)
}

#[derive(Default)]
pub struct FileDialog {
    name: String,
    title: String,
    endings: Vec<String>,
}
impl FileDialog {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add_filter(mut self, _: impl Into<String>, endings: &[impl ToString]) -> Self {
        self.endings.extend(endings.iter().map(|e| e.to_string()));
        self
    }
    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
    pub fn set_directory(self, _: impl AsRef<Path>) -> Self {
        self
    }
    fn take(&self, what: &str) -> Vec<PathBuf> {
        NEXT.with_borrow_mut(VecDeque::pop_front)
            .unwrap_or_else(|| panic!("no answer for a {what} dialog {} {}", self.title, self.name))
    }
    fn offered(&self, path: &Path) {
        let end = path.extension().unwrap_or_default().to_string_lossy();
        assert!(
            self.endings.is_empty() || self.endings.iter().any(|e| e.eq_ignore_ascii_case(&end)),
            "{} is not offered, only {:?}",
            path.display(),
            self.endings
        );
    }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        let all = self.take("open");
        all.iter().for_each(|p| self.offered(p));
        (!all.is_empty()).then_some(all)
    }
    pub fn pick_file(self) -> Option<PathBuf> {
        let one = self.take("open").into_iter().next()?;
        self.offered(&one);
        Some(one)
    }
    pub fn pick_folder(self) -> Option<PathBuf> {
        self.take("folder").into_iter().next()
    }
    pub fn save_file(self) -> Option<PathBuf> {
        let to = self.take("save").into_iter().next()?;
        Some(if to.is_dir() { to.join(&self.name) } else { to })
    }
}

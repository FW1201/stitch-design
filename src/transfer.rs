use crate::dst::*;
use anyhow::{Result, ensure};
use std::{fs, io::Write, path::Path};
pub trait Transport {
    fn deliver(&mut self, code: &str, data: &[u8]) -> Result<bool>;
}
pub struct Folder<'a>(pub &'a Path);
fn verify(code: &str, data: &[u8]) -> Result<()> {
    ensure!(valid_code(code), "檔名不合法");
    let src = read(data)?;
    ensure!(
        std::str::from_utf8(&src.bytes[3..19])?.trim() == code,
        "圖名與代碼不一致"
    );
    Ok(())
}
impl Transport for Folder<'_> {
    fn deliver(&mut self, code: &str, data: &[u8]) -> Result<bool> {
        verify(code, data)?;
        let path = self.0.join(format!("{code}.DST"));
        if path.exists() {
            ensure!(fs::read(path)? == data, "{code} 已有不同內容，請改代碼");
            return Ok(false);
        }
        save_new(&path, data)?;
        Ok(true)
    }
}
#[derive(Default)]
pub struct Simulator(pub std::collections::BTreeMap<String, Vec<u8>>);
impl Transport for Simulator {
    fn deliver(&mut self, code: &str, data: &[u8]) -> Result<bool> {
        verify(code, data)?;
        if let Some(old) = self.0.get(code) {
            ensure!(old == data, "代碼衝突");
            return Ok(false);
        }
        self.0.insert(code.into(), data.to_vec());
        Ok(true)
    }
}

pub fn save_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::Builder::new()
        .suffix(".part")
        .tempfile_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    ensure!(fs::read(tmp.path())? == data, "暫存回讀失敗");
    tmp.persist_noclobber(path).map_err(|e| e.error)?;
    ensure!(fs::read(path)? == data, "回讀失敗，請檢查目的地");
    Ok(())
}

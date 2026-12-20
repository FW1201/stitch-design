use crate::dst::*;
use anyhow::{Result, ensure};
use std::{fs, io::Write, path::Path};
pub trait Transport {
    fn check(&self, code: &str, data: &[u8]) -> Result<bool> {
        verify(code, data)?;
        Ok(true)
    }
    fn remaining(&self) -> Result<usize> {
        Ok(usize::MAX)
    }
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
    fn remaining(&self) -> Result<usize> {
        let mut used = 0;
        for e in fs::read_dir(self.0)? {
            let _ = e?;
            used += 1;
        }
        Ok(255usize.saturating_sub(used))
    }
    fn check(&self, code: &str, data: &[u8]) -> Result<bool> {
        verify(code, data)?;
        let path = self.0.join(format!("{code}.DST"));
        if path.exists() {
            ensure!(fs::read(path)? == data, "{code} 已有不同內容，請改代碼");
            return Ok(false);
        }
        Ok(true)
    }
    fn deliver(&mut self, code: &str, data: &[u8]) -> Result<bool> {
        if !self.check(code, data)? {
            return Ok(false);
        }
        ensure!(
            self.remaining()? > 0,
            "目的地已有 255 個項目，請分批使用空資料夾"
        );
        let path = self.0.join(format!("{code}.DST"));
        save_new(&path, data)?;
        Ok(true)
    }
}
#[derive(Default)]
pub struct Simulator(pub std::collections::BTreeMap<String, Vec<u8>>);
impl Transport for Simulator {
    fn check(&self, code: &str, data: &[u8]) -> Result<bool> {
        verify(code, data)?;
        if let Some(old) = self.0.get(code) {
            ensure!(old == data, "代碼衝突");
            return Ok(false);
        }
        Ok(true)
    }
    fn deliver(&mut self, code: &str, data: &[u8]) -> Result<bool> {
        if !self.check(code, data)? {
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

/// A handoff receipt describes a verified local copy only, never a machine acknowledgement.
pub fn receipt(code: &str, data: &[u8]) -> Result<String> {
    verify(code, data)?;
    let s = stats(&read(data)?.points);
    Ok(format!(
        "{} · {} bytes · CRC32 {:08X} · {} 落針 · {} 換色",
        code,
        data.len(),
        crc32fast::hash(data),
        s.stitches,
        s.changes
    ))
}
pub fn verify_copy(project: &crate::model::Project, code: &str, data: &[u8]) -> Result<String> {
    let expected = project.output(code)?;
    ensure!(
        expected == data,
        "此檔與目前作品的 DST 不同。請核對代碼、配線順序與定位。"
    );
    receipt(code, data)
}
pub fn source_for(path: &Path, project_path: &Path) -> Result<crate::model::Project> {
    ensure!(fs::metadata(path)?.len() <= 3_000_516, "DST 超出上限");
    let bytes = fs::read(path)?;
    let project = crate::model::Project::load(project_path)?;
    let code = std::str::from_utf8(
        bytes
            .get(3..19)
            .ok_or_else(|| anyhow::anyhow!("DST 檔頭不完整"))?,
    )?
    .trim();
    verify_copy(&project, code, &bytes)?;
    Ok(project)
}
pub fn bundle(project: &crate::model::Project, code: &str) -> Result<Vec<u8>> {
    let bytes = project.output(code)?;
    let mut private = project.clone();
    private.rows.clear();
    private.batch_spool = None;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let receipt = receipt(code, &bytes)?;
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (suffix, data) in [
        ("DST", bytes),
        ("stitch", private.package(false)?),
        (
            "json",
            serde_json::to_vec_pretty(&project.schedule(&project.layers))?,
        ),
        ("txt", receipt.into_bytes()),
    ] {
        writer.start_file(format!("{code}.{suffix}"), options)?;
        writer.write_all(&data)?;
    }
    Ok(writer.finish()?.into_inner())
}
/// Read only the expected entries in memory. Never extract untrusted paths.
pub fn open_pair(file: &Path) -> Result<crate::model::Project> {
    use std::io::Read;
    ensure!(fs::metadata(file)?.len() <= 80_000_000, "原稿包超過上限");
    let mut z = zip::ZipArchive::new(fs::File::open(file)?)?;
    ensure!(z.len() <= 8, "請選擇單件原稿包");
    let names: Vec<_> = z
        .file_names()
        .filter_map(|s| s.strip_suffix(".DST").map(str::to_owned))
        .collect();
    ensure!(
        names.len() == 1 && valid_code(&names[0]),
        "原稿包需含一份 DST"
    );
    let code = &names[0];
    let mut buf = vec![];
    z.by_name(&format!("{code}.stitch"))?
        .take(65_000_001)
        .read_to_end(&mut buf)?;
    ensure!(buf.len() <= 65_000_000, "原稿過大");
    let project = crate::model::Project::read_archive(std::io::Cursor::new(buf), false)?;
    let mut bytes = vec![];
    z.by_name(&format!("{code}.DST"))?
        .take(3_000_517)
        .read_to_end(&mut bytes)?;
    verify_copy(&project, code, &bytes)?;
    Ok(project)
}

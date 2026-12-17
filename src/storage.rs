use crate::stats::Record;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub fn save(dir: &Path, r: &Record) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}-{}.json", r.started_ms, std::process::id()));
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec(r)?)?;
    file.sync_all()?;
    fs::rename(tmp, &path)?;
    Ok(path)
}
pub fn list(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = vec![];
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(paths),
        other => other?,
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_file()
            && path.extension().is_some_and(|e| e == "json")
            && path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.split_once('-'))
                .is_some_and(|(a, b)| a.parse::<u64>().is_ok() && b.parse::<u32>().is_ok())
        {
            paths.push(path)
        }
    }
    paths.sort_unstable_by(|a, b| b.cmp(a));
    Ok(paths)
}
pub fn read(path: &Path) -> io::Result<Record> {
    let r: Record = serde_json::from_slice(&fs::read(path)?)?;
    if !r.valid() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid session",
        ));
    }
    Ok(r)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::Session;
    use std::time::Duration;
    #[test]
    fn failed_write_preserves_record_for_retry() {
        let dir = std::env::temp_dir().join(format!("rskey-sessions-{}", std::process::id()));
        let mut s = Session::default();
        s.resume(Duration::ZERO);
        s.press(3, Duration::ZERO);
        s.pause(Duration::from_secs(2));
        let p = save(&dir, &s.record).unwrap();
        fs::create_dir(p.with_extension("tmp")).unwrap();
        assert!(save(&dir, &s.record).is_err());
        assert_eq!(read(&p).unwrap().count(3), 1);
        fs::remove_dir(p.with_extension("tmp")).unwrap();
        assert_eq!(save(&dir, &s.record).unwrap(), p);
        assert_eq!(list(&dir).unwrap(), std::slice::from_ref(&p));
        assert_eq!(read(&p).unwrap().frequency(0, 1), [(3, 1)]);
        fs::remove_file(p).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

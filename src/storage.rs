use crate::stats::Record;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub fn save(dir: &Path, r: &Record) -> io::Result<PathBuf> {
    let (tmp, path) = stage(dir, r)?;
    fs::rename(tmp, &path)?;
    Ok(path)
}

fn stage(dir: &Path, r: &Record) -> io::Result<(PathBuf, PathBuf)> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}-{}.json", r.started_ms, std::process::id()));
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec(r)?)?;
    file.sync_all()?;
    Ok((tmp, path))
}

pub fn save_before_switch(
    dir: &Path,
    r: &Record,
    commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let (tmp, path) = stage(dir, r)?;
    // 같은 이름의 기존 기록을 덮어쓰거나 실패 시 삭제하지 않도록 새 파일만 게시
    let published = fs::hard_link(&tmp, &path);
    let _ = fs::remove_file(tmp);
    published?;
    if let Err(error) = commit() {
        fs::remove_file(path).map_err(|rollback| {
            io::Error::other(format!("{error}; session rollback failed: {rollback}"))
        })?;
        return Err(error);
    }
    Ok(())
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
    fn rejects_inconsistent_seconds_even_when_totals_match() {
        let mut session = Session::default();
        session.resume(Duration::ZERO);
        for (sec, key) in [(0, 2), (0, 3), (2, 2), (4, 3)] {
            session.press(key, Duration::from_secs(sec));
        }
        session.pause(Duration::from_secs(5));
        let path = std::env::temp_dir().join(format!("rskey-invalid-{}.json", std::process::id()));
        let valid = serde_json::to_value(&session.record).unwrap();
        fs::write(&path, serde_json::to_vec(&valid).unwrap()).unwrap();
        assert_eq!(
            read(&path)
                .unwrap()
                .counts(false)
                .peak(Duration::from_secs(5)),
            Some((0, 2))
        );
        for (field, value) in [
            ("all", serde_json::json!([[1, 2], [2, 3], [4, 4]])),
            ("all", serde_json::json!([[0, 1], [2, 3], [4, 4]])),
            (
                "keys",
                serde_json::json!({"2":[[0,1],[2,2]],"3":[[0,1],[2,2]]}),
            ),
            ("peak", serde_json::json!([2, 2])),
        ] {
            let mut bad = valid.clone();
            bad[field] = value;
            fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
            assert_eq!(
                read(&path).err().unwrap().kind(),
                io::ErrorKind::InvalidData
            );
        }
        fs::remove_file(path).unwrap();
    }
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
        assert_eq!(read(&p).unwrap().counts(false).frequency(0, 1), [(3, 1)]);
        fs::remove_file(p).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

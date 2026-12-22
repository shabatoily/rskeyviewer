use crate::messages::error as errors;
use crate::stats::{HISTORY_SECONDS, KEYBOARD_TOTAL, Record};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

type Id = (u64, u32);
const SESSIONS: TableDefinition<Id, &[u8]> = TableDefinition::new("sessions_v1");
const POINTS: TableDefinition<(Id, u16, u64), u64> = TableDefinition::new("cumulative_v1");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Archive {
    Legacy(PathBuf, u64),
    Db(PathBuf, Id),
}
impl Archive {
    pub fn started_ms(&self) -> u64 {
        match self {
            Self::Legacy(_, ms) | Self::Db(_, (ms, _)) => *ms,
        }
    }
    pub fn current(dir: &Path, r: &Record) -> Self {
        Self::Db(dir.join("history.redb"), (r.started_ms, std::process::id()))
    }
}

fn open(path: &Path, create: bool) -> io::Result<Database> {
    let mut builder = Database::builder();
    builder.set_cache_size(2 * 1024 * 1024);
    if create {
        builder.create(path)
    } else {
        builder.open(path)
    }
    .map_err(io::Error::other)
}

pub fn save(dir: &Path, r: &Record) -> io::Result<Archive> {
    fs::create_dir_all(dir)?;
    let path = dir.join("history.redb");
    let id = (r.started_ms, std::process::id());
    let db = open(&path, r.saved.is_none())?;
    let tx = db.begin_write().map_err(io::Error::other)?;
    {
        let mut sessions = tx.open_table(SESSIONS).map_err(io::Error::other)?;
        let exists = sessions.get(id).map_err(io::Error::other)?.is_some();
        if exists != r.saved.is_some() {
            return Err(io::Error::new(
                if exists {
                    io::ErrorKind::AlreadyExists
                } else {
                    io::ErrorKind::NotFound
                },
                errors::CHECKPOINT,
            ));
        }
        let mut points = tx.open_table(POINTS).map_err(io::Error::other)?;
        let mut metadata = r.clone();
        for (code, series) in metadata.series_mut() {
            // 직전 저장 당시 진행 중이던 초는 다음 저장에서 최종 누적값으로 덮어씀
            for &(sec, n) in &series.0 {
                if sec >= r.saved.unwrap_or(0) {
                    points
                        .insert((id, code, sec), n)
                        .map_err(io::Error::other)?;
                }
            }
            series.0.clear();
        }
        sessions
            .insert(id, serde_json::to_vec(&metadata)?.as_slice())
            .map_err(io::Error::other)?;
    }
    tx.commit().map_err(io::Error::other)?;
    Ok(Archive::Db(path, id))
}

pub fn save_before_switch(
    dir: &Path,
    r: &Record,
    commit: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let archive = save(dir, r)?;
    if let Err(error) = commit() {
        // 이미 주기 저장된 세션은 계속 사용하므로 이전 기록을 지우지 않음
        if r.saved.is_none() {
            delete(&[archive])?;
        }
        return Err(error);
    }
    Ok(())
}

pub fn list(dir: &Path) -> io::Result<Vec<Archive>> {
    let mut files = Vec::new();
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(files),
        other => other?,
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file() {
            continue;
        }
        if path.ends_with("history.redb") {
            let db = open(&path, false)?;
            let tx = db.begin_read().map_err(io::Error::other)?;
            let table = match tx.open_table(SESSIONS) {
                Ok(t) => t,
                Err(redb::TableError::TableDoesNotExist(_)) => continue,
                Err(e) => return Err(io::Error::other(e)),
            };
            for row in table.iter().map_err(io::Error::other)? {
                let (id, _) = row.map_err(io::Error::other)?;
                files.push(Archive::Db(path.clone(), id.value()));
            }
        } else if path.extension().is_some_and(|e| e == "json")
            && let Some((a, b)) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.split_once('-'))
            && let (Ok(ms), Ok(_)) = (a.parse(), b.parse::<u32>())
        {
            files.push(Archive::Legacy(path, ms));
        }
    }
    files.sort_unstable_by_key(|file| std::cmp::Reverse(file.started_ms()));
    Ok(files)
}

pub fn delete(files: &[Archive]) -> io::Result<()> {
    let mut ids = Vec::new();
    let mut db_path = None;
    for file in files {
        if let Archive::Db(path, id) = file {
            if db_path.replace(path).is_some_and(|p| p != path) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            ids.push(*id);
        }
    }
    if let Some(path) = db_path {
        let db = open(path, false)?;
        let tx = db.begin_write().map_err(io::Error::other)?;
        {
            let mut sessions = tx.open_table(SESSIONS).map_err(io::Error::other)?;
            let mut points = tx.open_table(POINTS).map_err(io::Error::other)?;
            // 목록에 없는 실행 중 세션과 다른 프로세스가 새로 저장한 기록은 유지
            for id in ids {
                sessions.remove(id).map_err(io::Error::other)?;
                points
                    .retain_in((id, 0, 0)..=(id, u16::MAX, u64::MAX), |_, _| false)
                    .map_err(io::Error::other)?;
            }
        }
        tx.commit().map_err(io::Error::other)?;
    }
    for file in files {
        if let Archive::Legacy(path, _) = file {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub file: Archive,
    pub first: u64,
    pub from: u64,
    pub selected: Option<(u64, u64)>,
}

pub fn read(file: &Archive) -> io::Result<Record> {
    read_window(file, None)
}
pub fn read_window(file: &Archive, window: Option<&Window>) -> io::Result<Record> {
    let r: Record = match file {
        Archive::Legacy(path, _) => serde_json::from_slice(&fs::read(path)?)?,
        Archive::Db(path, id) => {
            let db = open(path, false)?;
            let tx = db.begin_read().map_err(io::Error::other)?;
            let sessions = tx.open_table(SESSIONS).map_err(io::Error::other)?;
            let value = sessions
                .get(*id)
                .map_err(io::Error::other)?
                .ok_or(io::ErrorKind::NotFound)?;
            let mut r: Record = serde_json::from_slice(value.value())?;
            if r.started_ms != id.0 || r.elapsed.as_secs() >= u64::MAX / 2 || !r.metadata_valid() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    errors::SESSION_METADATA,
                ));
            }
            let points = tx.open_table(POINTS).map_err(io::Error::other)?;
            let end = r.elapsed.as_secs();
            r.saved = Some(end);
            let from = window.map_or_else(|| r.retained_from(), |w| w.first);
            let until = window.map_or(end + 1, |_| from.saturating_add(HISTORY_SECONDS));
            for (code, s) in r.series_mut() {
                let key = |sec| (*id, code, sec);
                let decode = |row: Result<_, redb::StorageError>| {
                    let (k, v): (
                        redb::AccessGuard<'_, (Id, u16, u64)>,
                        redb::AccessGuard<'_, u64>,
                    ) = row.map_err(io::Error::other)?;
                    Ok::<_, io::Error>((k.value().2, v.value()))
                };
                if let Some(w) = window
                    && code < KEYBOARD_TOTAL
                {
                    // 빈도표에는 두 경계 직전의 누적값만 필요
                    if let Some((a, b)) = w.selected {
                        for bound in [a, b] {
                            if let Some(row) = points
                                .range(key(0)..key(bound))
                                .map_err(io::Error::other)?
                                .next_back()
                            {
                                let point = decode(row)?;
                                if s.0.last() != Some(&point) {
                                    s.0.push(point);
                                }
                            }
                        }
                    }
                    continue;
                }
                for row in points
                    .range(key(0)..key(from))
                    .map_err(io::Error::other)?
                    .rev()
                    .take(2)
                {
                    s.0.push(decode(row)?);
                }
                s.0.reverse();
                for row in points
                    .range(key(from)..key(until))
                    .map_err(io::Error::other)?
                {
                    s.0.push(decode(row)?);
                }
            }
            r
        }
    };
    let mut r = r;
    let ordered = r
        .series_mut()
        .all(|(_, s)| s.0.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
    if !ordered
        || (window.is_none()
            && if r.retained_from() == 0 {
                !r.valid()
            } else {
                !r.valid_tail()
            })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            errors::INVALID_SESSION,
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
            read(&Archive::Legacy(path.clone(), 0))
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
                read(&Archive::Legacy(path.clone(), 0))
                    .err()
                    .unwrap()
                    .kind(),
                io::ErrorKind::InvalidData
            );
        }
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn incremental_sessions_round_trip_and_range_queries() {
        use crate::layout::MOUSE;
        let dir = std::env::temp_dir().join(format!("rskey-checkpoints-{}", std::process::id()));
        let sec = Duration::from_secs;
        let mut s = Session::default();
        s.resume(sec(0));
        s.record.register(4);
        for t in 0..=360 {
            s.press(2, sec(t));
            if t % 2 == 0 {
                s.press(MOUSE, sec(t));
            }
            if t % 60 == 0 && t > 0 {
                let mut snapshot = s.record.clone();
                snapshot.elapsed = sec(t);
                s.press(3, sec(t));
                let file = save(&dir, &snapshot).unwrap();
                assert_eq!(read(&file).unwrap().total(), snapshot.total());
                s.record.checkpointed(t);
                assert!(s.record.series_mut().all(|(_, s)| s.0.len() <= 63));
            }
        }
        s.pause(sec(361));
        let file = save(&dir, &s.record).unwrap();
        let r = read(&file).unwrap();
        assert_eq!(list(&dir).unwrap(), std::slice::from_ref(&file));
        assert_eq!(r.total(), 361 + 181 + 6);
        assert_eq!(r.counts(false).peak(r.elapsed), Some((60, 2)));
        assert_eq!(r.counts(false).at(360), 2);
        assert_eq!(
            r.counts(false).frequency(0, 362),
            [(2, 361), (3, 6), (4, 0)]
        );
        for (start, end) in [(0, 1), (32, 92), (100, 320), (120, 121), (180, 361)] {
            let query = Window {
                file: file.clone(),
                first: start,
                selected: Some((start, end)),
                from: r.retained_from(),
            };
            let older = read_window(&file, Some(&query)).unwrap();
            let counts = r.counts(false).frequency_with(
                start,
                end,
                r.retained_from(),
                Some(older.counts(false)),
            );
            assert_eq!(counts[0], (2, end - start));
            assert_eq!(
                counts[1].1,
                (start..end).filter(|n| *n > 0 && n % 60 == 0).count() as u64
            );
            assert_eq!(older.counts(true).at(start), u64::from(start % 2 == 0));
        }
        let legacy = dir.join("1234-1.json");
        fs::write(&legacy, serde_json::to_vec(&Record::default()).unwrap()).unwrap();
        let files = list(&dir).unwrap();
        assert_eq!(files.len(), 2);
        delete(&[file]).unwrap();
        assert_eq!(read(&files[1]).unwrap().total(), 0);
        delete(&files[1..]).unwrap();
        fs::remove_file(dir.join("history.redb")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn failed_checkpoint_can_retry_without_losing_samples() {
        let dir = std::env::temp_dir().join(format!("rskey-retry-{}", std::process::id()));
        let mut s = Session::default();
        s.resume(Duration::ZERO);
        s.press(2, Duration::ZERO);
        s.pause(Duration::from_secs(60));
        let file = save(&dir, &s.record).unwrap();
        s.record.checkpointed(60);
        s.resume(Duration::from_secs(60));
        s.press(3, Duration::from_secs(61));
        s.pause(Duration::from_secs(125));
        let db = dir.join("history.redb");
        let moved = dir.join("offline");
        fs::rename(&db, &moved).unwrap();
        assert!(save(&dir, &s.record).is_err());
        assert_eq!(s.record.saved, Some(60));
        assert_eq!(s.record.total(), 2);
        fs::rename(&moved, &db).unwrap();
        assert_eq!(read(&file).unwrap().total(), 1);
        save(&dir, &s.record).unwrap();
        assert_eq!(read(&file).unwrap().total(), 2);
        assert!(
            save_before_switch(&dir, &s.record, || Err(io::Error::other(
                "settings failure"
            )))
            .is_err()
        );
        assert_eq!(read(&file).unwrap().count(3), 1);
        let mut other = Record::default();
        other.started_ms = s.record.started_ms + 1;
        let other = save(&dir, &other).unwrap();
        delete(&[other]).unwrap();
        assert_eq!(list(&dir).unwrap(), [file]);
        fs::remove_file(db).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[ignore = "accelerated redb history measurement"]
    fn eight_hour_checkpoints() {
        let dir = std::env::temp_dir().join(format!("rskey-eight-hours-{}", std::process::id()));
        let mut s = Session::default();
        let mut times = Vec::new();
        let mut max_points = 0;
        let mut peak_capacity = 0;
        s.resume(Duration::ZERO);
        for minute in 0..480 {
            for i in 0..6000 {
                let code = [2, 3, 38, 40][(i % 4) as usize];
                s.press(code, Duration::from_millis((minute * 6000 + i) * 10));
            }
            let end = (minute + 1) * 60;
            let mut r = s.record.clone();
            r.elapsed = Duration::from_secs(end);
            let start = std::time::Instant::now();
            save(&dir, &r).unwrap();
            times.push(start.elapsed());
            s.record.checkpointed(end);
            max_points =
                max_points.max(s.record.series_mut().map(|(_, s)| s.0.len()).sum::<usize>());
            peak_capacity = peak_capacity.max(
                s.record
                    .series_mut()
                    .map(|(_, s)| s.0.capacity() * 16)
                    .sum::<usize>(),
            );
        }
        let files = list(&dir).unwrap();
        assert_eq!(files.len(), 1);
        let r = read(&files[0]).unwrap();
        assert_eq!(r.total(), 2_880_000);
        assert_eq!(r.count(2), 720_000);
        assert_eq!(r.counts(false).peak(r.elapsed), Some((0, 100)));
        assert!(max_points <= 310);
        times.sort();
        let db = dir.join("history.redb");
        println!(
            "8h redb: total={} max_points_after_commit={max_points} peak_series_capacity_bytes_after_commit={peak_capacity} bytes={} saves={} p50={:?} p99={:?}",
            r.total(),
            fs::metadata(&db).unwrap().len(),
            times.len(),
            times[239],
            times[475]
        );
        fs::remove_file(db).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn duplicate_session_does_not_overwrite_archive() {
        let dir = std::env::temp_dir().join(format!("rskey-sessions-{}", std::process::id()));
        let mut s = Session::default();
        s.resume(Duration::ZERO);
        s.press(3, Duration::ZERO);
        s.pause(Duration::from_secs(2));
        let p = save(&dir, &s.record).unwrap();
        assert_eq!(
            save(&dir, &s.record).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(read(&p).unwrap().count(3), 1);
        assert_eq!(list(&dir).unwrap(), std::slice::from_ref(&p));
        assert_eq!(read(&p).unwrap().counts(false).frequency(0, 1), [(3, 1)]);
        delete(&[p]).unwrap();
        assert!(list(&dir).unwrap().is_empty());
        fs::remove_file(dir.join("history.redb")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

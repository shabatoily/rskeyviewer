use flexi_logger::{Cleanup, Criterion, Duplicate, FileSpec, Logger, LoggerHandle, Naming};
use std::path::Path;

const MAX_BYTES: u64 = 5 * 1024 * 1024;

fn logger(spec: Option<&str>) -> Logger {
    Logger::try_with_str(spec.filter(|s| !s.trim().is_empty()).unwrap_or("info"))
        .unwrap_or_else(|_| {
            eprintln!("Invalid RUST_LOG, using info");
            Logger::with(log::LevelFilter::Info)
        })
        .format(flexi_logger::opt_format)
}

fn file_logger(dir: &Path, limit: u64, spec: Option<&str>) -> Logger {
    logger(spec)
        .log_to_file(FileSpec::default().directory(dir).basename("rskeyviewer"))
        .append()
        .rotate(
            Criterion::Size(limit),
            Naming::Numbers,
            Cleanup::KeepLogFiles(3),
        )
        .cleanup_in_background_thread(false)
}

pub fn init(home: &Path) -> Option<LoggerHandle> {
    let dir = home.join("Library/Logs/rskeyviewer");
    let spec = std::env::var("RUST_LOG").ok();
    file_logger(&dir, MAX_BYTES, spec.as_deref())
        .duplicate_to_stderr(Duplicate::Error)
        .start()
        .or_else(|err| {
            eprintln!("Could not initialize file logging: {err}");
            logger(spec.as_deref()).log_to_stderr().start()
        })
        .map_err(|err| eprintln!("Logging unavailable: {err}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::{Level, Record};
    use std::fs;

    fn emit(logger: &dyn log::Log, target: &str, level: Level) {
        logger.log(
            &Record::builder()
                .level(level)
                .target(target)
                .args(format_args!("test event"))
                .build(),
        );
    }

    #[test]
    fn filters_and_appends_to_the_same_file() {
        let dir = std::env::temp_dir().join(format!("rskey-log-levels-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("rskeyviewer_rCURRENT.log");
        for (spec, debug_count) in [
            (None, 0),
            (Some("debug"), 2),
            (Some("info,rskeyviewer::input=debug"), 3),
        ] {
            let (logger, _handle) = file_logger(&dir, MAX_BYTES, spec).build().unwrap();
            emit(&*logger, "rskeyviewer::input", Level::Debug);
            emit(&*logger, "rskeyviewer::storage", Level::Debug);
            emit(&*logger, "rskeyviewer", Level::Info);
            emit(&*logger, "rskeyviewer", Level::Error);
            logger.flush();
            let text = fs::read_to_string(&file).unwrap();
            assert_eq!(text.matches(" DEBUG ").count(), debug_count);
            assert!(text.contains(" INFO ") && text.contains(" ERROR "));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bounds_rotated_files() {
        let dir = std::env::temp_dir().join(format!("rskey-log-rotation-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        {
            let (logger, _handle) = file_logger(&dir, 128, None).build().unwrap();
            for _ in 0..40 {
                emit(&*logger, "rskeyviewer", Level::Info);
            }
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        fs::remove_dir_all(dir).unwrap();
    }
}

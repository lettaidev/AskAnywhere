//! Logging: `tracing` to a size-rotated file (5 × 1 MB) in the app log dir.
//!
//! Rules: never log user text or keys raw (use `SensitiveText` / `SecretString`), and the
//! panic hook records the panic location only, because a panic payload may embed user text.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const LOG_FILE_STEM: &str = "askanywhere";
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Current file plus rotated `.1` … `.4`.
const MAX_FILES: usize = 5;
/// After a failed rotation (e.g. a viewer holds a rotated file open), keep appending to the
/// current file and retry only after this delay.
const ROTATION_RETRY_DELAY: Duration = Duration::from_secs(60);

/// Installs the global subscriber. Never prevents startup: if the log file cannot be opened
/// (or `log_dir` is unknown), logging continues without the file layer and the open error is
/// returned so the caller can report it.
pub fn init(log_dir: Option<&Path>) -> io::Result<()> {
    let writer = log_dir
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "log dir unavailable"))
        .and_then(|dir| RotatingFileWriter::open(dir, LOG_FILE_STEM, MAX_FILE_BYTES, MAX_FILES));
    let (writer, file_error) = match writer {
        Ok(w) => (Some(w), None),
        Err(e) => (None, Some(e)),
    };
    let file_layer = writer.map(|w| {
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(w)
    });
    // Dev builds also mirror to stderr for `pnpm tauri dev`.
    let stderr_layer =
        cfg!(debug_assertions).then(|| tracing_subscriber::fmt::layer().with_writer(io::stderr));
    tracing_subscriber::registry()
        .with(LevelFilter::INFO)
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(io::Error::other)?;
    file_error.map_or(Ok(()), Err)
}

/// Replaces the default panic hook with one that logs the panic location only (the payload
/// may embed user text). Debug builds additionally run the default hook for developers.
/// Call first thing at startup, before anything can panic.
pub fn install_redacting_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".to_owned());
        tracing::error!(%location, "panic (payload withheld: may contain user text)");
        if cfg!(debug_assertions) {
            default_hook(info);
        }
    }));
}

/// Append-only log file that rotates by size: `stem.log` → `stem.1.log` → … → dropped.
pub struct RotatingFileWriter {
    dir: PathBuf,
    stem: String,
    max_bytes: u64,
    max_files: usize,
    state: Mutex<FileState>,
}

struct FileState {
    file: File,
    written: u64,
    retry_rotation_at: Option<Instant>,
}

impl RotatingFileWriter {
    pub fn open(dir: &Path, stem: &str, max_bytes: u64, max_files: usize) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join(format!("{stem}.log"));
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let written = file.metadata()?.len();
        Ok(Self {
            dir: dir.to_owned(),
            stem: stem.to_owned(),
            max_bytes,
            max_files: max_files.max(1),
            state: Mutex::new(FileState {
                file,
                written,
                retry_rotation_at: None,
            }),
        })
    }

    fn path_for(&self, index: usize) -> PathBuf {
        match index {
            0 => self.dir.join(format!("{}.log", self.stem)),
            n => self.dir.join(format!("{}.{n}.log", self.stem)),
        }
    }

    fn rotate(&self, state: &mut FileState) -> io::Result<()> {
        state.file.flush()?;
        let oldest = self.max_files - 1;
        // Missing files are expected on a fresh install; ignore NotFound.
        let _ = fs::remove_file(self.path_for(oldest));
        for index in (0..oldest).rev() {
            match fs::rename(self.path_for(index), self.path_for(index + 1)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        state.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path_for(0))?;
        state.written = 0;
        Ok(())
    }
}

impl Write for &RotatingFileWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut state = self.state.lock();
        let over_limit = state.written > 0 && state.written + buf.len() as u64 > self.max_bytes;
        let retry_due = state
            .retry_rotation_at
            .is_none_or(|at| Instant::now() >= at);
        if over_limit && retry_due {
            // On failure keep appending to the current file rather than dropping events.
            state.retry_rotation_at = self
                .rotate(&mut state)
                .err()
                .map(|_| Instant::now() + ROTATION_RETRY_DELAY);
        }
        let n = state.file.write(buf)?;
        state.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.state.lock().file.flush()
    }
}

impl<'a> MakeWriter<'a> for RotatingFileWriter {
    type Writer = &'a RotatingFileWriter;

    fn make_writer(&'a self) -> Self::Writer {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::RotatingFileWriter;
    use std::io::Write;

    #[test]
    fn rotates_by_size_and_keeps_at_most_max_files() {
        let dir = tempfile::tempdir().unwrap();
        let writer = RotatingFileWriter::open(dir.path(), "t", 10, 3).unwrap();
        for line in ["aaaaaaaa\n", "bbbbbbbb\n", "cccccccc\n", "dddddddd\n"] {
            (&writer).write_all(line.as_bytes()).unwrap();
        }
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read("t.log"), "dddddddd\n");
        assert_eq!(read("t.1.log"), "cccccccc\n");
        assert_eq!(read("t.2.log"), "bbbbbbbb\n");
        assert!(
            !dir.path().join("t.3.log").exists(),
            "oldest file must be dropped"
        );
    }

    #[cfg(windows)]
    #[test]
    fn failed_rotation_keeps_logging_to_current_file() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;

        let dir = tempfile::tempdir().unwrap();
        let writer = RotatingFileWriter::open(dir.path(), "t", 10, 3).unwrap();
        (&writer).write_all(b"aaaaaaaa\n").unwrap();
        (&writer).write_all(b"bbbbbbbb\n").unwrap(); // rotates: a -> t.1.log
        // Like a log viewer: hold t.1.log open without delete sharing, so renaming it fails.
        let _held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(dir.path().join("t.1.log"))
            .unwrap();
        (&writer).write_all(b"cccccccc\n").unwrap();
        (&writer).write_all(b"dddddddd\n").unwrap(); // within retry delay: no rotation attempt
        let current = std::fs::read_to_string(dir.path().join("t.log")).unwrap();
        assert_eq!(current, "bbbbbbbb\ncccccccc\ndddddddd\n");
    }

    #[test]
    fn reopening_appends_to_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let first = RotatingFileWriter::open(dir.path(), "t", 1024, 2).unwrap();
        (&first).write_all(b"one\n").unwrap();
        drop(first);
        let second = RotatingFileWriter::open(dir.path(), "t", 1024, 2).unwrap();
        (&second).write_all(b"two\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("t.log")).unwrap(),
            "one\ntwo\n"
        );
    }
}

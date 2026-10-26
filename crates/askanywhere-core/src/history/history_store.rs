//! Local answer history: one line per entry in `history.jsonl`, each line
//! `<id>:<base64 of the encrypted JSON entry>`. Encryption is injected ([`Crypto`]; DPAPI on
//! Windows), so the file is unreadable outside the user's account. Only the random id is in
//! clear text, so deleting and trimming never decrypt anything.
//!
//! Appends go straight to the end of the file (a torn last line is skipped on read). Once
//! [`COMPACT_AT`] lines exist the newest [`MAX_ENTRIES`] are rewritten through a temp file and
//! the injected [`ReplaceFile`], like the settings file.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use parking_lot::Mutex;
use secrecy::zeroize::Zeroizing;
use serde::{Deserialize, Serialize};

use crate::SensitiveText;
use crate::settings::ReplaceFile;

/// Entries kept after a trim.
pub const MAX_ENTRIES: usize = 1_000;
/// Line count that triggers a trim (so a trim is rare, not on every append).
pub const COMPACT_AT: usize = 1_100;

/// Encrypts or decrypts one entry.
pub type CryptoFn = fn(&[u8]) -> io::Result<Vec<u8>>;

#[derive(Clone, Copy)]
pub struct Crypto {
    pub protect: CryptoFn,
    pub unprotect: CryptoFn,
}

/// One finished answer.
#[derive(Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Random, 16 hex characters.
    pub id: String,
    /// Unix time in milliseconds.
    pub ts: u64,
    /// Friendly app name (may be empty).
    pub app: String,
    /// Command id; `None` for a typed prompt.
    pub command: Option<String>,
    /// The typed prompt or follow-up question, if any.
    pub prompt: Option<SensitiveText>,
    /// The selection the answer was made from, if any.
    pub input: Option<SensitiveText>,
    pub output: SensitiveText,
    /// The answer was about a screen area (the image itself is never stored).
    pub screen_area: bool,
}

impl HistoryEntry {
    /// A new entry stamped now with a fresh id.
    pub fn new(
        app: String,
        command: Option<String>,
        prompt: Option<SensitiveText>,
        input: Option<SensitiveText>,
        output: SensitiveText,
    ) -> Self {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        Self {
            id: fresh_id(),
            ts,
            app,
            command,
            prompt,
            input,
            output,
            screen_area: false,
        }
    }

    /// Case-insensitive match of `query` in the app, command, prompt, input or answer.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let texts = [
            Some(self.app.as_str()),
            self.command.as_deref(),
            self.prompt.as_ref().map(SensitiveText::expose),
            self.input.as_ref().map(SensitiveText::expose),
            Some(self.output.expose()),
        ];
        texts
            .into_iter()
            .flatten()
            .any(|text| text.to_lowercase().contains(&query))
    }
}

impl std::fmt::Debug for HistoryEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Texts stay redacted (see `SensitiveText`).
        f.debug_struct("HistoryEntry")
            .field("id", &self.id)
            .field("ts", &self.ts)
            .field("command", &self.command)
            .finish_non_exhaustive()
    }
}

/// The JSON form inside the encrypted line.
#[derive(Serialize, Deserialize)]
struct Stored {
    ts: u64,
    app: String,
    command: Option<String>,
    prompt: Option<String>,
    input: Option<String>,
    output: String,
    #[serde(default, skip_serializing_if = "is_false")]
    screen_area: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

pub struct HistoryStore {
    path: PathBuf,
    replace: ReplaceFile,
    crypto: Crypto,
    /// Lines in the file, once counted; held for every write so writes never interleave.
    lines: Mutex<Option<usize>>,
}

impl HistoryStore {
    pub fn new(path: PathBuf, replace: ReplaceFile, crypto: Crypto) -> Self {
        Self {
            path,
            replace,
            crypto,
            lines: Mutex::new(None),
        }
    }

    /// Adds `entry` at the end, trimming to the newest [`MAX_ENTRIES`] when the file is long.
    pub fn append(&self, entry: &HistoryEntry) -> io::Result<()> {
        self.append_if(entry, || true).map(|_| ())
    }

    /// Like [`Self::append`], but only if `still_wanted()` agrees at write time. It is asked
    /// under the store's lock, so a write queued before the user turned history off and
    /// deleted it can never bring the file back. False if nothing was written.
    pub fn append_if(
        &self,
        entry: &HistoryEntry,
        still_wanted: impl FnOnce() -> bool,
    ) -> io::Result<bool> {
        let line = self.encode(entry)?;
        let mut lines = self.lines.lock();
        if !still_wanted() {
            return Ok(false);
        }
        // First write of this run: count the lines, and end a line torn by a crash so this
        // entry does not get glued onto it.
        let (count, torn) = match *lines {
            Some(count) => (count, false),
            None => {
                let text = self.read_text()?;
                let torn = !text.is_empty() && !text.ends_with('\n');
                (non_empty_lines(&text).count(), torn)
            }
        };
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        if torn {
            file.write_all(b"\n")?;
        }
        file.write_all(line.as_bytes())?;
        drop(file);
        *lines = Some(count + 1);
        if count + 1 >= COMPACT_AT {
            let raw = self.raw_lines()?;
            let keep = raw[raw.len().saturating_sub(MAX_ENTRIES)..].to_vec();
            self.rewrite(&keep)?;
            *lines = Some(keep.len());
        }
        Ok(true)
    }

    /// Entry `id`, decrypting only its line (`None`: gone or unreadable).
    pub fn entry(&self, id: &str) -> io::Result<Option<HistoryEntry>> {
        let _guard = self.lines.lock();
        let text = self.read_text()?;
        Ok(non_empty_lines(&text)
            .find(|line| line_id(line) == Some(id))
            .and_then(|line| self.decode(line)))
    }

    /// All readable entries, newest first. Lines that cannot be decrypted or parsed (torn
    /// write, another account's file) are skipped.
    pub fn entries(&self) -> io::Result<Vec<HistoryEntry>> {
        let _guard = self.lines.lock();
        let mut entries: Vec<HistoryEntry> = self
            .raw_lines()?
            .iter()
            .filter_map(|line| self.decode(line))
            .collect();
        entries.reverse();
        Ok(entries)
    }

    /// Removes entry `id`; false if there was none.
    pub fn delete(&self, id: &str) -> io::Result<bool> {
        let mut lines = self.lines.lock();
        let raw = self.raw_lines()?;
        let keep: Vec<String> = raw
            .iter()
            .filter(|line| line_id(line) != Some(id))
            .cloned()
            .collect();
        if keep.len() == raw.len() {
            return Ok(false);
        }
        self.rewrite(&keep)?;
        *lines = Some(keep.len());
        Ok(true)
    }

    /// Deletes the file and any temp file an interrupted trim left (nothing left on disk).
    pub fn clear(&self) -> io::Result<()> {
        let mut lines = self.lines.lock();
        for path in [tmp_path(&self.path), self.path.clone()] {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        *lines = Some(0);
        Ok(())
    }

    fn encode(&self, entry: &HistoryEntry) -> io::Result<String> {
        let stored = Stored {
            ts: entry.ts,
            app: entry.app.clone(),
            command: entry.command.clone(),
            prompt: entry.prompt.as_ref().map(|t| t.expose().to_owned()),
            input: entry.input.as_ref().map(|t| t.expose().to_owned()),
            output: entry.output.expose().to_owned(),
            screen_area: entry.screen_area,
        };
        let json = Zeroizing::new(serde_json::to_vec(&stored).map_err(io::Error::other)?);
        let sealed = (self.crypto.protect)(&json)?;
        Ok(format!("{}:{}\n", entry.id, BASE64.encode(sealed)))
    }

    fn decode(&self, line: &str) -> Option<HistoryEntry> {
        let (id, data) = line.split_once(':')?;
        let sealed = BASE64.decode(data).ok()?;
        let json = Zeroizing::new((self.crypto.unprotect)(&sealed).ok()?);
        let stored: Stored = serde_json::from_slice(&json).ok()?;
        Some(HistoryEntry {
            id: id.to_owned(),
            ts: stored.ts,
            app: stored.app,
            command: stored.command,
            prompt: stored.prompt.map(SensitiveText::new),
            input: stored.input.map(SensitiveText::new),
            output: SensitiveText::new(stored.output),
            screen_area: stored.screen_area,
        })
    }

    /// The file's non-empty lines (none if there is no file).
    fn raw_lines(&self) -> io::Result<Vec<String>> {
        let text = self.read_text()?;
        Ok(non_empty_lines(&text).map(str::to_owned).collect())
    }

    /// The whole file (empty if there is none).
    fn read_text(&self) -> io::Result<String> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(e),
        }
    }

    /// Writes `lines` to a temp file, then swaps it in.
    fn rewrite(&self, lines: &[String]) -> io::Result<()> {
        let tmp = tmp_path(&self.path);
        let mut file = File::create(&tmp)?;
        for line in lines {
            file.write_all(line.as_bytes())?;
            file.write_all(b"\n")?;
        }
        file.sync_all()?;
        drop(file);
        (self.replace)(&tmp, &self.path)
    }
}

fn non_empty_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim().is_empty())
}

fn line_id(line: &str) -> Option<&str> {
    line.split_once(':').map(|(id, _)| id)
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

fn fresh_id() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("OS random number generator unavailable");
    format!("{:016x}", u64::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test "encryption": flips every bit, so the file never holds the plain text.
    fn flip(bytes: &[u8]) -> io::Result<Vec<u8>> {
        Ok(bytes.iter().map(|b| !b).collect())
    }

    fn refuse(_: &[u8]) -> io::Result<Vec<u8>> {
        Err(io::Error::other("not this account"))
    }

    fn rename(source: &Path, destination: &Path) -> io::Result<()> {
        fs::rename(source, destination)
    }

    fn store(dir: &tempfile::TempDir) -> HistoryStore {
        let crypto = Crypto {
            protect: flip,
            unprotect: flip,
        };
        HistoryStore::new(dir.path().join("history.jsonl"), rename, crypto)
    }

    fn entry(output: &str) -> HistoryEntry {
        HistoryEntry::new(
            "Notepad".into(),
            Some("translate".into()),
            None,
            Some(SensitiveText::new("xin chao")),
            SensitiveText::new(output),
        )
    }

    #[test]
    fn appended_entries_come_back_newest_first_and_never_in_clear_text() {
        let dir = tempfile::tempdir().unwrap();
        let history = store(&dir);
        history.append(&entry("hello")).unwrap();
        history.append(&entry("second")).unwrap();
        let entries = history.entries().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].output.expose(), "second");
        assert_eq!(entries[1].input.as_ref().unwrap().expose(), "xin chao");
        assert_eq!(entries[1].app, "Notepad");
        let file = fs::read_to_string(dir.path().join("history.jsonl")).unwrap();
        assert!(!file.contains("hello") && !file.contains("xin chao") && !file.contains("Notepad"));
    }

    #[test]
    fn screen_area_marker_round_trips_and_is_absent_from_text_entries() {
        let dir = tempfile::tempdir().unwrap();
        let history = store(&dir);
        let mut screen = entry("a chart");
        screen.screen_area = true;
        screen.input = None;
        history.append(&screen).unwrap();
        history.append(&entry("text")).unwrap();
        let entries = history.entries().unwrap();
        assert!(!entries[0].screen_area);
        assert!(entries[1].screen_area && entries[1].input.is_none());
        // Text entries are stored exactly as before (older builds read them unchanged).
        let line = history.encode(&entry("text")).unwrap();
        let (_, data) = line.trim_end().split_once(':').unwrap();
        let json = flip(&BASE64.decode(data).unwrap()).unwrap();
        assert!(!String::from_utf8(json).unwrap().contains("screen_area"));
        // Lines written before the marker existed read as text entries.
        let old: Stored = serde_json::from_str(
            r#"{"ts":1,"app":"","command":null,"prompt":null,"input":null,"output":"x"}"#,
        )
        .unwrap();
        assert!(!old.screen_area);
    }

    #[test]
    fn search_ignores_case_and_looks_at_every_text() {
        let found = entry("Good Morning");
        assert!(found.matches("good morning"));
        assert!(found.matches("XIN"));
        assert!(found.matches("notepad"));
        assert!(found.matches("translate"));
        assert!(found.matches("  "));
        assert!(!found.matches("evening"));
    }

    #[test]
    fn delete_removes_one_entry_and_clear_removes_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let history = store(&dir);
        let first = entry("one");
        history.append(&first).unwrap();
        history.append(&entry("two")).unwrap();
        assert!(history.delete(&first.id).unwrap());
        assert!(!history.delete(&first.id).unwrap());
        let left = history.entries().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].output.expose(), "two");

        history.clear().unwrap();
        assert!(!dir.path().join("history.jsonl").exists());
        assert!(history.entries().unwrap().is_empty());
        history.clear().unwrap();
        history.append(&entry("after")).unwrap();
        assert_eq!(history.entries().unwrap().len(), 1);
    }

    #[test]
    fn long_files_are_trimmed_to_the_newest_entries() {
        let dir = tempfile::tempdir().unwrap();
        let history = store(&dir);
        for i in 0..COMPACT_AT {
            history.append(&entry(&i.to_string())).unwrap();
        }
        let entries = history.entries().unwrap();
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].output.expose(), (COMPACT_AT - 1).to_string());
        assert_eq!(
            entries[MAX_ENTRIES - 1].output.expose(),
            (COMPACT_AT - MAX_ENTRIES).to_string()
        );
        assert!(!dir.path().join("history.jsonl.tmp").exists());
        // A new store counts the lines of the existing file.
        let reopened = store(&dir);
        reopened.append(&entry("next")).unwrap();
        assert_eq!(reopened.entries().unwrap().len(), MAX_ENTRIES + 1);
    }

    #[test]
    fn unreadable_lines_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let history = store(&dir);
        history.append(&entry("kept")).unwrap();
        let path = dir.path().join("history.jsonl");
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"torn-line-without-separator\nabc:!!!notbase64\n0123:AAAA")
            .unwrap();
        drop(file);
        let entries = history.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].output.expose(), "kept");

        // Another account cannot decrypt anything: no entries, no error.
        let foreign = HistoryStore::new(
            path,
            rename,
            Crypto {
                protect: flip,
                unprotect: refuse,
            },
        );
        assert!(foreign.entries().unwrap().is_empty());
    }

    #[test]
    fn one_entry_is_found_by_id_and_late_writes_can_be_refused() {
        let dir = tempfile::tempdir().unwrap();
        let history = store(&dir);
        let first = entry("one");
        history.append(&first).unwrap();
        history.append(&entry("two")).unwrap();
        assert_eq!(
            history.entry(&first.id).unwrap().unwrap().output.expose(),
            "one"
        );
        assert!(history.entry("ffffffffffffffff").unwrap().is_none());

        history.clear().unwrap();
        assert!(!history.append_if(&entry("late"), || false).unwrap());
        assert!(!dir.path().join("history.jsonl").exists());
    }

    #[test]
    fn an_entry_after_a_torn_line_is_kept_and_clear_removes_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        store(&dir).append(&entry("before")).unwrap();
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"0123456789abcdef:AAAA").unwrap();
        drop(file);
        fs::write(dir.path().join("history.jsonl.tmp"), b"left over").unwrap();

        let reopened = store(&dir);
        reopened.append(&entry("after")).unwrap();
        let outputs: Vec<String> = reopened
            .entries()
            .unwrap()
            .iter()
            .map(|e| e.output.expose().to_owned())
            .collect();
        assert_eq!(outputs, ["after", "before"]);

        reopened.clear().unwrap();
        assert!(!path.exists());
        assert!(!dir.path().join("history.jsonl.tmp").exists());
    }

    #[test]
    fn debug_output_hides_the_texts() {
        let shown = format!("{:?}", entry("secret answer"));
        assert!(!shown.contains("secret") && !shown.contains("xin chao"));
    }
}

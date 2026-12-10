//! The pin file of one tab of one Herdr session:
//! `<state dir>/sessions/<session key>/tabs/<tab id>.json`.
//!
//! `add`, `focus`, `clear` and `view` all change this file. Each change takes the
//! lock file, reads the newest content, changes it, writes a temporary file and
//! renames it over the pin file. So a reader never sees half a file, and two
//! writers never lose each other's change.

use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinFile {
    #[serde(default)]
    pub pins: Vec<Pin>,
    /// The pane the viewer sends the focus back to. `focus` stores the pane it
    /// came from; `add` stores the pane it ran in when none is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_pane_id: Option<String>,
    /// `clear` asked to remove all pins, and the viewer has not asked the
    /// user yet or waits for the answer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_requested: bool,
    /// The pin that `add` asks the viewer to show: the new pin, or the pin
    /// that already holds the text of a second `add`. The viewer moves the
    /// cursor to it and removes this request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_pin_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredPin")]
pub struct Pin {
    pub id: u64,
    pub created_at: String,
    /// The pane the text came from. Stored now for the later jump to the original place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_pane_id: Option<String>,
    pub lines: Vec<String>,
    /// The pin is done.
    pub marked: bool,
}

/// A pin as the file holds it: in the per-pin format, or in the older
/// per-line format, where each line has its own mark and the pin has none.
#[derive(Deserialize)]
struct StoredPin {
    id: u64,
    created_at: String,
    #[serde(default)]
    source_pane_id: Option<String>,
    lines: Vec<StoredLine>,
    marked: Option<bool>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredLine {
    Text(String),
    Marked {
        text: String,
        #[serde(default)]
        marked: bool,
    },
}

impl From<StoredPin> for Pin {
    fn from(stored: StoredPin) -> Self {
        let marked = stored.marked.unwrap_or_else(|| {
            !stored.lines.is_empty()
                && stored
                    .lines
                    .iter()
                    .all(|line| matches!(line, StoredLine::Marked { marked: true, .. }))
        });
        let lines = stored
            .lines
            .into_iter()
            .map(|line| match line {
                StoredLine::Text(text) | StoredLine::Marked { text, .. } => text,
            })
            .collect();
        Self {
            id: stored.id,
            created_at: stored.created_at,
            source_pane_id: stored.source_pane_id,
            lines,
            marked,
        }
    }
}

/// The folder name of a Herdr session in the state folder: the socket path of
/// the session with each character that is not an ASCII letter, a digit or a
/// hyphen replaced by `_`. The state folder is shared by all sessions, and a
/// tab id such as `w1:t1` exists in every session.
pub fn session_key(socket_path: &str) -> String {
    socket_path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Splits pinned text into lines. Drops `\r`, spaces at the end of each line,
/// and blank lines at the start and the end. Blank lines inside stay.
pub fn lines_from_text(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let first = lines.iter().position(|line| !line.is_empty());
    let last = lines.iter().rposition(|line| !line.is_empty());
    match (first, last) {
        (Some(first), Some(last)) => lines[first..=last]
            .iter()
            .map(|text| (*text).to_string())
            .collect(),
        _ => Vec::new(),
    }
}

impl PinFile {
    /// The id of the pin that holds exactly these lines, if there is one.
    pub fn pin_with_lines(&self, lines: &[String]) -> Option<u64> {
        self.pins
            .iter()
            .find(|pin| pin.lines == lines)
            .map(|pin| pin.id)
    }

    /// Appends a pin that is not marked and returns its id: the highest id in
    /// the file plus one.
    pub fn append(
        &mut self,
        lines: Vec<String>,
        source_pane_id: Option<String>,
        created_at: String,
    ) -> u64 {
        let id = self.pins.iter().map(|pin| pin.id).max().unwrap_or(0) + 1;
        self.pins.push(Pin {
            id,
            created_at,
            source_pane_id,
            lines,
            marked: false,
        });
        id
    }

    /// Marks or unmarks one pin. Returns false when the pin does not exist.
    pub fn toggle_mark(&mut self, pin_id: u64) -> bool {
        match self.pins.iter_mut().find(|pin| pin.id == pin_id) {
            Some(pin) => {
                pin.marked = !pin.marked;
                true
            }
            None => false,
        }
    }

    /// Removes one pin. Returns false when the pin does not exist.
    pub fn unpin(&mut self, pin_id: u64) -> bool {
        let count_before = self.pins.len();
        self.pins.retain(|pin| pin.id != pin_id);
        self.pins.len() != count_before
    }

    /// Removes all pins and ends a clear request. The stored work pane stays.
    pub fn clear(&mut self) {
        self.pins.clear();
        self.clear_requested = false;
        self.show_pin_id = None;
    }
}

#[derive(Debug, Clone)]
pub struct PinStore {
    tabs_dir: PathBuf,
    tab_id: String,
}

impl PinStore {
    /// The store of one tab of one session. The session key and the tab id
    /// become folder and file names. A session key that `session_key` would
    /// change is refused, and so is an empty one. For the tab id, an empty id,
    /// a path separator, `.` and `..` are refused.
    pub fn new(state_dir: &Path, key: &str, tab_id: &str) -> io::Result<Self> {
        if key.is_empty() || session_key(key) != key {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("session key {key:?} cannot be a folder name"),
            ));
        }
        let usable =
            !tab_id.is_empty() && !tab_id.contains(['/', '\\']) && tab_id != "." && tab_id != "..";
        if !usable {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("tab id {tab_id:?} cannot be a file name"),
            ));
        }
        Ok(Self {
            tabs_dir: state_dir.join("sessions").join(key).join("tabs"),
            tab_id: tab_id.to_string(),
        })
    }

    /// The folder that holds the pin files of all tabs of the session. The
    /// viewer watches it.
    pub fn tabs_dir(&self) -> &Path {
        &self.tabs_dir
    }

    pub fn path(&self) -> PathBuf {
        self.tabs_dir.join(format!("{}.json", self.tab_id))
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        self.tabs_dir.join(format!("{}.json.{suffix}", self.tab_id))
    }

    /// Reads the pin file. A missing file is an empty pin file.
    /// A damaged file is an `InvalidData` error.
    pub fn load(&self) -> io::Result<PinFile> {
        match fs::read_to_string(self.path()) {
            Ok(content) => serde_json::from_str(&content).map_err(|err| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}: {err}", self.path().display()),
                )
            }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(PinFile::default()),
            Err(err) => Err(err),
        }
    }

    /// Changes the pin file under the lock and returns what `change` returns.
    /// A damaged pin file is moved aside to `<tab id>.json.damaged`, and the
    /// change starts from an empty pin file.
    pub fn update<T>(&self, change: impl FnOnce(&mut PinFile) -> T) -> io::Result<T> {
        fs::create_dir_all(&self.tabs_dir)?;
        let lock = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(self.sibling("lock"))?;
        lock.lock()?;
        let mut file = match self.load() {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::InvalidData => {
                fs::rename(self.path(), self.sibling("damaged"))?;
                PinFile::default()
            }
            Err(err) => return Err(err),
        };
        let result = change(&mut file);
        self.write_atomically(&file)?;
        Ok(result)
    }

    fn write_atomically(&self, file: &PinFile) -> io::Result<()> {
        let temporary = self.sibling("tmp");
        let mut out = File::create(&temporary)?;
        out.write_all(serde_json::to_string_pretty(file)?.as_bytes())?;
        out.sync_all()?;
        fs::rename(&temporary, self.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn lines(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| (*text).to_string()).collect()
    }

    fn file_with_pins(count: usize) -> PinFile {
        let mut file = PinFile::default();
        for _ in 0..count {
            file.append(lines(&["a", "b"]), None, "2026-12-08T10:15:00Z".into());
        }
        file
    }

    #[test]
    fn append_gives_the_highest_id_plus_one() {
        let mut file = file_with_pins(3);
        assert_eq!(
            file.pins.iter().map(|pin| pin.id).collect::<Vec<_>>(),
            [1, 2, 3]
        );

        file.unpin(2);
        let id = file.append(lines(&["c"]), Some("w1:p1".into()), "t".into());

        assert_eq!(id, 4);
        assert_eq!(file.pins[2].source_pane_id.as_deref(), Some("w1:p1"));
    }

    #[test]
    fn lines_from_text_trims_blank_edges_and_trailing_spaces() {
        let text = "\n\n  a  \r\nb\n\n c\n\n";

        assert_eq!(lines_from_text(text), ["  a", "b", "", " c"]);
        assert!(lines_from_text(" \n \n").is_empty());
    }

    #[test]
    fn toggle_mark_flips_one_pin_and_reports_a_missing_pin() {
        let mut file = file_with_pins(2);

        assert!(file.toggle_mark(1));
        assert!(file.pins[0].marked);
        assert!(!file.pins[1].marked);
        assert!(file.toggle_mark(1));
        assert!(!file.pins[0].marked);
        assert!(!file.toggle_mark(7));
    }

    #[test]
    fn unpin_removes_one_pin_and_clear_keeps_the_work_pane() {
        let mut file = file_with_pins(3);
        file.work_pane_id = Some("w1:p1".into());

        assert!(file.unpin(2));
        assert!(!file.unpin(2));
        assert_eq!(
            file.pins.iter().map(|pin| pin.id).collect::<Vec<_>>(),
            [1, 3]
        );

        file.clear();
        assert!(file.pins.is_empty());
        assert_eq!(file.work_pane_id.as_deref(), Some("w1:p1"));
    }

    #[test]
    fn update_writes_the_design_format_and_load_reads_it_back() {
        let state_dir = tempfile::tempdir().unwrap();
        let store = PinStore::new(state_dir.path(), "s1", "w1:t1").unwrap();
        assert_eq!(store.load().unwrap(), PinFile::default());

        store
            .update(|file| {
                file.append(
                    lines(&["1 drrs-v2"]),
                    Some("w1:p12".into()),
                    "2026-12-08T10:15:00Z".into(),
                );
                file.work_pane_id = Some("w1:p12".into());
            })
            .unwrap();

        let path = state_dir.path().join("sessions/s1/tabs/w1:t1.json");
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["pins"][0]["id"], 1);
        assert_eq!(json["pins"][0]["created_at"], "2026-12-08T10:15:00Z");
        assert_eq!(json["pins"][0]["source_pane_id"], "w1:p12");
        assert_eq!(json["pins"][0]["lines"][0], "1 drrs-v2");
        assert_eq!(json["pins"][0]["marked"], false);
        assert_eq!(json["work_pane_id"], "w1:p12");
        assert_eq!(store.load().unwrap().pins.len(), 1);
    }

    #[test]
    fn per_line_format_is_read_and_written_back_per_pin() {
        let state_dir = tempfile::tempdir().unwrap();
        let store = PinStore::new(state_dir.path(), "s1", "w1:t1").unwrap();
        fs::create_dir_all(store.tabs_dir()).unwrap();
        fs::write(
            store.path(),
            r#"{"pins":[{"id":1,"created_at":"t","lines":[{"text":"a","marked":true},{"text":"b","marked":true}]},{"id":2,"created_at":"t","lines":[{"text":"c","marked":true},{"text":"d"}]},{"id":3,"created_at":"t","lines":[]}]}"#,
        )
        .unwrap();

        let pins = store.load().unwrap().pins;
        assert!(pins[0].marked);
        assert_eq!(pins[0].lines, ["a", "b"]);
        assert!(!pins[1].marked);
        assert_eq!(pins[1].lines, ["c", "d"]);
        assert!(!pins[2].marked);

        store.update(|_| ()).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(store.path()).unwrap()).unwrap();
        assert_eq!(json["pins"][0]["lines"][0], "a");
        assert_eq!(json["pins"][0]["marked"], true);
    }

    #[test]
    fn two_writers_at_the_same_time_lose_no_pin() {
        let state_dir = tempfile::tempdir().unwrap();
        let writers: Vec<_> = (0..8)
            .map(|_| {
                let store = PinStore::new(state_dir.path(), "s1", "w1:t1").unwrap();
                thread::spawn(move || {
                    for _ in 0..25 {
                        store
                            .update(|file| file.append(lines(&["x"]), None, "t".into()))
                            .unwrap();
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }

        let file = PinStore::new(state_dir.path(), "s1", "w1:t1")
            .unwrap()
            .load()
            .unwrap();
        let ids: Vec<u64> = file.pins.iter().map(|pin| pin.id).collect();
        assert_eq!(ids, (1..=200).collect::<Vec<u64>>());
    }

    #[test]
    fn damaged_file_is_moved_aside_and_the_next_update_starts_empty() {
        let state_dir = tempfile::tempdir().unwrap();
        let store = PinStore::new(state_dir.path(), "s1", "w1:t1").unwrap();
        fs::create_dir_all(store.tabs_dir()).unwrap();
        fs::write(store.path(), "{not json").unwrap();

        assert_eq!(store.load().unwrap_err().kind(), io::ErrorKind::InvalidData);
        let id = store
            .update(|file| file.append(lines(&["x"]), None, "t".into()))
            .unwrap();

        assert_eq!(id, 1);
        assert_eq!(store.load().unwrap().pins.len(), 1);
        let damaged = store.tabs_dir().join("w1:t1.json.damaged");
        assert_eq!(fs::read_to_string(damaged).unwrap(), "{not json");
    }

    #[test]
    fn session_key_replaces_every_character_but_letters_digits_and_hyphens() {
        assert_eq!(
            session_key("/Users/me/.config/herdr/sessions/pin-e2e/herdr.sock"),
            "_Users_me__config_herdr_sessions_pin-e2e_herdr_sock"
        );
        assert_eq!(session_key("/tmp/s\u{e9}ance.sock"), "_tmp_s_ance_sock");
    }

    #[test]
    fn tab_id_or_session_key_that_is_not_a_file_name_is_refused() {
        let state_dir = tempfile::tempdir().unwrap();
        for tab_id in ["", ".", "..", "a/b"] {
            let err = PinStore::new(state_dir.path(), "s1", tab_id).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "tab id {tab_id:?}");
        }
        for key in ["", "..", "a/b"] {
            let err = PinStore::new(state_dir.path(), key, "w1:t1").unwrap_err();
            assert_eq!(
                err.kind(),
                io::ErrorKind::InvalidInput,
                "session key {key:?}"
            );
        }
    }
}

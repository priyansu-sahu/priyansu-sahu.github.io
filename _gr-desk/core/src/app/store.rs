//! What the app remembers between runs, as plain files a person could read.

use serde::{de::DeserializeOwned, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Replaces a file in one step, so a crash leaves the old one or the new one.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("part");
    let mut f = fs::File::create(&part)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    fs::rename(&part, path)
}

pub fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    write_whole(path, &serde_json::to_vec_pretty(value).map_err(io::Error::other)?)
}

/// `Ok(None)` when there is no file yet. A file that cannot be read is moved
/// aside, not overwritten: it may be a library someone wants back.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let bytes = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(Some(value)),
        Err(_) => {
            let _ = fs::rename(path, path.with_extension("unreadable"));
            Ok(None)
        }
    }
}

/// Values by key, kept as a list of changes: marking a shot adds one line to
/// a file and rewrites nothing.
pub struct Log<T> {
    path: PathBuf,
    values: HashMap<String, T>,
}

impl<T: Serialize + DeserializeOwned + Clone> Log<T> {
    pub fn open(path: PathBuf) -> Log<T> {
        let text = String::from_utf8_lossy(&fs::read(&path).unwrap_or_default()).into_owned();
        let mut values = HashMap::new();
        let (mut lines, mut unread) = (0, 0);
        for line in text.lines() {
            lines += 1;
            match serde_json::from_str::<(String, Option<T>)>(line) {
                Ok((key, Some(value))) => {
                    values.insert(key, value);
                }
                Ok((key, None)) => {
                    values.remove(&key);
                }
                // Cut short by a crash or a full disk.
                Err(_) => unread += 1,
            }
        }
        let log = Log { path, values };
        // More than the odd one would be a log of another kind, which is not
        // this code's to shorten.
        if lines > 1000 && lines > log.values.len() * 2 && unread < 10 {
            let _ = log.rewrite();
        }
        log
    }

    pub fn get(&self, key: &str) -> Option<&T> {
        self.values.get(key)
    }

    pub fn values(&self) -> impl Iterator<Item = (&String, &T)> {
        self.values.iter()
    }

    pub fn set(&mut self, changes: impl IntoIterator<Item = (String, Option<T>)>) -> io::Result<()> {
        let mut lines = Vec::new();
        for change in changes {
            if change.1.is_none() && !self.values.contains_key(&change.0) {
                continue;
            }
            serde_json::to_writer(&mut lines, &change).map_err(io::Error::other)?;
            lines.push(b'\n');
            match change {
                (key, Some(value)) => self.values.insert(key, value),
                (key, None) => self.values.remove(&key),
            };
        }
        if lines.is_empty() {
            return Ok(());
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = fs::OpenOptions::new().create(true).read(true).append(true).open(&self.path)?;
        // What is left of a line that was cut short must not swallow the next.
        let mut last = *b"\n";
        if file.metadata()?.len() > 0 {
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
        }
        if last != *b"\n" {
            lines.insert(0, b'\n');
        }
        file.write_all(&lines)
    }

    fn rewrite(&self) -> io::Result<()> {
        let mut lines = Vec::new();
        for (key, value) in &self.values {
            serde_json::to_writer(&mut lines, &(key, Some(value))).map_err(io::Error::other)?;
            lines.push(b'\n');
        }
        write_whole(&self.path, &lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_remembers_the_last_word_on_each_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep/marks.log");
        let mut log: Log<u32> = Log::open(path.clone());
        log.set([("a".into(), Some(1)), ("b".into(), Some(2))]).unwrap();
        log.set([("a".into(), Some(3)), ("b".into(), None)]).unwrap();
        log.set([("never there".into(), None)]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 4);
        // A crash in the middle of a line.
        fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"[\"c\",").unwrap();
        let mut log: Log<u32> = Log::open(path.clone());
        assert_eq!((log.get("a"), log.get("b"), log.get("c")), (Some(&3), None, None));
        // The next thing said is not lost with it.
        log.set([("a".into(), Some(4))]).unwrap();
        assert_eq!(Log::<u32>::open(path).get("a"), Some(&4));
    }

    #[test]
    fn a_log_that_cannot_be_read_is_not_thrown_away() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("marks.log");
        let other = "{\"another\": \"kind\"}\n".repeat(1500);
        fs::write(&path, &other).unwrap();
        assert!(Log::<u32>::open(path.clone()).get("a").is_none());
        assert_eq!(fs::read_to_string(path).unwrap(), other);
    }

    #[test]
    fn a_long_log_is_shortened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("marks.log");
        let mut log: Log<u32> = Log::open(path.clone());
        log.set((0..1500).map(|n| ("same".to_string(), Some(n)))).unwrap();
        let log: Log<u32> = Log::open(path.clone());
        assert_eq!(log.get("same"), Some(&1499));
        assert_eq!(fs::read_to_string(path).unwrap().lines().count(), 1);
    }

    #[test]
    fn a_damaged_library_is_set_aside_and_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recipes.json");
        assert_eq!(read_json::<Vec<u32>>(&path).unwrap(), None);
        write_json(&path, &vec![1, 2]).unwrap();
        assert_eq!(read_json::<Vec<u32>>(&path).unwrap(), Some(vec![1, 2]));
        fs::write(&path, b"[1, 2").unwrap();
        assert_eq!(read_json::<Vec<u32>>(&path).unwrap(), None);
        assert_eq!(fs::read(path.with_extension("unreadable")).unwrap(), b"[1, 2");
    }
}

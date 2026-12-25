//! A shot is one press of the shutter: the JPEG and the raw file it made.

use crate::source::{file_kind, File, FileKind, Memory};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Keep,
    Remove,
}

/// The last time files of a shot were copied to this computer, and where each
/// went. Someone who imports only JPEGs still has raw files that are nowhere
/// else.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct Import {
    pub at: String,
    pub files: BTreeMap<FileKind, PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub memory: Memory,
    pub folder: String,
    /// The file name without its ending: `R0001234`.
    pub stem: String,
    /// One file of each kind at most, the JPEG first.
    pub files: Vec<(FileKind, File)>,
    pub mark: Option<Mark>,
    /// What of it was copied to this computer.
    pub imported: Option<Import>,
    /// Removed since the source was listed.
    pub gone: bool,
}

impl Shot {
    /// The file the shot is shown by.
    pub fn main(&self) -> &File {
        &self.files[0].1
    }

    pub fn file(&self, kind: FileKind) -> Option<&File> {
        self.files.iter().find(|f| f.0 == kind).map(|f| &f.1)
    }

    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.1.size).sum()
    }

    /// The files whose copies are where they were put, whole. A copy may have
    /// been moved or thrown away since.
    pub fn copies(&self) -> Vec<FileKind> {
        let whole = |kind: &FileKind, size: u64| {
            let copy = self.imported.as_ref().and_then(|i| i.files.get(kind));
            copy.and_then(|path| std::fs::metadata(path).ok()).is_some_and(|m| m.len() == size)
        };
        self.files.iter().filter(|(kind, file)| whole(kind, file.size)).map(|f| f.0).collect()
    }

    pub fn taken(&self) -> Option<&str> {
        self.main().taken.as_deref()
    }

    /// What a mark is filed under: the same for a shot seen over the cable and
    /// on its card, and different once the camera has counted past 9999 and
    /// used the name again.
    pub fn key(&self) -> String {
        let main = self.main();
        match self.memory {
            Memory::Card => format!("card:{}/{}:{}", self.folder, main.name, main.size),
            Memory::Internal => format!("internal:{}/{}:{}", self.folder, main.name, main.size),
            Memory::Computer => format!("computer:{}:{}", main.handle, main.size),
        }
    }
}

/// Puts files that belong together into shots, in the order they were taken.
pub fn group(files: Vec<File>) -> Vec<Shot> {
    let mut by_name: BTreeMap<(u8, String, String), Vec<(FileKind, File)>> = BTreeMap::new();
    for f in files {
        let Some(kind) = file_kind(&f.name) else { continue };
        let stem = f.name.rsplit_once('.').map_or(&f.name[..], |s| s.0).to_string();
        by_name.entry((f.memory as u8, f.folder.clone(), stem)).or_default().push((kind, f));
    }
    let mut shots = Vec::new();
    for ((_, folder, stem), mut files) in by_name {
        files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        // "a.jpg" beside "a.jpeg" are two photos, not one.
        while !files.is_empty() {
            let mut own: Vec<(FileKind, File)> = Vec::new();
            files.retain(|f| {
                let new = !own.iter().any(|o| o.0 == f.0);
                if new {
                    own.push(f.clone());
                }
                !new
            });
            shots.push(Shot {
                memory: own[0].1.memory,
                folder: folder.clone(),
                stem: stem.clone(),
                files: own,
                mark: None,
                imported: None,
                gone: false,
            });
        }
    }
    shots.sort_by(|a, b| (a.taken(), &a.folder, &a.stem).cmp(&(b.taken(), &b.folder, &b.stem)));
    shots
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn file(memory: Memory, folder: &str, name: &str, size: u64, taken: &str) -> File {
        File {
            memory,
            folder: folder.into(),
            name: name.into(),
            size,
            taken: Some(taken.into()),
            handle: format!("{folder}/{name}"),
        }
    }

    #[test]
    fn a_jpeg_and_its_raw_file_are_one_shot() {
        let shots = group(vec![
            file(Memory::Card, "100RICOH", "R0000002.JPG", 20, "2026-12-21T10:00:00"),
            file(Memory::Card, "100RICOH", "R0000001.DNG", 300, "2026-12-21T09:00:00"),
            file(Memory::Card, "100RICOH", "R0000001.JPG", 10, "2026-12-21T09:00:00"),
            file(Memory::Card, "101RICOH", "R0000001.JPG", 11, "2026-12-22T09:00:00"),
            file(Memory::Internal, "100RICOH", "R0000001.JPG", 10, "2026-12-21T09:00:00"),
        ]);
        let seen: Vec<_> =
            shots.iter().map(|s| (s.memory, s.folder.as_str(), s.files.len(), s.size())).collect();
        assert_eq!(
            seen,
            [
                (Memory::Card, "100RICOH", 2, 310),
                (Memory::Internal, "100RICOH", 1, 10),
                (Memory::Card, "100RICOH", 1, 20),
                (Memory::Card, "101RICOH", 1, 11),
            ]
        );
        assert_eq!(shots[0].main().name, "R0000001.JPG");
        let keys: std::collections::HashSet<_> = shots.iter().map(Shot::key).collect();
        assert_eq!(keys.len(), 4, "the camera's own memory and the card are told apart");
    }

    #[test]
    fn a_shot_has_the_same_key_over_the_cable_and_on_the_card() {
        let mut over_usb = file(Memory::Card, "100RICOH", "R0000001.JPG", 10, "2026-12-21T09:00:00");
        over_usb.handle = "0x3F2".into();
        let mut in_reader = over_usb.clone();
        in_reader.handle = "/Volumes/GR/DCIM/100RICOH/R0000001.JPG".into();
        assert_eq!(group(vec![over_usb])[0].key(), group(vec![in_reader])[0].key());
    }

    #[test]
    fn two_spellings_of_one_ending_are_two_photos() {
        let shots = group(vec![
            file(Memory::Computer, "", "a.jpg", 1, "2026-12-21T09:00:00"),
            file(Memory::Computer, "", "a.jpeg", 2, "2026-12-21T09:00:00"),
        ]);
        assert_eq!(shots.len(), 2);
    }
}

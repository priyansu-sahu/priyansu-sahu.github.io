//! Copying shots to this computer, and being sure of it.
//!
//! A copy counts once the file on the disk has been read back and matches what
//! the camera sent. Until then it has another name, so a cable pulled halfway
//! leaves nothing that looks like a photo.

use super::shots::Shot;
use crate::source::{file_kind, File, FileKind, Source};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use xxhash_rust::xxh3::Xxh3;

/// How copies are sorted into folders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// `2026/2026-12-21`
    #[default]
    Year,
    /// `2026-12-21`
    Day,
    /// Everything in one folder.
    Flat,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub to: PathBuf,
    #[serde(default)]
    pub layout: Layout,
    pub kinds: Vec<FileKind>,
}

impl Order {
    pub fn wants<'a>(&'a self, shot: &'a Shot) -> impl Iterator<Item = &'a (FileKind, File)> {
        shot.files.iter().filter(|f| self.kinds.contains(&f.0))
    }

    pub fn folder(&self, taken: Option<&str>) -> PathBuf {
        let day = taken.and_then(|t| t.get(..10)).unwrap_or("undated");
        match self.layout {
            Layout::Flat => self.to.clone(),
            Layout::Day => self.to.join(day),
            Layout::Year if day == "undated" => self.to.join(day),
            Layout::Year => self.to.join(&day[..4]).join(day),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Copied {
    New(PathBuf),
    /// The same file was already there.
    Already(PathBuf),
}

/// How much is asked of the source at a time.
const PIECE: u64 = 4 * 1024 * 1024;

fn digest_of(path: &Path) -> io::Result<u128> {
    let mut f = fs::File::open(path)?;
    let mut hash = Xxh3::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        match f.read(&mut buffer)? {
            0 => return Ok(hash.digest128()),
            n => hash.update(&buffer[..n]),
        }
    }
}

/// Whether the file at `path` starts and ends as `file` does. Asked only of
/// files with the same size, which for a photo settles it.
fn is_same(source: &dyn Source, file: &File, path: &Path) -> io::Result<bool> {
    const ENDS: u64 = 64 * 1024;
    let mut there = fs::File::open(path)?;
    let mut part = |at: u64| -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        there.seek(SeekFrom::Start(at))?;
        (&mut there).take(ENDS).read_to_end(&mut out)?;
        Ok(out)
    };
    let tail = file.size.saturating_sub(ENDS);
    Ok(source.read_fully(file, 0, ENDS)? == part(0)? && source.read_fully(file, tail, ENDS)? == part(tail)?)
}

/// The photos and movies called `name` in `folder`, whatever they end in.
fn called<'a>(folder: &'a Path, name: &'a str) -> impl Iterator<Item = (FileKind, PathBuf, u64)> + 'a {
    const ENDINGS: [&str; 10] = ["JPG", "jpg", "JPEG", "jpeg", "DNG", "dng", "MOV", "mov", "MP4", "mp4"];
    ENDINGS.iter().filter_map(move |ending| {
        let file = format!("{name}.{ending}");
        let path = folder.join(&file);
        Some((file_kind(&file)?, path.clone(), fs::metadata(path).ok()?.len()))
    })
}

/// What the files of a shot are called in `folder`: what the camera calls them,
/// or with a number where another shot has that name. The camera's counter goes
/// round, and two cameras may share the folder. A shot has one name: numbered
/// file by file, its raw file could end up beside another's JPEG and pass for
/// the other half of it.
pub fn name_for(source: &dyn Source, shot: &Shot, folder: &Path) -> io::Result<String> {
    let mut number = 0;
    loop {
        let name = if number == 0 { shot.stem.clone() } else { format!("{}-{number}", shot.stem) };
        let there: Vec<_> = called(folder, &name).collect();
        let mut own = false;
        for (kind, path, size) in &there {
            if let Some(file) = shot.file(*kind).filter(|f| f.size == *size) {
                own |= is_same(source, file, path)?;
            }
        }
        if own || there.is_empty() {
            return Ok(name);
        }
        number += 1;
    }
}

/// Copies one file of a shot into `folder` under the name `name_for` gave the
/// shot, dated when it was `taken`, telling `moved` about every piece. `None`
/// when `stop` was set before it was done.
pub fn copy(
    source: &dyn Source,
    file: &File,
    folder: &Path,
    name: &str,
    taken: Option<&str>,
    stop: &AtomicBool,
    moved: &mut dyn FnMut(u64),
) -> io::Result<Option<Copied>> {
    fs::create_dir_all(folder)?;
    let ending = file.name.rsplit_once('.').map_or("", |s| s.1);
    let mut to = folder.join(format!("{name}.{ending}"));
    let mut number = 0;
    // The name is this shot's, so a file there is its own, or was and has been
    // changed since. That one is kept too.
    while let Ok(there) = fs::metadata(&to) {
        if there.len() == file.size && is_same(source, file, &to)? {
            moved(file.size);
            return Ok(Some(Copied::Already(to)));
        }
        number += 1;
        to = folder.join(format!("{name}-{number}.{ending}"));
        while !to.exists() && called(folder, &format!("{name}-{number}")).next().is_some() {
            number += 1;
            to = folder.join(format!("{name}-{number}.{ending}"));
        }
    }

    let part = folder.join(format!(".{}.part", file.name));
    let done = (|| {
        let mut out = fs::File::create(&part)?;
        let mut hash = Xxh3::new();
        let mut at = 0;
        while at < file.size {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let piece = source.read(file, at, PIECE.min(file.size - at))?;
            if piece.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "The camera stopped sending before the end of the file.",
                ));
            }
            hash.update(&piece);
            out.write_all(&piece)?;
            at += piece.len() as u64;
            moved(piece.len() as u64);
        }
        out.sync_all()?;
        drop(out);
        if digest_of(&part)? != hash.digest128() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "What was written to the disk is not what the camera sent.",
            ));
        }
        if let Some(time) = taken.and_then(moment) {
            // Sorting by date in Finder or Explorer then shows shooting order.
            let _ = fs::File::options().write(true).open(&part).and_then(|f| f.set_modified(time));
        }
        fs::rename(&part, &to)?;
        Ok(Some(Copied::New(to)))
    })();
    if !matches!(done, Ok(Some(_))) {
        let _ = fs::remove_file(&part);
    }
    done
}

/// A camera's time as a moment, taken to be in this computer's time zone.
fn moment(taken: &str) -> Option<SystemTime> {
    let naive = chrono::NaiveDateTime::parse_from_str(taken, "%Y-%m-%dT%H:%M:%S").ok()?;
    let seconds = naive.and_local_timezone(chrono::Local).earliest()?.timestamp();
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::{folder::Folder, Info, Memory};
    use std::sync::Mutex;

    /// A source that hands out one file in small pieces and can go wrong.
    struct Cable {
        bytes: Vec<u8>,
        breaks_at: Option<u64>,
        reads: Mutex<u32>,
    }

    impl Source for Cable {
        fn info(&self) -> Info {
            Folder::at(Path::new("/")).info()
        }
        fn list(&self, _: &dyn Fn(u8)) -> io::Result<Vec<File>> {
            Ok(vec![])
        }
        fn read(&self, _: &File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
            *self.reads.lock().unwrap() += 1;
            if self.breaks_at.is_some_and(|b| offset + length > b) {
                return Err(io::Error::other("unplugged"));
            }
            let end = (offset + length.min(1000)).min(self.bytes.len() as u64);
            Ok(self.bytes[offset as usize..end as usize].to_vec())
        }
    }

    fn cable(bytes: Vec<u8>) -> (Cable, File) {
        let file = File {
            memory: Memory::Card,
            folder: "100RICOH".into(),
            name: "R0001234.JPG".into(),
            size: bytes.len() as u64,
            taken: Some("2026-12-21T16:04:31".into()),
            handle: String::new(),
        };
        (Cable { bytes, breaks_at: None, reads: Mutex::new(0) }, file)
    }

    /// Imports one file as a shot of its own.
    fn copy(
        source: &Cable,
        file: &File,
        folder: &Path,
        stop: &AtomicBool,
        moved: &mut dyn FnMut(u64),
    ) -> io::Result<Option<Copied>> {
        let shot = crate::app::shots::group(vec![file.clone()]).remove(0);
        super::copy(source, file, folder, &name_for(source, &shot, folder)?, shot.taken(), stop, moved)
    }

    fn photo(seed: u32) -> Vec<u8> {
        (0..5000u32).map(|i| (i.wrapping_mul(seed) >> 3) as u8).collect()
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut n: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    }

    static GO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn a_copy_is_exact_and_dated_when_it_was_taken() {
        let dir = tempfile::tempdir().unwrap();
        let (source, file) = cable(photo(7));
        let mut total = 0;
        let done = copy(&source, &file, dir.path(), &GO, &mut |n| total += n).unwrap().unwrap();
        let path = dir.path().join("R0001234.JPG");
        assert_eq!(done, Copied::New(path.clone()));
        assert_eq!(fs::read(&path).unwrap(), source.bytes);
        assert_eq!(total, 5000);
        let when: chrono::DateTime<chrono::Local> = fs::metadata(&path).unwrap().modified().unwrap().into();
        assert_eq!(when.format("%Y-%m-%dT%H:%M:%S").to_string(), "2026-12-21T16:04:31");
    }

    #[test]
    fn a_second_import_copies_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (source, file) = cable(photo(7));
        copy(&source, &file, dir.path(), &GO, &mut |_| {}).unwrap();
        let again = copy(&source, &file, dir.path(), &GO, &mut |_| {}).unwrap().unwrap();
        assert!(matches!(again, Copied::Already(_)));
        assert_eq!(names(dir.path()), ["R0001234.JPG"]);
    }

    #[test]
    fn another_photo_with_the_same_name_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let (first, file) = cable(photo(7));
        let (second, _) = cable(photo(11));
        copy(&first, &file, dir.path(), &GO, &mut |_| {}).unwrap();
        copy(&second, &file, dir.path(), &GO, &mut |_| {}).unwrap();
        assert_eq!(names(dir.path()), ["R0001234-1.JPG", "R0001234.JPG"]);
        assert_eq!(fs::read(dir.path().join("R0001234.JPG")).unwrap(), first.bytes);
        assert_eq!(fs::read(dir.path().join("R0001234-1.JPG")).unwrap(), second.bytes);
    }

    #[test]
    fn a_pair_stays_a_pair_beside_another_of_its_name() {
        let dir = tempfile::tempdir().unwrap();
        /// Two files, told apart by their ending.
        struct Pair(Vec<u8>, Vec<u8>);
        impl Source for Pair {
            fn info(&self) -> Info {
                Folder::at(Path::new("/")).info()
            }
            fn list(&self, _: &dyn Fn(u8)) -> io::Result<Vec<File>> {
                Ok(vec![])
            }
            fn read(&self, f: &File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
                let all = if f.name.ends_with("JPG") { &self.0 } else { &self.1 };
                Ok(all.iter().skip(offset as usize).take(length as usize).copied().collect())
            }
        }
        let pair = |seed| {
            let source = Pair(photo(seed), photo(seed + 2));
            let (_, jpeg) = cable(photo(seed));
            let raw = File { name: "R0001234.DNG".into(), ..jpeg.clone() };
            (source, crate::app::shots::group(vec![jpeg, raw]).remove(0))
        };
        let import = |(source, shot): &(Pair, Shot), only: Option<FileKind>| {
            let name = name_for(source, shot, dir.path()).unwrap();
            for (kind, file) in &shot.files {
                if only.is_none_or(|o| o == *kind) {
                    super::copy(source, file, dir.path(), &name, None, &GO, &mut |_| {}).unwrap();
                }
            }
        };
        let (first, second) = (pair(7), pair(11));
        import(&first, Some(FileKind::Jpeg));
        import(&second, None);
        assert_eq!(names(dir.path()), ["R0001234-1.DNG", "R0001234-1.JPG", "R0001234.JPG"]);
        // The first one's raw file still finds its own JPEG, and nothing is
        // copied twice.
        import(&first, None);
        import(&second, None);
        assert_eq!(names(dir.path()).len(), 4);
        assert_eq!(fs::read(dir.path().join("R0001234.DNG")).unwrap(), first.0 .1);

        // A JPEG that was worked on here is kept, and so is the camera's.
        fs::write(dir.path().join("R0001234.JPG"), b"cropped").unwrap();
        import(&first, None);
        assert_eq!(fs::read(dir.path().join("R0001234.JPG")).unwrap(), b"cropped");
        assert_eq!(fs::read(dir.path().join("R0001234-2.JPG")).unwrap(), first.0 .0);
        assert_eq!(names(dir.path()).len(), 5);
    }

    #[test]
    fn a_pulled_cable_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let (mut source, file) = cable(photo(7));
        source.breaks_at = Some(3000);
        assert!(copy(&source, &file, dir.path(), &GO, &mut |_| {}).is_err());
        assert!(names(dir.path()).is_empty());

        // The camera says the file is longer than what it sends.
        let (source, mut file) = cable(photo(7));
        file.size = 6000;
        let e = copy(&source, &file, dir.path(), &GO, &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("stopped sending"));
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn stopping_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let (source, file) = cable(photo(7));
        let stop = AtomicBool::new(false);
        let done = copy(&source, &file, dir.path(), &stop, &mut |_| stop.store(true, Ordering::Relaxed));
        assert_eq!(done.unwrap(), None);
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn folders_by_date() {
        let order = |layout| Order { to: "/p".into(), layout, kinds: vec![] };
        let t = Some("2026-12-21T16:04:31");
        assert_eq!(order(Layout::Year).folder(t), Path::new("/p/2026/2026-12-21"));
        assert_eq!(order(Layout::Day).folder(t), Path::new("/p/2026-12-21"));
        assert_eq!(order(Layout::Flat).folder(t), Path::new("/p"));
        assert_eq!(order(Layout::Year).folder(None), Path::new("/p/undated"));
    }
}

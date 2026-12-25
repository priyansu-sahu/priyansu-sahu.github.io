//! A card in a reader, or any folder.

use super::{file_kind, File, Info, Kind, Memory, Removal, Source};
use chrono::{DateTime, Local};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Folder {
    info: Info,
    root: PathBuf,
    skipped: Mutex<Vec<String>>,
}

/// How deep an opened folder is searched. Import folders by year and day are
/// two deep; the limit keeps a whole home folder from being walked.
const DEEPEST: usize = 6;

impl Folder {
    /// A card, given the place it is mounted.
    pub fn card(root: &Path, name: &str) -> Folder {
        Folder {
            root: root.to_path_buf(),
            skipped: Mutex::default(),
            info: Info {
                id: format!("card:{}", root.display()),
                kind: Kind::Card,
                name: name.to_string(),
                place: root.display().to_string(),
                removal: Removal::Forever,
                battery: None,
                free: fs4::available_space(root).ok(),
                total: fs4::total_space(root).ok(),
                demo: false,
            },
        }
    }

    /// Any folder on this computer.
    pub fn at(root: &Path) -> Folder {
        let name =
            root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into());
        let mut folder = Folder::card(root, &name);
        folder.info.id = format!("folder:{}", root.display());
        folder.info.kind = Kind::Folder;
        folder.info.removal = Removal::Trash;
        folder
    }

    /// Tells this card from another one that is put in its place, by the number
    /// it was given when it was formatted.
    pub fn numbered(mut self, number: &str) -> Folder {
        self.info.id = format!("{} {number}", self.info.id);
        self
    }

    /// What is removed goes to the trash, and not for good.
    pub fn with_trash(mut self) -> Folder {
        self.info.removal = Removal::Trash;
        self
    }

    pub fn demo(mut self) -> Folder {
        self.info.demo = true;
        self
    }

    fn memory(&self) -> Memory {
        match self.info.kind {
            Kind::Folder => Memory::Computer,
            _ => Memory::Card,
        }
    }

    fn walk(&self, dir: &Path, depth: usize, out: &mut Vec<File>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            // Follows no links, so a folder that contains itself ends.
            let kind = entry.file_type()?;
            if kind.is_dir() {
                // One folder that cannot be read does not hide the rest.
                if depth < DEEPEST && self.walk(&entry.path(), depth + 1, out).is_err() {
                    self.skipped.lock().unwrap().push(name);
                }
            } else if kind.is_file() && file_kind(&name).is_some() {
                let about = entry.metadata()?;
                let path = entry.path();
                let folder = match self.info.kind {
                    // The same name a camera gives over a cable.
                    Kind::Card => dir.file_name().map(|n| n.to_string_lossy().into_owned()),
                    _ => dir.strip_prefix(&self.root).ok().map(|p| p.to_string_lossy().into_owned()),
                };
                out.push(File {
                    memory: self.memory(),
                    folder: folder.unwrap_or_default(),
                    name,
                    size: about.len(),
                    taken: when(&about),
                    handle: path.to_string_lossy().into_owned(),
                });
            }
        }
        Ok(())
    }
}

/// When a file was last written, which for a photo is when it was taken.
fn when(about: &fs::Metadata) -> Option<String> {
    let time = DateTime::<Local>::from(about.modified().ok()?);
    Some(time.format("%Y-%m-%dT%H:%M:%S").to_string())
}

/// Makes sure that a file is still the one that was listed. While the computer
/// slept, another card may have been put in, with the same names on it.
fn same(file: &File, now: &fs::Metadata) -> io::Result<()> {
    if now.is_file() && now.len() == file.size && when(now) == file.taken {
        return Ok(());
    }
    Err(io::Error::other(
        "It has changed since it was listed, so it was left alone. Open the card or folder again.",
    ))
}

impl Source for Folder {
    fn info(&self) -> Info {
        Info { free: fs4::available_space(&self.root).ok().or(self.info.free), ..self.info.clone() }
    }

    fn list(&self, _progress: &dyn Fn(u8)) -> io::Result<Vec<File>> {
        let mut out = Vec::new();
        self.skipped.lock().unwrap().clear();
        match self.info.kind {
            Kind::Card => self.walk(&self.root.join("DCIM"), DEEPEST - 1, &mut out)?,
            _ => self.walk(&self.root, 0, &mut out)?,
        }
        Ok(out)
    }

    fn read(&self, file: &File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
        let mut f = fs::File::open(&file.handle)?;
        same(file, &f.metadata()?)?;
        if offset > 0 {
            f.seek(SeekFrom::Start(offset))?;
        }
        let mut out = Vec::with_capacity(length.min(64 * 1024 * 1024) as usize);
        f.take(length).read_to_end(&mut out)?;
        Ok(out)
    }

    fn remove(&self, file: &File) -> io::Result<()> {
        let path = Path::new(&file.handle);
        let now = fs::symlink_metadata(path)?;
        same(file, &now)?;
        if is_locked(&now) {
            return Err(io::Error::other(
                "It is protected, so it was left alone. Lift the protection on the camera first.",
            ));
        }
        match self.info.removal {
            Removal::Trash => to_trash(path),
            Removal::Forever => {
                fs::remove_file(path)?;
                // What macOS keeps beside it has no use without it.
                let _ = fs::remove_file(path.with_file_name(format!("._{}", file.name)));
                Ok(())
            }
            Removal::Never => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    fn holds(&self, place: &Path) -> bool {
        let real = |p: &Path| p.canonicalize().ok();
        // The place may not exist yet, but some folder above it does.
        let place = place.ancestors().find_map(real);
        real(&self.root).zip(place).is_some_and(|(root, place)| place.starts_with(root))
    }

    fn skipped(&self) -> Vec<String> {
        self.skipped.lock().unwrap().clone()
    }

    fn eject(&self) -> io::Result<()> {
        if self.info.kind == Kind::Card && !self.info.demo {
            super::volumes::eject(&self.root)?;
        }
        Ok(())
    }
}

/// Protecting a photo on the camera makes its file read-only. macOS shows that
/// as "locked", and Windows would remove the file all the same.
fn is_locked(about: &fs::Metadata) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const USER_IMMUTABLE: u32 = 2;
        if about.st_flags() & USER_IMMUTABLE != 0 {
            return true;
        }
    }
    about.permissions().readonly()
}

fn to_trash(path: &Path) -> io::Result<()> {
    let path = path.to_path_buf();
    // On a thread of its own: Windows' trash refuses to work on one that has
    // talked to a camera.
    let work = std::thread::spawn(move || {
        #[allow(unused_mut)]
        let mut trash = trash::TrashContext::new();
        #[cfg(target_os = "macos")]
        {
            // The other way is to have Finder do it, which macOS asks about first.
            use trash::macos::{DeleteMethod, TrashContextExtMacos};
            trash.set_delete_method(DeleteMethod::NsFileManager);
        }
        trash.delete(path).map_err(io::Error::other)
    });
    work.join().unwrap_or_else(|_| Err(io::Error::other("The trash did not answer.")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> (tempfile::TempDir, Folder) {
        let dir = tempfile::tempdir().unwrap();
        for (path, bytes) in [
            ("DCIM/100RICOH/R0000001.JPG", &b"jpeg one"[..]),
            ("DCIM/100RICOH/R0000001.DNG", b"raw one"),
            ("DCIM/100RICOH/._R0000001.JPG", b"left by macOS"),
            ("DCIM/101RICOH/R0000002.JPG", b"jpeg two"),
            ("DCIM/101RICOH/notes.txt", b"not a photo"),
            ("PRIVATE/thing.JPG", b"not under DCIM"),
        ] {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let source = Folder::card(dir.path(), "GR");
        (dir, source)
    }

    fn named(source: &Folder, name: &str) -> File {
        source.list(&|_| {}).unwrap().into_iter().find(|f| f.name == name).unwrap()
    }

    #[test]
    fn a_card_lists_its_photos_and_nothing_else() {
        let (_dir, source) = card();
        let mut names: Vec<_> =
            source.list(&|_| {}).unwrap().into_iter().map(|f| format!("{}/{}", f.folder, f.name)).collect();
        names.sort();
        assert_eq!(names, ["100RICOH/R0000001.DNG", "100RICOH/R0000001.JPG", "101RICOH/R0000002.JPG"]);
    }

    #[test]
    fn a_folder_is_searched_all_the_way_down() {
        let (dir, _) = card();
        let source = Folder::at(dir.path());
        let files = source.list(&|_| {}).unwrap();
        assert_eq!(files.len(), 4, "everything with a photo's name, wherever it is");
        assert!(files.iter().all(|f| f.memory == Memory::Computer));
    }

    #[test]
    fn reads_a_part_of_a_file() {
        let (_dir, source) = card();
        let f = named(&source, "R0000002.JPG");
        assert_eq!(source.read(&f, 5, 100).unwrap(), b"two");
        assert_eq!(source.read(&f, 0, 4).unwrap(), b"jpeg");
    }

    #[test]
    fn removes_exactly_one_file_and_what_macos_left_with_it() {
        let (dir, source) = card();
        source.remove(&named(&source, "R0000001.JPG")).unwrap();
        let folder = dir.path().join("DCIM/100RICOH");
        assert!(!folder.join("R0000001.JPG").exists());
        assert!(!folder.join("._R0000001.JPG").exists());
        assert!(folder.join("R0000001.DNG").exists());
    }

    #[test]
    fn a_file_that_changed_is_left_alone() {
        let (dir, source) = card();
        let f = named(&source, "R0000001.JPG");
        let path = dir.path().join("DCIM/100RICOH/R0000001.JPG");
        fs::write(&path, b"another photo altogether").unwrap();
        assert!(source.remove(&f).unwrap_err().to_string().contains("left alone"));
        assert!(path.exists());
        fs::remove_file(&path).unwrap();
        assert_eq!(source.remove(&f).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn another_card_with_the_same_names_is_noticed() {
        let (dir, source) = card();
        let f = named(&source, "R0000001.JPG");
        let path = dir.path().join("DCIM/100RICOH/R0000001.JPG");
        // As long as the first, and taken on another day.
        fs::write(&path, b"jpeg two").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3 * 86400);
        fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        assert!(source.read(&f, 0, 100).unwrap_err().to_string().contains("changed"));
        assert!(source.remove(&f).unwrap_err().to_string().contains("left alone"));
        assert!(path.exists());
        assert_ne!(Folder::card(dir.path(), "GR").numbered("1").info().id, source.info().id);
    }

    #[test]
    fn a_place_on_the_card_is_told_from_one_beside_it() {
        let (dir, source) = card();
        assert!(source.holds(dir.path()));
        assert!(source.holds(&dir.path().join("Pictures/2026/not there yet")));
        assert!(!source.holds(dir.path().parent().unwrap()));
        assert!(!source.holds(&dir.path().parent().unwrap().join("elsewhere")));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_is_told_about() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, source) = card();
        let shut = dir.path().join("DCIM/100RICOH");
        let allow = |mode| fs::set_permissions(&shut, fs::Permissions::from_mode(mode)).unwrap();
        allow(0o000);
        // An administrator may read everything, and there is nothing to see.
        if fs::read_dir(&shut).is_err() {
            let names: Vec<_> = source.list(&|_| {}).unwrap().into_iter().map(|f| f.name).collect();
            assert_eq!(names, ["R0000002.JPG"]);
            assert_eq!(source.skipped(), ["100RICOH"]);
        }
        allow(0o755);
        assert_eq!(source.list(&|_| {}).unwrap().len(), 3);
        assert!(source.skipped().is_empty());
    }

    #[test]
    fn a_photo_protected_on_the_camera_is_left_alone() {
        let (dir, source) = card();
        let f = named(&source, "R0000001.JPG");
        let path = dir.path().join("DCIM/100RICOH/R0000001.JPG");
        let mut locked = fs::metadata(&path).unwrap().permissions();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked.clone()).unwrap();
        assert!(source.remove(&f).unwrap_err().to_string().contains("protected"));
        assert!(path.exists());
        #[allow(clippy::permissions_set_readonly_false)]
        locked.set_readonly(false);
        fs::set_permissions(&path, locked).unwrap();
        source.remove(&f).unwrap();
        assert!(!path.exists());
    }
}

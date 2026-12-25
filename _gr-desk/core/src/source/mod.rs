//! Where photos come from: a camera on a cable, a card in a reader, or a
//! folder. All three look the same to the rest of the app apart from one
//! thing, whether they let files be removed. A GR on a cable does not.

pub mod folder;
pub mod volumes;

#[cfg(target_os = "macos")]
pub mod usb_mac;
#[cfg(windows)]
pub mod usb_windows;

use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Camera,
    Card,
    Folder,
}

/// What happens to a file this source is asked to remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Removal {
    /// Cards: the space comes back at once, and so does nothing else.
    Forever,
    /// Folders on this computer.
    Trash,
    /// The GR IV over USB. Ricoh: "Files on the camera cannot be deleted from
    /// the computer."
    Never,
}

/// Which memory a file is on. A mark made over the cable is only carried over
/// to a card for files that were on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Memory {
    Card,
    Internal,
    Computer,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// Stays the same for as long as the source is connected.
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub place: String,
    pub removal: Removal,
    pub battery: Option<u8>,
    pub free: Option<u64>,
    pub total: Option<u64>,
    pub demo: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub memory: Memory,
    /// `100RICOH`, or a path inside an opened folder.
    pub folder: String,
    pub name: String,
    pub size: u64,
    /// Camera time, `2026-12-21T16:04:31`.
    pub taken: Option<String>,
    /// What the source itself calls the file.
    pub handle: String,
}

pub trait Source: Send + Sync {
    fn info(&self) -> Info;

    /// Every photo and movie. `progress` is told how far it is, 0 to 100,
    /// where that is known.
    fn list(&self, progress: &dyn Fn(u8)) -> io::Result<Vec<File>>;

    /// Some of the bytes from `offset`, at most `length` of them. None at all
    /// means the file has ended.
    fn read(&self, file: &File, offset: u64, length: u64) -> io::Result<Vec<u8>>;

    /// All `length` bytes from `offset`, or fewer where the file ends.
    fn read_fully(&self, file: &File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
        let mut out = self.read(file, offset, length)?;
        while !out.is_empty() && (out.len() as u64) < length {
            let more = self.read(file, offset + out.len() as u64, length - out.len() as u64)?;
            if more.is_empty() {
                break;
            }
            out.extend(more);
        }
        Ok(out)
    }

    /// The source's own small picture, for files with none inside: movies.
    fn thumbnail(&self, _file: &File) -> io::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    /// Whether a place on this computer is on the source itself, where a copy is
    /// no copy.
    fn holds(&self, _place: &Path) -> bool {
        false
    }

    /// Folders that could not be read when it was last listed.
    fn skipped(&self) -> Vec<String> {
        Vec::new()
    }

    /// Files in the camera's own memory that `list` left out, where the camera
    /// can be asked. Whoever clears that memory loses them.
    fn unseen(&self) -> Option<usize> {
        None
    }

    fn remove(&self, _file: &File) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "This camera does not let a computer remove files."))
    }

    /// Makes it safe to pull out.
    fn eject(&self) -> io::Result<()> {
        Ok(())
    }
}

/// What a file is, by its name. Anything else on a card is left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Jpeg,
    Raw,
    Movie,
}

pub fn file_kind(name: &str) -> Option<FileKind> {
    // macOS leaves "._R0001234.JPG" beside files it has touched on a card.
    if name.starts_with('.') {
        return None;
    }
    let (_, extension) = name.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Some(FileKind::Jpeg),
        "dng" => Some(FileKind::Raw),
        "mov" | "mp4" => Some(FileKind::Movie),
        _ => None,
    }
}

/// A moment given as days since 30 December 1899, as `2026-12-21T16:04:31`.
#[cfg_attr(not(windows), allow(dead_code))]
fn days_to_time(days: f64) -> Option<String> {
    let start = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?.and_hms_opt(0, 0, 0)?;
    // Before the camera existed is as good as no date.
    let seconds = (days * 86400.0).round();
    if !(30_000.0 * 86400.0..200_000.0 * 86400.0).contains(&seconds) {
        return None;
    }
    let time = start.checked_add_signed(chrono::Duration::seconds(seconds as i64))?;
    Some(time.format("%Y-%m-%dT%H:%M:%S").to_string())
}

/// The numbers in a camera's answer to GetObjectHandles: how many there are,
/// then each. The answer may still have its 12-byte envelope on.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn ptp_handles(bytes: &[u8]) -> Option<std::collections::HashSet<u32>> {
    let number = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    [0, 12].into_iter().find_map(|start| {
        let count = number(start)? as usize;
        (bytes.len() == start + 4 + count.checked_mul(4)?)
            .then(|| (0..count).filter_map(|i| number(start + 4 + i * 4)).collect())
    })
}

/// What kind of thing the camera's answer to GetObjectInfo is about, for one
/// that lies on `storage`. This answer may have its envelope on too.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn ptp_format(bytes: &[u8], storage: u32) -> Option<u16> {
    [0, 12].into_iter().find_map(|start| {
        let about = bytes.get(start..start + 6)?;
        (about[..4] == storage.to_le_bytes()).then(|| u16::from_le_bytes([about[4], about[5]]))
    })
}

/// A file inside a source, for the photo reader.
pub struct Within<'a> {
    pub source: &'a dyn Source,
    pub file: &'a File,
}

impl crate::photo::Bytes for Within<'_> {
    fn len(&self) -> u64 {
        self.file.size
    }
    fn read_at(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let length = (len as u64).min(self.file.size.saturating_sub(offset));
        if length == 0 {
            return Ok(Vec::new());
        }
        self.source.read_fully(self.file, offset, length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_dates() {
        // 46377 days is 21 December 2026.
        assert_eq!(
            days_to_time(46377.0 + 16.0 / 24.0 + 4.0 / 1440.0 + 31.0 / 86400.0).as_deref(),
            Some("2026-12-21T16:04:31")
        );
        assert_eq!(days_to_time(0.0), None);
        assert_eq!(days_to_time(f64::NAN), None);
    }

    #[test]
    fn a_list_of_photos_from_the_camera_with_and_without_its_envelope() {
        let plain: Vec<u8> = [2u32, 7, 9].iter().flat_map(|n| n.to_le_bytes()).collect();
        let want = Some([7, 9].into());
        assert_eq!(ptp_handles(&plain), want);
        let envelope: Vec<u8> = [24u32, 0x1007_0002, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
        assert_eq!(ptp_handles(&[envelope, plain.clone()].concat()), want);
        assert_eq!(ptp_handles(&plain[..9]), None);
        assert_eq!(ptp_handles(&[]), None);
    }

    #[test]
    fn a_folder_is_told_from_a_photo_with_and_without_its_envelope() {
        let about =
            |format: u16| [&0x0008_0000u32.to_le_bytes()[..], &format.to_le_bytes(), &[0; 46]].concat();
        assert_eq!(ptp_format(&about(0x3001), 0x0008_0000), Some(0x3001));
        let envelope: Vec<u8> = [64u32, 0x1008_0002, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
        assert_eq!(ptp_format(&[envelope, about(0x3801)].concat(), 0x0008_0000), Some(0x3801));
        assert_eq!(ptp_format(&about(0x3001), 0x0001_0001), None, "it is on the card");
        assert_eq!(ptp_format(&[0, 0], 0x0008_0000), None);
    }

    #[test]
    fn files_by_name() {
        assert_eq!(file_kind("R0001234.JPG"), Some(FileKind::Jpeg));
        assert_eq!(file_kind("r0001234.dng"), Some(FileKind::Raw));
        assert_eq!(file_kind("R0001234.MOV"), Some(FileKind::Movie));
        assert_eq!(file_kind("._R0001234.JPG"), None);
        assert_eq!(file_kind("README"), None);
    }
}

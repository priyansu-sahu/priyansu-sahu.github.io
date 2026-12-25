//! Cards that are mounted right now.

use super::folder::Folder;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Volume {
    root: PathBuf,
    name: String,
    number: String,
    comes_out: bool,
}

impl Volume {
    pub fn source(&self) -> Folder {
        let card = Folder::card(&self.root, &self.name).numbered(&self.number);
        if self.comes_out {
            card
        } else {
            card.with_trash()
        }
    }
}

/// Every mounted volume with a camera's folder on it.
pub fn cards() -> Vec<Volume> {
    candidates().into_iter().filter(|root| root.join("DCIM").is_dir()).map(about).collect()
}

/// Has Windows return an error for an empty card slot. Otherwise it asks for a
/// disk in a box of its own, every time the slot is looked at.
pub fn quiet() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS};
        SetErrorMode(SEM_FAILCRITICALERRORS);
    }
}

/// `GR_DESK_CARDS` adds places to look, for tests and for cards mounted
/// somewhere unusual.
fn extra() -> Vec<PathBuf> {
    std::env::var_os("GR_DESK_CARDS").map_or_else(Vec::new, |v| std::env::split_paths(&v).collect())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn children(of: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(of).map(|entries| entries.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// Disks attached to this Mac. The system's own list is asked, and not the
/// disks: looking into a network drive every second would keep it awake, and
/// wait for one that is away.
#[cfg(target_os = "macos")]
fn candidates() -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    // Room for a few more, should one arrive in between.
    let mut disks: Vec<libc::statfs> = Vec::with_capacity(usize::try_from(count).unwrap_or(0) + 8);
    let bytes = disks.capacity() * std::mem::size_of::<libc::statfs>();
    // SAFETY: the system fills in as many whole entries as fit into `bytes`,
    // and says how many that was.
    unsafe {
        let filled = libc::getfsstat(disks.as_mut_ptr(), bytes as libc::c_int, libc::MNT_NOWAIT);
        disks.set_len(usize::try_from(filled).unwrap_or(0));
    }
    let mounted = disks.iter().filter(|d| d.f_flags & libc::MNT_LOCAL as u32 != 0).map(|d| {
        // SAFETY: the system ends the name with a zero.
        let name = unsafe { std::ffi::CStr::from_ptr(d.f_mntonname.as_ptr()) };
        PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes()))
    });
    mounted.filter(|p| p.starts_with("/Volumes")).chain(extra()).collect()
}

#[cfg(windows)]
fn candidates() -> Vec<PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    // Fixed drives are left out: a copy of a card in C:\DCIM is not a card.
    const REMOVABLE: u32 = 2;
    let present = unsafe { GetLogicalDrives() };
    let drives = (0..26u8)
        .filter(|i| present & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|root| unsafe { GetDriveTypeW(&HSTRING::from(root.as_str())) } == REMOVABLE)
        .map(PathBuf::from);
    drives.chain(extra()).collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn candidates() -> Vec<PathBuf> {
    let user = std::env::var("USER").unwrap_or_default();
    [children(&Path::new("/media").join(&user)), children(&Path::new("/run/media").join(&user)), extra()]
        .concat()
}

#[cfg(target_os = "macos")]
fn about(root: PathBuf) -> Volume {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{
        NSNumber, NSString, NSURLResourceKey, NSURLVolumeIsRemovableKey, NSURLVolumeUUIDStringKey, NSURL,
    };
    let (comes_out, number) = objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&root.to_string_lossy()));
        let ask = |key: &NSURLResourceKey| -> Option<Retained<AnyObject>> {
            let mut value = None;
            // SAFETY: the keys are the system's own.
            unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
            value
        };
        // A card comes out of its reader. A backup drive with a copy of a card
        // on it does not, and what is removed there goes to its trash.
        let comes_out = ask(unsafe { NSURLVolumeIsRemovableKey }).and_then(|v| v.downcast::<NSNumber>().ok());
        let number = ask(unsafe { NSURLVolumeUUIDStringKey }).and_then(|v| v.downcast::<NSString>().ok());
        (comes_out.is_some_and(|yes| yes.as_bool()), number.map(|n| n.to_string()).unwrap_or_default())
    });
    Volume { name: last_name(&root), number, comes_out, root }
}

/// Only drives with something that comes out are looked at on Windows.
#[cfg(windows)]
fn about(root: PathBuf) -> Volume {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetVolumeInformationW;
    let mut name = [0u16; 64];
    let mut number = 0;
    let read = unsafe {
        let root = HSTRING::from(root.as_os_str());
        GetVolumeInformationW(&root, Some(&mut name), Some(&mut number), None, None, None)
    };
    let end = name.iter().position(|c| *c == 0).unwrap_or(0);
    let name = match read {
        Ok(()) if end > 0 => String::from_utf16_lossy(&name[..end]),
        _ => "Memory card".into(),
    };
    Volume { name, number: format!("{number:08X}"), comes_out: true, root }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn about(root: PathBuf) -> Volume {
    use std::os::unix::fs::MetadataExt;
    let number = std::fs::metadata(&root).map_or(0, |m| m.dev());
    Volume { name: last_name(&root), number: number.to_string(), comes_out: true, root }
}

#[cfg(not(windows))]
fn last_name(root: &Path) -> String {
    root.file_name().map_or_else(|| "Memory card".into(), |n| n.to_string_lossy().into_owned())
}

/// Unmounts a card so that it can be pulled out.
pub fn eject(root: &Path) -> io::Result<()> {
    let mut command;
    #[cfg(target_os = "macos")]
    {
        command = Command::new("diskutil");
        command.arg("eject").arg(root);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer's own "Eject". The drive arrives as an argument, never as
        // part of the script.
        command = Command::new("powershell");
        command
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg("& { (New-Object -ComObject Shell.Application).Namespace(17).ParseName($args[0]).InvokeVerb('Eject'); Start-Sleep 2 }")
            .arg(root.to_string_lossy().trim_end_matches('\\'))
            // Without a console window flashing up.
            .creation_flags(0x0800_0000);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        command = Command::new("umount");
        command.arg(root);
    }
    let done = command.output()?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    Err(io::Error::other(format!("The card could not be ejected. {}", said.trim())))
}

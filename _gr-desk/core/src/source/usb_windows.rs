//! A GR on a USB cable, on Windows: through Windows Portable Devices, the
//! same way Explorer reaches it, so no driver has to be installed.
//!
//! Type-checked and built for Windows, and not yet run with a camera.

use super::{file_kind, File, Info, Kind, Memory, Removal, Source};
use crate::app::Cameras;
use std::io;
use std::sync::{Arc, Mutex};
use windows::core::{Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Devices::PortableDevices::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IStream, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    STREAM_SEEK_SET,
};
use windows::Win32::System::Variant::VT_DATE;

/// Ricoh Imaging's USB vendor number, as Windows writes it in a device's id.
const RICOH: &str = "vid_25fb";

/// Everything here runs on threads of the multithreaded apartment, where any
/// thread may use what another one made.
struct Shared<T>(T);
unsafe impl<T> Send for Shared<T> {}
unsafe impl<T> Sync for Shared<T> {}

fn enter() {
    thread_local!(static ENTERED: () = {
        // It fails only on a thread already set up another way, which none of
        // this app's worker threads is.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    });
    ENTERED.with(|_| {});
}

fn other(e: windows::core::Error) -> io::Error {
    io::Error::other(format!("The camera did not answer ({}).", e.message()))
}

/// Takes over a string Windows allocated.
fn take(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    let out = unsafe { text.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
    out
}

pub struct WindowsCameras;

impl WindowsCameras {
    fn found() -> Result<Vec<(String, String)>> {
        enter();
        unsafe {
            let manager: IPortableDeviceManager =
                CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER)?;
            manager.RefreshDeviceList()?;
            let mut count = 0;
            manager.GetDevices(std::ptr::null_mut(), &mut count)?;
            if count == 0 {
                return Ok(Vec::new());
            }
            let mut ids = vec![PWSTR::null(); count as usize];
            manager.GetDevices(ids.as_mut_ptr(), &mut count)?;
            ids.truncate(count as usize);
            Ok(ids
                .into_iter()
                .map(take)
                .filter(|id| id.to_ascii_lowercase().contains(RICOH))
                .map(|id| {
                    let name = Self::name(&manager, &id).unwrap_or_else(|_| "RICOH GR".into());
                    (id, name)
                })
                .collect())
        }
    }

    unsafe fn name(manager: &IPortableDeviceManager, id: &str) -> Result<String> {
        let id = HSTRING::from(id);
        let mut length = 0;
        manager.GetDeviceFriendlyName(&id, PWSTR::null(), &mut length)?;
        let mut text = vec![0u16; length as usize];
        manager.GetDeviceFriendlyName(&id, PWSTR(text.as_mut_ptr()), &mut length)?;
        Ok(String::from_utf16_lossy(&text).trim_end_matches('\0').to_string())
    }

    fn info(id: &str, name: &str) -> Info {
        Info {
            id: format!("usb:{id}"),
            kind: Kind::Camera,
            name: name.to_string(),
            place: "USB".into(),
            removal: Removal::Never,
            battery: None,
            free: None,
            total: None,
            demo: false,
        }
    }
}

impl Cameras for WindowsCameras {
    fn list(&self) -> Vec<Info> {
        Self::found().unwrap_or_default().iter().map(|(id, name)| Self::info(id, name)).collect()
    }

    fn open(&self, id: &str) -> io::Result<Arc<dyn Source>> {
        let (path, name) = Self::found()
            .map_err(other)?
            .into_iter()
            .find(|(path, _)| id == format!("usb:{path}"))
            .ok_or(io::ErrorKind::NotFound)?;
        Ok(Arc::new(Camera::open(&path, Self::info(&path, &name)).map_err(other)?))
    }
}

struct Camera {
    info: Info,
    device: Shared<IPortableDevice>,
    content: Shared<IPortableDeviceContent>,
    /// The file being read. A stream can only go forward, so a copy made in
    /// pieces has to continue where the last piece ended.
    reading: Mutex<Option<Reading>>,
    unseen: Mutex<Option<usize>>,
}

struct Reading {
    handle: String,
    at: u64,
    stream: Shared<IStream>,
}

impl Camera {
    fn open(path: &str, mut info: Info) -> Result<Camera> {
        enter();
        unsafe {
            let about: IPortableDeviceValues =
                CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER)?;
            about.SetStringValue(&WPD_CLIENT_NAME, &HSTRING::from("GR Desk"))?;
            about.SetUnsignedIntegerValue(&WPD_CLIENT_MAJOR_VERSION, 1)?;
            // SECURITY_IMPERSONATION, which the drivers ask for.
            about.SetUnsignedIntegerValue(&WPD_CLIENT_SECURITY_QUALITY_OF_SERVICE, 0x0002_0000)?;
            let device: IPortableDevice = CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER)?;
            device.Open(&HSTRING::from(path), &about)?;
            let content = device.Content()?;
            if let Ok(v) = values(&content, "DEVICE", &[WPD_DEVICE_POWER_LEVEL]) {
                info.battery =
                    v.GetUnsignedIntegerValue(&WPD_DEVICE_POWER_LEVEL).ok().and_then(|n| n.try_into().ok());
            }
            Ok(Camera {
                info,
                device: Shared(device),
                content: Shared(content),
                reading: Mutex::new(None),
                unseen: Mutex::new(None),
            })
        }
    }

    unsafe fn children(&self, of: &str) -> Result<Vec<String>> {
        let list = self.content.0.EnumObjects(0, &HSTRING::from(of), None)?;
        let mut out = Vec::new();
        loop {
            let mut ids = [PWSTR::null(); 64];
            let mut count = 0;
            // S_FALSE at the end, with what was left.
            list.Next(&mut ids, &mut count).ok()?;
            if count == 0 {
                return Ok(out);
            }
            out.extend(ids.into_iter().take(count as usize).map(take));
        }
    }

    /// Every photo on the camera. Goes level by level, storages first, so that
    /// how many files there are is known before the slow part: asking about
    /// each.
    unsafe fn walk(&self, progress: &dyn Fn(u8)) -> Result<Vec<File>> {
        let mut out = Vec::new();
        let mut unseen = 0;
        let mut level = vec![("DEVICE".to_string(), String::new(), Memory::Card)];
        for depth in 0..5 {
            let mut found = Vec::new();
            for (id, folder, memory) in &level {
                found.extend(self.children(id)?.into_iter().map(|child| (child, folder, *memory)));
            }
            let mut next = Vec::new();
            let count = found.len();
            for (at, (child, folder, memory)) in found.into_iter().enumerate() {
                if count > 100 && at % 20 == 0 {
                    progress((at * 100 / count) as u8);
                }
                let about = values(
                    &self.content.0,
                    &child,
                    &[
                        WPD_OBJECT_CONTENT_TYPE,
                        WPD_OBJECT_ORIGINAL_FILE_NAME,
                        WPD_OBJECT_NAME,
                        WPD_OBJECT_SIZE,
                        WPD_OBJECT_DATE_CREATED,
                        WPD_OBJECT_DATE_MODIFIED,
                        WPD_STORAGE_TYPE,
                    ],
                )?;
                let text =
                    |key: &PROPERTYKEY| about.GetStringValue(key).map(take).ok().filter(|t| !t.is_empty());
                let name = text(&WPD_OBJECT_ORIGINAL_FILE_NAME)
                    .or_else(|| text(&WPD_OBJECT_NAME))
                    .unwrap_or_default();
                let kind = about.GetGuidValue(&WPD_OBJECT_CONTENT_TYPE).unwrap_or_default();
                if kind == WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT || kind == WPD_CONTENT_TYPE_FOLDER {
                    let memory = match about.GetUnsignedIntegerValue(&WPD_STORAGE_TYPE) {
                        Ok(1 | 3) => Memory::Internal,
                        _ if depth == 0 && name.to_ascii_lowercase().contains("internal") => Memory::Internal,
                        _ => memory,
                    };
                    next.push((child, name, memory));
                } else {
                    // Without its size a file cannot be read or told apart.
                    let size = about.GetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE);
                    let (Some(_), Ok(size)) = (file_kind(&name), size) else {
                        unseen += usize::from(memory == Memory::Internal);
                        continue;
                    };
                    let taken = date(&about, &WPD_OBJECT_DATE_CREATED)
                        .or_else(|| date(&about, &WPD_OBJECT_DATE_MODIFIED));
                    out.push(File { memory, folder: folder.clone(), name, size, taken, handle: child });
                }
            }
            level = next;
        }
        *self.unseen.lock().unwrap() = Some(unseen);
        Ok(out)
    }

    unsafe fn stream(&self, handle: &str, what: &PROPERTYKEY) -> Result<IStream> {
        let mut best = 0;
        let mut stream = None;
        self.content.0.Transfer()?.GetStream(&HSTRING::from(handle), what, 0, &mut best, &mut stream)?;
        stream.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
    }
}

unsafe fn values(
    content: &IPortableDeviceContent,
    id: &str,
    keys: &[PROPERTYKEY],
) -> Result<IPortableDeviceValues> {
    let wanted: IPortableDeviceKeyCollection =
        CoCreateInstance(&PortableDeviceKeyCollection, None, CLSCTX_INPROC_SERVER)?;
    for key in keys {
        wanted.Add(key)?;
    }
    let id = HSTRING::from(id);
    content.Properties()?.GetValues(PCWSTR(id.as_ptr()), &wanted)
}

/// A date the way Windows' drivers give it: days since 30 December 1899, in
/// the camera's own time.
unsafe fn date(about: &IPortableDeviceValues, key: &PROPERTYKEY) -> Option<String> {
    let value = about.GetValue(key).ok()?;
    let inner = &value.Anonymous.Anonymous;
    if inner.vt != VT_DATE {
        return None;
    }
    super::days_to_time(inner.Anonymous.date)
}

/// Fills up to `length` bytes from where the stream is.
unsafe fn read_on(stream: &IStream, length: usize) -> io::Result<Vec<u8>> {
    let mut out = vec![0u8; length];
    let mut have = 0;
    while have < length {
        let ask = (length - have).min(1 << 20) as u32;
        let mut got = 0;
        stream.Read(out[have..].as_mut_ptr().cast(), ask, Some(&mut got)).ok().map_err(other)?;
        if got == 0 {
            break;
        }
        have += got as usize;
    }
    out.truncate(have);
    Ok(out)
}

impl Source for Camera {
    fn info(&self) -> Info {
        self.info.clone()
    }

    fn list(&self, progress: &dyn Fn(u8)) -> io::Result<Vec<File>> {
        enter();
        unsafe { self.walk(progress) }.map_err(other)
    }

    fn read(&self, file: &File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
        enter();
        let mut reading = self.reading.lock().unwrap();
        let mut now = match reading.take() {
            // Going on, or skipping ahead a little.
            Some(r) if r.handle == file.handle && r.at <= offset => r,
            _ => {
                let stream = unsafe { self.stream(&file.handle, &WPD_RESOURCE_DEFAULT) }.map_err(other)?;
                Reading { handle: file.handle.clone(), at: 0, stream: Shared(stream) }
            }
        };
        unsafe {
            if now.at < offset && now.stream.0.Seek(offset as i64, STREAM_SEEK_SET, None).is_ok() {
                now.at = offset;
            }
            // A driver that cannot jump has to be read through.
            while now.at < offset {
                let skipped = read_on(&now.stream.0, (offset - now.at).min(1 << 22) as usize)?;
                if skipped.is_empty() {
                    return Ok(Vec::new());
                }
                now.at += skipped.len() as u64;
            }
            let out = read_on(&now.stream.0, length as usize)?;
            now.at += out.len() as u64;
            // Kept for the next piece, unless this was the last.
            if now.at < file.size {
                *reading = Some(now);
            }
            Ok(out)
        }
    }

    fn unseen(&self) -> Option<usize> {
        *self.unseen.lock().unwrap()
    }

    fn thumbnail(&self, file: &File) -> io::Result<Option<Vec<u8>>> {
        enter();
        // One conversation with the camera at a time.
        let mut reading = self.reading.lock().unwrap();
        *reading = None;
        unsafe {
            let Ok(stream) = self.stream(&file.handle, &WPD_RESOURCE_THUMBNAIL) else { return Ok(None) };
            let picture = read_on(&stream, 1 << 20)?;
            Ok((!picture.is_empty()).then_some(picture))
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        enter();
        *self.reading.lock().unwrap() = None;
        let _ = unsafe { self.device.0.Close() };
    }
}

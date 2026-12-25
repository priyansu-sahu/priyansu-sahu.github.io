//! A GR on a USB cable, on macOS: through ImageCaptureCore, the system's own
//! way to cameras. Going around it does not work, because the system claims
//! every camera that is plugged in.
//!
//! Type-checked and built for macOS, and not yet run with a camera.

use super::{file_kind, File, Info, Kind, Memory, Removal, Source};
use crate::app::Cameras;
use block2::RcBlock;
use chrono::{DateTime, Local};
use dispatch2::MainThreadBound;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSObject};
use objc2_image_capture_core::*;
use std::collections::HashSet;
use std::io;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Ricoh Imaging's USB vendor number.
const RICOH: i32 = 0x25FB;

/// The camera's own memory, as it numbers it. Its card is 0x00010001.
const INTERNAL_STORAGE: u32 = 0x0008_0000;

#[derive(Clone, PartialEq)]
enum State {
    Idle,
    Opening,
    /// Its list of photos is complete.
    Ready,
    Closing,
    Failed(String),
}

struct Known {
    id: String,
    name: String,
    state: State,
    /// How many `Camera`s use its session. A camera closed and opened again at
    /// once has two for a moment, and the first must not end it for the second.
    users: usize,
    device: Arc<MainThreadBound<Retained<ICCameraDevice>>>,
}

#[derive(Default)]
struct Watched {
    cameras: Mutex<Vec<Known>>,
    news: Condvar,
}

impl Watched {
    fn set(&self, device: &ICDevice, state: State) {
        let id = id_of(device);
        if let Some(c) = self.cameras.lock().unwrap().iter_mut().find(|c| c.id == id) {
            c.state = state;
        }
        self.news.notify_all();
    }
}

fn id_of(device: &ICDevice) -> String {
    let serial = unsafe { device.serialNumberString() }.map(|s| s.to_string()).filter(|s| !s.is_empty());
    let place = || format!("at {:x}", unsafe { device.usbLocationID() });
    format!("usb:{}", serial.unwrap_or_else(place))
}

fn why(error: Option<&NSError>) -> String {
    error.map_or_else(String::new, |e| e.localizedDescription().to_string())
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GRDeskCameraWatcher"]
    #[ivars = Arc<Watched>]
    struct Watcher;

    unsafe impl NSObjectProtocol for Watcher {}

    unsafe impl ICDeviceBrowserDelegate for Watcher {
        #[unsafe(method(deviceBrowser:didAddDevice:moreComing:))]
        fn added(&self, _browser: &ICDeviceBrowser, device: &ICDevice, _more: bool) {
            // iPhones and other cameras are none of this app's business.
            if unsafe { device.usbVendorID() } != RICOH {
                return;
            }
            let Some(camera) = device.downcast_ref::<ICCameraDevice>() else { return };
            let name = unsafe { device.name() }.map_or_else(|| "RICOH GR".into(), |n| n.to_string());
            let id = id_of(device);
            let mut cameras = self.ivars().cameras.lock().unwrap();
            cameras.retain(|c| c.id != id);
            cameras.push(Known {
                id,
                name,
                state: State::Idle,
                users: 0,
                device: Arc::new(MainThreadBound::new(camera.retain(), self.mtm())),
            });
        }

        #[unsafe(method(deviceBrowser:didRemoveDevice:moreGoing:))]
        fn removed(&self, _browser: &ICDeviceBrowser, device: &ICDevice, _more: bool) {
            let id = id_of(device);
            self.ivars().cameras.lock().unwrap().retain(|c| c.id != id);
            self.ivars().news.notify_all();
        }
    }

    unsafe impl ICDeviceDelegate for Watcher {
        #[unsafe(method(didRemoveDevice:))]
        fn gone(&self, device: &ICDevice) {
            let id = id_of(device);
            self.ivars().cameras.lock().unwrap().retain(|c| c.id != id);
            self.ivars().news.notify_all();
        }

        #[unsafe(method(device:didOpenSessionWithError:))]
        fn opened(&self, device: &ICDevice, error: Option<&NSError>) {
            if error.is_some() {
                self.ivars().set(device, State::Failed(why(error)));
            }
        }

        #[unsafe(method(device:didCloseSessionWithError:))]
        fn closed(&self, device: &ICDevice, _error: Option<&NSError>) {
            self.ivars().set(device, State::Idle);
        }
    }

    unsafe impl ICCameraDeviceDelegate for Watcher {
        #[unsafe(method(deviceDidBecomeReadyWithCompleteContentCatalog:))]
        fn ready(&self, device: &ICCameraDevice) {
            self.ivars().set(device, State::Ready);
        }

        // The protocol requires the rest. Photos taken while the cable is in
        // show up the next time the camera is opened.
        #[unsafe(method(cameraDevice:didAddItems:))]
        fn items_added(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}
        #[unsafe(method(cameraDevice:didRemoveItems:))]
        fn items_removed(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}
        #[unsafe(method(cameraDevice:didRenameItems:))]
        fn items_renamed(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}
        #[unsafe(method(cameraDevice:didReceiveThumbnail:forItem:error:))]
        fn thumbnail(
            &self,
            _camera: &ICCameraDevice,
            _thumbnail: *const std::ffi::c_void,
            _item: &ICCameraItem,
            _error: Option<&NSError>,
        ) {
        }
        #[unsafe(method(cameraDevice:didReceiveMetadata:forItem:error:))]
        fn metadata(
            &self,
            _camera: &ICCameraDevice,
            _metadata: Option<&NSDictionary>,
            _item: &ICCameraItem,
            _error: Option<&NSError>,
        ) {
        }
        #[unsafe(method(cameraDeviceDidChangeCapability:))]
        fn capability(&self, _camera: &ICCameraDevice) {}
        #[unsafe(method(cameraDevice:didReceivePTPEvent:))]
        fn event(&self, _camera: &ICCameraDevice, _event: &NSData) {}
        #[unsafe(method(cameraDeviceDidRemoveAccessRestriction:))]
        fn unrestricted(&self, _device: &ICDevice) {}
        #[unsafe(method(cameraDeviceDidEnableAccessRestriction:))]
        fn restricted(&self, _device: &ICDevice) {}
    }
);

pub struct MacCameras {
    watched: Arc<Watched>,
    watcher: Arc<MainThreadBound<Retained<Watcher>>>,
    /// Looks for cameras for as long as it exists.
    _browser: MainThreadBound<Retained<ICDeviceBrowser>>,
}

impl MacCameras {
    /// Starts looking. `None` when called off the main thread, which is where
    /// ImageCaptureCore lives.
    pub fn start() -> Option<MacCameras> {
        let main = MainThreadMarker::new()?;
        let watched = Arc::new(Watched::default());
        let watcher = Watcher::alloc(main).set_ivars(watched.clone());
        let watcher: Retained<Watcher> = unsafe { msg_send![super(watcher), init] };
        let browser = unsafe { ICDeviceBrowser::new() };
        unsafe {
            browser.setDelegate(Some(ProtocolObject::from_ref(&*watcher)));
            browser.setBrowsedDeviceTypeMask(ICDeviceTypeMask(
                ICDeviceTypeMask::Camera.0 | ICDeviceLocationTypeMask::Local.0,
            ));
            browser.start();
        }
        Some(MacCameras {
            watched,
            watcher: Arc::new(MainThreadBound::new(watcher, main)),
            _browser: MainThreadBound::new(browser, main),
        })
    }
}

fn info(id: &str, name: &str, device: &MainThreadBound<Retained<ICCameraDevice>>) -> Info {
    let battery = device.get_on_main(|d| unsafe { d.batteryLevelAvailable().then(|| d.batteryLevel()) });
    Info {
        id: id.to_string(),
        kind: Kind::Camera,
        name: name.to_string(),
        place: "USB".into(),
        removal: Removal::Never,
        battery: battery.and_then(|n| u8::try_from(n).ok()).filter(|n| *n <= 100),
        free: None,
        total: None,
        demo: false,
    }
}

impl Cameras for MacCameras {
    fn list(&self) -> Vec<Info> {
        // Asking a camera for its battery waits for the main thread, which may
        // be waiting for this lock to add one.
        let known: Vec<_> = self
            .watched
            .cameras
            .lock()
            .unwrap()
            .iter()
            .map(|c| (c.id.clone(), c.name.clone(), c.device.clone()))
            .collect();
        known.iter().map(|(id, name, device)| info(id, name, device)).collect()
    }

    fn open(&self, id: &str) -> io::Result<Arc<dyn Source>> {
        let (name, device) = {
            let mut cameras = self.watched.cameras.lock().unwrap();
            let c = cameras.iter_mut().find(|c| c.id == id).ok_or(io::ErrorKind::NotFound)?;
            c.users += 1;
            (c.name.clone(), c.device.clone())
        };
        Ok(Arc::new(Camera {
            id: id.to_string(),
            name,
            device,
            watched: self.watched.clone(),
            watcher: self.watcher.clone(),
            files: Mutex::new(Vec::new()),
            unseen: Mutex::new(None),
        }))
    }
}

struct Camera {
    id: String,
    name: String,
    device: Arc<MainThreadBound<Retained<ICCameraDevice>>>,
    watched: Arc<Watched>,
    watcher: Arc<MainThreadBound<Retained<Watcher>>>,
    /// What each `File`'s handle, a number, stands for.
    files: Mutex<Vec<Arc<MainThreadBound<Retained<ICCameraFile>>>>>,
    unseen: Mutex<Option<usize>>,
}

type Answer = Result<Vec<u8>, String>;

/// A block that passes on the bytes ImageCaptureCore hands it.
fn receiver(send: mpsc::Sender<Answer>) -> RcBlock<dyn Fn(*mut NSData, *mut NSError)> {
    RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
        // SAFETY: both are valid for the length of the call, or null.
        let (data, error) = unsafe { (data.as_ref(), error.as_ref()) };
        let _ = send.send(match data {
            Some(data) if error.is_none() => Ok(data.to_vec()),
            _ => Err(why(error)),
        });
    })
}

fn wait(receive: &mpsc::Receiver<Answer>) -> io::Result<Vec<u8>> {
    match receive.recv_timeout(Duration::from_secs(60)) {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(why)) => Err(io::Error::other(format!("The camera did not answer. {why}"))),
        Err(_) => Err(io::ErrorKind::NotFound.into()),
    }
}

impl Camera {
    /// Opens a session where there is none, and waits until the camera has
    /// said what is on it.
    fn wait_until_ready(&self, progress: &dyn Fn(u8)) -> io::Result<()> {
        let started = Instant::now();
        loop {
            let state = {
                let mut cameras = self.watched.cameras.lock().unwrap();
                let state = cameras.iter_mut().find(|c| c.id == self.id).map(|c| {
                    let was = c.state.clone();
                    match was {
                        State::Idle => c.state = State::Opening,
                        // Said once; the next try starts over.
                        State::Failed(_) => c.state = State::Idle,
                        _ => {}
                    }
                    was
                });
                if matches!(state, Some(State::Opening | State::Closing)) {
                    drop(self.watched.news.wait_timeout(cameras, Duration::from_millis(250)).unwrap());
                }
                state
            };
            match state {
                Some(State::Ready) => return Ok(()),
                Some(State::Idle) => self.device.get_on_main(|d| unsafe {
                    let main = MainThreadMarker::new().expect("on the main thread");
                    d.setDelegate(Some(ProtocolObject::from_ref(&**self.watcher.get(main))));
                    d.requestOpenSession();
                }),
                Some(State::Failed(why)) => {
                    return Err(io::Error::other(format!("The camera could not be opened. {why}")))
                }
                None => return Err(io::ErrorKind::NotFound.into()),
                _ if started.elapsed() > Duration::from_secs(180) => {
                    return Err(io::Error::other(
                        "The camera did not finish listing its photos. Close other photo apps, unplug it and try again.",
                    ))
                }
                _ => progress(self.device.get_on_main(|d| unsafe { d.contentCatalogPercentCompleted() }) as u8),
            }
        }
    }

    /// Asks the camera something directly, and gives the data it sends back.
    fn ask(&self, operation: u16, parameters: &[u32]) -> Option<Vec<u8>> {
        let mut command = (12 + 4 * parameters.len() as u32).to_le_bytes().to_vec();
        // A command, and no number for it: ImageCaptureCore counts them.
        command.extend(1u16.to_le_bytes());
        command.extend(operation.to_le_bytes());
        command.extend(0u32.to_le_bytes());
        parameters.iter().for_each(|p| command.extend(p.to_le_bytes()));
        let (send, receive) = mpsc::channel();
        self.device.get_on_main(|d| {
            let block =
                RcBlock::new(move |data: NonNull<NSData>, _reply: NonNull<NSData>, _error: *mut NSError| {
                    // SAFETY: valid for the length of the call.
                    let _ = send.send(unsafe { data.as_ref() }.to_vec());
                });
            unsafe {
                d.requestSendPTPCommand_outData_completion(&NSData::with_bytes(&command), None, &block)
            };
        });
        receive.recv_timeout(Duration::from_secs(5)).ok()
    }

    /// Everything in the camera's own memory, by the numbers it gives them.
    /// ImageCaptureCore does not say which memory a photo is in, so the camera
    /// is asked directly. No answer means nothing worse than a photo described
    /// as being on the card.
    fn internal(&self) -> Option<HashSet<u32>> {
        const GET_OBJECT_HANDLES: u16 = 0x1007;
        // Any format, any folder.
        super::ptp_handles(&self.ask(GET_OBJECT_HANDLES, &[INTERNAL_STORAGE, 0, 0])?)
    }

    /// How many files among `all` are not among the `listed`. Folders have
    /// numbers too, and do not count.
    fn count_unseen(&self, all: &HashSet<u32>, listed: &HashSet<u32>) -> Option<usize> {
        const GET_OBJECT_INFO: u16 = 0x1008;
        const FOLDER: u16 = 0x3001;
        let rest: Vec<u32> = all.difference(listed).copied().collect();
        // More than there are folders. No need to go through each.
        if rest.len() > 100 {
            return Some(rest.len());
        }
        let mut files = 0;
        for handle in rest {
            let about = self.ask(GET_OBJECT_INFO, &[handle])?;
            if super::ptp_format(&about, INTERNAL_STORAGE)? != FOLDER {
                files += 1;
            }
        }
        Some(files)
    }
}

impl Source for Camera {
    fn info(&self) -> Info {
        info(&self.id, &self.name, &self.device)
    }

    fn list(&self, progress: &dyn Fn(u8)) -> io::Result<Vec<File>> {
        self.wait_until_ready(progress)?;
        let internal = self.internal();
        let in_memory = |handle: u32| internal.as_ref().is_some_and(|all| all.contains(&handle));
        let (list, files, listed) = self.device.get_on_main(|d| {
            let main = MainThreadMarker::new().expect("on the main thread");
            let mut list = Vec::new();
            let mut files = Vec::new();
            let mut listed = HashSet::new();
            for item in unsafe { d.mediaFiles() }.iter().flat_map(|items| items.to_vec()) {
                let Ok(file) = item.downcast::<ICCameraFile>() else { continue };
                // The raw file of a JPEG may only be listed beside it.
                let beside = unsafe { file.sidecarFiles() }.map(|b| b.to_vec()).unwrap_or_default();
                let beside = beside.into_iter().filter_map(|b| b.downcast::<ICCameraFile>().ok());
                for file in std::iter::once(file).chain(beside) {
                    let handle = unsafe { file.ptpObjectHandle() };
                    if listed.contains(&handle) {
                        continue;
                    }
                    let text = |t: Option<Retained<objc2_foundation::NSString>>| {
                        t.map(|s| s.to_string()).unwrap_or_default()
                    };
                    let name = text(unsafe { file.name() });
                    if file_kind(&name).is_none() {
                        continue;
                    }
                    listed.insert(handle);
                    let folder =
                        unsafe { file.parentFolder() }.map(|f| text(unsafe { f.name() })).unwrap_or_default();
                    let date = unsafe { file.exifCreationDate().or_else(|| file.creationDate()) };
                    list.push(File {
                        memory: if in_memory(handle) { Memory::Internal } else { Memory::Card },
                        folder,
                        name,
                        size: u64::try_from(unsafe { file.fileSize() }).unwrap_or(0),
                        // The camera's time was read as this computer's, so it is
                        // written out as this computer's.
                        taken: date.and_then(|d| {
                            let time = DateTime::from_timestamp(d.timeIntervalSince1970() as i64, 0)?;
                            Some(time.with_timezone(&Local).format("%Y-%m-%dT%H:%M:%S").to_string())
                        }),
                        handle: files.len().to_string(),
                    });
                    files.push(Arc::new(MainThreadBound::new(file, main)));
                }
            }
            (list, files, listed)
        });
        *self.files.lock().unwrap() = files;
        *self.unseen.lock().unwrap() = internal.as_ref().and_then(|all| self.count_unseen(all, &listed));
        Ok(list)
    }

    fn read(&self, file: &File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
        const PIECE: u64 = 4 * 1024 * 1024;
        let number: usize = file.handle.parse().map_err(|_| io::ErrorKind::NotFound)?;
        let source = self.files.lock().unwrap().get(number).cloned().ok_or(io::ErrorKind::NotFound)?;
        let mut out = Vec::with_capacity(length as usize);
        while (out.len() as u64) < length {
            let at = offset + out.len() as u64;
            let ask = PIECE.min(length - out.len() as u64);
            let (send, receive) = mpsc::channel();
            source.get_on_main(|f| unsafe {
                f.requestReadDataAtOffset_length_completion(at as i64, ask as i64, &receiver(send));
            });
            let piece = wait(&receive)?;
            if piece.is_empty() {
                break;
            }
            out.extend(piece);
        }
        Ok(out)
    }

    fn unseen(&self) -> Option<usize> {
        *self.unseen.lock().unwrap()
    }

    fn thumbnail(&self, file: &File) -> io::Result<Option<Vec<u8>>> {
        let number: usize = file.handle.parse().map_err(|_| io::ErrorKind::NotFound)?;
        let source = self.files.lock().unwrap().get(number).cloned().ok_or(io::ErrorKind::NotFound)?;
        let (send, receive) = mpsc::channel();
        source
            .get_on_main(|f| unsafe { f.requestThumbnailDataWithOptions_completion(None, &receiver(send)) });
        Ok(wait(&receive).ok().filter(|b| !b.is_empty()))
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        {
            let mut cameras = self.watched.cameras.lock().unwrap();
            // The same camera, unplugged and plugged in again, is another
            // device with a session of its own.
            let Some(c) = cameras.iter_mut().find(|c| Arc::ptr_eq(&c.device, &self.device)) else { return };
            c.users = c.users.saturating_sub(1);
            if c.users > 0 || !matches!(c.state, State::Opening | State::Ready) {
                return;
            }
            c.state = State::Closing;
        }
        self.device.get_on_main(|d| unsafe { d.requestCloseSession() });
    }
}

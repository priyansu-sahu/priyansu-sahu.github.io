//! The app without its window: everything the interface can ask for goes
//! through `App::handle`, and everything it is told comes from `events`.

mod demo;
mod import;
mod library;
mod session;
mod shots;
mod store;

pub use library::Recipe;
pub use shots::Mark;

use crate::photo;
use crate::recipe::{self, Beside, Look};
use crate::slots::{self, Control, Link, Stage};
use crate::source::folder::Folder;
use crate::source::{volumes, File, FileKind, Info, Kind, Memory, Removal, Source};
use base64::Engine;
use import::{Copied, Layout, Order};
use library::Library;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use session::Session;
use shots::{Import, Note, Shot};
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::Log;

/// Messages in here are shown as they are, so they say what happened and what
/// to do about it.
pub type Reply = Result<Value, String>;

pub struct Picture {
    pub mime: &'static str,
    pub bytes: Arc<Vec<u8>>,
}

/// Cameras on a cable. Each platform has its own way of finding them.
pub trait Cameras: Send + Sync {
    fn list(&self) -> Vec<Info>;
    fn open(&self, id: &str) -> io::Result<Arc<dyn Source>>;
}

/// For a platform without one, and for tests.
pub struct NoCameras;

impl Cameras for NoCameras {
    fn list(&self) -> Vec<Info> {
        Vec::new()
    }
    fn open(&self, _: &str) -> io::Result<Arc<dyn Source>> {
        Err(io::ErrorKind::NotFound.into())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    import_to: Option<PathBuf>,
    layout: Layout,
    kinds: Vec<String>,
    /// The look the reference photo was developed with; the photo itself is
    /// beside this file.
    reference: Option<Look>,
    has_reference: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            import_to: None,
            layout: Layout::default(),
            kinds: vec!["jpeg".into(), "raw".into(), "movie".into()],
            reference: None,
            has_reference: false,
        }
    }
}

pub struct App {
    dir: PathBuf,
    events: Box<dyn Fn(Value) + Send + Sync>,
    cameras: Box<dyn Cameras>,
    session: Mutex<Option<Arc<Session>>>,
    last_session: AtomicU32,
    marks: Mutex<Log<Note<Mark>>>,
    imports: Mutex<Log<Note<Import>>>,
    library: Mutex<Library>,
    settings: Mutex<Settings>,
    demo: Mutex<Option<demo::Demo>>,
    /// Set while photos are being removed.
    removing: AtomicBool,
    /// Set while an import runs; setting it to true stops the import.
    importing: Mutex<Option<Arc<AtomicBool>>>,
    /// Shots marked for removal on each card, worked out when it appears.
    pending: Mutex<HashMap<String, usize>>,
    /// The Bluetooth link to a camera's Custom slots, while one is open.
    link: Mutex<Option<Box<dyn Link>>>,
    linking: Mutex<Option<Arc<Control>>>,
}

/// Holds a flag up for as long as something is going on that nothing else may
/// come between.
struct Alone<'a>(&'a AtomicBool);

impl<'a> Alone<'a> {
    fn enter(flag: &'a AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::SeqCst)).then_some(Alone(flag))
    }
}

impl Drop for Alone<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn say(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => {
            "It is no longer there. The card or camera may have been disconnected.".into()
        }
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            "The computer may not write there. If it is a card, check the lock switch on its adapter.".into()
        }
        io::ErrorKind::StorageFull => "The disk is full.".into(),
        _ => e.to_string(),
    }
}

/// macOS asks before an app may look at a card, and remembers a no.
fn say_opening(e: io::Error) -> String {
    if cfg!(target_os = "macos") && e.kind() == io::ErrorKind::PermissionDenied {
        return "macOS does not let GR Desk see this. Allow it in System Settings, under Privacy & Security, Files & Folders.".into();
    }
    say(e)
}

fn arg<T: serde::de::DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null)).map_err(|e| format!("{name}: {e}"))
}

impl App {
    /// `dir` is where the app keeps its own files.
    pub fn new(
        dir: PathBuf,
        cameras: Box<dyn Cameras>,
        events: Box<dyn Fn(Value) + Send + Sync>,
    ) -> io::Result<Arc<App>> {
        volumes::quiet();
        std::fs::create_dir_all(&dir)?;
        let settings = store::read_json(&dir.join("settings.json"))?.unwrap_or_default();
        Ok(Arc::new(App {
            events,
            cameras,
            session: Mutex::new(None),
            last_session: AtomicU32::new(0),
            marks: Mutex::new(Log::open(dir.join("marks.log"))),
            imports: Mutex::new(Log::open(dir.join("imports.log"))),
            library: Mutex::new(Library::open(dir.join("recipes.json"))?),
            settings: Mutex::new(settings),
            demo: Mutex::new(None),
            removing: AtomicBool::new(false),
            importing: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            link: Mutex::new(None),
            linking: Mutex::new(None),
            dir,
        }))
    }

    /// Looks for cards and cameras coming and going, for as long as the app
    /// runs.
    pub fn watch(self: &Arc<Self>) {
        let app = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut last = Vec::new();
            while let Some(app) = app.upgrade() {
                let now = app.sources();
                // Free space changes all the time and is not news.
                let shape: Vec<_> =
                    now.iter().map(|s| (s.0.id.clone(), s.0.name.clone(), s.0.battery, s.1)).collect();
                if shape != last {
                    last = shape;
                    app.tell_sources(&now);
                }
                drop(app);
                std::thread::sleep(Duration::from_millis(1200));
            }
        });
    }

    fn tell_sources(&self, sources: &[(Info, usize)]) {
        (self.events)(json!({ "type": "sources", "sources": sources_json(sources) }));
    }

    /// Everything connected, with how many of its shots wait to be removed.
    fn sources(&self) -> Vec<(Info, usize)> {
        let mut infos = self.cameras.list();
        let mut cards: Vec<Folder> = volumes::cards().iter().map(volumes::Volume::source).collect();
        if let Some(demo) = &*self.demo.lock().unwrap() {
            infos.push(demo.camera().info());
            cards.push(demo.card());
        }
        let mut out: Vec<(Info, usize)> = infos.into_iter().map(|i| (i, 0)).collect();
        let known: HashMap<String, usize> = {
            let mut pending = self.pending.lock().unwrap();
            pending.retain(|id, _| cards.iter().any(|c| c.info().id == *id));
            pending.clone()
        };
        for card in cards {
            let info = card.info();
            // Counted with nothing locked: it can take a slow card a while, and
            // someone may be marking photos meanwhile.
            let count = known.get(&info.id).copied().unwrap_or_else(|| {
                let count = self.count_removals(&card);
                *self.pending.lock().unwrap().entry(info.id.clone()).or_insert(count)
            });
            out.push((info, count));
        }
        out
    }

    fn count_removals(&self, source: &dyn Source) -> usize {
        // Most cards have nothing waiting, and need not be listed for that.
        let waits =
            |(key, mark): (&String, &Note<Mark>)| mark.note == Mark::Remove && key.starts_with("card:");
        if !self.marks.lock().unwrap().values().any(waits) {
            return 0;
        }
        let shots = shots::group(source.list(&|_| {}).unwrap_or_default());
        let marks = self.marks.lock().unwrap();
        shots.iter().filter(|s| s.recall(&marks) == Some(Mark::Remove)).count()
    }

    fn find(&self, id: &str) -> Result<Arc<dyn Source>, String> {
        if let Some(path) = id.strip_prefix("folder:") {
            return Ok(Arc::new(Folder::at(Path::new(path))));
        }
        if let Some(demo) = &*self.demo.lock().unwrap() {
            if demo.camera().info().id == id {
                return Ok(demo.camera());
            }
            if demo.card().info().id == id {
                return Ok(Arc::new(demo.card()));
            }
        }
        if let Some(card) = volumes::cards().iter().map(volumes::Volume::source).find(|c| c.info().id == id) {
            return Ok(Arc::new(card));
        }
        self.cameras.open(id).map_err(say)
    }

    fn current(&self, args: &Value) -> Result<Arc<Session>, String> {
        let wanted: u32 = arg(args, "session")?;
        self.session(wanted).ok_or_else(|| "That camera or card is no longer open.".into())
    }

    fn session(&self, id: u32) -> Option<Arc<Session>> {
        self.session.lock().unwrap().clone().filter(|s| s.id == id)
    }

    /// Answers one request from the interface. May take as long as the camera
    /// does, so it is called off the window's thread.
    pub fn handle(self: &Arc<Self>, name: &str, args: Value) -> Reply {
        match name {
            "hello" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "platform": std::env::consts::OS,
                "schema": recipe::schema(),
                "settings": &*self.settings.lock().unwrap(),
                "recipes": self.library.lock().unwrap().all(),
                "sources": sources_json(&self.sources()),
            })),
            "sources" => Ok(sources_json(&self.sources())),
            "demo.start" => {
                let mut demo = self.demo.lock().unwrap();
                if demo.is_none() {
                    let new = demo::Demo::build(&self.dir.join("demo")).map_err(say)?;
                    self.forget_demo(&new)?;
                    *demo = Some(new);
                }
                drop(demo);
                let sources = self.sources();
                self.tell_sources(&sources);
                Ok(sources_json(&sources))
            }
            "demo.stop" => {
                if let Some(demo) = self.demo.lock().unwrap().take() {
                    self.forget_demo(&demo)?;
                }
                let mut session = self.session.lock().unwrap();
                if let Some(s) = session.take_if(|s| s.source.info().demo) {
                    s.close();
                }
                drop(session);
                let sources = self.sources();
                self.tell_sources(&sources);
                Ok(sources_json(&sources))
            }
            "open" => self.open(&arg::<String>(&args, "id")?),
            "read" => {
                self.read(self.current(&args)?);
                Ok(Value::Null)
            }
            "close" => {
                if let Some(s) = self.session.lock().unwrap().take() {
                    s.close();
                }
                Ok(Value::Null)
            }
            "eject" => {
                let session = self.current(&args)?;
                if self.importing.lock().unwrap().is_some() {
                    return Err("An import is still copying from it. Eject it when that is done.".into());
                }
                let Some(_quiet) = Alone::enter(&self.removing) else {
                    return Err("Photos are still being removed from it. Eject it when that is done.".into());
                };
                session.settle();
                session.source.eject().map_err(say)?;
                self.handle("close", Value::Null)
            }
            "mark" => self.mark(&args),
            "remove" => self.remove(&args),
            "copies" => {
                let session = self.current(&args)?;
                let numbers: Vec<u32> = arg(&args, "shots")?;
                let shots = session.shots.read().unwrap();
                let copies = |n: &u32| Some(json!([n, shots.get(*n as usize)?.copies(&*session.source)]));
                Ok(numbers.iter().filter_map(copies).collect())
            }
            "import.start" => self.import(&args),
            "import.stop" => {
                if let Some(stop) = &*self.importing.lock().unwrap() {
                    stop.store(true, Ordering::Relaxed);
                }
                Ok(Value::Null)
            }
            "settings" => {
                let mut settings = self.settings.lock().unwrap();
                let mut all = json!(&*settings);
                for (k, v) in args.as_object().into_iter().flatten() {
                    all[k] = v.clone();
                }
                *settings = serde_json::from_value(all).map_err(|e| e.to_string())?;
                store::write_json(&self.dir.join("settings.json"), &*settings).map_err(say)?;
                Ok(json!(&*settings))
            }
            "recipe.save" => {
                let saved = self.library.lock().unwrap().put(arg(&args, "recipe")?).map_err(say)?;
                Ok(json!(saved))
            }
            "recipe.remove" => {
                let id: String = arg(&args, "id")?;
                self.library.lock().unwrap().remove(&id).map_err(say)?;
                Ok(Value::Null)
            }
            "recipe.read" => Ok(json!(recipe::parse_text(&arg::<String>(&args, "text")?))),
            "recipe.text" => {
                let beside: Option<Beside> = arg(&args, "beside")?;
                Ok(json!(recipe::to_text(
                    &arg::<String>(&args, "name")?,
                    &arg(&args, "look")?,
                    &beside.unwrap_or_default(),
                )))
            }
            "recipe.file" => {
                let recipes: Vec<Recipe> = arg(&args, "recipes")?;
                Ok(json!(String::from_utf8_lossy(&library::to_file(&recipes))))
            }
            "file.read" => self.read_dropped(&args),
            "file.write" => {
                // Only ever a place the person has just picked in a dialog.
                let bytes = decode(&arg::<String>(&args, "bytes")?)?;
                store::write_whole(&arg::<PathBuf>(&args, "path")?, &bytes).map_err(say)?;
                Ok(Value::Null)
            }
            "show" => {
                let folder: PathBuf = arg(&args, "folder")?;
                if !folder.is_dir() {
                    return Err("That folder is no longer there.".into());
                }
                open_outside(&folder)
            }
            "play" => {
                let session = self.current(&args)?;
                let n: usize = arg(&args, "shot")?;
                let movie =
                    session.shots.read().unwrap().get(n).and_then(|s| s.file(FileKind::Movie).cloned());
                let movie = movie.ok_or("There is no movie in this shot.")?;
                if session.source.info().kind == Kind::Camera {
                    return Err("A movie has to be imported before it can be played.".into());
                }
                open_outside(Path::new(&movie.handle))
            }
            "reference" => self.set_reference(&args),
            "slots.open" => self.open_slots(),
            "slots.answer" => {
                if let Some(control) = &*self.linking.lock().unwrap() {
                    control.answer(arg(&args, "yes")?);
                }
                Ok(Value::Null)
            }
            "slots.write" => {
                let link = self.link.lock().unwrap();
                let link = link.as_ref().ok_or("The camera is no longer connected.")?;
                let slot = slots::write_slot(
                    &**link,
                    arg(&args, "slot")?,
                    &arg::<String>(&args, "name")?,
                    &arg(&args, "look")?,
                )?;
                Ok(json!(slot))
            }
            "slots.close" => {
                if let Some(control) = self.linking.lock().unwrap().take() {
                    control.stop();
                }
                *self.link.lock().unwrap() = None;
                Ok(Value::Null)
            }
            _ => Err(format!("There is no request called {name}.")),
        }
    }

    fn open(self: &Arc<Self>, id: &str) -> Reply {
        let source = self.find(id)?;
        let events = |percent| (self.events)(json!({ "type": "listing", "percent": percent }));
        let files = source.list(&events).map_err(say_opening)?;
        let mut shots = shots::group(files);
        {
            let marks = self.marks.lock().unwrap();
            let imports = self.imports.lock().unwrap();
            for s in &mut shots {
                s.mark = s.recall(&marks);
                s.imported = s.recall(&imports);
            }
        }
        let number = self.last_session.fetch_add(1, Ordering::Relaxed) + 1;
        let list: Vec<Value> = shots.iter().enumerate().map(|(n, s)| shot_json(n as u32, s)).collect();
        let session = Arc::new(Session::new(number, source.clone(), shots));
        if let Some(old) = self.session.lock().unwrap().replace(session) {
            old.close();
        }
        Ok(
            json!({ "session": number, "source": source.info(), "shots": list, "unseen": source.unseen(), "skipped": source.skipped() }),
        )
    }

    /// Tells what every shot was taken with, as it is read. The interface asks
    /// for this once it shows the shots: a small card is read quicker than the
    /// answer to `open` arrives, and the news would come to nobody.
    fn read(self: &Arc<Self>, session: Arc<Session>) {
        let app = self.clone();
        std::thread::spawn(move || {
            session.read_ahead(&|batch| {
                let metas: Vec<Value> = batch.iter().map(|(n, m)| json!([n, &**m])).collect();
                (app.events)(json!({ "type": "metas", "session": session.id, "metas": metas }));
            });
            (app.events)(json!({ "type": "read", "session": session.id }));
        });
    }

    fn mark(&self, args: &Value) -> Reply {
        let session = self.current(args)?;
        let numbers: Vec<u32> = arg(args, "shots")?;
        let mark: Option<Mark> = arg(args, "mark")?;
        let mut shots = session.shots.write().unwrap();
        let mut changes = Vec::new();
        for n in numbers {
            if let Some(s) = shots.get_mut(n as usize) {
                s.mark = mark;
                changes.push(s.note(mark));
            }
        }
        self.marks.lock().unwrap().set(changes).map_err(say)?;
        self.recount(&session.source.info(), &shots);
        Ok(Value::Null)
    }

    /// Keeps the count on a card's tile right while the card is open.
    fn recount(&self, info: &Info, shots: &[Shot]) {
        if info.kind == Kind::Card {
            let count = shots.iter().filter(|s| !s.gone && s.mark == Some(Mark::Remove)).count();
            self.pending.lock().unwrap().insert(info.id.clone(), count);
        } else {
            // Marks made over the cable are for the card, wherever it is seen.
            self.pending.lock().unwrap().clear();
        }
    }

    fn remove(&self, args: &Value) -> Reply {
        let session = self.current(args)?;
        let info = session.source.info();
        if info.removal == Removal::Never {
            return Err("The camera does not let a computer remove its files. Put the card in a reader to remove them here, or remove them on the camera.".into());
        }
        let Some(_alone) = Alone::enter(&self.removing) else {
            return Err("Photos are being removed already.".into());
        };
        if self.importing.lock().unwrap().is_some() {
            return Err("An import is still running. Remove photos when it is done.".into());
        }
        let numbers: Vec<u32> = arg(args, "shots")?;
        let kinds: Vec<FileKind> = arg(args, "kinds")?;
        let of = numbers.len();
        let (mut files, mut freed, mut changed) = (0u32, 0u64, Vec::new());
        let mut failed: Vec<Value> = Vec::new();
        let mut last = Instant::now();
        for (done, n) in numbers.into_iter().enumerate() {
            if last.elapsed() > Duration::from_millis(80) {
                last = Instant::now();
                (self.events)(json!({ "type": "removing", "session": session.id, "done": done, "of": of }));
            }
            let Some(before) = session.shots.read().unwrap().get(n as usize).filter(|s| !s.gone).cloned()
            else {
                continue;
            };
            let mut left = Vec::new();
            for (kind, file) in &before.files {
                if !kinds.contains(kind) {
                    left.push((*kind, file.clone()));
                    continue;
                }
                match session.source.remove(file) {
                    Ok(()) => {
                        files += 1;
                        freed += file.size;
                    }
                    Err(e) => {
                        failed.push(json!({ "n": n, "name": file.name, "why": say(e) }));
                        left.push((*kind, file.clone()));
                    }
                }
            }
            // Noted shot by shot, so that a card pulled halfway through leaves
            // nothing remembered wrongly. A note that cannot be written is no
            // reason to stop: at worst a mark outlives its photo.
            let mut shots = session.shots.write().unwrap();
            let shot = &mut shots[n as usize];
            if left.is_empty() {
                shot.gone = true;
                shot.mark = None;
                let _ = self.file(&before.key(), None);
                changed.push(json!({ "n": n, "gone": true }));
                continue;
            }
            // The mark has done its work, and what is left is meant to stay.
            if shot.mark == Some(Mark::Remove) && !left.iter().any(|(kind, _)| kinds.contains(kind)) {
                shot.mark = None;
            }
            shot.files = left;
            if shot.key() == before.key() {
                let _ = self.marks.lock().unwrap().set([shot.note(shot.mark)]);
            } else {
                // Its JPEG is gone and the raw file speaks for it now.
                let _ = self.file(&before.key(), Some(shot));
                session.forget(n);
            }
            changed.push(shot_json(n, shot));
        }
        self.recount(&info, &session.shots.read().unwrap());
        Ok(json!({
            "files": files, "freed": freed, "failed": failed, "shots": changed,
            "free": session.source.info().free,
        }))
    }

    /// Moves what is remembered under `key` to the name a shot goes by now, or
    /// forgets its mark when there is no shot any more.
    fn file(&self, key: &str, now: Option<&Shot>) -> io::Result<()> {
        let mut marks = self.marks.lock().unwrap();
        let mut imports = self.imports.lock().unwrap();
        marks.set([(key.to_string(), None)])?;
        if let Some(shot) = now {
            marks.set([shot.note(shot.mark)])?;
            imports.set([(key.to_string(), None), shot.note(shot.imported.clone())])?;
        }
        Ok(())
    }

    fn import(self: &Arc<Self>, args: &Value) -> Reply {
        let session = self.current(args)?;
        let numbers: Vec<u32> = arg(args, "shots")?;
        let order: Order = arg(args, "order")?;
        let on_itself = match session.source.info().kind {
            _ if !session.source.holds(&order.to) => None,
            Kind::Card => Some("That folder is on the card itself. Choose one on this computer."),
            _ => Some("That folder is inside the one with the photos. Choose another."),
        };
        if let Some(why) = on_itself {
            return Err(why.into());
        }
        /// One shot, and which of its files are wanted.
        struct Job {
            n: u32,
            shot: Shot,
            files: Vec<(FileKind, File)>,
        }
        let work: Vec<Job> = {
            let shots = session.shots.read().unwrap();
            numbers
                .iter()
                .filter_map(|n| Some((*n, shots.get(*n as usize).filter(|s| !s.gone)?)))
                .map(|(n, s)| Job { n, shot: s.clone(), files: order.wants(s).cloned().collect() })
                .filter(|job| !job.files.is_empty())
                .collect()
        };
        let total_files: usize = work.iter().map(|job| job.files.len()).sum();
        let total: u64 = work.iter().flat_map(|job| &job.files).map(|f| f.1.size).sum();
        if total_files == 0 {
            return Err("None of these shots has a file of the chosen kinds.".into());
        }
        std::fs::create_dir_all(&order.to).map_err(say)?;
        let free = fs4::available_space(&order.to).map_err(say)?;
        if free < total {
            return Err(format!("This needs {} and the disk has {} free.", size(total), size(free)));
        }
        let mut running = self.importing.lock().unwrap();
        if running.is_some() {
            return Err("An import is already running.".into());
        }
        if self.removing.load(Ordering::SeqCst) {
            return Err("Photos are being removed. Import when that is done.".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        *running = Some(stop.clone());
        drop(running);

        let app = self.clone();
        std::thread::spawn(move || {
            let tell = |extra: Value| {
                let mut event =
                    json!({ "type": "import", "session": session.id, "files": total_files, "bytes": total });
                event.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
                (app.events)(event);
            };
            let (mut done, mut moved, mut new, mut already) = (0usize, 0u64, 0u32, 0u32);
            let mut failed: Vec<Value> = Vec::new();
            let mut last = Instant::now();
            // What goes wrong again and again is not about the photo: the cable
            // is out, or the disk is gone.
            let mut in_a_row = 0;
            for Job { n, shot, files } in &work {
                // The photo knows best when it was taken: a file has lost its
                // date when it was copied before. Its files share a folder and
                // a name, whatever each says.
                let meta = session.meta(*n).ok();
                let taken = meta.as_ref().and_then(|m| m.taken.as_deref()).or(shot.taken());
                let folder = order.folder(taken);
                let name = import::name_for(&*session.source, shot, &folder);
                let mut copies = BTreeMap::new();
                let mut ended = false;
                for (kind, file) in files {
                    let before = moved;
                    let result = match &name {
                        Ok(name) => {
                            import::copy(&*session.source, file, &folder, name, taken, &stop, &mut |bytes| {
                                moved += bytes;
                                if last.elapsed() > Duration::from_millis(80) {
                                    last = Instant::now();
                                    tell(json!({
                                        "state": "running", "done": done, "moved": moved, "name": file.name,
                                    }));
                                }
                            })
                        }
                        Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
                    };
                    match result {
                        Ok(Some(copied)) => {
                            let path = match copied {
                                Copied::New(path) => {
                                    new += 1;
                                    path
                                }
                                Copied::Already(path) => {
                                    already += 1;
                                    path
                                }
                            };
                            copies.insert(*kind, path);
                            in_a_row = 0;
                        }
                        Ok(None) => {
                            ended = true;
                            break;
                        }
                        Err(e) => {
                            in_a_row += 1;
                            ended = in_a_row == 3 || e.kind() == io::ErrorKind::StorageFull;
                            failed.push(json!({ "name": file.name, "why": say(e) }));
                        }
                    }
                    done += 1;
                    moved = before + file.size;
                    if ended {
                        break;
                    }
                }
                if !copies.is_empty() {
                    let mut shots = session.shots.write().unwrap();
                    let shot = &mut shots[*n as usize];
                    let mut files = shot.imported.take().map(|i| i.files).unwrap_or_default();
                    files.extend(copies);
                    shot.imported = Some(Import { at: now(), files });
                    let _ = app.imports.lock().unwrap().set([shot.note(shot.imported.clone())]);
                    tell(
                        json!({ "state": "shot", "shot": shot_json(*n, shot), "done": done, "moved": moved }),
                    );
                }
                if ended {
                    break;
                }
            }
            *app.importing.lock().unwrap() = None;
            let stopped = stop.load(Ordering::Relaxed);
            tell(json!({
                "state": if stopped { "stopped" } else { "done" },
                "done": done, "moved": moved, "new": new, "already": already, "failed": failed,
                "left": total_files - done, "to": order.to,
            }));
        });
        Ok(json!({ "files": total_files, "bytes": total }))
    }

    /// A file dropped on the window or picked in a dialog: a photo with a
    /// recipe in it, or a file of recipes. Its start is enough.
    fn read_dropped(&self, args: &Value) -> Reply {
        let bytes = decode(&arg::<String>(args, "bytes")?)?;
        if let Some(recipes) = library::from_file(&bytes) {
            return Ok(json!({ "recipes": recipes }));
        }
        match photo::read_meta(&bytes[..]).map_err(say)? {
            Some(meta) => Ok(json!({ "photo": meta })),
            None => match std::str::from_utf8(&bytes) {
                Ok(text) => Ok(json!({ "text": recipe::parse_text(text) })),
                Err(_) => Err("This is not a photo or a recipe file.".into()),
            },
        }
    }

    /// Picks the photo every recipe is shown on.
    fn set_reference(&self, args: &Value) -> Reply {
        let path = self.dir.join("reference.jpg");
        let mut settings = self.settings.lock().unwrap();
        if args.get("shot").is_none_or(Value::is_null) {
            settings.has_reference = false;
            settings.reference = None;
        } else {
            let session = self.current(args)?;
            let n: u32 = arg(args, "shot")?;
            let meta = session.meta(n).map_err(say)?;
            let whole = session.full(n).map_err(say)?;
            let small = photo::shrink_jpeg(&whole, 1548).ok_or("This photo could not be read.")?;
            // Shrinking loses the note of how to turn it.
            store::write_whole(&path, &photo::upright(small, meta.orientation)).map_err(say)?;
            settings.has_reference = true;
            settings.reference = meta.recipe.as_ref().map(|r| r.look.clone());
        }
        store::write_json(&self.dir.join("settings.json"), &*settings).map_err(say)?;
        Ok(json!(&*settings))
    }

    /// Connects to a camera's Custom slots. Takes as long as it takes someone
    /// to accept a code on two screens.
    fn open_slots(&self) -> Reply {
        let control = Arc::new(Control::default());
        if let Some(old) = self.linking.lock().unwrap().replace(control.clone()) {
            old.stop();
        }
        *self.link.lock().unwrap() = None;
        let tell = |stage: Stage| {
            let mut event = json!(stage);
            event["type"] = json!("slots");
            (self.events)(event);
        };
        let link = if self.demo.lock().unwrap().is_some() {
            slots::fake::connect(&tell, &control)?
        } else {
            connect_radio(&tell, &control)?
        };
        let camera = slots::look_at(&*link)?;
        if control.stopped() {
            return Err(String::new());
        }
        *self.link.lock().unwrap() = Some(link);
        Ok(json!(camera))
    }

    /// Forgets what was marked and imported while trying the app out.
    fn forget_demo(&self, demo: &demo::Demo) -> Result<(), String> {
        let shots = shots::group(demo.camera().list(&|_| {}).map_err(say)?);
        let keys: Vec<String> = shots.iter().map(Shot::key).collect();
        self.marks.lock().unwrap().set(keys.iter().map(|k| (k.clone(), None))).map_err(say)?;
        self.imports.lock().unwrap().set(keys.into_iter().map(|k| (k, None))).map_err(say)
    }

    /// A picture by its address: `small/<session>/<shot>`,
    /// `full/<session>/<shot>`, `reference` or `sample/<number>`.
    pub fn picture(&self, path: &str) -> Option<Picture> {
        let mut parts = path.trim_matches('/').split('/');
        let kind = parts.next()?;
        let bytes = match kind {
            "small" | "full" => {
                let session = self.session(parts.next()?.parse().ok()?)?;
                let n = parts.next()?.parse().ok()?;
                let found = if kind == "small" { session.small(n) } else { session.full(n) };
                found.ok()?
            }
            "reference" => Arc::new(std::fs::read(self.dir.join("reference.jpg")).ok()?),
            "sample" => Arc::new(demo::sample(parts.next()?.parse().ok()?)?.to_vec()),
            _ => return None,
        };
        Some(Picture { mime: "image/jpeg", bytes })
    }
}

#[cfg(any(target_os = "macos", windows))]
fn connect_radio(tell: &dyn Fn(Stage), control: &Control) -> Result<Box<dyn Link>, String> {
    slots::radio::connect(tell, control)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn connect_radio(_: &dyn Fn(Stage), _: &Control) -> Result<Box<dyn Link>, String> {
    Err("Sending recipes works on macOS and Windows.".into())
}

/// Hands a file or folder to whatever the computer opens it with.
fn open_outside(path: &Path) -> Reply {
    let program = match std::env::consts::OS {
        "macos" => "open",
        "windows" => "explorer",
        _ => "xdg-open",
    };
    let mut child = std::process::Command::new(program).arg(path).spawn().map_err(say)?;
    // Not waited for: Explorer answers late, and with an error when all is well.
    std::thread::spawn(move || child.wait());
    Ok(Value::Null)
}

fn sources_json(sources: &[(Info, usize)]) -> Value {
    sources
        .iter()
        .map(|(info, pending)| {
            let mut v = json!(info);
            v["pending"] = json!(pending);
            v
        })
        .collect()
}

fn shot_json(n: u32, s: &Shot) -> Value {
    json!({
        "n": n,
        "folder": s.folder,
        "stem": s.stem,
        "internal": s.memory == Memory::Internal,
        "files": s.files.iter().map(|(k, f)| json!({
            "kind": k,
            "size": f.size,
            "imported": s.imported.as_ref().is_some_and(|i| i.files.contains_key(k)),
        })).collect::<Vec<_>>(),
        "size": s.size(),
        "taken": s.taken(),
        "mark": s.mark,
        "imported": s.imported.as_ref().map(|i| &i.at),
        "movie": s.file(FileKind::Movie).is_some() && s.files.len() == 1,
    })
}

fn decode(text: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| e.to_string())
}

fn size(bytes: u64) -> String {
    if bytes < 1_000_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.1} GB", bytes as f64 / 1e9)
    }
}

//! One opened source: its shots, what is known about each, and the pictures
//! asked for so far.

use super::shots::Shot;
use crate::photo::{self, Meta, Span};
use crate::source::{FileKind, Kind, Source, Within};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub struct Session {
    pub id: u32,
    pub source: Arc<dyn Source>,
    pub shots: RwLock<Vec<Shot>>,
    metas: RwLock<Vec<Option<Arc<Meta>>>>,
    small: Mutex<Recent<u32, Arc<Vec<u8>>>>,
    full: Mutex<Recent<u32, Arc<Vec<u8>>>>,
    /// Pictures someone is waiting to see. Reading ahead stops for them.
    wanted: AtomicUsize,
    closed: AtomicBool,
    /// Held for as long as the source is being read ahead.
    reading: Mutex<()>,
}

/// The long side of a small picture made here, for files with none inside.
const SMALL: usize = 720;

impl Session {
    pub fn new(id: u32, source: Arc<dyn Source>, shots: Vec<Shot>) -> Session {
        let count = shots.len();
        Session {
            id,
            source,
            shots: RwLock::new(shots),
            metas: RwLock::new(vec![None; count]),
            small: Mutex::new(Recent::new(96 * 1024 * 1024)),
            full: Mutex::new(Recent::new(256 * 1024 * 1024)),
            wanted: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
            reading: Mutex::new(()),
        }
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }

    /// Stops reading ahead, and returns once nothing is open any more. A card
    /// with an open file on it cannot be ejected.
    pub fn settle(&self) {
        self.close();
        drop(self.reading.lock().unwrap());
    }

    fn shot(&self, n: u32) -> io::Result<Shot> {
        self.shots
            .read()
            .unwrap()
            .get(n as usize)
            .filter(|s| !s.gone && !s.files.is_empty())
            .cloned()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    /// What the photo was taken with, read once.
    pub fn meta(&self, n: u32) -> io::Result<Arc<Meta>> {
        if let Some(Some(meta)) = self.metas.read().unwrap().get(n as usize) {
            return Ok(meta.clone());
        }
        let shot = self.shot(n)?;
        let main = shot.main();
        let meta = if shot.files[0].0 == FileKind::Movie {
            None
        } else {
            photo::read_meta(Within { source: &*self.source, file: main })?
        };
        let meta = Arc::new(meta.unwrap_or(Meta { orientation: 1, ..Meta::default() }));
        self.metas.write().unwrap()[n as usize] = Some(meta.clone());
        Ok(meta)
    }

    /// Forgets what was read of a shot, for when the file it is shown by has
    /// become another.
    pub fn forget(&self, n: u32) {
        self.metas.write().unwrap()[n as usize] = None;
        self.small.lock().unwrap().forget(&n);
        self.full.lock().unwrap().forget(&n);
    }

    fn part(&self, shot: &Shot, span: Span) -> io::Result<Vec<u8>> {
        self.source.read_fully(shot.main(), span.at, span.length)
    }

    /// The picture for the contact sheet.
    pub fn small(&self, n: u32) -> io::Result<Arc<Vec<u8>>> {
        if let Some(found) = self.small.lock().unwrap().get(&n) {
            return Ok(found);
        }
        let _asking = Asking::new(&self.wanted);
        let shot = self.shot(n)?;
        let (kind, main) = &shot.files[0];
        if *kind == FileKind::Movie {
            let picture = self.source.thumbnail(main)?.ok_or(io::ErrorKind::NotFound)?;
            return Ok(self.keep_small(n, picture));
        }
        let meta = self.meta(n)?;
        let is_jpeg = |b: &Vec<u8>| b.starts_with(&[0xFF, 0xD8]);
        let inside = match meta.preview {
            Some(span) => Some(self.part(&shot, span)?).filter(is_jpeg),
            None => None,
        };
        let picture = match inside {
            Some(preview) => photo::upright(preview, meta.orientation),
            None => {
                let whole = self.full(n)?;
                photo::shrink_jpeg(&whole, SMALL)
                    .map(|p| photo::upright(p, meta.orientation))
                    .ok_or(io::ErrorKind::InvalidData)?
            }
        };
        Ok(self.keep_small(n, picture))
    }

    fn keep_small(&self, n: u32, picture: Vec<u8>) -> Arc<Vec<u8>> {
        let picture = Arc::new(picture);
        self.small.lock().unwrap().put(n, picture.clone(), picture.len());
        picture
    }

    /// The finished photo at its full size: the JPEG, or the one inside a raw
    /// file.
    pub fn full(&self, n: u32) -> io::Result<Arc<Vec<u8>>> {
        if let Some(found) = self.full.lock().unwrap().get(&n) {
            return Ok(found);
        }
        let _asking = Asking::new(&self.wanted);
        let shot = self.shot(n)?;
        let (kind, main) = &shot.files[0];
        let picture = match kind {
            FileKind::Jpeg => self.source.read_fully(main, 0, main.size)?,
            FileKind::Raw => {
                let meta = self.meta(n)?;
                let span = meta.developed.or(meta.preview).ok_or(io::ErrorKind::NotFound)?;
                photo::upright(self.part(&shot, span)?, meta.orientation)
            }
            FileKind::Movie => return Err(io::ErrorKind::NotFound.into()),
        };
        let picture = Arc::new(picture);
        self.full.lock().unwrap().put(n, picture.clone(), picture.len());
        Ok(picture)
    }

    /// Reads every shot's metadata, handing it over in batches. Returns when
    /// all of it is read or the session is closed.
    pub fn read_ahead(self: &Arc<Self>, hand_over: &(dyn Fn(Vec<(u32, Arc<Meta>)>) + Sync)) {
        let _reading = self.reading.lock().unwrap();
        let count = self.shots.read().unwrap().len() as u32;
        let next = AtomicU32::new(0);
        // A camera answers one question at a time. A card reader is quicker
        // with a few at once.
        let hands = if self.source.info().kind == Kind::Camera { 1 } else { 4 };
        std::thread::scope(|scope| {
            for _ in 0..hands {
                scope.spawn(|| {
                    let mut batch = Vec::new();
                    let mut since = Instant::now();
                    loop {
                        while self.wanted.load(Ordering::Relaxed) > 0 {
                            std::thread::sleep(Duration::from_millis(4));
                        }
                        // The newest shots first: that is where people look.
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        if at >= count || self.closed.load(Ordering::Relaxed) {
                            break;
                        }
                        let n = count - 1 - at;
                        if let Ok(meta) = self.meta(n) {
                            batch.push((n, meta));
                        }
                        if since.elapsed() > Duration::from_millis(150) {
                            hand_over(std::mem::take(&mut batch));
                            since = Instant::now();
                        }
                    }
                    if !batch.is_empty() && !self.closed.load(Ordering::Relaxed) {
                        hand_over(batch);
                    }
                });
            }
        });
    }
}

struct Asking<'a>(&'a AtomicUsize);

impl<'a> Asking<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::Relaxed);
        Asking(count)
    }
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Keeps what was used last, up to a number of bytes.
struct Recent<K, V> {
    limit: usize,
    held: usize,
    values: HashMap<K, (V, usize)>,
    order: VecDeque<K>,
}

impl<K: Eq + Hash + Copy, V: Clone> Recent<K, V> {
    fn new(limit: usize) -> Self {
        Recent { limit, held: 0, values: HashMap::new(), order: VecDeque::new() }
    }

    fn get(&mut self, key: &K) -> Option<V> {
        let value = self.values.get(key)?.0.clone();
        self.order.retain(|k| k != key);
        self.order.push_back(*key);
        Some(value)
    }

    fn forget(&mut self, key: &K) {
        if let Some((_, size)) = self.values.remove(key) {
            self.held -= size;
            self.order.retain(|k| k != key);
        }
    }

    fn put(&mut self, key: K, value: V, size: usize) {
        if let Some((_, old)) = self.values.insert(key, (value, size)) {
            self.held -= old;
            self.order.retain(|k| *k != key);
        }
        self.held += size;
        self.order.push_back(key);
        // The newest is kept even when it is larger than the limit by itself.
        while self.held > self.limit && self.order.len() > 1 {
            let oldest = self.order.pop_front().expect("more than one");
            if let Some((_, size)) = self.values.remove(&oldest) {
                self.held -= size;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_things_are_kept_and_old_ones_let_go() {
        let mut r = Recent::new(10);
        r.put('a', 1, 4);
        r.put('b', 2, 4);
        assert_eq!(r.get(&'a'), Some(1));
        r.put('c', 3, 4);
        assert_eq!((r.get(&'a'), r.get(&'b'), r.get(&'c')), (Some(1), None, Some(3)));
        r.put('d', 4, 100);
        assert_eq!((r.get(&'c'), r.get(&'d'), r.held), (None, Some(4), 100));
        r.forget(&'d');
        r.forget(&'d');
        assert_eq!((r.get(&'d'), r.held, r.order.len()), (None, 0, 0));
    }
}

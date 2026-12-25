//! Reading the files a GR writes: what a photo was taken with, which recipe
//! it was developed with, and the small pictures already inside it.
//!
//! Nothing here loads a whole photo. A 15 MB JPEG or a 30 MB DNG gives up
//! everything below from a few blocks near its start, which is what makes
//! browsing a camera over a cable quick.

mod jpeg;
mod makernote;
mod meta;
mod shrink;
mod tiff;
pub mod write;

pub use jpeg::{size_of as jpeg_size, upright};
pub use meta::{read as read_meta, Meta, Span};
pub use shrink::{moments_later, shrink_jpeg};

use std::collections::BTreeMap;
use std::io;

/// Random access to a file, whether it is on a disk or inside a camera.
pub trait Bytes {
    fn len(&self) -> u64;
    /// Up to `len` bytes from `offset`; fewer only at the end of the file.
    fn read_at(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>>;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Bytes for &[u8] {
    fn len(&self) -> u64 {
        <[u8]>::len(self) as u64
    }
    fn read_at(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let start = (offset as usize).min(<[u8]>::len(self));
        let end = start.saturating_add(len).min(<[u8]>::len(self));
        Ok(self[start..end].to_vec())
    }
}

/// Keeps the blocks already read, so that following a file's many small
/// pointers costs a handful of reads and not hundreds.
pub struct Blocks<B: Bytes> {
    inner: B,
    blocks: BTreeMap<u64, Vec<u8>>,
}

/// Large enough that a GR JPEG's whole header arrives in one read.
const BLOCK: u64 = 128 * 1024;

impl<B: Bytes> Blocks<B> {
    pub fn new(inner: B) -> Self {
        Blocks { inner, blocks: BTreeMap::new() }
    }

    fn block(&mut self, number: u64) -> io::Result<&[u8]> {
        if !self.blocks.contains_key(&number) {
            let bytes = self.inner.read_at(number * BLOCK, BLOCK as usize)?;
            self.blocks.insert(number, bytes);
        }
        Ok(&self.blocks[&number])
    }
}

impl<B: Bytes> Bytes for Blocks<B> {
    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn read_at(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        // Something large, such as a preview, is read in one go.
        if len as u64 > BLOCK {
            return self.inner.read_at(offset, len);
        }
        let end = offset.saturating_add(len as u64).min(self.len());
        let mut out = Vec::with_capacity(len);
        let mut at = offset;
        while at < end {
            let number = at / BLOCK;
            let from = (at % BLOCK) as usize;
            let block = self.block(number)?;
            if from >= block.len() {
                break;
            }
            let take = ((end - at) as usize).min(block.len() - from);
            out.extend_from_slice(&block[from..from + take]);
            at += take as u64;
        }
        Ok(out)
    }
}

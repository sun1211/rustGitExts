//! A measuring tool, never in a shipped program (feature `alloc-trace`): an allocator that counts.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

/// What a block of `bytes` takes. glibc puts 8 bytes before each block, rounds up to 16 and gives no less than 32: with a dozen small texts
/// for each commit that is a sixth of the whole. Elsewhere the bytes asked for are counted.
fn taken(bytes: usize) -> usize {
    if cfg!(all(target_os = "linux", target_env = "gnu")) {
        (bytes + 8).next_multiple_of(16).max(32)
    } else {
        bytes
    }
}

/// The system's allocator with a count of the bytes in use, for tests that hold a memory budget (RES-L1).
#[derive(Default)]
pub struct AllocCount {
    live: AtomicIsize,
}

impl AllocCount {
    pub const fn new() -> Self {
        AllocCount {
            live: AtomicIsize::new(0),
        }
    }

    /// The bytes in use, of all threads.
    pub fn live_bytes(&self) -> isize {
        self.live.load(Ordering::Relaxed)
    }

    fn add(&self, bytes: usize) {
        self.live.fetch_add(taken(bytes) as isize, Ordering::Relaxed);
    }

    fn remove(&self, bytes: usize) {
        self.live.fetch_sub(taken(bytes) as isize, Ordering::Relaxed);
    }
}

// SAFETY: every call goes to `System` with the caller's own arguments; the count neither touches the block nor changes what is returned.
unsafe impl GlobalAlloc for AllocCount {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.add(layout.size());
        // SAFETY: the caller keeps `GlobalAlloc::alloc`'s rules, which are the same for `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        self.remove(layout.size());
        self.add(size);
        // SAFETY: as in `alloc`; the block came from `System`.
        unsafe { System.realloc(block, layout, size) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        self.remove(layout.size());
        // SAFETY: as in `alloc`; the block came from `System`.
        unsafe { System.dealloc(block, layout) }
    }
}

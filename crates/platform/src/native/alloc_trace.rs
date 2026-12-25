//! A measuring tool, never in a shipped program (feature `alloc-trace`, RES-M4): an allocator that writes down who asks for a large block.
//!
//! One line in `GITEXT_ALLOC_TRACE_FILE` for each block of 1 MiB or more: `<bytes> <slide> <address>,<address>,… <thread>`. The addresses are
//! the callers, innermost first; `atos -o <program> -s <slide> <address>…` gives their names.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::{c_int, c_void};
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;

const LARGE: usize = 1 << 20;
const FRAMES: usize = 48;

extern "C" {
    fn backtrace(frames: *mut *mut c_void, count: c_int) -> c_int;
    fn _dyld_get_image_vmaddr_slide(image: u32) -> isize;
}

thread_local! {
    /// This thread is writing a line: what that allocates is not traced.
    static WRITING: Cell<bool> = const { Cell::new(false) };
}

/// The system's allocator with a look at every large block.
#[derive(Default)]
pub struct AllocTrace {
    file: OnceLock<Option<File>>,
}

impl AllocTrace {
    pub const fn new() -> Self {
        AllocTrace {
            file: OnceLock::new(),
        }
    }

    /// Writes the line of one block; a block that cannot be written down is left out, the program goes on.
    fn log(&self, bytes: usize) {
        if bytes < LARGE {
            return;
        }
        // 1. Not for what the writing itself allocates, and not on a thread that is ending (its flag is gone).
        let begun = WRITING.try_with(|writing| !writing.replace(true));
        if begun != Ok(true) {
            return;
        }
        self.write(bytes);
        let _ = WRITING.try_with(|writing| writing.set(false));
    }

    fn write(&self, bytes: usize) {
        // 2. The callers first, before anything else changes the stack.
        let mut frames = [std::ptr::null_mut::<c_void>(); FRAMES];
        // SAFETY: the array has room for the count that is passed, and the call writes no more than that.
        let found = unsafe { backtrace(frames.as_mut_ptr(), FRAMES as c_int) };
        // SAFETY: image 0 is the program itself and always there; the call only reads.
        let slide = unsafe { _dyld_get_image_vmaddr_slide(0) };
        let Some(mut file) = self.file().as_ref() else {
            return;
        };
        // 3. The line in one write, so lines of two threads do not mix.
        let mut line = format!("{bytes} {slide:#x} ");
        for (at, frame) in frames.iter().take(found.max(0) as usize).enumerate() {
            let comma = if at == 0 { "" } else { "," };
            let _ = write!(line, "{comma}{:p}", *frame);
        }
        let _ = writeln!(line, " {}", std::thread::current().name().unwrap_or("-"));
        let _ = file.write_all(line.as_bytes());
    }

    /// The file named by `GITEXT_ALLOC_TRACE_FILE`, opened once; without the variable nothing is written.
    fn file(&self) -> &Option<File> {
        self.file.get_or_init(|| {
            let path = PathBuf::from(std::env::var_os("GITEXT_ALLOC_TRACE_FILE")?);
            File::options().create(true).append(true).open(path).ok()
        })
    }
}

// SAFETY: every call goes to `System` with the caller's own arguments; the log neither touches the block nor changes what is returned.
unsafe impl GlobalAlloc for AllocTrace {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.log(layout.size());
        // SAFETY: the caller keeps `GlobalAlloc::alloc`'s rules, which are the same for `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        self.log(layout.size());
        // SAFETY: as in `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // A list that grows gets its large block here.
        self.log(size);
        // SAFETY: as in `alloc`; the block came from `System`.
        unsafe { System.realloc(block, layout, size) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: as in `alloc`; the block came from `System`.
        unsafe { System.dealloc(block, layout) }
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

    /// The bytes asked for and not given back yet, of all threads.
    pub fn live_bytes(&self) -> isize {
        self.live.load(Ordering::Relaxed)
    }

    fn add(&self, bytes: usize) {
        self.live.fetch_add(bytes as isize, Ordering::Relaxed);
    }

    fn remove(&self, bytes: usize) {
        self.live.fetch_sub(bytes as isize, Ordering::Relaxed);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines written while one block of `bytes` is made and freed.
    fn lines(bytes: usize) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trace.txt");
        let trace = AllocTrace::new();
        trace.file.set(Some(File::create(&path).unwrap())).unwrap();
        let layout = Layout::from_size_align(bytes, 8).unwrap();
        // SAFETY: the size is not zero, and the block is freed with the layout it was made with.
        unsafe {
            let block = trace.alloc(layout);
            assert!(!block.is_null());
            trace.dealloc(block, layout);
        }
        let text = std::fs::read_to_string(&path).unwrap();
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn logs_one_line_for_a_3_mib_allocation() {
        let lines = lines(3 << 20);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let words: Vec<&str> = lines[0].splitn(4, ' ').collect();
        assert_eq!(words[0], "3145728");
        assert!(words[1].starts_with("0x"), "{lines:?}");
        // The addresses are those of the callers: this test is among them.
        let names = std::process::Command::new("atos")
            .arg("-o")
            .arg(std::env::current_exe().unwrap())
            .args(["-s", words[1]])
            .args(words[2].split(','))
            .output()
            .unwrap();
        let names = String::from_utf8_lossy(&names.stdout).into_owned();
        assert!(names.contains("logs_one_line_for_a_3_mib_allocation"), "{names}");
        assert!(words[3].contains("logs_one_line"), "the thread: {lines:?}");
    }

    #[test]
    fn ignores_a_900_kib_allocation() {
        assert_eq!(lines(900 << 10), Vec::<String>::new());
    }
}

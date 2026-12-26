//! Memory that was freed goes back to the system. Only glibc has to be asked for it.

/// One store of memory for all threads. Without it glibc gives every thread its own (32 after a long session), and what the threads leave
/// behind between blocks in use cannot be returned. Called once, before the first thread starts.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn share_one_store() {}

/// One store of memory for all threads. Without it glibc gives every thread its own (32 after a long session), and what the threads leave
/// behind between blocks in use cannot be returned. Called once, before the first thread starts.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(unsafe_code)]
pub fn share_one_store() {
    extern "C" {
        /// `mallopt(3)`.
        fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
    }
    /// From `<malloc.h>`.
    const M_ARENA_MAX: std::ffi::c_int = -8;
    // SAFETY: it takes two numbers and no pointer. A refusal (0) leaves the default, which only costs memory.
    unsafe {
        mallopt(M_ARENA_MAX, 1);
    }
}

/// Asks the C library to give back the memory it keeps after it was freed. glibc has a store for each thread and returns only the end of each,
/// so after a long session most of the process could be free memory. macOS and Windows do this by themselves.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub fn return_free_memory() {}

/// Asks the C library to give back the memory it keeps after it was freed. glibc has a store for each thread and returns only the end of each,
/// so after a long session most of the process could be free memory. Takes some milliseconds: not for the window's thread.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(unsafe_code)]
pub fn return_free_memory() {
    extern "C" {
        /// `malloc_trim(3)`.
        fn malloc_trim(pad: usize) -> std::ffi::c_int;
    }
    // SAFETY: it may be called at any time from any thread, takes no pointer and leaves every block in use where it is. The answer says
    // only whether anything was given back.
    unsafe {
        malloc_trim(0);
    }
}

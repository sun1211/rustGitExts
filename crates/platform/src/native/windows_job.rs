//! A Windows Job Object around one child process: ending the job ends the child and everything it started
//! (`git.exe` starts `sh`, `ssh`, a credential helper), which `Child::kill` does not.

#![allow(unsafe_code)]

use std::os::windows::io::AsRawHandle;
use std::process::Child;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};

/// The job of one running child. Closing it does not end anything, so a helper git leaves running on purpose survives.
pub(crate) struct Job(HANDLE);

impl Job {
    /// Puts `child` into a new job; `None` when Windows refuses, and then only the child itself can be ended.
    /// A process the child starts before this call is outside the job: git has not started any that early.
    pub(crate) fn of(child: &Child) -> Option<Self> {
        // SAFETY: both pointers may be null (default security, no name); the result is checked below.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return None;
        }
        let job = Self(handle);
        // SAFETY: `handle` is the job just made and `child` owns a live process handle for as long as it is borrowed.
        let assigned = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) };
        (assigned != 0).then_some(job)
    }

    /// Ends every process in the job.
    pub(crate) fn terminate(&self) {
        // SAFETY: the handle is open until `drop`. A job whose processes have all ended is not an error.
        unsafe { TerminateJobObject(self.0, 1) };
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle was made by `of` and is closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

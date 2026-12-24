//! Keeps the local model servers from outliving Onda, and from waiting behind other programs.
//!
//! A server that stays behind is worse than a memory leak. It keeps its gigabytes of video memory,
//! which slows down every later dictation, and it keeps listening on the port of its successor.
//! Windows lets several of them share one port, so an old server may answer instead of the new one.

use std::path::{Path, PathBuf};
use std::process::Child;
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const SERVER_NAMES: [&str; 2] = ["whisper-server", "llama-server"];

#[cfg(target_os = "windows")]
pub const ABOVE_NORMAL_PRIORITY: u32 = 0x8000;

/// Lets Onda itself go before other programs when every core is busy. It is idle nearly all the
/// time; when it is not, somebody is waiting for a text. Programs it starts are not affected.
pub fn put_app_first() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn SetPriorityClass(process: *mut std::ffi::c_void, class: u32) -> i32;
        }
        // SAFETY: the handle of the current process is always valid and needs no closing.
        if unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY) } == 0 {
            eprintln!("[onda-engine] could not raise the priority");
        }
    }
}

/// Makes the operating system end `child` together with Onda, even when Onda crashes or an
/// installer closes it. Only Windows can do this; elsewhere `stop_orphans` cleans up later.
pub fn tie_to_app(child: &Child) {
    #[cfg(target_os = "windows")]
    {
        use std::sync::OnceLock;
        // Never dropped on purpose: Windows closes it when Onda ends, however that happens.
        static JOB: OnceLock<Option<job::Job>> = OnceLock::new();
        let tied = JOB
            .get_or_init(job::Job::new)
            .as_ref()
            .is_some_and(|job| job.add(child));
        if !tied {
            eprintln!("[onda-engine] server {} is not tied to Onda", child.id());
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = child;
}

/// Ends servers from `dirs` whose Onda is gone. Servers of another running Onda and servers the
/// user started from somewhere else are left alone. Returns how many were ended.
pub fn stop_orphans(dirs: &[PathBuf]) -> usize {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::new().with_exe(UpdateKind::Always),
    );
    system
        .processes()
        .values()
        .filter(|p| p.exe().is_some_and(|exe| is_our_server(exe, dirs)))
        .filter(|p| {
            let parent = p.parent().and_then(|pid| system.process(pid));
            is_orphan(p.parent(), parent.map(Process::start_time), p.start_time())
        })
        .filter(|p| p.kill())
        .count()
}

fn is_our_server(exe: &Path, dirs: &[PathBuf]) -> bool {
    exe.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|name| SERVER_NAMES.contains(&name))
        && dirs.iter().any(|dir| exe.starts_with(dir))
}

/// `parent_started` is `None` when no process with the parent's number exists.
fn is_orphan(parent: Option<Pid>, parent_started: Option<u64>, started: u64) -> bool {
    // macOS and Linux hand orphans over to process 1.
    if cfg!(unix) && parent == Some(Pid::from_u32(1)) {
        return true;
    }
    match parent_started {
        None => true,
        // The number of the dead parent was given to a newer program.
        Some(parent_started) => parent_started > started,
    }
}

#[cfg(target_os = "windows")]
mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    const EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const KILL_ON_JOB_CLOSE: u32 = 0x2000;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        per_process_user_time: i64,
        per_job_user_time: i64,
        flags: u32,
        min_working_set: usize,
        max_working_set: usize,
        active_processes: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io_counters: [u64; 6],
        process_memory: usize,
        job_memory: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            job: *mut c_void,
            class: i32,
            info: *const c_void,
            length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    /// A group of processes that ends when the last handle to it is closed.
    pub struct Job(*mut c_void);

    // SAFETY: a job handle may be used from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> Option<Self> {
            let limits = ExtendedLimits {
                basic: BasicLimits {
                    flags: KILL_ON_JOB_CLOSE,
                    ..Default::default()
                },
                ..Default::default()
            };
            // SAFETY: both pointers may be null, and `limits` has the layout and size that belong
            // to EXTENDED_LIMIT_INFORMATION.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let job = Self(handle);
                let done = SetInformationJobObject(
                    handle,
                    EXTENDED_LIMIT_INFORMATION,
                    std::ptr::addr_of!(limits).cast(),
                    std::mem::size_of::<ExtendedLimits>() as u32,
                );
                (done != 0).then_some(job)
            }
        }

        pub fn add(&self, child: &Child) -> bool {
            // SAFETY: both handles are valid as long as `self` and `child` exist.
            unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle().cast()) != 0 }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle belongs to this value and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_servers_from_our_folders_count() {
        let dirs = [PathBuf::from("/data/onda/engines")];
        let ours = |p: &str| is_our_server(Path::new(p), &dirs);
        assert!(ours("/data/onda/engines/whisper/Release/whisper-server.exe"));
        assert!(ours("/data/onda/engines/llama/llama-server"));
        assert!(!ours("/opt/homebrew/bin/llama-server"), "started by the user");
        assert!(!ours("/data/onda/engines/llama/llama-bench"));
    }

    #[test]
    fn a_server_is_an_orphan_once_its_parent_is_gone() {
        let parent = Some(Pid::from_u32(4711));
        assert!(!is_orphan(parent, Some(100), 105), "Onda still runs");
        assert!(is_orphan(parent, None, 105), "Onda is gone");
        assert!(is_orphan(parent, Some(900), 105), "the number was reused");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn closing_the_job_ends_the_server() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let job = job::Job::new().expect("job");
        assert!(job.add(&child));
        assert!(child.try_wait().unwrap().is_none(), "still running");
        drop(job);
        let started = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(started.elapsed().as_secs() < 5, "survived the job");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

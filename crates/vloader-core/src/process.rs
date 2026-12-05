use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, OnceLock};

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{OpenProcess, PROCESS_ALL_ACCESS};

pub struct JobObjectGuard {
    #[cfg(windows)]
    handle: isize,
}

impl JobObjectGuard {
    pub fn global() -> &'static Arc<JobObjectGuard> {
        static GLOBAL: OnceLock<Arc<JobObjectGuard>> = OnceLock::new();
        GLOBAL.get_or_init(|| Arc::new(Self::new()))
    }

    fn new() -> Self {
        #[cfg(windows)]
        unsafe {
            let handle = CreateJobObjectW(None, None).unwrap_or(HANDLE::default());
            if !handle.is_invalid() {
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let _ = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
            }
            Self {
                handle: handle.0 as isize,
            }
        }
        #[cfg(not(windows))]
        Self {}
    }

    pub fn assign_pid(&self, pid: u32) {
        #[cfg(windows)]
        unsafe {
            let job = HANDLE(self.handle as *mut std::ffi::c_void);
            if job.is_invalid() {
                return;
            }
            if let Ok(proc_handle) = OpenProcess(PROCESS_ALL_ACCESS, false, pid) {
                let _ = AssignProcessToJobObject(job, proc_handle);
                let _ = CloseHandle(proc_handle);
            }
        }
        #[cfg(not(windows))]
        let _ = pid;
    }

    pub fn assign_child(&self, child: &tokio::process::Child) {
        if let Some(pid) = child.id() {
            self.assign_pid(pid);
        }
    }
}

#[cfg(windows)]
impl Drop for JobObjectGuard {
    fn drop(&mut self) {
        unsafe {
            let h = HANDLE(self.handle as *mut std::ffi::c_void);
            if !h.is_invalid() {
                let _ = CloseHandle(h);
            }
        }
    }
}

pub fn spawn_hidden_command(program: &Path) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW = 0x08000000
        cmd.creation_flags(0x08000000);
    }
    cmd
}

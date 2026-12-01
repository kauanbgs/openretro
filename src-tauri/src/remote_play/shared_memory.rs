//! The runtime's shared memory, as a mapped view: a named file mapping on
//! Windows (`Local\Name-<pid>`), a POSIX shared memory object on Linux
//! (`/dev/shm/Name-<pid>`, see the runtime's 0011 patch).
use std::ffi::c_void;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
    fn MapViewOfFile(
        mapping: *mut c_void,
        access: u32,
        high: u32,
        low: u32,
        size: usize,
    ) -> *mut c_void;
    fn UnmapViewOfFile(view: *const c_void) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetTickCount() -> u32;
}

pub struct View {
    view: *mut u8,
    #[cfg(windows)]
    handle: *mut c_void,
    #[cfg(not(windows))]
    length: usize,
}

// The view is plain memory; readers synchronize through the runtime's sequence.
unsafe impl Send for View {}

impl View {
    /// Maps the runtime's `name` (such as "OpenRetroFrames") for process
    /// `pid`. `size` is the least the mapping must hold; `write` also allows
    /// writing (the frames' `wanted` stamp).
    pub fn open(name: &str, pid: u32, size: usize, write: bool) -> Option<Self> {
        #[cfg(windows)]
        unsafe {
            const FILE_MAP_WRITE: u32 = 2;
            const FILE_MAP_READ: u32 = 4;
            let access = if write { FILE_MAP_READ | FILE_MAP_WRITE } else { FILE_MAP_READ };
            let name: Vec<u16> =
                format!("Local\\{name}-{pid}").encode_utf16().chain(Some(0)).collect();
            let handle = OpenFileMappingW(access, 0, name.as_ptr());
            if handle.is_null() {
                return None;
            }
            // An explicit size makes Windows reject a mapping shorter than the protocol.
            let view = MapViewOfFile(handle, access, 0, 0, size) as *mut u8;
            if view.is_null() {
                CloseHandle(handle);
                return None;
            }
            Some(Self { view, handle })
        }
        #[cfg(not(windows))]
        unsafe {
            let path = std::ffi::CString::new(format!("/{name}-{pid}")).ok()?;
            let flags = if write { libc::O_RDWR } else { libc::O_RDONLY };
            let fd = libc::shm_open(path.as_ptr(), flags, 0);
            if fd < 0 {
                return None;
            }
            let mut stat: libc::stat = std::mem::zeroed();
            let length = if libc::fstat(fd, &mut stat) == 0 { stat.st_size as usize } else { 0 };
            if length < size.max(1) {
                libc::close(fd);
                return None;
            }
            let protection =
                if write { libc::PROT_READ | libc::PROT_WRITE } else { libc::PROT_READ };
            let view = libc::mmap(std::ptr::null_mut(), length, protection, libc::MAP_SHARED, fd, 0);
            libc::close(fd);
            if view == libc::MAP_FAILED {
                return None;
            }
            Some(Self { view: view as *mut u8, length })
        }
    }

    pub fn as_ptr(&self) -> *mut u8 {
        self.view
    }
}

impl Drop for View {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            UnmapViewOfFile(self.view as *const c_void);
            CloseHandle(self.handle);
        }
        #[cfg(not(windows))]
        unsafe {
            libc::munmap(self.view as *mut c_void, self.length);
        }
    }
}

/// The millisecond clock the runtime compares `wanted` with: GetTickCount on
/// Windows, CLOCK_MONOTONIC on Linux. Both are system-wide.
pub fn tick_ms() -> u32 {
    #[cfg(windows)]
    unsafe {
        GetTickCount()
    }
    #[cfg(not(windows))]
    unsafe {
        let mut now: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now);
        (now.tv_sec as u64 * 1000 + now.tv_nsec as u64 / 1_000_000) as u32
    }
}

/// Removes names left by runtimes that ended without OpenRetro seeing it
/// (OpenRetro itself was closed or crashed mid-game).
pub fn forget_stale() {
    #[cfg(target_os = "linux")]
    for entry in std::fs::read_dir("/dev/shm").into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let pid = ["OpenRetroFrames-", "OpenRetroAudio-"]
            .iter()
            .find_map(|prefix| name.strip_prefix(prefix))
            .and_then(|pid| pid.parse::<u32>().ok());
        if let Some(pid) = pid.filter(|pid| !std::path::Path::new(&format!("/proc/{pid}")).exists()) {
            forget(pid);
        }
    }
}

/// Removes a finished runtime's shared memory names. Windows frees its named
/// mappings with the process; Linux keeps them in /dev/shm until unlinked.
pub fn forget(pid: u32) {
    #[cfg(not(windows))]
    for name in ["OpenRetroFrames", "OpenRetroAudio"] {
        if let Ok(path) = std::ffi::CString::new(format!("/{name}-{pid}")) {
            unsafe {
                libc::shm_unlink(path.as_ptr());
            }
        }
    }
    #[cfg(windows)]
    let _ = pid;
}

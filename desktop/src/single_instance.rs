use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[cfg(windows)]
use std::ffi::c_void;

pub const DEFAULT_MUTEX_NAME: &str = "Local\\KSMxTech_OrbitalDrop_SingleInstance";
pub const DEFAULT_WAKE_EVENT_NAME: &str = "Local\\KSMxTech_OrbitalDrop_WakeWindow";

/// Result of attempting to acquire the single-instance desktop lock.
pub enum AcquireOutcome {
    Primary(SingleInstanceGuard),
    SignaledExisting,
}

/// Holds the active single-instance mutex and cleans up instance metadata on drop.
pub struct SingleInstanceGuard {
    info_path: PathBuf,
    pid: u32,
    wake_event_name: String,
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    mutex_handle: isize,
    #[cfg(windows)]
    wake_event_handle: isize,
}

impl SingleInstanceGuard {
    /// Persists the primary window's HWND so subsequent launches can restore it immediately.
    pub fn record_hwnd(&self, hwnd: isize) {
        if let Some(parent) = self.info_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&self.info_path, format_instance_info(self.pid, hwnd));
    }

    /// Spawns a zero-spin OS waiter that triggers `on_wake` whenever a second launch signals us.
    pub fn start_wake_listener<F>(&self, on_wake: F)
    where
        F: Fn() + Send + 'static,
    {
        #[cfg(windows)]
        {
            let event_name = self.wake_event_name.clone();
            let stop = Arc::clone(&self.stop_flag);
            std::thread::spawn(move || unsafe {
                let wide = to_wide(&event_name);
                let handle = win32::OpenEventW(win32::SYNCHRONIZE, 0, wide.as_ptr());
                if handle.is_null() {
                    return;
                }
                while !stop.load(Ordering::Relaxed) {
                    let wait = win32::WaitForSingleObject(handle, win32::INFINITE);
                    if stop.load(Ordering::Relaxed) || wait != win32::WAIT_OBJECT_0 {
                        break;
                    }
                    on_wake();
                }
                let _ = win32::CloseHandle(handle);
            });
        }
        #[cfg(not(windows))]
        {
            let _ = (&self.wake_event_name, &self.stop_flag, on_wake);
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Ok(raw) = fs::read_to_string(&self.info_path) {
            if let Some((recorded_pid, _)) = parse_instance_info(&raw) {
                if recorded_pid == self.pid {
                    let _ = fs::remove_file(&self.info_path);
                }
            }
        }
        #[cfg(windows)]
        unsafe {
            if self.wake_event_handle != 0 {
                let h = self.wake_event_handle as *mut c_void;
                let _ = win32::SetEvent(h);
                let _ = win32::CloseHandle(h);
                self.wake_event_handle = 0;
            }
            if self.mutex_handle != 0 {
                let _ = win32::CloseHandle(self.mutex_handle as *mut c_void);
                self.mutex_handle = 0;
            }
        }
    }
}

pub fn default_info_path() -> PathBuf {
    let appdata = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    appdata.join("OrbitalDrop").join("instance.info")
}

pub fn acquire_or_wake() -> AcquireOutcome {
    acquire_or_wake_with(
        default_info_path(),
        DEFAULT_MUTEX_NAME,
        DEFAULT_WAKE_EVENT_NAME,
    )
}

pub fn acquire_or_wake_with(
    info_path: PathBuf,
    mutex_name: &str,
    wake_event_name: &str,
) -> AcquireOutcome {
    #[cfg(windows)]
    unsafe {
        let mutex_wide = to_wide(mutex_name);
        let mutex = win32::CreateMutexW(std::ptr::null(), 0, mutex_wide.as_ptr());
        let err = win32::GetLastError();

        if !mutex.is_null() && err == win32::ERROR_ALREADY_EXISTS {
            let _ = win32::CloseHandle(mutex);
            wake_existing_instance(&info_path, wake_event_name);
            return AcquireOutcome::SignaledExisting;
        }

        let wake_wide = to_wide(wake_event_name);
        let wake_ev = win32::CreateEventW(std::ptr::null(), 0, 0, wake_wide.as_ptr());
        let guard = SingleInstanceGuard {
            info_path,
            pid: std::process::id(),
            wake_event_name: wake_event_name.to_string(),
            stop_flag: Arc::new(AtomicBool::new(false)),
            mutex_handle: mutex as isize,
            wake_event_handle: wake_ev as isize,
        };
        guard.record_hwnd(0);
        AcquireOutcome::Primary(guard)
    }

    #[cfg(not(windows))]
    {
        let _ = (info_path, mutex_name, wake_event_name);
        AcquireOutcome::Primary(SingleInstanceGuard {
            info_path,
            pid: std::process::id(),
            wake_event_name: wake_event_name.to_string(),
            stop_flag: Arc::new(AtomicBool::new(false)),
        })
    }
}

pub fn bring_hwnd_to_front(hwnd: isize) {
    #[cfg(windows)]
    unsafe {
        if hwnd == 0 || win32::IsWindow(hwnd) == 0 {
            return;
        }
        let _ = win32::ShowWindow(hwnd, win32::SW_SHOW);
        let _ = win32::ShowWindow(hwnd, win32::SW_RESTORE);
        let _ = win32::SetWindowPos(
            hwnd,
            win32::HWND_TOP,
            0,
            0,
            0,
            0,
            win32::SWP_NOMOVE | win32::SWP_NOSIZE | win32::SWP_SHOWWINDOW,
        );
        let _ = win32::BringWindowToTop(hwnd);
        let _ = win32::SetForegroundWindow(hwnd);
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
}

pub fn format_instance_info(pid: u32, hwnd: isize) -> String {
    format!("{pid}:{hwnd}")
}

pub fn parse_instance_info(raw: &str) -> Option<(u32, isize)> {
    let mut parts = raw.trim().split(':');
    let pid = parts.next()?.parse::<u32>().ok()?;
    let hwnd = parts.next()?.parse::<isize>().ok()?;
    Some((pid, hwnd))
}

#[cfg(windows)]
unsafe fn wake_existing_instance(info_path: &Path, wake_event_name: &str) {
    if let Ok(raw) = fs::read_to_string(info_path) {
        if let Some((pid, hwnd)) = parse_instance_info(&raw) {
            let _ = win32::AllowSetForegroundWindow(pid);
            if hwnd != 0 {
                bring_hwnd_to_front(hwnd);
            }
        }
    } else {
        let _ = win32::AllowSetForegroundWindow(win32::ASFW_ANY);
    }

    let wake_wide = to_wide(wake_event_name);
    let handle = win32::OpenEventW(win32::EVENT_MODIFY_STATE, 0, wake_wide.as_ptr());
    if !handle.is_null() {
        let _ = win32::SetEvent(handle);
        let _ = win32::CloseHandle(handle);
    }
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    pub const ERROR_ALREADY_EXISTS: u32 = 183;
    pub const INFINITE: u32 = 0xFFFF_FFFF;
    pub const WAIT_OBJECT_0: u32 = 0;
    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    pub const EVENT_MODIFY_STATE: u32 = 0x0002;
    pub const SW_SHOW: i32 = 5;
    pub const SW_RESTORE: i32 = 9;
    pub const HWND_TOP: isize = 0;
    pub const SWP_NOSIZE: u32 = 0x0001;
    pub const SWP_NOMOVE: u32 = 0x0002;
    pub const SWP_SHOWWINDOW: u32 = 0x0040;
    pub const ASFW_ANY: u32 = 0xFFFF_FFFF;

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateMutexW(
            lp_mutex_attributes: *const c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        pub fn CreateEventW(
            lp_event_attributes: *const c_void,
            b_manual_reset: i32,
            b_initial_state: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        pub fn OpenEventW(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            lp_name: *const u16,
        ) -> *mut c_void;
        pub fn SetEvent(h_event: *mut c_void) -> i32;
        pub fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        pub fn GetLastError() -> u32;
        pub fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn IsWindow(hwnd: isize) -> i32;
        pub fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        pub fn SetForegroundWindow(hwnd: isize) -> i32;
        pub fn BringWindowToTop(hwnd: isize) -> i32;
        pub fn SetWindowPos(
            hwnd: isize,
            hwnd_insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        pub fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn roundtrips_instance_info() {
        let formatted = format_instance_info(4321, 987654);
        assert_eq!(parse_instance_info(&formatted), Some((4321, 987654)));
        assert_eq!(parse_instance_info("bad"), None);
    }

    #[cfg(windows)]
    #[test]
    fn second_instance_signals_primary_without_taking_ownership() {
        let id = uuid::Uuid::new_v4().to_string();
        let temp_info = std::env::temp_dir().join(format!("sendme_test_{id}.info"));
        let mutex_name = format!("Local\\SendMeTestMutex_{id}");
        let event_name = format!("Local\\SendMeTestWake_{id}");

        let primary = match acquire_or_wake_with(temp_info.clone(), &mutex_name, &event_name) {
            AcquireOutcome::Primary(g) => g,
            AcquireOutcome::SignaledExisting => panic!("expected first acquire to be Primary"),
        };

        let wake_hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&wake_hits);
        primary.start_wake_listener(move || {
            hits_clone.fetch_add(1, Ordering::Relaxed);
        });
        std::thread::sleep(std::time::Duration::from_millis(60));

        assert!(matches!(
            acquire_or_wake_with(temp_info.clone(), &mutex_name, &event_name),
            AcquireOutcome::SignaledExisting
        ));
        std::thread::sleep(std::time::Duration::from_millis(120));
        assert!(wake_hits.load(Ordering::Relaxed) >= 1);

        drop(primary);
        assert!(!temp_info.exists());
    }
}

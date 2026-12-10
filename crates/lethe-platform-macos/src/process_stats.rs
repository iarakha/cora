//! Memory and CPU time of a tab's WebContent process (FR-TAB-15, docs/03 §9.2 T-006).
//!
//! The process id comes from the private `_webProcessIdentifier` property of `WKWebView`. It is read
//! only when the object says it responds to it; without it the task manager shows "not available".

use objc2::{msg_send, runtime::Sel, sel};
use wry::{WebView, WebViewExtMacOS};

/// One reading of a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessSample {
    pub pid: i32,
    /// Physical footprint, as Activity Monitor counts memory.
    pub footprint_bytes: u64,
    /// User plus system CPU time since the process started.
    pub cpu_ns: u64,
}

pub(crate) fn web_content_sample(view: &WebView) -> Option<ProcessSample> {
    let webview = view.webview();
    let selector: Sel = sel!(_webProcessIdentifier);
    // SAFETY: `respondsToSelector:` is defined on every NSObject.
    let responds: bool = unsafe { msg_send![&*webview, respondsToSelector: selector] };
    if !responds {
        return None;
    }
    // SAFETY: just checked that the selector exists; it returns a `pid_t`.
    let pid: i32 = unsafe { msg_send![&*webview, _webProcessIdentifier] };
    (pid > 0).then(|| sample(pid)).flatten()
}

/// `kern.memorystatus_vm_pressure_level`: 1 normal, 2 warning, 4 critical. `None` if unreadable.
pub fn memory_pressure_level() -> Option<i32> {
    let mut level: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    // SAFETY: a NUL-terminated name, an out buffer of the stated size, and no new value.
    let status = unsafe {
        libc::sysctlbyname(
            c"kern.memorystatus_vm_pressure_level".as_ptr(),
            (&raw mut level).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (status == 0).then_some(level)
}

/// Read a process of the same user; `None` when it has exited.
// libc marks the timebase call deprecated in favour of `mach2`; one call is not worth a dependency.
#[allow(deprecated)]
pub fn sample(pid: i32) -> Option<ProcessSample> {
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
    // SAFETY: the buffer is a `rusage_info_v4`, which is what flavor V4 writes.
    let status =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, info.as_mut_ptr().cast()) };
    if status != 0 {
        return None;
    }
    // SAFETY: zeroed above and filled by the successful call.
    let info = unsafe { info.assume_init() };
    let mut timebase = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: valid out pointer.
    if unsafe { libc::mach_timebase_info(&mut timebase) } != 0 || timebase.denom == 0 {
        return None;
    }
    // CPU times are in mach absolute units, not nanoseconds, on Apple silicon.
    let units = u128::from(info.ri_user_time) + u128::from(info.ri_system_time);
    let cpu_ns = units * u128::from(timebase.numer) / u128::from(timebase.denom);
    Some(ProcessSample {
        pid,
        footprint_bytes: info.ri_phys_footprint,
        cpu_ns: u64::try_from(cpu_ns).unwrap_or(u64::MAX),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_pressure_level_is_one_of_the_kernel_values() {
        assert!(matches!(super::memory_pressure_level(), Some(1 | 2 | 4)));
    }

    #[test]
    fn reads_this_process_and_rejects_a_missing_one() {
        let pid = i32::try_from(std::process::id()).unwrap_or(0);
        assert!(super::sample(pid).is_some_and(|s| s.footprint_bytes > 0));
        assert_eq!(super::sample(i32::MAX), None);
    }
}

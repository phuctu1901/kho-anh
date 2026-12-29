//! Keeps the OS from throttling or sleeping while the app indexes, analyses or backs up photos.
//!
//! On macOS, App Nap lowers the priority of an app whose window is hidden or in the background; on Windows,
//! `SetThreadExecutionState` prevents idle system sleep while the worker thread runs.

/// Background work the user asked for is running; held on the worker thread until it finishes.
pub struct Activity {
    #[cfg(target_os = "macos")]
    token: objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>,
    #[cfg(target_os = "windows")]
    _thread_local: std::marker::PhantomData<*const ()>,
}

impl Activity {
    pub fn begin(reason: &str) -> Self {
        #[cfg(target_os = "macos")]
        {
            use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
            let token = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                &NSString::from_str(reason),
            );
            Self { token }
        }
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
            let _ = reason;
            // SAFETY: `SetThreadExecutionState` only updates the calling thread's power request flags.
            let _ = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
            Self {
                _thread_local: std::marker::PhantomData,
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = reason;
            Self {}
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for Activity {
    fn drop(&mut self) {
        // SAFETY: the token is the object `beginActivityWithOptions:reason:` returned.
        unsafe { objc2_foundation::NSProcessInfo::processInfo().endActivity(&self.token) };
    }
}

#[cfg(target_os = "windows")]
impl Drop for Activity {
    fn drop(&mut self) {
        use windows::Win32::System::Power::{ES_CONTINUOUS, SetThreadExecutionState};
        // SAFETY: clears the calling thread's power request flags on exit.
        let _ = unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

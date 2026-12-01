#![allow(unsafe_code)]
use crate::application::ShutdownSignal;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

static INSTALLED: AtomicBool = AtomicBool::new(false);
static REQUESTED: AtomicBool = AtomicBool::new(false);
const SIGNALS: [i32; 2] = [libc::SIGINT, libc::SIGTERM];

extern "C" fn request_shutdown(_: i32) {
    REQUESTED.store(true, Ordering::Relaxed);
}

pub struct HostShutdown {
    previous: Vec<(i32, libc::sigaction)>,
}

impl std::fmt::Debug for HostShutdown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostShutdown").finish_non_exhaustive()
    }
}

/// Installs SIGINT and SIGTERM observers for the foreground loop.
///
/// # Errors
///
/// Returns an error for a duplicate observer or failed signal registration.
pub fn install_shutdown() -> io::Result<HostShutdown> {
    if INSTALLED.swap(true, Ordering::AcqRel) {
        return Err(io::Error::other("shutdown observer already installed"));
    }
    REQUESTED.store(false, Ordering::Release);
    let mut observer = HostShutdown {
        previous: Vec::with_capacity(SIGNALS.len()),
    };
    // Only the atomic flag is touched from the handler. Drop also rolls back
    // registrations already installed if a later sigaction fails.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = request_shutdown as *const () as usize;
        action.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&raw mut action.sa_mask);
        for signal in SIGNALS {
            let mut previous = std::mem::zeroed();
            if libc::sigaction(signal, &raw const action, &raw mut previous) < 0 {
                return Err(io::Error::last_os_error());
            }
            observer.previous.push((signal, previous));
        }
    }
    Ok(observer)
}

impl HostShutdown {
    pub fn is_requested(&self) -> bool {
        REQUESTED.load(Ordering::Acquire)
    }
}
impl ShutdownSignal for HostShutdown {
    fn is_requested(&self) -> bool {
        self.is_requested()
    }
}
impl Drop for HostShutdown {
    fn drop(&mut self) {
        for (signal, previous) in &self.previous {
            unsafe { libc::sigaction(*signal, previous, std::ptr::null_mut()) };
        }
        INSTALLED.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn console_and_termination_signals_reach_the_host_loop() {
        for signal in SIGNALS {
            let observer = install_shutdown().unwrap();
            assert!(!observer.is_requested());
            assert!(install_shutdown().is_err());
            assert_eq!(unsafe { libc::raise(signal) }, 0);
            assert!(observer.is_requested());
        }
    }
}

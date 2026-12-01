#![allow(unsafe_code)]

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::application::{
    CapturedLogStream, LaunchSpec, ManagedProcessTree, ProcessIdentity, ProcessTreeSpawner,
    ServiceLogSink, TreeStopReport,
};
use crate::platform::log_pump::{LogThread, RotatingLogWriter, spawn_log_thread};

const PROC_PGRP_ONLY: u32 = 2; // <sys/proc_info.h>

#[derive(Debug)]
pub struct MacProcessSpawner(pub(super) Arc<dyn ServiceLogSink>);

#[derive(Debug)]
pub struct MacProcessTree {
    // This child remains waitable until Drop. Its PID therefore cannot be
    // recycled as another service's process group, even after launcher exit.
    child: Child,
    pumps: Vec<LogThread>,
}

impl ProcessTreeSpawner for MacProcessSpawner {
    type Process = MacProcessTree;

    fn preflight_launch(&self, service_id: &str, launch: &LaunchSpec) -> io::Result<()> {
        for (path, kind, matches) in [
            (launch.cwd(), "working directory", launch.cwd().is_dir()),
            (
                launch.executable(),
                "executable file",
                launch.executable().is_file(),
            ),
        ] {
            let cpath = CString::new(path.as_os_str().as_bytes())?;
            if !matches || unsafe { libc::access(cpath.as_ptr(), libc::X_OK) } != 0 {
                return Err(io::Error::other(format!(
                    "{service_id}: {kind} unavailable: {}",
                    path.display()
                )));
            }
        }
        Ok(())
    }

    fn spawn(&self, service_id: &str, launch: &LaunchSpec) -> io::Result<MacProcessTree> {
        self.preflight_launch(service_id, launch)?;
        let stdout = launch
            .stdout_log()
            .map(RotatingLogWriter::open)
            .transpose()?;
        let stderr = launch
            .stderr_log()
            .map(RotatingLogWriter::open)
            .transpose()?;
        let mut command = Command::new(launch.executable());
        command
            .args(launch.args())
            .current_dir(launch.cwd())
            .envs(launch.environment())
            .stdin(Stdio::null());
        if stdout.is_some() {
            command.stdout(Stdio::piped());
        }
        if stderr.is_some() {
            command.stderr(Stdio::piped());
        }
        // An unrelated process in the operator's session cannot join the
        // service group. setsid is async-signal-safe in the pre-exec child.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut tree = MacProcessTree {
            child: command.spawn()?,
            pumps: Vec::new(),
        };
        if let Some(writer) = stdout {
            tree.pumps.push(spawn_log_thread(
                tree.child.stdout.take().expect("piped stdout"),
                writer,
                Some(service_id.to_owned()),
                Some(self.0.clone()),
                CapturedLogStream::Stdout,
            )?);
        }
        if let Some(writer) = stderr {
            tree.pumps.push(spawn_log_thread(
                tree.child.stderr.take().expect("piped stderr"),
                writer,
                Some(service_id.to_owned()),
                Some(self.0.clone()),
                CapturedLogStream::Stderr,
            )?);
        }
        Ok(tree)
    }
}

impl MacProcessTree {
    fn signal(&self, signal: i32) -> io::Result<()> {
        let pgid = i32::try_from(self.child.id()).expect("Darwin pid_t");
        if unsafe { libc::killpg(pgid, signal) } < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::ESRCH) {
                return Err(error);
            }
        }
        Ok(())
    }

    fn wait_for_empty(&self, budget: Duration) -> io::Result<Vec<u32>> {
        let start = Instant::now();
        loop {
            let pids = self.owned_pids()?;
            if pids.is_empty() || start.elapsed() >= budget {
                return Ok(pids);
            }
            thread::sleep(Duration::from_millis(20).min(budget.saturating_sub(start.elapsed())));
        }
    }

    fn finish_logs(&mut self) -> io::Result<()> {
        let start = Instant::now();
        for pump in &self.pumps {
            while !pump.handle.is_finished() {
                if start.elapsed() >= Duration::from_secs(5) {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("log pipe still open: {}", pump.path.display()),
                    ));
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
        for pump in self.pumps.drain(..) {
            pump.handle
                .join()
                .map_err(|_| io::Error::other("log pump panicked"))??;
        }
        Ok(())
    }
}

impl ManagedProcessTree for MacProcessTree {
    type Error = io::Error;
    fn root_pid(&self) -> u32 {
        self.child.id()
    }
    fn owned_pids(&self) -> io::Result<Vec<u32>> {
        // Observe exit before the kernel group snapshot. Filtering PIDs by a
        // later liveness check could lose the final fork of an exiting parent.
        let launcher_exited = self.exit_status()?.is_some();
        let mut ids = vec![0i32; 32];
        loop {
            let bytes = i32::try_from(std::mem::size_of_val(&ids[..])).unwrap();
            let n = unsafe {
                *libc::__error() = 0;
                libc::proc_listpids(
                    PROC_PGRP_ONLY,
                    self.root_pid(),
                    ids.as_mut_ptr().cast(),
                    bytes,
                )
            };
            // libproc returns zero for both an empty list and a failed syscall.
            if n <= 0 {
                let error = io::Error::last_os_error();
                if n == 0 && matches!(error.raw_os_error(), Some(0 | libc::ESRCH)) {
                    return Ok(Vec::new());
                }
                return Err(error);
            }
            if n < bytes {
                ids.truncate(usize::try_from(n).expect("positive byte count") / size_of::<i32>());
                break;
            }
            if ids.len() >= 131_072 {
                return Err(io::Error::other("process group exceeds PID table capacity"));
            }
            ids.resize(ids.len() * 2, 0);
        }
        let mut pids: Vec<_> = ids
            .into_iter()
            .map(i32::cast_unsigned)
            .filter(|pid| !(launcher_exited && *pid == self.root_pid()))
            .collect();
        pids.sort_unstable();
        Ok(pids)
    }

    fn owned_processes(&self) -> io::Result<Vec<ProcessIdentity>> {
        Ok(self
            .owned_pids()?
            .into_iter()
            .map(|pid| {
                let mut name = [0u8; 256];
                let written =
                    unsafe { libc::proc_name(pid.cast_signed(), name.as_mut_ptr().cast(), 256) };
                let name = usize::try_from(written)
                    .ok()
                    .and_then(|n| name.get(..n))
                    .map(|bytes| {
                        String::from_utf8_lossy(bytes)
                            .trim_end_matches('\0')
                            .to_owned()
                    })
                    .filter(|name| !name.is_empty());
                ProcessIdentity { pid, name }
            })
            .collect())
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.exit_status()
    }

    fn stop(&mut self, grace: Duration) -> io::Result<TreeStopReport> {
        let before = self.owned_pids()?;
        let sent = if before.is_empty() {
            None
        } else {
            Some(self.signal(libc::SIGTERM))
        };
        let mut after = self.wait_for_empty(grace)?;
        let forced = !after.is_empty();
        if forced {
            self.signal(libc::SIGKILL)?;
            after = self.wait_for_empty(Duration::from_secs(5))?;
        }
        if after.is_empty() {
            self.finish_logs()?;
        }
        Ok(TreeStopReport {
            owned_pids_before: before,
            owned_pids_after: after,
            graceful_signal_sent: matches!(sent, Some(Ok(()))),
            graceful_signal_error: sent.and_then(Result::err).map(|e| e.to_string()),
            forced,
        })
    }
}

impl MacProcessTree {
    fn exit_status(&self) -> io::Result<Option<ExitStatus>> {
        let mut status: libc::siginfo_t = unsafe { std::mem::zeroed() };
        if unsafe {
            libc::waitid(
                libc::P_PID,
                self.child.id(),
                &raw mut status,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        } < 0
        {
            return Err(io::Error::last_os_error());
        }
        if status.si_pid == 0 {
            return Ok(None);
        }
        let raw = match status.si_code {
            libc::CLD_EXITED => status.si_status << 8,
            libc::CLD_KILLED => status.si_status,
            libc::CLD_DUMPED => status.si_status | 0x80,
            _ => return Err(io::Error::other("unexpected waitid event")),
        };
        Ok(Some(ExitStatus::from_raw(raw)))
    }
}

impl Drop for MacProcessTree {
    fn drop(&mut self) {
        if self.signal(libc::SIGKILL).is_ok() {
            let _ = self.child.wait();
        } else {
            // Darwin can reject a signal to a group whose only member is
            // the exited launcher. Collect it even when signaling failed.
            let _ = self.child.try_wait();
        }
        let _ = self.finish_logs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Debug)]
    struct Sink;
    impl ServiceLogSink for Sink {
        fn publish(&self, _: &str, _: CapturedLogStream, _: &[u8]) {}
        fn close_stream(&self, _: &str, _: CapturedLogStream) {}
    }
    #[test]
    fn dropping_a_gracefully_stopped_group_reaps_its_launcher() {
        let spec = LaunchSpec::new("/bin/sleep", ["30"], "/", [] as [(&str, &str); 0]);
        let mut tree = MacProcessSpawner(Arc::new(Sink))
            .spawn("test", &spec)
            .unwrap();
        let pid = tree.root_pid().cast_signed();
        assert!(tree.stop(Duration::from_secs(2)).unwrap().is_complete());
        drop(tree);
        // ECHILD means the owner already collected the exit status.
        let waited = unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) };
        assert_eq!(waited, -1, "launcher {pid} was left waitable");
        assert_eq!(
            io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
    }

    #[test]
    fn exited_launcher_keeps_owned_child_until_forced_stop() {
        let cmd = LaunchSpec::new(
            "/bin/sh",
            ["-c", "trap '' TERM; /bin/sleep 30 & exit 17"],
            "/",
            [] as [(&str, &str); 0],
        );
        let mut tree = MacProcessSpawner(Arc::new(Sink))
            .spawn("test", &cmd)
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let status = loop {
            if let Some(status) = tree.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(status.code(), Some(17));
        let pids = tree.owned_pids().unwrap();
        assert_eq!(pids.len(), 1);
        assert!(!pids.contains(&tree.root_pid()));
        let mut outsider = Command::new("/bin/sleep").arg("2").spawn().unwrap();
        let result = tree.stop(Duration::from_millis(30)).unwrap();
        assert!(result.forced && result.is_complete(), "{result:?}");
        assert_eq!(result.owned_pids_before, pids);
        assert!(outsider.try_wait().unwrap().is_none());
        outsider.kill().unwrap();
        outsider.wait().unwrap();
    }
}

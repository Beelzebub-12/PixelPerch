//! The watchdog: a tiny second copy of the exe (`--watchdog <pid>`) that
//! waits for the main process to end and, if Windows' taskbar is still
//! hidden (the marker file exists), restores it. It holds no windows.

use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::explorer::{self, Marker};
use crate::log;
use crate::store::{self, Apart, STORE};

/// How often to look whether Windows' taskbar is hidden by now.
const LOOK_MS: u32 = 500;

/// The pid after `--watchdog`, when this run is a watchdog.
pub fn watchdog_pid(args: &[String]) -> Option<u32> {
    let i = args.iter().position(|a| a == "--watchdog")?;
    args.get(i + 1)?.parse().ok()
}

/// A running watchdog; dropping it ends it (the taskbar was turned off
/// cleanly, so there is nothing to watch).
pub struct Watchdog(Run);

enum Run {
    Child(std::process::Child),
    /// The Store's copy: see `store::spawn_apart`.
    Apart(Apart),
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        match &mut self.0 {
            Run::Child(c) => {
                let _ = c.kill();
                let _ = c.wait();
            }
            Run::Apart(a) => a.kill(),
        }
    }
}

/// Starts a watchdog for this process.
pub fn spawn() -> Result<Watchdog, String> {
    if STORE {
        let args = format!("--watchdog {}", std::process::id());
        return store::spawn_apart(&args).map(|a| Watchdog(Run::Apart(a)));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = std::process::Command::new(exe)
        .arg("--watchdog")
        .arg(std::process::id().to_string())
        .spawn()
        .map_err(|e| format!("watchdog failed to start: {e}"))?;
    Ok(Watchdog(Run::Child(child)))
}

/// Watchdog mode: wait for `pid` to end, then restore Windows' taskbar if
/// it was left hidden.
pub fn run(pid: u32) {
    let left = match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        Ok(h) => {
            let left = left_behind(STORE, |ms| unsafe { WaitForSingleObject(h, ms) } != WAIT_TIMEOUT, explorer::read_marker);
            let _ = unsafe { CloseHandle(h) };
            left
        }
        Err(e) => {
            log::debug(&format!("watchdog: can't watch {pid}: {e}"));
            explorer::read_marker()
        }
    };
    if let Some(m) = left {
        log::debug("watchdog: PixelPerch stopped with Windows' taskbar hidden; restoring it");
        explorer::restore(&m, &[]);
    }
}

/// Waits until the app has `ended` and says what it left to restore. With
/// `files_may_go` the marker is remembered as soon as it is there: Windows
/// deletes the Store copy's files together with the app.
fn left_behind(files_may_go: bool, mut ended: impl FnMut(u32) -> bool, mut marker: impl FnMut() -> Option<Marker>) -> Option<Marker> {
    let mut seen = None;
    while !ended(if files_may_go && seen.is_none() { LOOK_MS } else { INFINITE }) {
        seen = marker();
    }
    marker().or(seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Marker = Marker { autohide_was: true };

    #[test]
    fn the_taskbar_comes_back_although_the_files_went_with_the_app() {
        // Not hidden yet, hidden, and then the app and its files are gone.
        let mut waits = Vec::new();
        let mut on_disk = [None, Some(M), None].into_iter();
        let left = left_behind(true, |ms| { waits.push(ms); waits.len() == 3 }, || on_disk.next().unwrap());
        assert_eq!(left, Some(M));
        assert_eq!(waits, [LOOK_MS, LOOK_MS, INFINITE]);
    }

    #[test]
    fn otherwise_only_what_is_there_at_the_end_counts() {
        assert_eq!(left_behind(false, |ms| ms == INFINITE, || None), None);
        assert_eq!(left_behind(false, |ms| ms == INFINITE, || Some(M)), Some(M));
    }

    #[test]
    fn watchdog_flag_needs_a_pid() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(watchdog_pid(&a(&["x.exe", "--watchdog", "42"])), Some(42));
        assert_eq!(watchdog_pid(&a(&["x.exe", "--watchdog"])), None);
        assert_eq!(watchdog_pid(&a(&["x.exe", "--settings"])), None);
    }
}

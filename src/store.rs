//! What is different in the copy from the Microsoft Store (`--features store`,
//! made by scripts/store.ps1). Windows installs, updates and removes that one,
//! so it has no setup and no updater; its folder is read-only, so its files
//! are elsewhere; and Windows' settings are changed in official ways only.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::OnceLock;

use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Storage::ApplicationData;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_DESKTOP_APP_POLICY, PROCESS_INFORMATION, STARTUPINFOEXW, STARTUPINFOW, UpdateProcThreadAttribute,
};
use windows::core::{HSTRING, PWSTR, Result};

use crate::log;

pub const STORE: bool = cfg!(feature = "store");

/// As in package/store/AppxManifest.xml.
const TASK: &str = "PixelPerch";
/// Tells the watchdog, which has left the package, where the files are.
const FOLDER: &str = "PIXELPERCH_DATA";
/// `PROCESS_CREATION_DESKTOP_APP_BREAKAWAY_ENABLE_PROCESS_TREE`.
const LEAVE_PACKAGE: u32 = 1;

/// Where this copy keeps its files: a folder Windows made for it, and takes
/// away with it. None: beside the exe, as usual.
pub fn folder() -> Option<PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    if !STORE {
        return None;
    }
    let own = || Some(PathBuf::from(ApplicationData::Current().ok()?.LocalFolder().ok()?.Path().ok()?.to_os_string()));
    FOUND.get_or_init(|| own().or_else(|| std::env::var_os(FOLDER).map(PathBuf::from))).clone()
}

/// Windows' own list of what starts at sign-in. What the user switched off
/// there stays off.
pub fn start_with_windows(on: bool) {
    crate::net::spawn("startup", move || {
        if let Err(e) = set_startup(on) {
            log::debug(&format!("start with windows failed: {e}"));
        }
    });
}

fn set_startup(on: bool) -> Result<()> {
    let task = StartupTask::GetAsync(&HSTRING::from(TASK))?.join()?;
    match (on, task.State()?) {
        (true, StartupTaskState::Disabled) => task.RequestEnableAsync()?.join().map(drop),
        (false, StartupTaskState::Enabled) => task.Disable(),
        _ => Ok(()),
    }
}

/// A process of this exe that isn't part of the package.
pub struct Apart(HANDLE);

impl Apart {
    pub fn kill(&self) {
        unsafe {
            let _ = windows::Win32::System::Threading::TerminateProcess(self.0, 0);
        }
    }
}

impl Drop for Apart {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Starts this exe with `args` outside the package. Windows ends everything
/// in a package when it removes or replaces it: what tidies up afterwards
/// must not be in there.
pub fn spawn_apart(args: &str) -> std::result::Result<Apart, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut line: Vec<u16> = format!("\"{}\" {args}", exe.display()).encode_utf16().chain([0]).collect();
    let env = environment_with(FOLDER, crate::config::data_dir().as_os_str());
    unsafe { start(&mut line, &env) }.map_err(|e| e.to_string())
}

/// This process' environment and one more, as CreateProcessW wants it.
fn environment_with(name: &str, value: &OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut out = Vec::new();
    for (k, v) in std::env::vars_os().filter(|(k, _)| k != name).chain([(name.into(), value.to_owned())]) {
        out.extend(k.encode_wide().chain([b'=' as u16]).chain(v.encode_wide()).chain([0]));
    }
    out.push(0);
    out
}

unsafe fn start(line: &mut [u16], env: &[u16]) -> Result<Apart> {
    unsafe {
        let mut size = 0;
        // Only says how much room it needs.
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
        let mut room = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
        let policy = LEAVE_PACKAGE;
        let mut made = PROCESS_INFORMATION::default();
        let done = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_DESKTOP_APP_POLICY as usize, Some((&policy as *const u32).cast()), size_of::<u32>(), None, None).and_then(|_| {
            let how = STARTUPINFOEXW {
                StartupInfo: STARTUPINFOW { cb: size_of::<STARTUPINFOEXW>() as u32, ..Default::default() },
                lpAttributeList: list,
            };
            let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT;
            CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, flags, Some(env.as_ptr().cast()), None, (&raw const how).cast(), &mut made)
        });
        DeleteProcThreadAttributeList(list);
        done?;
        let _ = CloseHandle(made.hThread);
        Ok(Apart(made.hProcess))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_has_the_new_one_once_and_ends_twice() {
        let e = environment_with("NP_TEST_FOLDER", OsStr::new("E:/a b"));
        let text = String::from_utf16_lossy(&e);
        assert_eq!(text.matches("NP_TEST_FOLDER=E:/a b\0").count(), 1);
        assert!(text.ends_with("\0\0"));
    }

    #[test]
    fn the_manifest_names_the_same_startup_task() {
        let m = include_str!("../package/store/AppxManifest.xml");
        assert!(m.contains(&format!("TaskId=\"{TASK}\"")));
    }
}

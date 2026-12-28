//! Starting with Windows, and the registry in general.
use crate::engine::Result;
use std::path::PathBuf;
use windows_registry::{Key, CURRENT_USER};

/// Starts in the tray, without a window.
pub const HIDDEN: &str = "--hidden";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager and Settings keep what the person switched off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "Vault Desktop";

/// A key under the current user. Test builds get a corner of their own.
pub fn key(path: &str) -> Result<Key> {
    #[cfg(debug_assertions)]
    let path = &std::env::var("VAULT_DESKTOP_REGISTRY").map_or(path.to_string(), |r| format!(r"{r}\{path}"));
    CURRENT_USER.create(path).map_err(|e| format!("Windows did not save the setting: {}", e.message()))
}
/// Scoop gives every version a folder of its own, and `current` always leads to the newest.
pub fn lasting(p: PathBuf) -> PathBuf {
    let find = || {
        let top = std::env::current_exe().ok()?.parent()?.to_path_buf();
        let same = top.parent()?.join("current").join(p.strip_prefix(&top).ok()?);
        (std::fs::canonicalize(&same).ok()? == std::fs::canonicalize(&p).ok()?).then_some(same)
    };
    find().unwrap_or(p)
}
fn command() -> Result<String> {
    Ok(format!("\"{}\" {HIDDEN}", lasting(std::env::current_exe().map_err(|e| e.to_string())?).display()))
}
fn is_on() -> Result<bool> {
    // the first byte is even when it may start
    let off = key(APPROVED)?.get_bytes(NAME).is_ok_and(|b| b.first().is_some_and(|x| x % 2 == 1));
    Ok(!off && key(RUN)?.get_string(NAME).is_ok())
}
/// The app may have moved since this was turned on.
pub fn mend() {
    let fix = || -> Result<()> {
        let k = key(RUN)?;
        let Ok(was) = k.get_string(NAME) else { return Ok(()) };
        let exe = was.trim_start_matches('"').split('"').next().unwrap_or_default().to_string();
        if !std::path::Path::new(&exe).is_file() { k.set_string(NAME, command()?).map_err(|e| e.message())? }
        Ok(())
    };
    let _ = fix();
}
#[tauri::command]
pub fn starts_with_windows() -> Result<bool> {
    is_on()
}
#[tauri::command]
pub fn start_with_windows(on: bool) -> Result<bool> {
    let (run, approved) = (key(RUN)?, key(APPROVED)?);
    if on {
        run.set_string(NAME, command()?).map_err(|e| format!("Windows did not save the setting: {}", e.message()))?;
        let _ = approved.remove_value(NAME);
    } else {
        let _ = run.remove_value(NAME);
    }
    is_on()
}

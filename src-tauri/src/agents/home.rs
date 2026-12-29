//! A copy of `vault-agent` outside the app's own folder. Claude and browsers keep it running for days, and Scoop doesn't
//! update an app while a program from its folder runs. Windows lets a running program be renamed but not overwritten,
//! so an old copy steps aside for the new one and goes away once nothing uses it.
use crate::startup::lasting;
use std::{fs, io, path::{Path, PathBuf}};

pub const PROGRAM: &str = "vault-agent.exe";
const ASIDE: &str = "vault-agent.old-";

fn put(to: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::read(to).is_ok_and(|b| b == bytes) { return Ok(()) }
    let new = to.with_extension("new");
    fs::write(&new, bytes)?;
    if fs::rename(&new, to).is_ok() { return Ok(()) }
    let aside = (0..1000).map(|n| to.with_file_name(format!("{ASIDE}{n}.exe"))).find(|p| !p.exists()).ok_or(io::ErrorKind::AlreadyExists)?;
    fs::rename(to, &aside)?;
    fs::rename(&new, to).inspect_err(|_| { let _ = fs::rename(&aside, to); })
}
fn aside(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(ASIDE))).collect()
}
/// Brings the copy up to date and says where it is.
pub fn settle(beside: &Path, dir: &Path, app: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    // the ones still running stay
    for p in aside(dir) { let _ = fs::remove_file(p); }
    // so the copy can start the app
    put(&dir.join("app.txt"), lasting(app.into()).to_string_lossy().as_bytes())?;
    for f in ["provider.lua", PROGRAM] {
        if let Ok(b) = fs::read(beside.with_file_name(f)) { put(&dir.join(f), &b)? }
    }
    let p = dir.join(PROGRAM);
    if p.is_file() { Ok(p) } else { Err(io::ErrorKind::NotFound.into()) }
}
/// Every copy that may ask: the current one, and older ones that are still running.
pub fn ours(helper: &Path) -> Vec<PathBuf> {
    let mut l = aside(helper.parent().unwrap_or(Path::new("")));
    l.push(helper.into());
    l
}
#[cfg(test)]
#[test]
fn a_running_copy_steps_aside() {
    use std::process::{Command, Stdio};
    let d = std::env::temp_dir().join(format!("vd-home-{}", std::process::id()));
    let (from, to) = (d.join("app"), d.join("agent"));
    fs::create_dir_all(&from).unwrap();
    let beside = from.join(PROGRAM);
    // any program that waits will do
    let cmd = std::env::var("ComSpec").unwrap();
    fs::copy(&cmd, &beside).unwrap();
    let p = settle(&beside, &to, &from.join("vault-desktop.exe")).unwrap();
    let mut run = Command::new(&p).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
    let mut newer = fs::read(&cmd).unwrap();
    newer.push(0);
    fs::write(&beside, &newer).unwrap();
    assert_eq!(settle(&beside, &to, &from).unwrap(), p);
    assert!(fs::read(&p).unwrap() == newer && ours(&p).len() == 2 && run.try_wait().unwrap().is_none());
    // still in use, so it stays
    settle(&beside, &to, &from).unwrap();
    assert_eq!(ours(&p).len(), 2);
    run.kill().unwrap();
    run.wait().unwrap();
    settle(&beside, &to, &from).unwrap();
    assert_eq!(ours(&p).len(), 1);
    fs::remove_dir_all(d).unwrap();
}

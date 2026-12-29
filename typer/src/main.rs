//! Types for Vault Desktop where Windows doesn't let an ordinary program type: the screen of a VMware machine belongs
//! to a system process, which hides clicks from the app and drops its keys. Installed by the app into Program Files.
//!
//!   vault-typer <pipe> click          waits for the person's next click and types there
//!   vault-typer <pipe> now <window>   types into that window if it is in front
//!
//! It says `ready` when it knows where to type, and only then gets the text, so a vault that locked meanwhile stays shut.
#![windows_subsystem = "windows"]
mod keys;
use std::{fs::{File, OpenOptions}, io::{Read, Write}};
use zeroize::Zeroizing;

fn say(f: &mut File, s: &str) -> bool { f.write_all(format!("{s}\n").as_bytes()).is_ok() }
fn text(f: &mut File) -> Option<(bool, Zeroizing<String>)> {
    let mut head = [0u8; 5];
    f.read_exact(&mut head).ok()?;
    let n = u32::from_le_bytes(head[1..].try_into().ok()?) as usize;
    if n > 65536 { return None }
    let mut v = Zeroizing::new(vec![0u8; n]);
    f.read_exact(&mut v).ok()?;
    Some((head[0] == 1, Zeroizing::new(std::str::from_utf8(&v).ok()?.to_string())))
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(pipe), Some(mode)) = (a.get(1), a.get(2)) else { return };
    // nothing but a pipe of the app's
    if !pipe.starts_with("vault-desktop-typer-") || !pipe.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') { return }
    let Ok(mut f) = OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\{pipe}")) else { return };
    let spot = if mode == "click" { keys::clicked() } else {
        Ok(a.get(3).and_then(|w| w.parse().ok()).map(|w| keys::Spot { window: w, inner: 0 }))
    };
    let done = match spot {
        Ok(Some(s)) => {
            if !say(&mut f, "ready") { return }
            let Some((plain, t)) = text(&mut f) else { return };
            keys::write(&t, plain, s)
        }
        Ok(None) => { say(&mut f, "no"); return }
        Err(e) => Err(e),
    };
    say(&mut f, &done.map_or_else(|e| format!("bad {e}"), |()| "ok".into()));
}

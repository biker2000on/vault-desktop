//! Attached files and Sends. Paths stay on this side: the window only learns names.
use crate::{clipboard, engine::{Change, Result, Secret}, slow, App, Changed, Core};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::WebviewWindow;

/// Names of files to offer, such as "CSV" and its endings.
pub type Kinds<'a> = &'a [(&'a str, &'a [&'a str])];

/// Tests can't click in a Windows dialog, so they leave the answer in a file.
fn answered() -> Option<Option<PathBuf>> {
    #[cfg(debug_assertions)]
    if let Ok(f) = std::env::var("VAULT_DESKTOP_PICK") {
        return Some(std::fs::read_to_string(f).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).map(PathBuf::from));
    }
    None
}
fn dialog(w: &WebviewWindow, kinds: Kinds) -> rfd::FileDialog {
    kinds.iter().fold(rfd::FileDialog::new().set_parent(w), |d, (n, e)| d.add_filter(*n, e))
}
pub fn pick(w: &WebviewWindow, kinds: Kinds) -> Option<PathBuf> {
    answered().unwrap_or_else(|| dialog(w, kinds).pick_file())
}
/// Asks where to save. A name from a vault can't lead to another folder.
pub fn place(w: &WebviewWindow, name: &str, kinds: Kinds) -> Option<PathBuf> {
    answered().unwrap_or_else(|| dialog(w, kinds).set_file_name(tidy(name)).save_file())
}
fn tidy(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let n = n.trim_matches(['.', ' ']);
    if n.is_empty() { "file".into() } else { n.into() }
}
fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl Core {
    fn file_job(&self, id: &str, job: &Value) -> Result<Changed> {
        self.refresh(id, |b, a, _| b.file(a, job)).map(|(vault, c)| Changed { vault, made: c.made, error: c.error })
    }
    /// Items that ask for the master password again keep their files until it was given.
    fn may_touch(&self, id: &str, item: &str) -> Result<()> {
        self.look(id, item, |i| if i.is_closed() { Err(format!("{} asks for your master password again. Open it first.", i.name)) } else { Ok(()) })
    }
}

/// Saves an attached file. Answers with the name it got, or nothing when the person changed their mind.
#[tauri::command]
pub async fn file_save(app: App<'_>, window: WebviewWindow, id: String, item: String, file: String) -> Result<Option<String>> {
    slow(&app, move |c| {
        c.may_touch(&id, &item)?;
        let name = c.look(&id, &item, |i| i.file_list.iter().find(|f| f.id == file).map(|f| f.name.clone()).ok_or("That file is no longer there.".into()))?;
        let Some(to) = place(&window, &name, &[]) else { return Ok(None) };
        let (a, q) = (c.account(&id)?, c.queue(&id));
        let _one = q.lock().unwrap();
        c.peek(&id, |_| Ok(()))?;
        let Change { error, .. } = c.engine(&a).file(&a, &json!({ "do": "save", "item": item, "file": file, "to": to }))?;
        error.map_or(Ok(Some(name_of(&to))), |e| Err(if e.contains("request returned error") { format!("Bitwarden didn't hand over the file. Sync and try again. ({e})") } else { e }))
    }).await
}
#[derive(Serialize)]
pub struct Added {
    name: String,
    changed: Changed,
}
#[tauri::command]
pub async fn file_add(app: App<'_>, window: WebviewWindow, id: String, item: String) -> Result<Option<Added>> {
    slow(&app, move |c| {
        c.may_touch(&id, &item)?;
        let Some(path) = pick(&window, &[]) else { return Ok(None) };
        Ok(Some(Added { name: name_of(&path), changed: c.file_job(&id, &json!({ "do": "add", "item": item, "path": path }))? }))
    }).await
}
#[tauri::command]
pub async fn file_remove(app: App<'_>, id: String, item: String, file: String) -> Result<Changed> {
    slow(&app, move |c| {
        c.may_touch(&id, &item)?;
        c.file_job(&id, &json!({ "do": "remove", "item": item, "file": file }))
    }).await
}

#[derive(Serialize)]
pub struct Picked {
    name: String,
    size: u64,
}
/// Chooses the file for a new Send.
#[tauri::command]
pub async fn send_pick(app: App<'_>, window: WebviewWindow) -> Result<Option<Picked>> {
    slow(&app, move |c| {
        let Some(p) = pick(&window, &[]) else { return Ok(None) };
        let size = std::fs::metadata(&p).map_err(|_| "That file could not be opened.")?.len();
        let name = name_of(&p);
        *c.picked.lock().unwrap() = Some(p);
        Ok(Some(Picked { name, size }))
    }).await
}
/// Adds a Send, or changes one. The new one's id comes back as `new`.
#[tauri::command]
pub async fn send_save(app: App<'_>, id: String, send: Option<String>, revision: Option<String>, mut draft: Value, with_file: bool) -> Result<Changed> {
    slow(&app, move |c| {
        if let Some(o) = draft.as_object_mut() { o.remove("file"); }
        if with_file {
            draft["file"] = json!(c.picked.lock().unwrap().clone().ok_or("Choose the file again.")?);
        }
        let mut op = match send {
            None => json!([{ "op": "addSend", "ref": "new", "send": draft }]),
            Some(s) => json!([{ "op": "editSend", "id": s, "revision": revision, "send": draft }]),
        };
        let r = c.change(&id, &op);
        crate::vault::wipe(&mut op);
        if r.as_ref().is_ok_and(|r| r.error.is_none()) { *c.picked.lock().unwrap() = None }
        r
    }).await
}
#[tauri::command]
pub fn send_text(app: App<'_>, id: String, send: String) -> Result<String> {
    app.peek(&id, |v| Ok(v.sent(&send)?.text.to_string()))
}
/// Copies the link. It is meant to be passed on, so it stays in the clipboard.
#[tauri::command]
pub fn send_copy(app: App<'_>, id: String, send: String) -> Result<()> {
    let url: Secret = app.peek(&id, |v| Ok(v.sent(&send)?.url.clone()))?;
    if url.is_empty() { return Err("This Send has no link.".into()) }
    clipboard::copy(url, 0)
}

#[cfg(test)]
#[test]
fn names_from_a_vault_stay_in_the_folder() {
    assert_eq!(tidy(r"..\..\Startup\a.exe"), "_.._Startup_a.exe");
    assert_eq!((tidy(" . "), tidy("a:b\n")), ("file".into(), "a_b_".into()));
}

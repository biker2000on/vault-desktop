//! A small search box over any program, opened with a shortcut that works everywhere.
use crate::{clipboard, engine::Result, slow, tray, typing, App};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};

const NAME: &str = "quick";
/// The window that was in front before ours.
static BEFORE: AtomicIsize = AtomicIsize::new(0);
/// The box is typing for the person, so losing the front is part of the plan.
static AWAY: AtomicBool = AtomicBool::new(false);

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    Builder::new().with_handler(|app, _, e| if e.state() == ShortcutState::Pressed { toggle(app) }).build()
}
fn toggle(app: &AppHandle) {
    let Some(w) = app.get_webview_window(NAME) else { return tray::open(app) };
    if w.is_visible().unwrap_or(false) { hide(&w, true) } else { BEFORE.store(typing::front(), SeqCst); show(app, &w) }
}
fn show(app: &AppHandle, w: &WebviewWindow) {
    // on the screen where the pointer is
    if let (Ok(p), Ok(all), Ok(size)) = (app.cursor_position(), app.available_monitors(), w.outer_size()) {
        let on = |m: &&tauri::Monitor| { let (a, s) = (m.position(), m.size()); p.x >= a.x as f64 && p.y >= a.y as f64 && p.x < a.x as f64 + s.width as f64 && p.y < a.y as f64 + s.height as f64 };
        if let Some(m) = all.iter().find(on) {
            let _ = w.set_position(PhysicalPosition::new(m.position().x + (m.size().width as i32 - size.width as i32) / 2, m.position().y + m.size().height as i32 / 5));
        }
    }
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit_to(NAME, "quick", ());
}
fn hide(w: &WebviewWindow, back: bool) {
    let before = BEFORE.load(SeqCst);
    if back && before != 0 { typing::bring(before); }
    let _ = w.hide();
}

/// Sets the shortcut, or turns the box off. The window sends its setting when it starts.
#[tauri::command]
pub async fn quick_set(handle: AppHandle, keys: Option<String>) -> Result<()> {
    let g = handle.global_shortcut();
    g.unregister_all().map_err(|e| e.to_string())?;
    let Some(keys) = keys else { return Ok(()) };
    // tests run next to the real app, which has the shortcut
    #[cfg(debug_assertions)]
    if std::env::var_os("VAULT_DESKTOP_QUICK").is_none() { return Ok(()) }
    if handle.get_webview_window(NAME).is_none() {
        let w = WebviewWindowBuilder::new(&handle, NAME, WebviewUrl::default()).title("Vault Desktop quick search").inner_size(680.0, 440.0).visible(false).decorations(false).resizable(false).always_on_top(true).skip_taskbar(true).build().map_err(|e| e.to_string())?;
        let me = w.clone();
        w.on_window_event(move |e| match e {
            WindowEvent::Focused(false) if !AWAY.load(SeqCst) => { let _ = me.hide(); }
            WindowEvent::CloseRequested { api, .. } => { api.prevent_close(); let _ = me.hide(); }
            _ => {}
        });
    }
    g.register(keys.as_str()).map_err(|_| format!("{keys} can't be used. Another program may have it already."))
}
#[tauri::command]
pub fn quick_show(handle: AppHandle) {
    if let Some(w) = handle.get_webview_window(NAME) { BEFORE.store(typing::front(), SeqCst); show(&handle, &w) }
}
#[tauri::command]
pub fn quick_hide(handle: AppHandle) {
    if let Some(w) = handle.get_webview_window(NAME) { hide(&w, true) }
}
/// What the box searches: names, usernames, websites and places in open vaults. No hidden value and no notes.
#[tauri::command]
pub fn quick_list(app: App<'_>) -> Value {
    let (mut open, mut shut) = (vec![], vec![]);
    // copied first: a lock taken in the `for` line is held to its end, and hello_ready needs it
    let accounts = app.accounts.lock().unwrap().clone();
    for a in accounts {
        match app.peek(&a.id, |v| Ok(v.brief())) {
            Ok(b) => open.push(json!({ "id": a.id, "name": a.name, "line": a.line, "items": b })),
            Err(_) => shut.push(json!({ "id": a.id, "name": a.name, "hello": app.hello_ready(&a.id) })),
        }
    }
    json!({ "open": open, "shut": shut })
}
/// Does something with the chosen item, and puts the box away unless that failed.
#[tauri::command]
pub async fn quick_do(handle: AppHandle, app: App<'_>, id: String, item: String, what: String, clear_after: u64, plain: bool) -> Result<()> {
    let w = handle.get_webview_window(NAME).ok_or("The search box is closed.")?;
    // working here counts as using the app, so it does not lock in the middle
    let _ = handle.emit_to("main", "used", ());
    if let Some(what) = what.strip_prefix("type:").map(str::to_string) {
        let text = app.typed(&id, &item, &what)?;
        AWAY.store(true, SeqCst);
        let me = w.clone();
        let r = slow(&app, move |_| {
            let to = BEFORE.load(SeqCst);
            // our window may hand over the front only while it is there
            let there = typing::bring(to);
            let _ = me.hide();
            if !there { return Err("The other window didn't come back to the front, so nothing was typed.".into()) }
            typing::into(to, &text, plain)
        }).await;
        AWAY.store(false, SeqCst);
        if r.is_err() { let _ = w.show(); let _ = w.set_focus(); }
        return r;
    }
    match what.as_str() {
        "show" => {
            hide(&w, false);
            tray::open(&handle);
            let _ = handle.emit_to("main", "show", json!({ "acc": id, "item": item }));
        }
        "username" | "password" | "totp" => {
            let text = app.typed(&id, &item, &what)?;
            slow(&app, move |_| clipboard::copy(text, clear_after)).await?;
            hide(&w, true);
        }
        _ => return Err("The search box can't do that.".into()),
    }
    Ok(())
}
/// Opens one vault from the box. The main window shows it too.
#[tauri::command]
pub async fn quick_unlock(handle: AppHandle, app: App<'_>, id: String) -> Result<()> {
    let w = handle.get_webview_window(NAME).ok_or("The search box is closed.")?;
    AWAY.store(true, SeqCst);
    // or it would cover the Windows Hello window
    let _ = w.set_always_on_top(false);
    let r = slow(&app, move |c| c.hello_vault(&id).map(|v| (id, v))).await;
    let _ = w.set_always_on_top(true);
    let _ = w.set_focus();
    AWAY.store(false, SeqCst);
    let (id, v) = r?;
    handle.emit_to("main", "opened", json!({ "acc": id, "vault": v })).map_err(|e| e.to_string())
}

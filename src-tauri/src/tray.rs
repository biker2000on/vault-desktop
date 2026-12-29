//! Keeps the app running in the tray when its window is closed.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow, WindowEvent,
};

/// Whether closing the window only hides it. The window sends its setting when it starts.
static STAY: AtomicBool = AtomicBool::new(true);
/// The window was hidden when a passkey request brought it up, so it goes away again afterwards.
static BORROWED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub fn stay_in_tray(on: bool) {
    STAY.store(on, Relaxed);
}
/// Test builds run on a made-up data folder, off the screen, so they don't get in the way of whoever uses this PC.
pub fn aside() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VAULT_DESKTOP_DIR").is_some() && std::env::var_os("VAULT_DESKTOP_SHOW").is_none()
}
pub fn first(w: &WebviewWindow) -> tauri::Result<()> {
    if aside() {
        w.set_skip_taskbar(true)?;
        w.set_focusable(false)?;
        w.set_position(tauri::PhysicalPosition::new(-20000, -20000))?;
    }
    w.show()
}
fn front(w: &WebviewWindow) {
    let _ = w.show();
    if aside() { return }
    let _ = w.unminimize();
    let _ = w.set_focus();
}
/// The person asked for the window.
pub fn open(app: &AppHandle) {
    BORROWED.store(false, Relaxed);
    if let Some(w) = app.get_webview_window("main") { front(&w) }
}
/// Something needs an answer in the window.
pub fn borrow(w: &WebviewWindow) {
    if !w.is_visible().unwrap_or(true) { BORROWED.store(true, Relaxed) }
    front(w);
}
pub fn give_back(w: &WebviewWindow) {
    if BORROWED.swap(false, Relaxed) { let _ = w.hide(); }
}
pub fn setup(app: &tauri::App, w: &WebviewWindow) -> tauri::Result<()> {
    let item = |id, text| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(app, &[&item("open", "Open Vault Desktop")?, &item("lock", "Lock all vaults")?, &PredefinedMenuItem::separator(app)?, &item("quit", "Quit")?])?;
    let mut t = TrayIconBuilder::with_id("main").tooltip("Vault Desktop").menu(&menu).show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => open(app),
            "lock" => { let _ = app.emit("lock", ()); }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { open(t.app_handle()) });
    if let Some(i) = app.default_window_icon() { t = t.icon(i.clone()) }
    t.build(app)?;
    let me = w.clone();
    w.on_window_event(move |e| if let WindowEvent::CloseRequested { api, .. } = e {
        if STAY.load(Relaxed) {
            api.prevent_close();
            BORROWED.store(false, Relaxed);
            let _ = me.hide();
        } else {
            // the hidden search box would keep the app, and open vaults, alive without a window
            me.app_handle().exit(0);
        }
    });
    Ok(())
}

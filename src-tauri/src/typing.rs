//! Types a value into another program as if from the keyboard, for places that don't allow pasting: remote desktops,
//! virtual machine consoles, and windows that block the clipboard. ClickPaste gave the idea of clicking on the target.
use crate::{engine::{Result, Secret}, slow, tray, App};
use std::{
    sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering::SeqCst},
    thread,
    time::{Duration, Instant},
};
use tauri::Manager;
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM},
    Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
    System::Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// Remote consoles lose keys that come faster.
const PACE: Duration = Duration::from_millis(12);
static BUSY: AtomicBool = AtomicBool::new(false);
/// 0 while waiting, 1 after a click, 2 after Esc.
static TARGET: AtomicIsize = AtomicIsize::new(0);
static CLICK: AtomicU8 = AtomicU8::new(0);

/// Only one at a time, however it ends.
struct Turn;
impl Turn {
    fn take() -> Result<Turn> {
        if BUSY.swap(true, SeqCst) { Err("Something is being typed already.".into()) } else { Ok(Turn) }
    }
}
impl Drop for Turn {
    fn drop(&mut self) { BUSY.store(false, SeqCst) }
}

pub fn front() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}
/// Windows lets a program hand over the front only while it has it, so this can fail.
pub fn bring(w: isize) -> bool {
    let h = HWND(w as *mut _);
    unsafe {
        if !IsWindow(Some(h)).as_bool() { return false }
        let _ = SetForegroundWindow(h);
    }
    let end = Instant::now() + Duration::from_millis(800);
    while front() != w && Instant::now() < end { thread::sleep(Duration::from_millis(15)) }
    front() == w
}
unsafe fn raised(process: HANDLE) -> Option<bool> {
    let mut t = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut t).ok()?;
    let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
    let r = GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n);
    let _ = CloseHandle(t);
    r.ok().map(|()| e.TokenIsElevated != 0)
}
/// Windows silently drops keys meant for a program with more rights than ours.
unsafe fn out_of_reach(pid: u32) -> bool {
    if raised(GetCurrentProcess()) == Some(true) { return false }
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
    let r = raised(p);
    let _ = CloseHandle(p);
    r != Some(false)
}
fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}
/// A key by its place on the keyboard as well as its meaning, because a remote console only sees the place.
unsafe fn press(vk: VIRTUAL_KEY, up: bool, far: bool) -> INPUT {
    let mut f = KEYBD_EVENT_FLAGS(0);
    if up { f |= KEYEVENTF_KEYUP }
    if far { f |= KEYEVENTF_EXTENDEDKEY }
    key(vk.0, MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as u16, f)
}
/// The keys that make a character on this layout, or the character itself when no key does.
unsafe fn strokes(c: u16, layout: HKL, plain: bool) -> Vec<INPUT> {
    let named = match c { 9 => Some(VK_TAB), 10 | 13 => Some(VK_RETURN), _ => None };
    if let Some(k) = named { return vec![press(k, false, false), press(k, true, false)] }
    let r = VkKeyScanExW(c, layout);
    let (vk, shift) = (VIRTUAL_KEY((r & 0xff) as u16), (r >> 8) & 0xff);
    // an accent key waits for the next letter and would swallow it
    let accent = MapVirtualKeyExW(vk.0 as u32, MAPVK_VK_TO_CHAR, Some(layout)) & 0x8000_0000 != 0;
    if plain || r == -1 || shift & !7 != 0 || accent {
        return vec![key(0, c, KEYEVENTF_UNICODE), key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)];
    }
    // the right Alt key alone is AltGr; adding Ctrl confuses remote consoles
    let mut hold = vec![];
    if shift & 1 != 0 { hold.push((VK_LSHIFT, false)) }
    if shift & 6 == 6 { hold.push((VK_RMENU, true)) } else {
        if shift & 2 != 0 { hold.push((VK_LCONTROL, false)) }
        if shift & 4 != 0 { hold.push((VK_LMENU, false)) }
    }
    let mut v: Vec<_> = hold.iter().map(|(k, far)| press(*k, false, *far)).collect();
    v.extend([press(vk, false, false), press(vk, true, false)]);
    v.extend(hold.iter().rev().map(|(k, far)| press(*k, true, *far)));
    v
}
unsafe fn send(list: &[INPUT]) -> Result<()> {
    if SendInput(list, size_of::<INPUT>() as i32) as usize == list.len() { Ok(()) } else { Err("Windows did not let the app type there.".into()) }
}

/// Types into the window in front, if it is the one that was meant.
fn write(text: &Secret, plain: bool, into: isize) -> Result<()> {
    unsafe {
        let w = GetForegroundWindow();
        if w.is_invalid() || into != w.0 as isize { return Err("The window you chose isn't in front, so nothing was typed.".into()) }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(w, Some(&mut pid));
        if pid == GetCurrentProcessId() { return Err("That is Vault Desktop itself, so nothing was typed. Choose another window.".into()) }
        if out_of_reach(pid) { return Err("That program runs as administrator, so Windows doesn't let other programs type into it.".into()) }
        // a key that is still down would turn the text into shortcuts
        let end = Instant::now() + Duration::from_secs(4);
        while [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0) {
            if Instant::now() > end { return Err("Let go of Ctrl, Shift and Alt, then try again.".into()) }
            thread::sleep(Duration::from_millis(20));
        }
        let layout = GetKeyboardLayout(thread);
        let caps = !plain && GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0;
        let flip = || send(&[press(VK_CAPITAL, false, false), press(VK_CAPITAL, true, false)]);
        if caps { flip()? }
        let mut done = Ok(());
        for c in text.encode_utf16() {
            // the rest of a password must not end up in a window that jumped to the front
            if GetForegroundWindow() != w { done = Err("Another window came to the front, so typing stopped partway.".into()); break }
            done = send(&strokes(c, layout, plain));
            if done.is_err() { break }
            thread::sleep(PACE);
        }
        if caps { flip()? }
        done
    }
}
/// Types into a window that was in front before ours.
pub fn into(w: isize, text: &Secret, plain: bool) -> Result<()> {
    let _one = Turn::take()?;
    if !bring(w) { return Err("The other window didn't come back to the front, so nothing was typed.".into()) }
    // it needs a moment to give its text box the focus back
    thread::sleep(Duration::from_millis(120));
    write(text, plain, w)
}

unsafe extern "system" fn mouse(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 && w.0 as u32 == WM_LBUTTONUP {
        // the window under the pointer is the one that gets the text, whatever comes to the front after it
        let w = GetAncestor(WindowFromPoint((*(l.0 as *const MSLLHOOKSTRUCT)).pt), GA_ROOT);
        TARGET.store(w.0 as isize, SeqCst);
        CLICK.store(1, SeqCst); PostQuitMessage(0) }
    CallNextHookEx(None, n, w, l)
}
unsafe extern "system" fn escape(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 && (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode == VK_ESCAPE.0 as u32 {
        if w.0 as u32 == WM_KEYDOWN { CLICK.store(2, SeqCst); PostQuitMessage(0) }
        return LRESULT(1);
    }
    CallNextHookEx(None, n, w, l)
}
/// Turns the pointer into a cross until it is dropped.
struct Cross;
impl Cross {
    fn show() -> Cross {
        unsafe {
            for which in [OCR_NORMAL, OCR_IBEAM, OCR_HAND] {
                if let Some(c) = LoadCursorW(None, IDC_CROSS).ok().and_then(|c| CopyIcon(HICON(c.0)).ok()) { let _ = SetSystemCursor(HCURSOR(c.0), which); }
            }
        }
        Cross
    }
}
impl Drop for Cross {
    fn drop(&mut self) {
        unsafe { let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    }
}
/// Waits for the person's next click. False when they pressed Esc or didn't click within a minute.
fn clicked() -> Result<bool> {
    CLICK.store(0, SeqCst);
    unsafe {
        let bad = |e: windows::core::Error| format!("Windows didn't let the app wait for a click: {}", e.message());
        let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0).map_err(bad)?;
        let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(escape), None, 0).map_err(bad);
        let cross = Cross::show();
        let timer = SetTimer(None, 0, 60_000, None);
        let mut msg = MSG::default();
        while k.is_ok() && GetMessageW(&mut msg, None, 0, 0).0 > 0 && msg.message != WM_TIMER {}
        let _ = KillTimer(None, timer);
        drop(cross);
        let _ = UnhookWindowsHookEx(m);
        let _ = UnhookWindowsHookEx(k?);
    }
    Ok(CLICK.load(SeqCst) == 1)
}

/// Types one of an item's values where the person clicks next. False when they changed their mind.
#[tauri::command]
pub async fn type_at_click(window: tauri::WebviewWindow, app: App<'_>, id: String, item: String, what: String, plain: bool) -> Result<bool> {
    let main = window.app_handle().get_webview_window("main");
    let r = slow(&app, move |c| {
        // only to say at once when there is nothing to type
        drop(c.typed(&id, &item, &what)?);
        let _one = Turn::take()?;
        if let Some(w) = &main { let _ = w.minimize(); }
        if !thread::spawn(clicked).join().map_err(|_| "Waiting for a click failed.")?? { return Ok(false) }
        // the click reaches the other program only after we have seen it
        thread::sleep(Duration::from_millis(250));
        // read now, so a vault that locked in the meantime stays shut
        let text = c.typed(&id, &item, &what)?;
        write(&text, plain, TARGET.load(SeqCst)).map(|()| true)
    }).await;
    if !matches!(r, Ok(true)) { tray::open(window.app_handle()) }
    r
}
impl crate::Core {
    /// `login` is the username, a Tab, then the password.
    pub fn typed(&self, id: &str, item: &str, what: &str) -> Result<Secret> {
        match what {
            "totp" => Ok(Secret::new(self.code(id, item)?.code)),
            "login" => { let (u, p) = (self.secret(id, item, "username")?, self.secret(id, item, "password")?); Ok(Secret::new(format!("{}\t{}", *u, *p))) }
            "username" | "password" => self.secret(id, item, what),
            _ => Err("There is nothing like that to type.".into()),
        }
    }
}
#[cfg(test)]
#[test]
fn every_character_gets_a_key_or_is_sent_as_itself() {
    unsafe {
        let layout = GetKeyboardLayout(0);
        for c in "aZ9 !@#~\\é漢".encode_utf16() {
            let v = strokes(c, layout, false);
            assert!(v.len() >= 2 && v.len() % 2 == 0);
            let ups = v.iter().filter(|i| i.Anonymous.ki.dwFlags.contains(KEYEVENTF_KEYUP)).count();
            assert_eq!(ups * 2, v.len(), "every key that goes down comes up");
        }
        assert!(strokes('a' as u16, layout, true)[0].Anonymous.ki.dwFlags.contains(KEYEVENTF_UNICODE));
    }
}

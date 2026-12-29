//! Finding where the person clicks and typing there. Shared by the app and by `vault-typer`, which Windows lets do both in
//! places where it doesn't let the app.
use std::{
    path::PathBuf,
    sync::atomic::{AtomicIsize, AtomicU8, Ordering::SeqCst},
    thread,
    time::{Duration, Instant},
};
use windows::{core::PWSTR, Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM},
    Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TokenUIAccess, TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY},
    System::Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
    UI::{Input::KeyboardAndMouse::*, Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath, KF_FLAG_DEFAULT}, WindowsAndMessaging::*},
}};

type Result<T> = std::result::Result<T, String>;
/// Remote consoles lose keys that come faster.
const PACE: Duration = Duration::from_millis(12);
/// Programs with administrator rights start here.
const HIGH: u32 = 0x3000;
pub const NEEDS_HELP: &str = "Windows blocks typing into VMware machines until you turn it on under Settings, Quick search and typing.";
const ADMIN: &str = "That program runs as administrator, so Windows doesn't let other programs type into it.";

/// 0 while waiting, 1 after a click, 2 after Esc.
static CLICK: AtomicU8 = AtomicU8::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static INNER: AtomicIsize = AtomicIsize::new(0);

/// Where to type: the whole window, and the part of it that was clicked (0 when there was no click).
#[derive(Clone, Copy)]
pub struct Spot { pub window: isize, pub inner: isize }

unsafe fn token<T>(process: HANDLE, what: TOKEN_INFORMATION_CLASS, read: impl Fn(&[u64]) -> T) -> Option<T> {
    let mut t = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut t).ok()?;
    let (mut b, mut n) = ([0u64; 32], 0);
    let r = GetTokenInformation(t, what, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n);
    let _ = CloseHandle(t);
    r.ok().map(|()| read(&b))
}
unsafe fn level(process: HANDLE) -> Option<u32> {
    token(process, TokenIntegrityLevel, |b| {
        let sid = (*(b.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid;
        *GetSidSubAuthority(sid, *GetSidSubAuthorityCount(sid) as u32 - 1)
    })
}
fn special() -> bool { unsafe { token(GetCurrentProcess(), TokenUIAccess, |b| b[0] as u32 != 0) == Some(true) } }
unsafe fn image(process: HANDLE) -> Option<PathBuf> {
    let (mut b, mut n) = ([0u16; 1024], 1024);
    QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
}
/// VMware's own program, from a folder that only an administrator can put it in.
fn is_machine(p: &std::path::Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    ["vmware-vmx.exe", "vmware-vmx-debug.exe", "vmware-vmx-stats.exe"].contains(&&*name) && [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86].iter().any(|id| unsafe {
        let Ok(s) = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) else { return false };
        let dir = s.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(s.0 as _));
        !dir.is_empty() && p.starts_with(dir)
    })
}
#[derive(PartialEq, Debug, Clone, Copy)]
pub enum Reach { Open, Machine, Admin }
/// Windows silently drops keys meant for a program with more rights than ours, and hides clicks on it.
pub fn reach(pid: u32) -> Reach {
    unsafe {
        let mine = level(GetCurrentProcess()).unwrap_or(0);
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return Reach::Admin };
        let (theirs, what) = (level(p), image(p));
        let _ = CloseHandle(p);
        // the helper may do more than the app, but isn't there to help anything into administrator programs
        let most = if special() { HIGH - 1 } else { mine };
        if theirs.is_some_and(|t| t <= most) { Reach::Open } else if what.is_some_and(|w| is_machine(&w)) { Reach::Machine } else { Reach::Admin }
    }
}
fn allowed(pid: u32) -> Result<()> {
    match reach(pid) {
        Reach::Open => Ok(()),
        Reach::Machine if special() => Ok(()),
        Reach::Machine => Err(NEEDS_HELP.into()),
        Reach::Admin => Err(ADMIN.into()),
    }
}
fn owner(w: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(w, Some(&mut pid)); }
    pid
}
/// The program that gets the keys now. It can differ from the one that owns the window around it.
pub fn focused() -> u32 {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(0, &mut g).is_ok() && !g.hwndFocus.is_invalid() { owner(g.hwndFocus) } else { owner(GetForegroundWindow()) }
    }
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
pub fn write(text: &str, plain: bool, into: Spot) -> Result<()> {
    unsafe {
        let w = GetForegroundWindow();
        if w.is_invalid() || into.window != w.0 as isize { return Err("The window you chose isn't in front, so nothing was typed.".into()) }
        let thread = GetWindowThreadProcessId(w, None);
        if owner(w) == GetCurrentProcessId() { return Err("That is Vault Desktop itself, so nothing was typed. Choose another window.".into()) }
        allowed(owner(w))?;
        if into.inner != 0 {
            let inner = owner(HWND(into.inner as *mut _));
            if inner != 0 { allowed(inner)? }
        }
        allowed(focused())?;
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

/// Clicks that only switch windows, so a machine can be brought forward first.
fn switches(root: HWND) -> bool {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(root, &mut b) } as usize;
    ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "TaskListThumbnailWnd", "XamlExplorerHostIslandWindow", "TopLevelWindowForOverflowXamlIsland"].contains(&&*String::from_utf16_lossy(&b[..n]))
}
unsafe extern "system" fn mouse(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 && w.0 as u32 == WM_LBUTTONUP && CLICK.load(SeqCst) == 0 {
        // the window under the pointer is the one that gets the text, whatever comes to the front after it
        let inner = WindowFromPoint((*(l.0 as *const MSLLHOOKSTRUCT)).pt);
        let root = GetAncestor(inner, GA_ROOT);
        if !switches(root) {
            WINDOW.store(root.0 as isize, SeqCst);
            INNER.store(inner.0 as isize, SeqCst);
            CLICK.store(1, SeqCst);
            PostQuitMessage(0)
        }
    }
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
    fn drop(&mut self) { arrow() }
}
/// Gives the pointer its usual look back.
pub fn arrow() {
    unsafe { let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
}
/// A window in front that hides its clicks from us. Waiting on would leave the pointer a cross for nothing.
fn deaf(before: (isize, u32)) -> Result<()> {
    unsafe {
        let now = (GetForegroundWindow().0 as isize, focused());
        if now == before || now.0 == 0 || now.1 == 0 || now.1 == GetCurrentProcessId() { return Ok(()) }
        // a click on the frame around the machine belongs to it as well
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let under = WindowFromPoint(at);
        if GetAncestor(under, GA_ROOT).0 as isize == now.0 { allowed(owner(under))? }
        allowed(now.1)
    }
}
/// Waits for the person's next click. None when they pressed Esc or didn't click within a minute.
pub fn clicked() -> Result<Option<Spot>> {
    CLICK.store(0, SeqCst);
    let mut blind = Ok(());
    unsafe {
        let bad = |e: windows::core::Error| format!("Windows didn't let the app wait for a click: {}", e.message());
        let before = (GetForegroundWindow().0 as isize, focused());
        let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0).map_err(bad)?;
        let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(escape), None, 0).map_err(bad);
        let cross = Cross::show();
        let timer = SetTimer(None, 0, 60, None);
        let end = Instant::now() + Duration::from_secs(60);
        let mut msg = MSG::default();
        while k.is_ok() && GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_TIMER {
                blind = deaf(before);
                if blind.is_err() || Instant::now() > end { break }
            }
        }
        let _ = KillTimer(None, timer);
        drop(cross);
        let _ = UnhookWindowsHookEx(m);
        let _ = UnhookWindowsHookEx(k?);
    }
    if CLICK.load(SeqCst) != 1 { return blind.map(|()| None) }
    // the click reaches the other program only after we have seen it
    thread::sleep(Duration::from_millis(250));
    Ok(Some(Spot { window: WINDOW.load(SeqCst), inner: INNER.load(SeqCst) }))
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
#[cfg(test)]
#[test]
fn only_vmware_itself_counts_as_a_machine() {
    let p = |s: &str| is_machine(std::path::Path::new(s));
    assert!(p(r"C:\Program Files\VMware\VMware Workstation\x64\vmware-vmx.exe"));
    assert!(p(r"C:\Program Files (x86)\VMware\VMware Workstation\x64\VMWARE-VMX.EXE"));
    assert!(!p(r"C:\Users\someone\vmware-vmx.exe") && !p(r"C:\Program Files Fake\vmware-vmx.exe") && !p(r"C:\Program Files\Other\other.exe"));
    assert_eq!(reach(std::process::id()), Reach::Open);
    assert_eq!(reach(4), Reach::Admin, "Windows itself");
}

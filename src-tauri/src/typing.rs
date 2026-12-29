//! Types a value into another program as if from the keyboard, for places that don't allow pasting: remote desktops,
//! virtual machine consoles, and windows that block the clipboard. ClickPaste gave the idea of clicking on the target.
//!
//! The screen of a VMware machine belongs to a system process, so Windows hides clicks on it from us and drops our keys.
//! `vault-typer` does it there. Windows lets it because it is signed and sits in Program Files, which `setup` arranges.
use crate::{engine::{Result, Secret}, passkeys::is_helper, slow, tray, App};
use std::{
    fs::File, io::{Read, Write}, os::windows::io::{AsRawHandle, FromRawHandle}, path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, AtomicU32, Ordering::SeqCst}, mpsc}, thread, time::{Duration, Instant},
};
use tauri::Manager;
use windows::{core::{w, HSTRING, PCWSTR}, Win32::{
    Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_PIPE_CONNECTED, HANDLE, HWND},
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
    System::{Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT}, Threading::{GetExitCodeProcess, WaitForSingleObject}},
    UI::{Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW}, WindowsAndMessaging::*},
}};

#[path = "../../typer/src/keys.rs"]
mod keys;
use keys::{Reach, Spot};

/// Goes up when the helper changes in a way that needs a new copy in Program Files.
const VERSION: &str = "1";
static BUSY: AtomicBool = AtomicBool::new(false);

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

// ---------- the helper
fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into())).join("Vault Desktop")
}
/// The helper, once it is set up. Tests use the one they built, which can do no more than the app.
fn helper() -> Option<PathBuf> {
    if cfg!(debug_assertions) { return std::env::var_os("VAULT_DESKTOP_TYPER").map(PathBuf::from).filter(|p| p.exists()) }
    let p = home().join("vault-typer.exe");
    (p.exists() && std::fs::read_to_string(home().join("version.txt")).is_ok_and(|v| v.trim() == VERSION)).then_some(p)
}
/// Starts a program the way Explorer does, the only way Windows gives one more rights.
fn start(program: &Path, args: &str, admin: bool) -> std::result::Result<HANDLE, windows::core::Error> {
    let (file, args) = (HSTRING::from(program), HSTRING::from(args));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: if admin { w!("runas") } else { w!("open") }, lpFile: PCWSTR(file.as_ptr()), lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0, ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i)? };
    Ok(i.hProcess)
}
/// A helper at work, at the other end of a pipe that only it may use.
struct Hand { pipe: File }
impl Hand {
    fn call(helper: &Path, what: &str) -> Result<Hand> {
        static N: AtomicU32 = AtomicU32::new(0);
        let id = format!("vault-desktop-typer-{}-{}", std::process::id(), N.fetch_add(1, SeqCst));
        let path = format!(r"\\.\pipe\{id}");
        let h = unsafe { CreateNamedPipeW(&HSTRING::from(&path), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 65536, 65536, 0, None) };
        if h.is_invalid() { return Err("The typing helper couldn't be reached.".into()) }
        let pipe = unsafe { File::from_raw_handle(h.0) };
        let p = start(helper, &format!("{id} {what}"), false).map_err(|e| format!("The typing helper didn't start: {}", e.message()))?;
        unsafe { let _ = CloseHandle(p); }
        let (tell, told) = mpsc::channel();
        let wait = thread::spawn(move || {
            let ok = match unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) } { Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(), Ok(()) => true };
            let _ = tell.send(());
            (pipe, ok)
        });
        // a helper that never came would leave us waiting, so we knock ourselves
        if told.recv_timeout(Duration::from_secs(10)).is_err() { let _ = std::fs::OpenOptions::new().read(true).write(true).open(&path); }
        let (pipe, ok) = wait.join().map_err(|_| "The typing helper couldn't be reached.")?;
        if ok && is_helper(&pipe, helper) { Ok(Hand { pipe }) } else { Err("The typing helper didn't answer.".into()) }
    }
    fn line(&mut self) -> Result<String> {
        let (mut v, mut b) = (vec![], [0u8]);
        while v.len() < 1000 {
            match self.pipe.read(&mut b) {
                Ok(1) if b[0] == b'\n' => return Ok(String::from_utf8_lossy(&v).into_owned()),
                Ok(1) => v.push(b[0]),
                _ => break,
            }
        }
        // it may have died while the pointer was a cross
        keys::arrow();
        Err("The typing helper stopped before it was done.".into())
    }
    /// False when the person changed their mind.
    fn ready(&mut self) -> Result<bool> {
        match self.line()?.as_str() { "ready" => Ok(true), "no" => Ok(false), e => Err(e.trim_start_matches("bad ").into()) }
    }
    fn write(mut self, text: &Secret, plain: bool) -> Result<()> {
        let mut head = vec![plain as u8];
        head.extend((text.len() as u32).to_le_bytes());
        self.pipe.write_all(&head).and_then(|()| self.pipe.write_all(text.as_bytes())).map_err(|_| "The typing helper stopped before it was done.")?;
        match self.line()?.as_str() { "ok" => Ok(()), e => Err(e.trim_start_matches("bad ").into()) }
    }
}

/// Types into a window that was in front before ours.
pub fn into(w: isize, text: &Secret, plain: bool) -> Result<()> {
    let _one = Turn::take()?;
    if !bring(w) { return Err("The other window didn't come back to the front, so nothing was typed.".into()) }
    // it needs a moment to give its text box the focus back
    thread::sleep(Duration::from_millis(120));
    if keys::reach(keys::focused()) == Reach::Machine {
        let mut h = Hand::call(&helper().ok_or(keys::NEEDS_HELP)?, &format!("now {w}"))?;
        h.ready()?;
        return h.write(text, plain);
    }
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(HWND(w as *mut _), &mut class) } as usize;
    // VMware keeps the keys to itself until its machine is clicked
    if String::from_utf16_lossy(&class[..n]) == "VMUIFrame" { return Err("The machine isn't taking keys yet. Use Type into another app on the item, then click inside the machine.".into()) }
    keys::write(text, plain, Spot { window: w, inner: 0 })
}

/// Types one of an item's values where the person clicks next. False when they changed their mind.
#[tauri::command]
pub async fn type_at_click(window: tauri::WebviewWindow, app: App<'_>, id: String, item: String, what: String, plain: bool) -> Result<bool> {
    let main = window.app_handle().get_webview_window("main");
    let r = slow(&app, move |c| {
        // only to say at once when there is nothing to type
        drop(c.typed(&id, &item, &what)?);
        let _one = Turn::take()?;
        // With no window in front, the next click always brings one there, even where Windows hides the click itself.
        // It also keeps VMware from taking the pointer as soon as it moves over a machine.
        unsafe { let _ = SetForegroundWindow(GetShellWindow()); }
        if let Some(w) = &main { let _ = w.minimize(); }
        // the text is read only after the click, so a vault that locked in the meantime stays shut
        if let Some(p) = helper() {
            let mut h = Hand::call(&p, "click")?;
            if !h.ready()? { return Ok(false) }
            return h.write(&c.typed(&id, &item, &what)?, plain).map(|()| true);
        }
        let Some(spot) = thread::spawn(keys::clicked).join().map_err(|_| "Waiting for a click failed.")?? else { return Ok(false) };
        keys::write(&c.typed(&id, &item, &what)?, plain, spot).map(|()| true)
    }).await;
    if !matches!(r, Ok(true)) { tray::open(window.app_handle()) }
    r
}

// ---------- setting it up
const NAME: &str = "CN=Vault Desktop typing helper (this PC only)";
/// Windows wants a trusted signature. The key that makes it is thrown away at once, so it can never sign anything else.
fn script(on: bool, from: &Path) -> String {
    let q = |s: &str| s.replace('\'', "''");
    let head = format!(r#"$ErrorActionPreference='Stop'; $env:PSModulePath="$PSHOME\Modules;$env:ProgramFiles\WindowsPowerShell\Modules"
$n='{NAME}'; $d=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'Vault Desktop'; $x="$d\vault-typer.exe"
function Clear-Trust {{ foreach($s in 'My','CA','Root'){{ Get-ChildItem "Cert:\LocalMachine\$s" | Where-Object {{ $_.Subject -eq $n }} | ForEach-Object {{ if($_.HasPrivateKey){{ Remove-Item $_.PSPath -DeleteKey }} else {{ Remove-Item $_.PSPath }} }} }} }}
function Clear-Files {{ foreach($f in $x,"$d\version.txt"){{ if(Test-Path -LiteralPath $f){{ Remove-Item -LiteralPath $f -Force }} }}; if((Test-Path -LiteralPath $d) -and -not (Get-ChildItem -LiteralPath $d -Force)){{ Remove-Item -LiteralPath $d }} }}
"#, NAME = q(NAME));
    if !on { return head + "try { Clear-Files; Clear-Trust } catch { exit 1 }; exit 0" }
    head + &format!(r#"try {{
Clear-Files; Clear-Trust; [void](New-Item -ItemType Directory -Force $d); Copy-Item -LiteralPath '{}' $x
$c=New-SelfSignedCertificate -Type CodeSigningCert -Subject $n -CertStoreLocation Cert:\LocalMachine\My -KeyExportPolicy NonExportable -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 -NotAfter (Get-Date).AddYears(30)
$p=New-Object Security.Cryptography.X509Certificates.X509Certificate2 (,$c.RawData)
$s=New-Object Security.Cryptography.X509Certificates.X509Store 'Root','LocalMachine'; $s.Open('ReadWrite'); $s.Add($p); $s.Close()
$r=Set-AuthenticodeSignature -LiteralPath $x -Certificate $c -HashAlgorithm SHA256
Remove-Item "Cert:\LocalMachine\My\$($c.Thumbprint)" -DeleteKey
if($r.Status -ne 'Valid'){{ throw 'signature' }}
Set-Content -LiteralPath "$d\version.txt" '{VERSION}' -Encoding ascii
}} catch {{ try {{ Clear-Files }} catch {{}}; try {{ Clear-Trust }} catch {{}}; exit 1 }}; exit 0"#, q(&from.display().to_string()))
}
#[tauri::command]
pub fn typer_state() -> &'static str {
    if helper().is_some() { "on" } else if home().join("vault-typer.exe").exists() { "old" } else { "off" }
}
/// Sets the helper up or takes it away. Windows asks the person for administrator approval.
#[tauri::command]
pub async fn typer_set(app: App<'_>, on: bool) -> Result<&'static str> {
    slow(&app, move |_| {
        use base64::Engine;
        let from = std::env::current_exe().unwrap_or_default().with_file_name("typer").join("vault-typer.exe");
        if on && !from.exists() { return Err("The typing helper is missing from this copy of Vault Desktop.".into()) }
        let code = base64::engine::general_purpose::STANDARD.encode(script(on, &from).encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        let shell = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let p = start(&shell, &format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {code}"), true)
            .map_err(|e| if e.code() == ERROR_CANCELLED.to_hresult() { "You didn't approve it, so nothing changed.".to_string() } else { format!("Windows couldn't start the setup: {}", e.message()) })?;
        let mut code = 1;
        unsafe { WaitForSingleObject(p, 90_000); let _ = GetExitCodeProcess(p, &mut code); let _ = CloseHandle(p); }
        if code != 0 { return Err(if on { "The setup didn't finish, so typing into VMware machines is still off." } else { "The helper couldn't be removed. Wait until nothing is being typed, then try again." }.into()) }
        Ok(typer_state())
    }).await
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
fn the_setup_script_is_what_powershell_expects() {
    for (on, name) in [(true, "typer-on"), (false, "typer-off")] {
        let f = std::env::temp_dir().join(format!("{name}-{}.ps1", std::process::id()));
        std::fs::write(&f, script(on, Path::new(r"C:\it's here\vault-typer.exe"))).unwrap();
        // only reads the script, never runs it
        let ask = format!("$e=$null; [void][Management.Automation.Language.Parser]::ParseFile('{}',[ref]$null,[ref]$e); $e.Count", f.display());
        let o = std::process::Command::new("powershell.exe").args(["-NoProfile", "-Command", &ask]).output().unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "0");
    }
    // Windows refuses longer command lines
    assert!(script(true, Path::new(r"C:\x")).len() * 2 * 4 / 3 < 30_000);
}

//! Stands between Windows' passkey prompts and Vault Desktop. Windows only lets an app with a package identity answer
//! its prompts, and closes a running app of that kind when it needs it, so the app itself stays out of the package.
//!
//! This program never sees a private key. It checks that a request really comes from Windows, passes it to the app
//! over a pipe, asks for Windows Hello when the app says so, and hands the app's signature back.
#![windows_subsystem = "windows"]
#[allow(non_snake_case)] // the names Windows gives them
mod api;
mod setup;
#[path = "../ids.rs"]
mod ids;

use api::*;
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    os::windows::io::AsRawHandle,
    ptr::null,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{implement, IUnknown, Interface, Ref, BOOL, GUID, HRESULT, PCWSTR},
    Win32::{
        Foundation::{CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, HANDLE, S_OK, WAIT_OBJECT_0},
        Security::Cryptography::*,
        System::{Com::*, Pipes::GetNamedPipeServerProcessId, Threading::{CreateEventW, WaitForSingleObject}},
        UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY},
    },
};

pub const UNSUPPORTED: HRESULT = HRESULT(0x80090029u32 as i32);
const CANCELLED: HRESULT = HRESULT(0x80090036u32 as i32);
const NOT_FOUND: HRESULT = HRESULT(0x80090011u32 as i32);
const EXISTS: HRESULT = HRESULT(0x8009000Fu32 as i32);
const BAD_SIGNATURE: HRESULT = HRESULT(0x80090006u32 as i32);

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn class() -> GUID {
    GUID::try_from(ids::CLASS).unwrap()
}
pub mod b64 {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B, Engine as _};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn text(v: &[u8]) -> String {
        B.encode(v)
    }
    pub fn bytes(s: &str) -> Option<Vec<u8>> {
        B.decode(s).ok()
    }
    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&text(v))
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<u8>, D::Error> {
        bytes(&String::deserialize(d)?).ok_or(serde::de::Error::custom("not base64"))
    }
}

/// Checks a signature that Windows made over `data` with a key only it has.
unsafe fn signed(key: &[u8], data: &[u8], signature: &[u8]) -> Result<(), HRESULT> {
    let fail = |e: windows::core::Error| e.code();
    let mut hash = [0u8; 32];
    BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).ok().map_err(fail)?;
    let mut provider = NCRYPT_PROV_HANDLE::default();
    NCryptOpenStorageProvider(&mut provider, PCWSTR::null(), 0).map_err(fail)?;
    let mut k = NCRYPT_KEY_HANDLE::default();
    let r = NCryptImportKey(provider, None, BCRYPT_PUBLIC_KEY_BLOB, None, &mut k, key, NCRYPT_FLAGS(0)).and_then(|()| {
        let rsa = key.get(..4) == Some(&BCRYPT_RSAPUBLIC_MAGIC.0.to_le_bytes());
        let pad = BCRYPT_PSS_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM, cbSalt: 32 };
        let r = NCryptVerifySignature(k, rsa.then_some((&raw const pad).cast()), &hash, signature, if rsa { NCRYPT_FLAGS(BCRYPT_PAD_PSS.0) } else { NCRYPT_FLAGS(0) });
        let _ = NCryptFreeObject(NCRYPT_HANDLE(k.0));
        r
    });
    let _ = NCryptFreeObject(NCRYPT_HANDLE(provider.0));
    r.map_err(|_| BAD_SIGNATURE)
}
type GetKey = unsafe extern "system" fn(*const GUID, *mut u32, *mut *mut u8) -> HRESULT;
unsafe fn key(name: &str) -> Result<Vec<u8>, HRESULT> {
    let (f, c) = (find::<GetKey>(name)?, class());
    bytes("WebAuthNPluginFreePublicKeyResponse", |n, p| f(&c, n, p))
}
/// Test builds take requests from the test client, which signs with this word, and skip Windows Hello for them.
fn testing(signature: &[u8]) -> bool {
    cfg!(debug_assertions) && signature == b"test"
}
unsafe fn from_windows(data: &[u8], signature: &[u8]) -> Result<(), HRESULT> {
    if testing(signature) { Ok(()) } else { signed(&key("WebAuthNPluginGetOperationSigningPublicKey")?, data, signature) }
}
/// Asks for Windows Hello, and checks that the yes is about this very request.
unsafe fn hello(r: &Request, body: &[u8], ask: &Value) -> Result<(), HRESULT> {
    if testing(slice(r.signature, r.signature_len)) {
        return Ok(());
    }
    let f: unsafe extern "system" fn(*const Verify, *mut u32, *mut *mut u8) -> HRESULT = find("WebAuthNPluginPerformUserVerification")?;
    let (user, hint) = (wide(ask["user"].as_str().unwrap_or_default()), wide(ask["hint"].as_str().unwrap_or_default()));
    let own = ask["hwnd"].as_u64().unwrap_or(0) as usize as *mut c_void;
    let v = Verify { hwnd: if own.is_null() { r.hwnd } else { own }, transaction: &r.transaction, user: PCWSTR(user.as_ptr()), hint: PCWSTR(hint.as_ptr()) };
    let yes = bytes("WebAuthNPluginFreeUserVerificationResponse", |n, p| f(&v, n, p))?;
    signed(&key("WebAuthNPluginGetUserVerificationPublicKey")?, body, &yes)
}

fn pipe_name() -> String {
    let v = |k| std::env::var(k).unwrap_or_default();
    format!(r"\\.\pipe\vault-desktop-passkeys{}-{}-{}", if cfg!(debug_assertions) { "-dev" } else { "" }, v("USERDOMAIN"), v("USERNAME"))
}
fn connect() -> Option<File> {
    for _ in 0..40 {
        match std::fs::OpenOptions::new().read(true).write(true).open(pipe_name()) {
            Ok(f) => return Some(f),
            Err(e) if e.raw_os_error() == Some(231) => std::thread::sleep(Duration::from_millis(25)), // all ends busy
            Err(_) => return None,
        }
    }
    None
}
/// Opens the app, outside this package so that Windows leaves it alone.
unsafe fn start_app() -> Option<()> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    // test builds must not open the real app and its accounts
    let exe = if cfg!(debug_assertions) { dir.join("examples").join("probe.exe") } else { dir.parent()?.join("vault-desktop.exe") };
    if !exe.is_file() {
        return None;
    }
    // Explorer starts it as if it had been double-clicked. A child of this program would belong to the package.
    let _ = AllowSetForegroundWindow(ASFW_ANY);
    std::process::Command::new("explorer.exe").arg(exe).spawn().ok().map(|_| ())
}
unsafe fn app(start: bool) -> Option<File> {
    if let Some(f) = connect() {
        let mut pid = 0;
        if GetNamedPipeServerProcessId(HANDLE(f.as_raw_handle()), &mut pid).is_ok() {
            let _ = AllowSetForegroundWindow(pid);
        }
        return Some(f);
    }
    if !start || start_app().is_none() {
        return None;
    }
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(f) = connect() {
            return Some(f);
        }
    }
    None
}
fn send(mut f: &File, v: &Value) -> Result<(), HRESULT> {
    f.write_all(format!("{v}\n").as_bytes()).map_err(|_| CANCELLED)
}
fn read(f: &mut BufReader<&File>) -> Result<Value, HRESULT> {
    let mut line = String::new();
    f.by_ref().take(1 << 20).read_line(&mut line).map_err(|_| CANCELLED)?;
    serde_json::from_str(&line).map_err(|_| CANCELLED)
}
/// Passes one request to the app and sees it through.
unsafe fn ask(r: &Request, body: &[u8], question: Value) -> Result<Value, HRESULT> {
    let f = app(true).ok_or(E_FAIL)?;
    send(&f, &question)?;
    let mut lines = BufReader::new(&f);
    loop {
        let a = read(&mut lines)?;
        if a["verify"].is_object() {
            let ok = hello(r, body, &a["verify"]);
            send(&f, &json!({ "verified": ok.is_ok() }))?;
            ok?;
        } else if let Some(e) = a["error"].as_str() {
            return Err(match e { "missing" => NOT_FOUND, "exists" => EXISTS, "cancelled" => CANCELLED, _ => E_FAIL });
        } else {
            return Ok(a);
        }
    }
}
fn field(v: &Value, k: &str) -> Result<Vec<u8>, HRESULT> {
    v[k].as_str().and_then(b64::bytes).ok_or(E_FAIL)
}
unsafe fn ids(l: &CredList) -> Vec<String> {
    if l.list.is_null() { return vec![] }
    (0..l.len as usize).filter_map(|i| (*l.list.add(i)).as_ref()).map(|c| b64::text(slice(c.id, c.id_len))).collect()
}
struct Decoded<T>(*mut T, &'static str);
impl<T> Drop for Decoded<T> {
    fn drop(&mut self) {
        unsafe { if let Ok(f) = find::<Free>(self.1) { f(self.0.cast()) } }
    }
}
unsafe fn decode<T>(name: &str, free: &'static str, body: &[u8]) -> Result<Decoded<T>, HRESULT> {
    let f: unsafe extern "system" fn(u32, *const u8, *mut *mut T) -> HRESULT = find(name)?;
    let mut p = std::ptr::null_mut();
    f(body.len() as u32, body.as_ptr(), &mut p).ok().map_err(|e| e.code())?;
    if p.is_null() { Err(E_FAIL) } else { Ok(Decoded(p, free)) }
}
unsafe fn encode<T>(name: &str, v: &T) -> Result<Response, HRESULT> {
    let f: unsafe extern "system" fn(*const T, *mut u32, *mut *mut u8) -> HRESULT = find(name)?;
    let mut r = Response { len: 0, body: std::ptr::null_mut() };
    f(v, &mut r.len, &mut r.body).ok().map_err(|e| e.code())?; // allocated the way COM wants it
    Ok(r)
}
fn name_of(r: &Request) -> String {
    format!("{:?}", r.transaction)
}

const PUBLIC_KEY: PCWSTR = windows::core::w!("public-key");

unsafe fn get(r: &Request) -> Result<Response, HRESULT> {
    let body = slice(r.body, r.body_len);
    from_windows(body, slice(r.signature, r.signature_len))?;
    let d = decode::<GetRequest>("WebAuthNDecodeGetAssertionRequest", "WebAuthNFreeDecodedGetAssertionRequest", body)?;
    let q = &*d.0;
    let a = ask(r, body, json!({
        "ask": "get", "id": name_of(r), "hwnd": r.hwnd as usize, "rp": String::from_utf8_lossy(slice(q.rp, q.rp_len)), "hash": b64::text(slice(q.hash, q.hash_len)), "allow": ids(&q.allow),
    }))?;
    let (id, data, signature, user) = (field(&a, "cred")?, field(&a, "data")?, field(&a, "signature")?, field(&a, "user")?);
    let (user_name, display) = (wide(a["userName"].as_str().unwrap_or_default()), wide(a["display"].as_str().unwrap_or_default()));
    let u = User { version: 1, id_len: user.len() as u32, id: user.as_ptr(), name: PCWSTR(user_name.as_ptr()), icon: PCWSTR::null(), display: PCWSTR(display.as_ptr()) };
    let mut out: GetResponse = std::mem::zeroed();
    out.assertion.version = 6;
    (out.assertion.data_len, out.assertion.data) = (data.len() as u32, data.as_ptr());
    (out.assertion.signature_len, out.assertion.signature) = (signature.len() as u32, signature.as_ptr());
    out.assertion.cred = PlainCred { version: 1, id_len: id.len() as u32, id: id.as_ptr(), kind: PUBLIC_KEY };
    (out.assertion.user_len, out.assertion.user) = (user.len() as u32, user.as_ptr());
    out.user = if user.is_empty() { null() } else { &u };
    encode("WebAuthNEncodeGetAssertionResponse", &out)
}
unsafe fn make(r: &Request) -> Result<Response, HRESULT> {
    let body = slice(r.body, r.body_len);
    from_windows(body, slice(r.signature, r.signature_len))?;
    let d = decode::<MakeRequest>("WebAuthNDecodeMakeCredentialRequest", "WebAuthNFreeDecodedMakeCredentialRequest", body)?;
    let q = &*d.0;
    // ES256 is the only kind of key Bitwarden's apps all know
    if q.algs.is_null() || !(0..q.algs_len as usize).any(|i| (*q.algs.add(i)).alg == -7) {
        return Err(UNSUPPORTED);
    }
    let (rp, u) = (q.rp_info.as_ref().ok_or(E_INVALIDARG)?, q.user.as_ref().ok_or(E_INVALIDARG)?);
    let a = ask(r, body, json!({
        "ask": "make", "id": name_of(r), "hwnd": r.hwnd as usize, "rp": String::from_utf8_lossy(slice(q.rp, q.rp_len)), "rpName": text(rp.name),
        "user": b64::text(slice(u.id, u.id_len)), "userName": text(u.name), "display": text(u.display), "exclude": ids(&q.exclude), "aaguid": b64::text(&setup::AAGUID),
    }))?;
    let data = field(&a, "data")?;
    let mut out: Attestation = std::mem::zeroed();
    out.version = 8;
    out.format = windows::core::w!("none");
    (out.data_len, out.data) = (data.len() as u32, data.as_ptr());
    encode("WebAuthNEncodeMakeCredentialResponse", &out)
}

static BUSY: AtomicUsize = AtomicUsize::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// Keeps the program alive while it works.
struct Working;
impl Working {
    fn new() -> Self {
        BUSY.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for Working {
    fn drop(&mut self) {
        LAST.store(now(), Ordering::SeqCst);
        BUSY.fetch_sub(1, Ordering::SeqCst);
    }
}
unsafe fn answer(r: *const Request, out: *mut Response, f: unsafe fn(&Request) -> Result<Response, HRESULT>) -> HRESULT {
    let _w = Working::new();
    let (Some(r), false) = (r.as_ref(), out.is_null()) else { return E_INVALIDARG };
    out.write(Response { len: 0, body: std::ptr::null_mut() });
    if r.kind != 1 {
        return UNSUPPORTED;
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(r))) {
        Ok(Ok(v)) => { out.write(v); S_OK }
        Ok(Err(h)) => h,
        Err(_) => E_FAIL,
    }
}

#[implement(IPluginAuthenticator)]
struct Plugin;
impl IPluginAuthenticator_Impl for Plugin_Impl {
    unsafe fn MakeCredential(&self, r: *const Request, out: *mut Response) -> HRESULT {
        answer(r, out, make)
    }
    unsafe fn GetAssertion(&self, r: *const Request, out: *mut Response) -> HRESULT {
        answer(r, out, get)
    }
    unsafe fn CancelOperation(&self, r: *const Cancel) -> HRESULT {
        let _w = Working::new();
        let Some(r) = r.as_ref() else { return E_INVALIDARG };
        // only ever stops something, so it is taken without checking the signature
        if let Some(f) = app(false) {
            let _ = send(&f, &json!({ "ask": "cancel", "id": format!("{:?}", r.transaction) }));
            let _ = read(&mut BufReader::new(&f));
        }
        S_OK
    }
    unsafe fn GetLockStatus(&self, status: *mut i32) -> HRESULT {
        let _w = Working::new();
        if status.is_null() {
            return E_INVALIDARG;
        }
        let open = app(false).is_some_and(|f| send(&f, &json!({ "ask": "status" })).is_ok() && read(&mut BufReader::new(&f)).is_ok_and(|v| v["open"] == true));
        status.write(open.into());
        S_OK
    }
}
#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> windows::core::Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let p: IPluginAuthenticator = Plugin.into();
        unsafe { p.query(iid, out).ok() }
    }
    fn LockServer(&self, _: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}
/// Set when the feature is turned off. Windows waits half a minute for programs that stay open when it removes a package.
pub fn quit_signal() -> Option<HANDLE> {
    let name = wide(&format!("Local\\{}.Quit", ids::PACKAGE));
    unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())).ok() }
}
fn serve() -> Result<(), String> {
    let f: IClassFactory = Factory.into();
    LAST.store(now(), Ordering::SeqCst);
    let c = unsafe { CoRegisterClassObject(&class(), &f, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE) }.map_err(|e| e.to_string())?;
    let quit = quit_signal();
    while BUSY.load(Ordering::SeqCst) > 0 || now().saturating_sub(LAST.load(Ordering::SeqCst)) < 60 {
        match quit {
            Some(q) => if unsafe { WaitForSingleObject(q, 1000) } == WAIT_OBJECT_0 { std::process::exit(0) },
            None => std::thread::sleep(Duration::from_secs(1)),
        }
    }
    unsafe { let _ = CoRevokeClassObject(c); }
    std::thread::sleep(Duration::from_millis(500));
    while BUSY.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

fn main() {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let r = match std::env::args().nth(1).as_deref() {
        Some("serve") => serve(),
        Some("add") => setup::add(),
        Some("drop") => setup::drop(),
        Some("state") => { println!("{}", setup::state()); Ok(()) }
        Some("sync") => serde_json::from_reader(std::io::stdin()).map_err(|e| e.to_string()).and_then(setup::sync),
        _ => Err("Vault Desktop runs this itself.".into()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

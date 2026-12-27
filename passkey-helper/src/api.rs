//! The parts of webauthn.dll that passkey providers use, from webauthn.h and webauthnplugin.h (SDK 10.0.26100).
//! They are looked up while running, because older versions of Windows don't have them.
use std::{ffi::c_void, ptr::null_mut};
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCSTR, PCWSTR};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

#[repr(C)]
pub struct Request {
    pub hwnd: *mut c_void,
    pub transaction: GUID,
    pub signature_len: u32,
    pub signature: *const u8,
    pub kind: u32,
    pub body_len: u32,
    pub body: *const u8,
}
#[repr(C)]
pub struct Response {
    pub len: u32,
    pub body: *mut u8,
}
#[repr(C)]
pub struct Cancel {
    pub transaction: GUID,
    pub signature_len: u32,
    pub signature: *const u8,
}
#[interface("d26bcf6f-b54c-43ff-9f06-d5bf148625f7")]
pub unsafe trait IPluginAuthenticator: IUnknown {
    pub fn MakeCredential(&self, request: *const Request, response: *mut Response) -> HRESULT;
    pub fn GetAssertion(&self, request: *const Request, response: *mut Response) -> HRESULT;
    pub fn CancelOperation(&self, request: *const Cancel) -> HRESULT;
    pub fn GetLockStatus(&self, status: *mut i32) -> HRESULT;
}

#[repr(C)]
pub struct AddOptions {
    pub name: PCWSTR,
    pub class: *const GUID,
    pub rp: PCWSTR,
    pub light: PCWSTR,
    pub dark: PCWSTR,
    pub info_len: u32,
    pub info: *const u8,
    pub rps_len: u32,
    pub rps: *const PCWSTR,
}
#[repr(C)]
pub struct Details {
    pub id_len: u32,
    pub id: *const u8,
    pub rp: PCWSTR,
    pub rp_name: PCWSTR,
    pub user_len: u32,
    pub user: *const u8,
    pub user_name: PCWSTR,
    pub display: PCWSTR,
}
#[repr(C)]
pub struct Verify {
    pub hwnd: *mut c_void,
    pub transaction: *const GUID,
    pub user: PCWSTR,
    pub hint: PCWSTR,
}
#[repr(C)]
pub struct Rp {
    pub version: u32,
    pub id: PCWSTR,
    pub name: PCWSTR,
    pub icon: PCWSTR,
}
#[repr(C)]
pub struct User {
    pub version: u32,
    pub id_len: u32,
    pub id: *const u8,
    pub name: PCWSTR,
    pub icon: PCWSTR,
    pub display: PCWSTR,
}
#[repr(C)]
pub struct Alg {
    pub version: u32,
    pub kind: PCWSTR,
    pub alg: i32,
}
#[repr(C)]
pub struct Cred {
    pub version: u32,
    pub id_len: u32,
    pub id: *const u8,
    pub kind: PCWSTR,
    pub transports: u32,
}
#[repr(C)]
pub struct CredList {
    pub len: u32,
    pub list: *const *const Cred,
}
/// The start of WEBAUTHN_CTAPCBOR_MAKE_CREDENTIAL_REQUEST. Windows allocates it, so the rest can be left off.
#[repr(C)]
pub struct MakeRequest {
    pub version: u32,
    pub rp_len: u32,
    pub rp: *const u8,
    pub hash_len: u32,
    pub hash: *const u8,
    pub rp_info: *const Rp,
    pub user: *const User,
    pub algs_len: u32,
    pub algs: *const Alg,
    pub exclude: CredList,
}
/// The start of WEBAUTHN_CTAPCBOR_GET_ASSERTION_REQUEST.
#[repr(C)]
pub struct GetRequest {
    pub version: u32,
    pub rp_id: PCWSTR,
    pub rp_len: u32,
    pub rp: *const u8,
    pub hash_len: u32,
    pub hash: *const u8,
    pub allow: CredList,
}
/// WEBAUTHN_CREDENTIAL_ATTESTATION up to version 1, then room for the later versions, which stay zero.
#[repr(C)]
pub struct Attestation {
    pub version: u32,
    pub format: PCWSTR,
    pub data_len: u32,
    pub data: *const u8,
    pub rest: [u64; 40],
}
#[repr(C)]
pub struct PlainCred {
    pub version: u32,
    pub id_len: u32,
    pub id: *const u8,
    pub kind: PCWSTR,
}
/// WEBAUTHN_ASSERTION, all six versions.
#[repr(C)]
pub struct Assertion {
    pub version: u32,
    pub data_len: u32,
    pub data: *const u8,
    pub signature_len: u32,
    pub signature: *const u8,
    pub cred: PlainCred,
    pub user_len: u32,
    pub user: *const u8,
    pub extensions: (u32, *const c_void),
    pub blob: (u32, *const u8, u32),
    pub hmac: *const c_void,
    pub transport: u32,
    pub outputs: (u32, *const u8),
    pub client: (u32, *const u8),
    pub json: (u32, *const u8),
}
#[repr(C)]
pub struct GetResponse {
    pub assertion: Assertion,
    pub user: *const User,
    pub count: u32,
    pub selected: i32,
    pub blob: (u32, *const u8),
    pub outputs: (u32, *const u8),
}

/// Looks up a function. The caller names its type, which has to match the header.
pub unsafe fn find<T: Copy>(name: &str) -> Result<T, HRESULT> {
    const { assert!(size_of::<T>() == size_of::<usize>()) };
    let c = std::ffi::CString::new(name).unwrap();
    let dll = LoadLibraryExW(windows::core::w!("webauthn.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|e| e.code())?;
    let f = GetProcAddress(dll, PCSTR(c.as_ptr().cast())).ok_or(super::UNSUPPORTED)?;
    Ok(std::mem::transmute_copy(&f))
}
pub type Free = unsafe extern "system" fn(*const c_void);
/// Calls a function that hands back bytes, and copies them out.
pub unsafe fn bytes(free: &str, get: impl FnOnce(*mut u32, *mut *mut u8) -> HRESULT) -> Result<Vec<u8>, HRESULT> {
    let (mut len, mut p) = (0, null_mut());
    get(&mut len, &mut p).ok().map_err(|e| e.code())?;
    if p.is_null() {
        return Err(windows::Win32::Foundation::E_FAIL);
    }
    let out = std::slice::from_raw_parts(p, len as usize).to_vec();
    if let Ok(f) = find::<Free>(free) {
        f(p.cast());
    }
    Ok(out)
}
pub unsafe fn slice<'a>(p: *const u8, len: u32) -> &'a [u8] {
    if p.is_null() { &[] } else { std::slice::from_raw_parts(p, len as usize) }
}
pub unsafe fn text(p: PCWSTR) -> String {
    if p.is_null() { String::new() } else { String::from_utf16_lossy(p.as_wide()) }
}

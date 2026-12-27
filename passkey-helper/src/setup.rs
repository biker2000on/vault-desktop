//! Adding ourselves to Windows' passkey apps, and telling Windows which passkeys exist. All of it needs the package
//! identity, so the app registers the package first (src-tauri/src/package.rs).
use crate::{api::*, class, ids, wide};
use serde::{Deserialize, Serialize};
use std::ptr::null_mut;
use windows::{
    core::{GUID, HRESULT, PCWSTR},
    Win32::{Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER}, Storage::Packaging::Appx::GetCurrentPackageFullName},
};

type R<T> = Result<T, String>;
const EXISTS: HRESULT = HRESULT(0x8009000Fu32 as i32);
const MISSING: HRESULT = HRESULT(0x80090011u32 as i32);

/// Identifies this kind of authenticator to websites. It is our own, because this is not Bitwarden's app.
pub const AAGUID: [u8; 16] = [0x8e, 0x1c, 0x4a, 0x57, 0x2f, 0x0b, 0x4d, 0x93, 0xa6, 0x71, 0x3d, 0xc9, 0x5e, 0x60, 0xb2, 0x18];

/// What the CTAP command authenticatorGetInfo would say:
/// {1: ["FIDO_2_0", "FIDO_2_1"], 3: aaguid, 4: {rk, up, uv}, 9: ["internal"], 10: [{alg: -7, type: "public-key"}]}
fn info() -> Vec<u8> {
    let mut v = vec![0xa5, 0x01, 0x82, 0x68];
    v.extend(b"FIDO_2_0");
    v.push(0x68);
    v.extend(b"FIDO_2_1");
    v.extend([0x03, 0x50]);
    v.extend(AAGUID);
    v.extend(b"\x04\xa3\x62rk\xf5\x62up\xf5\x62uv\xf5\x09\x81\x68internal\x0a\x81\xa2\x63alg\x26\x64type\x6apublic-key");
    v
}

pub fn identity() -> bool {
    let mut n = 0;
    let e = unsafe { GetCurrentPackageFullName(&mut n, None) };
    e == ERROR_INSUFFICIENT_BUFFER && e != APPMODEL_ERROR_NO_PACKAGE
}
fn say(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {} ({:#010X})", e.message(), e.code().0)
}
fn hr(what: &str, h: HRESULT) -> R<()> {
    h.ok().map_err(say(what))
}
pub fn add() -> R<()> {
    let (name, rp, logo, info, class) = (wide(ids::NAME), wide("vaultdesktop.local"), wide(LOGO), info(), class());
    let o = AddOptions { name: PCWSTR(name.as_ptr()), class: &class, rp: PCWSTR(rp.as_ptr()), light: PCWSTR(logo.as_ptr()), dark: PCWSTR(logo.as_ptr()), info_len: info.len() as u32, info: info.as_ptr(), rps_len: 0, rps: std::ptr::null() };
    unsafe {
        let f: unsafe extern "system" fn(*const AddOptions, *mut *mut std::ffi::c_void) -> HRESULT = find("WebAuthNPluginAddAuthenticator").map_err(|h| h.message())?;
        let mut r = null_mut();
        let h = f(&o, &mut r);
        if !r.is_null() {
            if let Ok(free) = find::<Free>("WebAuthNPluginFreeAddAuthenticatorResponse") { free(r) }
        }
        if h == EXISTS { Ok(()) } else { hr("Windows did not add Vault Desktop to its passkey apps", h) }
    }
}
pub fn drop() -> R<()> {
    if let Some(q) = crate::quit_signal() {
        unsafe { let _ = windows::Win32::System::Threading::SetEvent(q); }
        // long enough for the other copy to see it, since the signal goes away with this one
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let c = class();
    for n in ["WebAuthNPluginAuthenticatorRemoveAllCredentials", "WebAuthNPluginRemoveAuthenticator"] {
        unsafe {
            let f: unsafe extern "system" fn(*const GUID) -> HRESULT = find(n).map_err(|h| h.message())?;
            let h = f(&c);
            if h != MISSING { hr("Windows did not remove Vault Desktop from its passkey apps", h)? }
        }
    }
    Ok(())
}

/// `unsupported`, `off`, `waiting` for the switch in Windows Settings, or `on`.
pub fn state() -> &'static str {
    unsafe {
        let Ok(f) = find::<unsafe extern "system" fn(*const GUID, *mut i32) -> HRESULT>("WebAuthNPluginGetAuthenticatorState") else { return "unsupported" };
        let mut s = 0;
        if !identity() || f(&class(), &mut s).is_err() { "off" } else if s == 0 { "waiting" } else { "on" }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Known {
    #[serde(with = "crate::b64")]
    pub id: Vec<u8>,
    pub rp: String,
    pub rp_name: String,
    #[serde(with = "crate::b64")]
    pub user: Vec<u8>,
    pub user_name: String,
    pub display: String,
}
#[derive(Deserialize)]
pub struct Sync {
    /// Ids that may no longer be offered, written like the ones in `add`.
    remove: Vec<String>,
    add: Vec<Known>,
}
/// Brings Windows' own list in line. It holds websites and usernames, never keys.
pub fn sync(s: Sync) -> R<()> {
    let c = class();
    unsafe {
        type Change = unsafe extern "system" fn(*const GUID, u32, *const Details) -> HRESULT;
        let all: unsafe extern "system" fn(*const GUID, *mut u32, *mut *mut Details) -> HRESULT = find("WebAuthNPluginAuthenticatorGetAllCredentials").map_err(|h| h.message())?;
        let (mut n, mut p) = (0, null_mut::<Details>());
        let h = all(&c, &mut n, &mut p);
        if h != MISSING { hr("Windows did not list its passkeys", h)? }
        let have: Vec<Known> = (0..if p.is_null() { 0 } else { n as usize }).map(|i| { let d = &*p.add(i); Known { id: slice(d.id, d.id_len).into(), rp: text(d.rp), rp_name: text(d.rp_name), user: slice(d.user, d.user_len).into(), user_name: text(d.user_name), display: text(d.display) } }).collect();
        if !p.is_null() {
            if let Ok(f) = find::<unsafe extern "system" fn(u32, *mut Details)>("WebAuthNPluginAuthenticatorFreeCredentialDetailsArray") { f(n, p) }
        }
        let gone = |k: &&Known| s.remove.contains(&crate::b64::text(&k.id)) || s.add.iter().any(|a| a.id == k.id && a != *k);
        let old: Vec<Known> = have.iter().filter(gone).cloned().collect();
        let new: Vec<Known> = s.add.iter().filter(|a| !have.contains(a)).cloned().collect();
        for (name, list) in [("WebAuthNPluginAuthenticatorRemoveCredentials", old), ("WebAuthNPluginAuthenticatorAddCredentials", new)] {
            if list.is_empty() { continue }
            let words: Vec<[Vec<u16>; 4]> = list.iter().map(|k| [&k.rp, &k.rp_name, &k.user_name, &k.display].map(|t| wide(t))).collect();
            let d: Vec<Details> = list.iter().zip(&words).map(|(k, w)| Details { id_len: k.id.len() as u32, id: k.id.as_ptr(), rp: PCWSTR(w[0].as_ptr()), rp_name: PCWSTR(w[1].as_ptr()), user_len: k.user.len() as u32, user: k.user.as_ptr(), user_name: PCWSTR(w[2].as_ptr()), display: PCWSTR(w[3].as_ptr()) }).collect();
            let f: Change = find(name).map_err(|h| h.message())?;
            hr("Windows did not update its list of passkeys", f(&c, d.len() as u32, d.as_ptr()))?;
        }
    }
    Ok(())
}

/// The app's icon as base64 SVG, which Windows shows in its prompts.
const LOGO: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/package/logo.txt"));

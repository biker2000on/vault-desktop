//! Unlocking with Windows Hello. Off until the person turns it on for a vault.
//!
//! What is kept is the vault's own key, never the master password. It is encrypted with a key that only exists while
//! Windows Hello signs a random challenge, which it does after a face, finger or PIN check, and then once more for this
//! Windows account. Items that ask for the master password again still do.
use crate::{agents, engine::{Result, Secret}, slow, vault::View, App, Core, Reply};
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use base64::{prelude::BASE64_STANDARD as B64, Engine as _};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, thread, time::Duration};
use windows::{
    core::{w, Array, HSTRING},
    Security::{Credentials::*, Cryptography::CryptographicBuffer},
    Win32::{
        Foundation::{LocalFree, HLOCAL},
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
        UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow},
    },
};
use zeroize::Zeroizing;

#[derive(Serialize, Deserialize)]
struct Kept {
    challenge: String,
    nonce: String,
    data: String,
}
const STALE: &str = "Windows Hello can't open this vault any more. Type your master password, then turn Windows Hello on again in Settings.";

/// Protects or opens something for this Windows account.
pub fn own(data: &[u8], seal: bool) -> Result<Zeroizing<Vec<u8>>> {
    let i = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as _ };
    let mut o = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let r = if seal { CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) } else { CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) };
        r.map_err(|_| STALE)?;
        let v = Zeroizing::new(std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec());
        std::slice::from_raw_parts_mut(o.pbData, o.cbData as usize).fill(0);
        LocalFree(Some(HLOCAL(o.pbData as _)));
        Ok(v)
    }
}
/// The Hello window opens behind others when a program without a console asks for it.
fn raise() {
    thread::spawn(|| for _ in 0..40 {
        thread::sleep(Duration::from_millis(100));
        if let Ok(h) = unsafe { FindWindowW(w!("Credential Dialog Xaml Host"), None) } { unsafe { let _ = SetForegroundWindow(h); } return }
    });
}
/// The key that Windows Hello makes from a challenge. It is always the same one for the same challenge.
fn key(name: &str, challenge: &[u8], fresh: bool) -> Result<Zeroizing<[u8; 32]>> {
    let seal = |sig: &[u8]| Zeroizing::new(<[u8; 32]>::from(Sha256::new().chain_update(b"vault-desktop hello 1").chain_update(sig).finalize()));
    #[cfg(debug_assertions)]
    if std::env::var_os("VAULT_DESKTOP_HELLO").is_some() {
        return if agents::hello(0, "")? { Ok(seal(challenge)) } else { Err("Windows Hello was cancelled.".into()) };
    }
    let why = |s: KeyCredentialStatus| match s {
        KeyCredentialStatus::UserCanceled | KeyCredentialStatus::UserPrefersPassword => "Windows Hello was cancelled.",
        KeyCredentialStatus::SecurityDeviceLocked => "Windows Hello is locked after too many tries. Use your master password.",
        KeyCredentialStatus::NotFound => STALE,
        _ => "Windows Hello did not work. Use your master password.",
    };
    let go = || -> windows::core::Result<Result<Zeroizing<[u8; 32]>>> {
        let name = HSTRING::from(name);
        raise();
        let r = if fresh { KeyCredentialManager::RequestCreateAsync(&name, KeyCredentialCreationOption::ReplaceExisting)? } else { KeyCredentialManager::OpenAsync(&name)? }.join()?;
        if r.Status()? != KeyCredentialStatus::Success { return Ok(Err(why(r.Status()?).into())) }
        raise();
        let s = r.Credential()?.RequestSignAsync(&CryptographicBuffer::CreateFromByteArray(challenge)?)?.join()?;
        if s.Status()? != KeyCredentialStatus::Success { return Ok(Err(why(s.Status()?).into())) }
        let mut out = Array::<u8>::new();
        CryptographicBuffer::CopyToByteArray(&s.Result()?, &mut out)?;
        Ok(Ok(seal(&out)))
    };
    go().map_err(|e| format!("Windows Hello did not work: {}", e.message()))?
}
fn name(id: &str) -> String {
    format!("VaultDesktop-{id}")
}
fn forget_key(id: &str) {
    #[cfg(debug_assertions)]
    if std::env::var_os("VAULT_DESKTOP_HELLO").is_some() { return }
    let _ = KeyCredentialManager::DeleteAsync(&HSTRING::from(name(id))).and_then(|r| r.join());
}
fn supported() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("VAULT_DESKTOP_HELLO").is_some() { return true }
    KeyCredentialManager::IsSupportedAsync().and_then(|r| r.join()).unwrap_or(false)
}

impl Core {
    fn hello_file(&self, id: &str) -> PathBuf {
        self.dir.join(format!("hello-{id}.json"))
    }
    pub fn hello_ready(&self, id: &str) -> bool {
        self.hello_file(id).is_file() && self.account(id).is_ok_and(|a| a.engine == "rbw")
    }
    pub fn hello_forget(&self, id: &str) {
        if fs::remove_file(self.hello_file(id)).is_ok() { forget_key(id) }
    }
    fn hello_on(&self, id: &str, password: &Secret) -> Result<()> {
        let (a, q) = (self.account(id)?, self.queue(id));
        let secret = { let _one = q.lock().unwrap(); self.engine(&a).key(&a, password)? };
        if !supported() { return Err("Windows Hello isn't set up on this PC. Add a PIN, face or finger in Windows Settings first.".into()) }
        let (mut challenge, mut nonce) = ([0u8; 32], [0u8; 12]);
        OsRng.fill_bytes(&mut challenge);
        OsRng.fill_bytes(&mut nonce);
        let k = key(&name(id), &challenge, true)?;
        let shut = Aes256Gcm::new((&*k).into()).encrypt(Nonce::from_slice(&nonce), secret.as_bytes()).map_err(|_| "The key could not be encrypted.")?;
        let kept = Kept { challenge: B64.encode(challenge), nonce: B64.encode(nonce), data: B64.encode(own(&shut, true)?) };
        let part = self.dir.join(format!("hello-{id}.part"));
        fs::write(&part, serde_json::to_vec(&kept).map_err(|e| e.to_string())?).and_then(|()| fs::rename(part, self.hello_file(id))).map_err(|e| format!("The setting could not be saved: {e}"))
    }
    pub fn hello_vault(&self, id: &str) -> Result<View> {
        match self.hello_open(id)? { Reply::Open { vault } => Ok(vault), _ => Err(STALE.into()) }
    }
    fn hello_open(&self, id: &str) -> Result<Reply> {
        let a = self.account(id)?;
        let read = || -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
            let k: Kept = serde_json::from_slice(&fs::read(self.hello_file(id)).ok()?).ok()?;
            Some((B64.decode(k.challenge).ok()?, B64.decode(k.nonce).ok().filter(|n| n.len() == 12)?, B64.decode(k.data).ok()?))
        };
        let (challenge, nonce, data) = read().ok_or(STALE)?;
        let shut = own(&data, false)?;
        let k = key(&name(id), &challenge, false)?;
        let plain = Aes256Gcm::new((&*k).into()).decrypt(Nonce::from_slice(&nonce), shut.as_slice()).map_err(|_| STALE)?;
        let secret = Secret::new(String::from_utf8(plain).map_err(|_| STALE)?);
        let turn = self.next(id);
        let q = self.queue(id);
        let _one = q.lock().unwrap();
        let step = self.engine(&a).open_key(&a, &secret).inspect_err(|e| if e.contains("no longer opens") { self.hello_forget(id) })?;
        drop(secret);
        self.finish(&a, turn, step)
    }
}

/// The vaults that open with Windows Hello.
#[tauri::command]
pub fn hello_state(app: App<'_>) -> Vec<String> {
    let ids: Vec<_> = app.accounts.lock().unwrap().iter().map(|a| a.id.clone()).collect();
    ids.into_iter().filter(|id| app.hello_ready(id)).collect()
}
#[tauri::command]
pub async fn hello_set(app: App<'_>, id: String, password: Option<String>) -> Result<()> {
    let password = password.map(Secret::new);
    slow(&app, move |c| match password { Some(p) => c.hello_on(&id, &p), None => { c.hello_forget(&id); Ok(()) } }).await
}
#[tauri::command]
pub async fn hello_unlock(app: App<'_>, id: String) -> Result<Reply> {
    slow(&app, move |c| c.hello_open(&id)).await
}
#[cfg(test)]
#[test]
fn what_windows_protects_comes_back() {
    let shut = own(b"secret", true).unwrap();
    assert!(!shut.windows(6).any(|w| w == b"secret"));
    assert_eq!(own(&shut, false).unwrap().as_slice(), b"secret");
}

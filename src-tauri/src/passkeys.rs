//! Answers Windows' passkey prompts from the open vaults.
//!
//! Windows talks to the helper (../passkey-helper), and the helper talks to us over a pipe. We find the passkey, ask
//! the window when a person has to unlock or choose, and sign. A private key is fetched for one signature and wiped.
use crate::{agents::home, engine::{Result, Secret}, vault::Passkey, Core};
use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64}, Engine as _};
use p256::{ecdsa::{signature::Signer, Signature, SigningKey}, pkcs8::{DecodePrivateKey, EncodePrivateKey}};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    os::windows::{io::{AsRawHandle, FromRawHandle}, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HWND},
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX},
        System::{Pipes::*, Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION}},
        UI::WindowsAndMessaging::SetForegroundWindow,
    },
};

/// Websites give up long before this.
const PATIENCE: Duration = Duration::from_secs(300);

/// What the window shows while a request waits for a person.
#[derive(Clone, Serialize)]
pub struct Prompt {
    id: String,
    /// `unlock`, `pick` or `save`
    stage: &'static str,
    rp: String,
    user: String,
    /// Vaults that may hold the passkey, or could keep the new one.
    accounts: Vec<String>,
    options: Vec<Choice>,
}
#[derive(Clone, Serialize)]
struct Choice {
    acc: String,
    item: String,
    user: String,
}
/// The window's answer. For a new passkey, no `item` means a new login.
#[derive(Clone, Deserialize)]
pub struct Answer {
    acc: String,
    item: Option<String>,
}
#[derive(Default)]
struct Now {
    prompt: Option<Prompt>,
    answer: Option<Answer>,
    cancelled: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    on: bool,
    /// Which account holds which passkeys, so a prompt can ask for the right vault while it is locked. Ids only.
    ids: HashMap<String, Vec<String>>,
}

/// Tells the window about a prompt (or that it is over), and brings it to the front when asked.
type Show = Box<dyn Fn(Option<&Prompt>, bool) + Send + Sync>;
pub struct Passkeys {
    helper: PathBuf,
    file: PathBuf,
    saved: Mutex<Saved>,
    now: Mutex<Now>,
    changed: Condvar,
    /// One request at a time.
    one: Mutex<()>,
    /// What Windows was last told about each account.
    told: Mutex<HashMap<String, Value>>,
    show: Mutex<Option<Show>>,
    hwnd: Mutex<usize>,
    listening: Mutex<bool>,
}

fn b64(s: &Value) -> Vec<u8> {
    s.as_str().and_then(|s| B64.decode(s).ok()).unwrap_or_default()
}
/// Bitwarden writes ids as a UUID, or as base64 after "b64." when they are any other length.
pub fn cred_id(s: &str) -> Option<Vec<u8>> {
    if let Some(x) = s.strip_prefix("b64.") {
        return B64.decode(x).ok();
    }
    let hex: Vec<char> = s.chars().filter(|c| *c != '-').collect();
    if s.len() != 36 || hex.len() != 32 {
        return None;
    }
    hex.chunks(2).map(|c| u8::from_str_radix(&c.iter().collect::<String>(), 16).ok()).collect()
}
fn uuid(b: &[u8; 16]) -> String {
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}
/// Present, verified, able to sync, and synced.
const FLAGS: u8 = 0x01 | 0x04 | 0x08 | 0x10;
fn auth_data(rp: &str, counter: u32, new: Option<&[u8]>) -> Vec<u8> {
    let mut v = Sha256::digest(rp).to_vec();
    v.push(FLAGS | if new.is_some() { 0x40 } else { 0 });
    v.extend(counter.to_be_bytes());
    v.extend(new.unwrap_or_default());
    v
}
fn sign(key: &SigningKey, data: &[u8], hash: &[u8]) -> Vec<u8> {
    let s: Signature = key.sign(&[data, hash].concat());
    s.to_der().as_bytes().to_vec()
}
/// The part of the authenticator data that introduces a new key.
fn introduce(aaguid: &[u8], id: &[u8], key: &SigningKey) -> Vec<u8> {
    let p = key.verifying_key().to_encoded_point(false);
    let mut v = [aaguid, &(id.len() as u16).to_be_bytes(), id].concat();
    // COSE: {1: 2 (EC2), 3: -7 (ES256), -1: 1 (P-256), -2: x, -3: y}
    v.extend([0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
    v.extend(p.x().unwrap());
    v.extend([0x22, 0x58, 0x20]);
    v.extend(p.y().unwrap());
    v
}

/// What Windows and browsers list a passkey as. One website can have several with the same username, so the entry
/// is named too, and the vault when there are more.
fn label(user: &str, item: &str, vault: &str) -> String {
    let place = [item, vault].into_iter().filter(|x| !x.is_empty() && *x != user).collect::<Vec<_>>().join(", ");
    match (user.is_empty(), place.is_empty()) { (true, _) => place, (_, true) => user.into(), _ => format!("{user} ({place})") }
}

enum Stop {
    Missing,
    Exists,
    Cancelled,
    Failed(String),
}
impl From<String> for Stop {
    fn from(e: String) -> Self {
        Stop::Failed(e)
    }
}
/// What happened, in words for the person, and the reply for Windows.
type Done = std::result::Result<(String, Value), Stop>;

impl Passkeys {
    pub fn new(dir: &Path) -> Self {
        let beside = std::env::current_exe().unwrap_or_default().with_file_name("passkeys");
        let dir_of_helper = if cfg!(debug_assertions) { Path::new(env!("CARGO_MANIFEST_DIR")).join("../passkey-helper/target/debug") } else { beside };
        #[cfg(debug_assertions)]
        let dir_of_helper = std::env::var_os("VAULT_DESKTOP_PASSKEYS_FROM").map_or(dir_of_helper, PathBuf::from);
        let from = dir_of_helper.join("vault-passkeys.exe");
        // test builds must not open the real app and its accounts
        let app = if cfg!(debug_assertions) { dir_of_helper.join("examples").join("probe.exe") } else { std::env::current_exe().unwrap_or_default() };
        let helper = home::settle(&from, &["AppxManifest.xml", "logo.png"], &dir.join("passkeys"), &app).unwrap_or(from);
        let file = dir.join("passkeys.json");
        let saved = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self {
            helper, file, saved: Mutex::new(saved), now: Mutex::default(), changed: Condvar::new(), one: Mutex::new(()),
            told: Mutex::default(), show: Mutex::default(), hwnd: Mutex::default(), listening: Mutex::default(),
        }
    }
    /// Called once the window exists.
    pub fn start(&self, core: &Arc<Core>, hwnd: usize, show: Show) {
        *self.show.lock().unwrap() = Some(show);
        *self.hwnd.lock().unwrap() = hwnd;
        if self.saved.lock().unwrap().on {
            listen(core.clone());
        }
    }
    fn save(&self, s: &Saved) -> Result<()> {
        let write = || { fs::create_dir_all(self.file.parent().unwrap())?; fs::write(&self.file, serde_json::to_vec(s)?) };
        write().map_err(|e: std::io::Error| format!("Could not save the passkey setting: {e}"))
    }
    fn run(&self, arg: &str, input: &str) -> Result<String> {
        if !self.helper.is_file() {
            return Err("The passkeys folder is missing beside the app.".into());
        }
        let mut p = Command::new(&self.helper).arg(arg).creation_flags(0x0800_0000).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start the passkey helper: {e}"))?;
        let _ = p.stdin.take().unwrap().write_all(input.as_bytes());
        let o = p.wait_with_output().map_err(|e| e.to_string())?;
        let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
        if o.status.success() { Ok(text(&o.stdout)) } else { Err(text(&o.stderr)) }
    }
    /// `unsupported`, `off`, `moved` when Windows still starts the helper of another copy of the app, `waiting` for the
    /// switch in Windows Settings, or `on`.
    pub fn state(&self) -> Result<String> {
        let s = self.run("state", "")?;
        let real = |p: &Path| fs::canonicalize(p).ok();
        let elsewhere = || crate::package::place().is_some_and(|p| real(&p) != self.helper.parent().and_then(real));
        Ok(if s == "unsupported" { s } else if !self.saved.lock().unwrap().on { "off".into() } else if elsewhere() { "moved".into() } else { s })
    }
    pub fn set(&self, core: &Arc<Core>, on: bool) -> Result<String> {
        if on {
            match self.run("state", "")?.as_str() {
                "unsupported" => return self.state(),
                "off" => {}
                _ => { let _ = self.run("drop", ""); }
            }
            crate::package::add(self.helper.parent().unwrap())?;
            if let Err(e) = self.run("add", "") {
                let _ = crate::package::remove();
                return Err(e);
            }
        } else {
            // taking the package away is what matters, even if Windows has already forgotten the rest
            let first = self.run("drop", "");
            crate::package::remove()?;
            if let Err(e) = first { eprintln!("{e}") }
        }
        {
            let mut s = self.saved.lock().unwrap();
            *s = Saved { on, ids: HashMap::new() };
            self.save(&s)?;
        }
        self.told.lock().unwrap().clear();
        if on {
            listen(core.clone());
            for (acc, keys) in core.passkeys_open() {
                self.tell(&acc, &core.vault_label(&acc), &keys)?;
            }
        }
        self.state()
    }
    /// A vault was just read. Lets a waiting request look again, and keeps Windows' list current.
    pub fn learned(self: &Arc<Self>, acc: &str, vault: String, keys: Vec<Passkey>) {
        let _now = self.now.lock().unwrap();
        self.changed.notify_all();
        if self.saved.lock().unwrap().on {
            let (me, acc) = (self.clone(), acc.to_string());
            thread::spawn(move || { let _ = me.tell(&acc, &vault, &keys); });
        }
    }
    pub fn forget(&self, acc: &str) {
        let known = self.saved.lock().unwrap().ids.contains_key(acc);
        if known {
            let _ = self.tell(acc, "", &[]);
        }
    }
    fn tell(&self, acc: &str, vault: &str, keys: &[Passkey]) -> Result<()> {
        let or = |a: &str, b: &str| if a.is_empty() { b.to_string() } else { a.to_string() };
        let label = |k: &Passkey| label(&k.user_name, &k.item_name, vault);
        let add: Vec<Value> = keys.iter().filter(|k| k.discoverable).map(|k| json!({ "id": B64.encode(&k.id), "rp": k.rp, "rp_name": or(&k.rp_name, &k.rp), "user": k.user, "user_name": label(k), "display": label(k) })).collect();
        let next = json!(add);
        // held throughout, so two readings of one vault can't be told in the wrong order
        let mut told = self.told.lock().unwrap();
        if told.get(acc) == Some(&next) {
            return Ok(());
        }
        let ids: Vec<String> = keys.iter().map(|k| B64.encode(&k.id)).collect();
        let remove: Vec<String> = {
            let s = self.saved.lock().unwrap();
            let elsewhere: Vec<&String> = s.ids.iter().filter(|(a, _)| *a != acc).flat_map(|(_, i)| i).collect();
            s.ids.get(acc).into_iter().flatten().filter(|i| !ids.contains(i) && !elsewhere.contains(i)).cloned().collect()
        };
        self.run("sync", &json!({ "remove": remove, "add": add }).to_string())?;
        let mut s = self.saved.lock().unwrap();
        if ids.is_empty() { s.ids.remove(acc); } else { s.ids.insert(acc.into(), ids); }
        told.insert(acc.into(), next);
        self.save(&s)
    }

    pub fn prompt(&self) -> Option<Prompt> {
        self.now.lock().unwrap().prompt.clone()
    }
    /// The window answers, or gives up when `a` is missing.
    pub fn answer(&self, id: &str, a: Option<Answer>) {
        let mut n = self.now.lock().unwrap();
        if n.prompt.as_ref().is_some_and(|p| p.id == id) {
            n.cancelled = a.is_none();
            n.answer = a;
            self.changed.notify_all();
        }
    }
    fn tell_window(&self, p: Option<&Prompt>, front: bool) {
        if let Some(f) = self.show.lock().unwrap().as_ref() { f(p, front) }
    }
}

/// Handles one request from start to finish.
struct Job<'a> {
    core: &'a Arc<Core>,
    q: Value,
    pipe: &'a File,
    lines: BufReader<&'a File>,
    end: Instant,
    /// Someone typed a master password for this very request.
    unlocked: bool,
    raised: bool,
}
impl Job<'_> {
    fn text(&self, k: &str) -> &str {
        self.q[k].as_str().unwrap_or_default()
    }
    /// Shows a prompt and waits for an answer, or for a vault to open when `opens` is set.
    fn wait(&mut self, stage: &'static str, accounts: Vec<String>, options: Vec<Choice>) -> std::result::Result<Option<Answer>, Stop> {
        let k = &self.core.passkeys;
        let p = Prompt { id: self.text("id").into(), stage, rp: self.text("rp").into(), user: self.text("userName").into(), accounts, options };
        let before = self.core.turns();
        {
            let mut n = k.now.lock().unwrap();
            *n = Now { prompt: Some(p.clone()), answer: None, cancelled: false };
        }
        k.tell_window(Some(&p), !self.raised);
        self.raised = true;
        loop {
            let n = k.now.lock().unwrap();
            let (mut n, _) = k.changed.wait_timeout(n, Duration::from_millis(400)).unwrap();
            if n.cancelled || Instant::now() > self.end || gone(self.pipe) {
                return Err(Stop::Cancelled);
            }
            if let Some(a) = n.answer.take() {
                return Ok(Some(a));
            }
            drop(n);
            if stage == "unlock" && self.core.turns() != before && p.accounts.iter().any(|a| self.core.is_open(a)) {
                self.unlocked = true;
                return Ok(None);
            }
        }
    }
    fn say(&self, v: &Value) -> std::result::Result<(), Stop> {
        let mut f = self.pipe;
        f.write_all(format!("{v}\n").as_bytes()).map_err(|_| Stop::Cancelled)
    }
    /// Windows Hello, unless a master password was just typed.
    fn verify(&mut self, user: &str) -> std::result::Result<(), Stop> {
        if self.unlocked {
            return Ok(());
        }
        let hwnd = if self.raised { *self.core.passkeys.hwnd.lock().unwrap() } else { 0 };
        self.say(&json!({ "verify": { "user": user, "hint": format!("Passkey for {}", self.text("rp")), "hwnd": hwnd } }))?;
        let mut l = String::new();
        self.lines.by_ref().take(4096).read_line(&mut l).map_err(|_| Stop::Cancelled)?;
        let v: Value = serde_json::from_str(&l).map_err(|_| Stop::Cancelled)?;
        if v["verified"] == true { Ok(()) } else { Err(Stop::Cancelled) }
    }

    fn get(&mut self) -> Done {
        let rp = self.text("rp").to_string();
        let allow: Vec<Vec<u8>> = self.q["allow"].as_array().into_iter().flatten().map(b64).collect();
        let fits = |k: &Passkey| k.rp == rp && if allow.is_empty() { k.discoverable } else { allow.contains(&k.id) };
        let found = loop {
            let open: Vec<(String, Passkey)> = self.core.passkeys_open().into_iter().flat_map(|(a, l)| l.into_iter().map(move |k| (a.clone(), k))).filter(|x| fits(&x.1)).collect();
            if !open.is_empty() {
                break open;
            }
            let ids: Vec<String> = allow.iter().map(|a| B64.encode(a)).collect();
            let holders: Vec<String> = self.core.passkeys.saved.lock().unwrap().ids.iter().filter(|(_, have)| ids.is_empty() || ids.iter().any(|i| have.contains(i))).map(|x| x.0.clone()).collect();
            let closed: Vec<String> = holders.into_iter().filter(|a| self.core.account(a).is_ok() && !self.core.is_open(a)).collect();
            if closed.is_empty() {
                return Err(Stop::Missing);
            }
            self.wait("unlock", closed, vec![])?;
        };
        let pick = if found.len() == 1 { &found[0] } else {
            let options = found.iter().map(|(a, k)| Choice { acc: a.clone(), item: k.item.clone(), user: k.user_name.clone() }).collect();
            let a = self.wait("pick", vec![], options)?.ok_or(Stop::Cancelled)?;
            found.iter().find(|(acc, k)| *acc == a.acc && Some(&k.item) == a.item.as_ref()).ok_or(Stop::Missing)?
        };
        let (acc, k) = pick;
        self.verify(&k.user_name)?;
        let counter = if k.counter == 0 { 0 } else {
            // some websites refuse a number they have already seen, so the new one is saved first
            let next = k.counter + 1;
            let c = self.core.change_told(acc, &json!([{ "op": "passkey", "id": k.item, "revision": k.rev, "index": k.index, "set": { "counter": next.to_string() } }]))?;
            c.map_or(Ok(next), Err)?
        };
        let key = {
            let mut item = self.core.export_one(acc, &k.item)?;
            let c = &mut item["login"]["fido2Credentials"][k.index];
            if c["credentialId"].as_str().and_then(cred_id).as_ref() != Some(&k.id) {
                return Err(Stop::Failed("That item changed in the meantime. Try again.".into()));
            }
            let text = match c["keyValue"].take() { Value::String(s) => Secret::new(s), _ => Secret::default() };
            crate::vault::wipe(&mut item);
            // our own are written without padding, and some imports are not
            let der = zeroize::Zeroizing::new(B64.decode(text.trim_end_matches('=')).or_else(|_| STANDARD.decode(text.as_str())).map_err(|_| "This passkey is damaged, so it can't sign in.".to_string())?);
            SigningKey::from_pkcs8_der(&der).map_err(|_| "This passkey uses a kind of key that isn't supported here yet. Use Bitwarden's own app for it.".to_string())?
        };
        let data = auth_data(&rp, counter, None);
        let signature = sign(&key, &data, &b64(&self.q["hash"]));
        // whether the website takes it is something only the website knows
        Ok((format!("Sent {rp} the passkey from {}", if k.item_name.is_empty() { &k.user_name } else { &k.item_name }), json!({ "cred": B64.encode(&k.id), "data": B64.encode(data), "signature": B64.encode(signature), "user": k.user, "userName": k.user_name, "display": k.display })))
    }

    fn make(&mut self) -> Done {
        let rp = self.text("rp").to_string();
        let writable = |c: &Core| c.writable();
        if !writable(self.core).iter().any(|a| self.core.is_open(a)) {
            let all = writable(self.core);
            if all.is_empty() {
                return Err(Stop::Failed("New passkeys need a vault that opens with rbw.".into()));
            }
            self.wait("unlock", all, vec![])?;
        }
        let exclude: Vec<Vec<u8>> = self.q["exclude"].as_array().into_iter().flatten().map(b64).collect();
        if self.core.passkeys_open().iter().flat_map(|x| &x.1).any(|k| k.rp == rp && exclude.contains(&k.id)) {
            return Err(Stop::Exists);
        }
        let open = writable(self.core).into_iter().filter(|a| self.core.is_open(a)).collect();
        let a = self.wait("save", open, vec![])?.ok_or(Stop::Cancelled)?;
        let user_name = self.text("userName").to_string();
        self.verify(&user_name)?;
        let mut raw = [0u8; 16];
        p256::elliptic_curve::rand_core::RngCore::fill_bytes(&mut p256::elliptic_curve::rand_core::OsRng, &mut raw);
        (raw[6], raw[8]) = (raw[6] & 0x0f | 0x40, raw[8] & 0x3f | 0x80);
        let key = SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let der = key.to_pkcs8_der().map_err(|e| e.to_string())?;
        let mut set = json!({
            "credentialId": uuid(&raw), "keyType": "public-key", "keyAlgorithm": "ECDSA", "keyCurve": "P-256", "keyValue": B64.encode(der.as_bytes()), "rpId": rp, "rpName": self.text("rpName"),
            "userHandle": self.text("user"), "userName": user_name, "userDisplayName": self.text("display"), "counter": "0", "discoverable": "true",
        });
        let ops = match &a.item {
            Some(i) => json!([{ "op": "passkey", "id": i, "revision": self.core.peek(&a.acc, |v| Ok(v.item(i)?.rev.clone()))?, "index": null, "set": set, "username": user_name }]),
            None => {
                set["creationDate"] = json!(now_text());
                let name = Some(self.text("rpName")).filter(|n| !n.is_empty()).unwrap_or(&rp);
                json!([{ "op": "create", "ref": "new", "folder": null, "org": null, "cols": [], "item": { "type": 1, "name": name, "login": { "username": user_name, "uris": [{ "uri": format!("https://{rp}") }], "fido2Credentials": [set] } } }])
            }
        };
        let done = self.core.change_told(&a.acc, &ops);
        let mut ops = ops;
        crate::vault::wipe(&mut ops);
        if let Some(e) = done? {
            return Err(Stop::Failed(e));
        }
        // a website that gets a key we then can't find would lock its owner out
        if !self.core.passkeys_open().iter().any(|(acc, l)| *acc == a.acc && l.iter().any(|k| k.id == raw)) {
            return Err(Stop::Failed("The passkey was not in the vault after saving, so it was not given to the website.".into()));
        }
        let data = auth_data(&rp, 0, Some(&introduce(&b64(&self.q["aaguid"]), &raw, &key)));
        Ok((format!("Passkey for {rp} saved"), json!({ "data": B64.encode(data) })))
    }
}
fn now_text() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, s) = ((t / 86400) as i64 + 719_468, t % 86400);
    let (era, doe) = (days / 146_097, days % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{:02}T{:02}:{:02}:{:02}.000Z", yoe + era * 400 + i64::from(m <= 2), doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}

fn pipe_name() -> String {
    let v = |k| std::env::var(k).unwrap_or_default();
    format!(r"\\.\pipe\vault-desktop-passkeys{}-{}-{}", if cfg!(debug_assertions) { "-dev" } else { "" }, v("USERDOMAIN"), v("USERNAME"))
}
pub fn gone(f: &File) -> bool {
    unsafe { PeekNamedPipe(HANDLE(f.as_raw_handle()), None, 0, None, None, None).is_err() }
}
/// Whether the program at the other end is our helper, and not something else that found the pipe.
pub fn is_helper(f: &File, helper: &Path) -> bool {
    unsafe {
        let mut pid = 0;
        if GetNamedPipeClientProcessId(HANDLE(f.as_raw_handle()), &mut pid).is_err() { return false }
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (mut buf, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        let real = |p: &Path| fs::canonicalize(p).ok();
        ok && real(Path::new(&String::from_utf16_lossy(&buf[..n as usize]))).is_some_and(|c| Some(c) == real(helper))
    }
}
/// Waits for the helper in the background, from now until the app closes.
fn listen(core: Arc<Core>) {
    if std::mem::replace(&mut *core.passkeys.listening.lock().unwrap(), true) {
        return;
    }
    thread::spawn(move || {
        let name = HSTRING::from(pipe_name());
        let mut first = FILE_FLAG_FIRST_PIPE_INSTANCE;
        loop {
            let h = unsafe { CreateNamedPipeW(&name, PIPE_ACCESS_DUPLEX | first, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, None) };
            if h.is_invalid() {
                // another copy of the app has it
                thread::sleep(Duration::from_secs(5));
                continue;
            }
            first = FILE_FLAGS_AND_ATTRIBUTES(0);
            let f = unsafe { File::from_raw_handle(h.0) };
            match unsafe { ConnectNamedPipe(h, None) } {
                Err(e) if e.code() != ERROR_PIPE_CONNECTED.to_hresult() => continue,
                _ => {}
            }
            let core = core.clone();
            thread::spawn(move || {
                if !core.passkeys.saved.lock().unwrap().on { return }
                if !home::ours(&core.passkeys.helper).iter().any(|p| is_helper(&f, p)) {
                    // refused, but not in silence: the website only says that it didn't work
                    if core.passkeys.state().is_ok_and(|s| s == "moved") {
                        core.passkey_news("Windows sent a passkey request through another copy of Vault Desktop. Fix it under Settings, Windows passkeys");
                    }
                } else {
                    handle(&core, &f);
                    // waits until the reply has been read, because closing the pipe would throw it away
                    unsafe { let _ = windows::Win32::Storage::FileSystem::FlushFileBuffers(HANDLE(f.as_raw_handle())); }
                }
            });
        }
    });
}
fn handle(core: &Arc<Core>, f: &File) {
    let mut lines = BufReader::new(f);
    let mut l = String::new();
    let q: Value = match lines.by_ref().take(1 << 20).read_line(&mut l).ok().and_then(|_| serde_json::from_str(&l).ok()) { Some(q) => q, None => return };
    let k = &core.passkeys;
    let reply = |v: Value| { let mut f = f; let _ = f.write_all(format!("{v}\n").as_bytes()); };
    match q["ask"].as_str() {
        Some("status") => return reply(json!({ "open": !core.passkeys_open().is_empty() })),
        Some("cancel") => { k.answer(q["id"].as_str().unwrap_or_default(), None); return reply(json!({})) }
        Some("get" | "make") => {}
        _ => return,
    }
    let Ok(_one) = k.one.try_lock() else { return reply(json!({ "error": "busy" })) };
    let caller = q["hwnd"].as_u64().unwrap_or(0) as usize;
    let mut j = Job { core, pipe: f, lines, end: Instant::now() + PATIENCE, unlocked: false, raised: false, q };
    let done = if j.q["ask"] == "get" { j.get() } else { j.make() };
    let (raised, rp) = (j.raised, j.text("rp").to_string());
    *k.now.lock().unwrap() = Now::default();
    k.tell_window(None, false);
    let (say, v) = match done {
        Ok((text, v)) => (Some(text), v),
        Err(Stop::Missing) => (Some(format!("No passkey for {rp} in your vaults")), json!({ "error": "missing" })),
        Err(Stop::Exists) => (Some(format!("You already have a passkey for {rp}")), json!({ "error": "exists" })),
        Err(Stop::Cancelled) => (None, json!({ "error": "cancelled" })),
        Err(Stop::Failed(e)) => (Some(format!("The passkey for {rp} did not work: {e}")), json!({ "error": "failed" })),
    };
    if let Some(t) = say { core.passkey_news(&t) }
    if raised && caller != 0 {
        unsafe { let _ = SetForegroundWindow(HWND(caller as *mut _)); }
    }
    reply(v);
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Verifier, VerifyingKey};

    #[test]
    fn ids_are_read_the_way_bitwarden_writes_them() {
        assert_eq!(cred_id("00112233-4455-6677-8899-aabbccddeeff").unwrap()[..3], [0, 0x11, 0x22]);
        assert_eq!(cred_id("b64.AQID").unwrap(), [1, 2, 3]);
        assert!(cred_id("cred").is_none());
        let b = [7u8; 16];
        assert_eq!(cred_id(&uuid(&b)).unwrap(), b);
    }
    #[test]
    fn a_new_key_signs_and_its_public_half_checks_out() {
        let key = SigningKey::from_slice(&[9; 32]).unwrap();
        let again = SigningKey::from_pkcs8_der(key.to_pkcs8_der().unwrap().as_bytes()).unwrap();
        let data = auth_data("claude.ai", 0, Some(&introduce(&[1; 16], &[2; 16], &key)));
        assert_eq!((data[32], data.len()), (0x5d, 37 + 16 + 2 + 16 + 77));
        let n = data.len();
        let point = [&[4], &data[n - 67..n - 35], &data[n - 32..]].concat();
        let plain = auth_data("claude.ai", 5, None);
        assert_eq!((plain[32], &plain[33..]), (0x1d, &[0, 0, 0, 5][..]));
        let s = Signature::from_der(&sign(&again, &plain, &[3; 32])).unwrap();
        VerifyingKey::from_sec1_bytes(&point).unwrap().verify(&[&plain[..], &[3; 32]].concat(), &s).unwrap();
    }
    #[test]
    fn passkeys_with_one_username_can_be_told_apart() {
        assert_eq!(label("sam", "GitHub", ""), "sam (GitHub)");
        assert_eq!(label("sam", "GitHub", "Work"), "sam (GitHub, Work)");
        assert_eq!((label("", "GitHub", ""), label("sam", "sam", "")), ("GitHub".into(), "sam".into()));
    }
    #[test]
    fn dates_look_like_the_servers() {
        assert!(now_text().starts_with("20") && now_text().ends_with(".000Z") && now_text().len() == 24);
    }
}

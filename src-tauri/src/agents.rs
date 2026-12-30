//! Lets agents use logins and keys without ever being given one.
//!
//! Agents talk to `vault-agent` (../agent-cli), which passes their requests to us over a pipe. We do the part that needs
//! the secret ourselves: send the web request (`net`), start the program (`run`) or fill in the login page (`web`). Only
//! the outcome goes back, with the secret blanked out if it shows up in it.
//!
//! Only folders the person has shared with agents exist for them, and every new use is approved in the window.
use crate::{engine::{Result, Secret}, pairs::Side, passkeys::{gone, is_helper}, totp, vault::Vault, Core};
use common::Blank;
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
    path::{Path, PathBuf},
    sync::{mpsc::Sender, Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{ERROR_PIPE_CONNECTED, HANDLE, HWND},
        Storage::FileSystem::{FlushFileBuffers, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
        System::Pipes::*,
    },
};

pub mod browser;
pub mod common;
mod fnox;
pub mod home;
mod keys;
pub mod link;
pub mod net;
mod run;
pub mod shared;
pub mod vm;
mod web;

const PATIENCE: Duration = Duration::from_secs(300);
/// For a long list of keys, which takes longer to look through.
const READING: Duration = Duration::from_secs(1800);
/// The same work Bitwarden asks for on a master password, because a rule must not make a weak password easier to guess.
const ROUNDS: u32 = 600_000;
const KEEP_LOG: usize = 300;

/// One value in a vault, and what it is called where it is going.
#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Key {
    acc: String,
    item: String,
    field: String,
    /// The variable a program finds it in. Empty for the other uses.
    #[serde(default)]
    name: String,
}
impl Key {
    /// `account:item/field`. The field may be left out.
    fn read(s: &str) -> Result<Key> {
        let (id, field) = s.split_once('/').unwrap_or((s, ""));
        let (acc, item) = id.split_once(':').filter(|x| !x.0.is_empty() && !x.1.is_empty()).ok_or("Use an item reference as find_secrets gives it, like 123:abc/password.")?;
        Ok(Key { acc: acc.into(), item: item.into(), field: field.into(), name: String::new() })
    }
}
/// Something the person allowed for good. It only counts while `mac` matches, which takes the secret itself to work out,
/// so a program that can write this file still can't add a rule. Changing the password ends the rule.
#[derive(Clone, Serialize, Deserialize)]
struct Rule {
    id: String,
    kind: String,
    target: String,
    keys: Vec<Key>,
    at: u64,
    salt: String,
    mac: String,
    /// The virtual machine it is for. Empty for this PC.
    #[serde(default)]
    vm: String,
}
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    on: bool,
    /// Folders and collections agents may use, with everything below them.
    #[serde(default)]
    places: Vec<Side>,
    #[serde(default)]
    rules: Vec<Rule>,
    /// The list of each vault as it was when this computer and Bitwarden last agreed.
    #[serde(default)]
    base: HashMap<String, std::collections::BTreeSet<(String, String)>>,
    /// Whether browsers may fill in logins, and the ones that were connected.
    #[serde(default)]
    browser: bool,
    #[serde(default)]
    browsers: Vec<browser::Paired>,
    #[serde(default)]
    vms: Vec<vm::Vm>,
}
/// Allowed until one of its vaults locks.
struct Brief {
    kind: String,
    target: String,
    keys: Vec<Key>,
    turns: Vec<u64>,
    vm: String,
}
/// What the window shows while an agent waits.
#[derive(Clone, Serialize)]
pub struct Prompt {
    id: String,
    /// `unlock` or `allow`
    stage: &'static str,
    who: String,
    /// The virtual machine it comes from.
    vm: String,
    kind: &'static str,
    target: String,
    detail: String,
    /// It would be sent without encryption.
    open: bool,
    /// It can only be allowed for this one time.
    once: bool,
    /// Windows Hello confirms the answer.
    hello: bool,
    accounts: Vec<String>,
    keys: Vec<Key>,
    /// What an import would save, or the servers a switch would change.
    entries: Vec<keys::Entry>,
    /// Vaults an import could not look through, because they are locked.
    unchecked: Vec<String>,
}
#[derive(Default)]
struct Now {
    prompt: Option<Prompt>,
    answer: Option<String>,
    cancelled: bool,
}
enum Up {
    Data(Vec<u8>),
    /// Nothing more will be typed.
    End,
    /// The person or the agent ended it.
    Stop,
}
struct Live {
    kind: &'static str,
    who: String,
    target: String,
    keys: Vec<Key>,
    at: u64,
    vm: String,
    stop: Box<dyn Fn() + Send>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Event {
    at: u64,
    who: String,
    kind: String,
    target: String,
    keys: Vec<Key>,
    /// `allowed`, `rule`, `quiet`, `declined`
    how: String,
}
type Show = Box<dyn Fn(Option<&Prompt>, bool) + Send + Sync>;
pub struct Agents {
    dir: PathBuf,
    /// The copy that agents and browsers are pointed at.
    helper: PathBuf,
    /// The one that came with the app. Setups from before there was a copy still use it.
    beside: PathBuf,
    /// One of those showed up.
    moved: std::sync::atomic::AtomicBool,
    saved: Mutex<Saved>,
    brief: Mutex<Vec<Brief>>,
    now: Mutex<Now>,
    changed: Condvar,
    /// One question at a time. The others wait their turn.
    one: Mutex<()>,
    live: Mutex<HashMap<String, Live>>,
    /// Connections that carry what an agent types to something already running.
    tickets: Mutex<HashMap<String, Sender<Up>>>,
    /// Keys for the fnox runs we started, by process.
    given: Mutex<HashMap<u32, fnox::Given>>,
    log: Mutex<Vec<Event>>,
    show: Mutex<Option<Show>>,
    /// Brings the window up.
    pub up: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    hwnd: Mutex<usize>,
    listening: Mutex<bool>,
    /// Vaults to compare with their note.
    opened: Mutex<Option<Sender<String>>>,
    /// Why a vault's list could not be saved in it.
    unsaved: Mutex<HashMap<String, String>>,
    skip: Mutex<std::collections::HashSet<String>>,
    vms: vm::Host,
}

/// Today, as exports are named.
pub fn days() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}{:02}{:02}", t.wYear, t.wMonth, t.wDay)
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}
fn random() -> String {
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn within(path: &str, top: &str) -> bool {
    path == top || path.strip_prefix(top).is_some_and(|r| r.starts_with('/'))
}
/// The folders and collections of one vault that agents may use.
fn inside<'a>(v: &'a Vault, acc: &str, places: &[Side]) -> Vec<&'a crate::vault::Place> {
    let tops: Vec<_> = places.iter().filter(|s| s.acc == acc).filter_map(|s| v.places.iter().find(|p| p.id == s.place && p.kind == s.kind)).collect();
    v.places.iter().filter(|p| tops.iter().any(|t| t.kind == p.kind && t.owner == p.owner && within(&p.path, &t.path))).collect()
}
/// The items of one vault that agents may use.
fn visible<'a>(v: &'a Vault, acc: &str, places: &[Side]) -> Vec<&'a crate::vault::Item> {
    let inside: Vec<&str> = inside(v, acc, places).into_iter().map(|p| p.id.as_str()).collect();
    let single: Vec<&str> = places.iter().filter(|s| s.acc == acc && s.kind == "item").map(|s| s.place.as_str()).collect();
    v.items.iter().filter(|i| i.deleted.is_none() && !i.is_archived() && !shared::is_note(i) && (single.contains(&i.id.as_str()) || i.folder.as_deref().is_some_and(|f| inside.contains(&f)) || i.cols.iter().any(|c| inside.contains(&c.as_str())))).collect()
}
fn seal(salt: &str, kind: &str, target: &str, keys: &[Key], values: &[Secret]) -> String {
    use hmac::{Hmac, Mac};
    let mut k = zeroize::Zeroizing::new([0u8; 32]);
    let all = Secret::new(values.iter().map(|v| format!("{}:{}", v.len(), v.as_str())).collect());
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(all.as_bytes(), salt.as_bytes(), ROUNDS, &mut *k);
    let mut m = Hmac::<sha2::Sha256>::new_from_slice(&*k).unwrap();
    m.update(json!([kind, target, keys]).to_string().as_bytes());
    m.finalize().into_bytes().iter().map(|x| format!("{x:02x}")).collect()
}

/// Windows Hello, so that something moving the mouse can't approve itself.
pub fn hello(hwnd: usize, text: &str) -> Result<bool> {
    use windows::{Security::Credentials::UI::*, Win32::System::WinRT::IUserConsentVerifierInterop};
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("VAULT_DESKTOP_HELLO") {
        return Ok(fs::read_to_string(&v).unwrap_or(v).trim() == "yes");
    }
    let ask = || -> windows::core::Result<bool> {
        if UserConsentVerifier::CheckAvailabilityAsync()?.join()? != UserConsentVerifierAvailability::Available {
            return Ok(true); // this PC has no Hello or PIN, so the click has to do
        }
        let f = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let r: windows_future::IAsyncOperation<UserConsentVerificationResult> = unsafe { f.RequestVerificationForWindowAsync(HWND(hwnd as *mut _), &HSTRING::from(text))? };
        Ok(r.join()? == UserConsentVerificationResult::Verified)
    };
    ask().map_err(|e| format!("Windows Hello did not work: {}", e.message()))
}

/// What an agent wants to do.
#[derive(Default)]
struct Use {
    kind: &'static str,
    target: String,
    detail: String,
    open: bool,
    once: bool,
    /// A click is enough.
    click: bool,
    keys: Vec<Key>,
    entries: Vec<keys::Entry>,
    unchecked: Vec<String>,
}
/// One connection from an agent.
struct Call<'a> {
    core: &'a Arc<Core>,
    pipe: &'a File,
    who: String,
    /// The virtual machine it comes from.
    vm: Option<&'a vm::Vm>,
}
impl Call<'_> {
    fn agents(&self) -> &Arc<Agents> {
        &self.core.agents
    }
    fn vm_id(&self) -> String {
        self.vm.map(|v| v.id.clone()).unwrap_or_default()
    }
    /// What this caller may use. A machine only gets what was picked for it, as long as agents may use that at all.
    fn places(&self) -> Vec<Side> {
        let s = self.agents().saved.lock().unwrap();
        match self.vm {
            None => s.places.clone(),
            Some(v) => s.vms.iter().find(|x| x.id == v.id).map(|x| x.places.iter().filter(|p| s.places.contains(p)).cloned().collect()).unwrap_or_default(),
        }
    }
    fn wait(&self, stage: &'static str, u: &Use, accounts: Vec<String>, raise: bool) -> Result<String> {
        let g = self.agents();
        let p = Prompt { id: random(), stage, who: self.who.clone(), vm: self.vm.map(|v| v.name.clone()).unwrap_or_default(), kind: u.kind, target: u.target.clone(), detail: u.detail.clone(), open: u.open, once: u.once, hello: !u.click, accounts, keys: u.keys.clone(), entries: u.entries.clone(), unchecked: u.unchecked.clone() };
        *g.now.lock().unwrap() = Now { prompt: Some(p.clone()), answer: None, cancelled: false };
        g.tell_window(Some(&p), raise);
        let end = Instant::now() + if ["move", "clean"].contains(&u.kind) { READING } else { PATIENCE };
        loop {
            let n = g.now.lock().unwrap();
            let (mut n, _) = g.changed.wait_timeout(n, Duration::from_millis(400)).unwrap();
            if n.cancelled { return Err("The person declined this in Vault Desktop. Don't ask again unless they tell you to.".into()) }
            if gone(self.pipe) { return Err("The agent stopped waiting.".into()) }
            if Instant::now() > end { return Err("Nobody answered the question in Vault Desktop.".into()) }
            if let Some(a) = n.answer.take() { return Ok(a) }
            drop(n);
            let mut open = p.accounts.iter().map(|a| self.core.is_open(a));
            // an import can go to any vault, and fnox doesn't say which one it needs, so those go on after the first
            if stage == "unlock" && if ["import", "move", "clean", "fnox"].contains(&u.kind) { open.any(|x| x) } else { open.all(|x| x) } { return Ok(String::new()) }
        }
    }
    /// Values to use now, and what a rule is tied to. They differ for one-time codes.
    fn read(&self, keys: &mut [Key]) -> Result<(Vec<Secret>, Vec<Secret>)> {
        let places = self.places();
        let (mut use_, mut tie) = (vec![], vec![]);
        for k in keys {
            let v = self.core.peek(&k.acc, |v| {
                let i = visible(v, &k.acc, &places).into_iter().find(|i| i.id == k.item).ok_or("No item with that reference is shared with agents.")?;
                if k.field.is_empty() { k.field = i.agent_field().into() }
                i.agent_value(&k.field)
            })?;
            use_.push(if k.field == "totp" { Secret::new(totp::at(&v, now()).ok_or("The authenticator key on this item is not valid.")?.code) } else { v.clone() });
            tie.push(v);
        }
        Ok((use_, tie))
    }
    /// The one way to a secret: unlocks, checks that it is shared, and asks unless this exact use was allowed before.
    fn allow(&self, u: &mut Use) -> Result<Vec<Secret>> {
        let g = self.agents().clone();
        let known: Vec<String> = u.keys.iter().map(|k| k.acc.clone()).collect();
        if known.iter().any(|a| self.core.account(a).is_err()) {
            return Err("No item with that reference is shared with agents.".into());
        }
        let _one = g.one.lock().unwrap_or_else(|e| e.into_inner());
        let mut asked = false;
        let r = self.allow_in_turn(&g, u, &known, &mut asked);
        if asked {
            *g.now.lock().unwrap() = Now::default();
            g.tell_window(None, false);
        }
        r
    }
    fn allow_in_turn(&self, g: &Arc<Agents>, u: &mut Use, known: &[String], asked: &mut bool) -> Result<Vec<Secret>> {
        let mut closed: Vec<String> = known.iter().filter(|a| !self.core.is_open(a)).cloned().collect();
        closed.sort();
        closed.dedup();
        if !closed.is_empty() {
            // nothing outside a shared folder may bring up the unlock screen
            if !self.places().iter().any(|p| closed.contains(&p.acc)) {
                return Err("No item with that reference is shared with agents.".into());
            }
            *asked = true;
            self.wait("unlock", u, closed, true)?;
        }
        let (values, tie) = self.read(&mut u.keys)?;
        let turns = |k: &[Key]| -> Vec<u64> { k.iter().map(|k| self.core.turn(&k.acc)).collect() };
        let mine = turns(&u.keys);
        let vm = self.vm_id();
        // an approval for a machine never counts for this PC or another machine
        let scope = if vm.is_empty() { u.kind.to_string() } else { format!("{}@{vm}", u.kind) };
        if !u.once && g.brief.lock().unwrap().iter().any(|b| b.vm == vm && b.kind == u.kind && b.target == u.target && b.keys == u.keys && b.turns == mine) {
            g.note(self, u, "rule");
            return Ok(values);
        }
        let rules: Vec<Rule> = g.saved.lock().unwrap().rules.iter().filter(|r| r.vm == vm && r.kind == u.kind && r.target == u.target && r.keys == u.keys).cloned().collect();
        if !u.once && rules.iter().any(|r| seal(&r.salt, &scope, &u.target, &u.keys, &tie) == r.mac) {
            // worked out once per unlock, because it is slow on purpose
            g.brief.lock().unwrap().push(Brief { kind: u.kind.into(), target: u.target.clone(), keys: u.keys.clone(), turns: mine, vm: vm.clone() });
            g.note(self, u, "rule");
            return Ok(values);
        }
        // printing a key hands it over, so that is always asked and confirmed
        let places = self.places();
        let mode = if u.once { shared::Mode::Hello } else { u.keys.iter().map(|k| self.core.peek(&k.acc, |v| Ok(shared::mode_of(v, &k.acc, &places, &k.item)))).collect::<Result<Vec<_>>>()?.into_iter().min().unwrap_or(shared::Mode::Hello) };
        // this PC can't check what a machine runs, so there it asks until the person says otherwise for that machine
        if mode == shared::Mode::Quiet && self.vm.is_none_or(|v| g.saved.lock().unwrap().vms.iter().any(|x| x.id == v.id && x.quiet)) {
            g.note(self, u, "quiet");
            return Ok(values);
        }
        u.click = mode > shared::Mode::Hello;
        let how = self.wait("allow", u, vec![], !*asked).inspect_err(|_| { *asked = true; g.note(self, u, "declined") })?;
        *asked = true;
        if !u.click && !hello(*g.hwnd.lock().unwrap(), &format!("Let {} use a key from your vault", self.who))? {
            g.note(self, u, "declined");
            return Err("The person did not confirm this with Windows Hello.".into());
        }
        // the vault may have locked while the question was open
        if turns(&u.keys) != mine { return Err(crate::LOCKED.into()) }
        // a machine tells us itself what it runs, so a program there is never allowed for good
        let how = if how == "always" && self.vm.is_some() && ["run", "fnox"].contains(&u.kind) { "session".to_string() } else { how };
        match how.as_str() {
            _ if u.once => {}
            "always" => {
                let salt = random();
                let mac = seal(&salt, &scope, &u.target, &u.keys, &tie);
                let mut s = g.saved.lock().unwrap();
                s.rules.retain(|r| !(r.vm == vm && r.kind == u.kind && r.target == u.target && r.keys == u.keys));
                s.rules.push(Rule { id: random(), kind: u.kind.into(), target: u.target.clone(), keys: u.keys.clone(), at: now(), salt, mac, vm: vm.clone() });
                g.save(&s)?;
                drop(s);
                g.brief.lock().unwrap().push(Brief { kind: u.kind.into(), target: u.target.clone(), keys: u.keys.clone(), turns: mine, vm: vm.clone() });
            }
            "session" => g.brief.lock().unwrap().push(Brief { kind: u.kind.into(), target: u.target.clone(), keys: u.keys.clone(), turns: mine, vm: vm.clone() }),
            _ => {}
        }
        g.note(self, u, "allowed");
        Ok(values)
    }
    fn find(&self, q: &str) -> Value {
        let places = self.places();
        let words: Vec<String> = q.to_lowercase().split_whitespace().map(str::to_string).collect();
        let (mut items, mut locked) = (vec![], vec![]);
        let accounts = self.core.accounts.lock().unwrap().clone();
        for a in accounts {
            if !places.iter().any(|p| p.acc == a.id) { continue }
            let found = self.core.peek(&a.id, |v| Ok(visible(v, &a.id, &places).into_iter().filter_map(|i| {
                let mut x = i.for_agents()?;
                let path = v.places.iter().find(|p| Some(&p.id) == i.folder.as_ref() || i.cols.contains(&p.id)).map(|p| p.path.clone()).unwrap_or_default();
                let hay = format!("{} {} {} {}", x["name"], x["username"], x["sites"], path).to_lowercase();
                if !words.iter().all(|w| hay.contains(w)) { return None }
                x["item"] = json!(format!("{}:{}", a.id, i.id));
                x["vault"] = json!(a.name);
                x["folder"] = json!(path);
                Some(x)
            }).collect::<Vec<_>>()));
            match found { Ok(f) => items.extend(f), Err(_) => locked.push(a.name) }
        }
        let mut out = json!({ "items": items });
        if !locked.is_empty() { out["locked_vaults"] = json!(locked); out["note"] = json!("Items in locked vaults are not listed. Ask the person to unlock them in Vault Desktop.") }
        else if places.is_empty() && self.vm.is_some() { out["note"] = json!("Nothing is shared with this virtual machine yet. The person can pick folders for it in Vault Desktop on the host PC, under Settings, Virtual machines.") }
        else if places.is_empty() { out["note"] = json!("Nothing is shared with agents yet. The person can right-click a folder or an item in Vault Desktop and choose \"Let agents use this\".") }
        out
    }
    fn say(&self, v: &Value) {
        let mut f = self.pipe;
        let _ = f.write_all(format!("{v}\n").as_bytes());
    }
}

impl Agents {
    pub fn new(dir: &Path) -> Self {
        let beside = std::env::current_exe().unwrap_or_default().with_file_name("agent");
        let beside = if cfg!(debug_assertions) { Path::new(env!("CARGO_MANIFEST_DIR")).join("../agent-cli/target/debug") } else { beside }.join(home::PROGRAM);
        let helper = home::settle(&beside, home::REST, &dir.join("agent"), &std::env::current_exe().unwrap_or_default()).unwrap_or_else(|_| beside.clone());
        let read = |f: &str| fs::read(dir.join(f)).unwrap_or_default();
        Self {
            dir: dir.into(), helper, beside, moved: Default::default(), saved: Mutex::new(serde_json::from_slice(&read("agents.json")).unwrap_or_default()), log: Mutex::new(serde_json::from_slice(&read("agents-log.json")).unwrap_or_default()),
            brief: Mutex::default(), now: Mutex::default(), changed: Condvar::new(), one: Mutex::default(), live: Mutex::default(), tickets: Mutex::default(), given: Mutex::default(), show: Mutex::default(), up: Mutex::default(), hwnd: Mutex::default(), listening: Mutex::default(), opened: Mutex::default(), unsaved: Mutex::default(), skip: Mutex::default(), vms: Default::default(),
        }
    }
    pub fn start(&self, core: &Arc<Core>, hwnd: usize, show: Show) {
        *self.show.lock().unwrap() = Some(show);
        *self.hwnd.lock().unwrap() = hwnd;
        self.follow(core);
        let (on, browser) = { let s = self.saved.lock().unwrap(); (s.on, s.browser) };
        // the app may have been updated or moved
        if browser { let _ = self.install(); }
        if on || browser { listen(core.clone()) }
        let _ = self.vm_look(core);
    }
    fn write(&self, name: &str, v: Vec<u8>) -> Result<()> {
        let part = self.dir.join(format!("{name}.part"));
        let go = || { fs::create_dir_all(&self.dir)?; fs::write(&part, v)?; fs::rename(&part, self.dir.join(name)) };
        go().map_err(|e| format!("Could not save the agent settings: {e}"))
    }
    fn save(&self, s: &Saved) -> Result<()> {
        self.write("agents.json", serde_json::to_vec(s).map_err(|e| e.to_string())?)
    }
    fn note(&self, c: &Call, u: &Use, how: &str) {
        let mut l = self.log.lock().unwrap();
        l.push(Event { at: now(), who: c.who.clone(), kind: u.kind.into(), target: u.target.clone(), keys: u.keys.clone(), how: how.into() });
        let extra = l.len().saturating_sub(KEEP_LOG);
        l.drain(..extra);
        let _ = serde_json::to_vec(&*l).map(|b| self.write("agents-log.json", b));
    }
    fn tell_window(&self, p: Option<&Prompt>, front: bool) {
        if let Some(f) = self.show.lock().unwrap().as_ref() { f(p, front) }
    }
    pub fn state(&self, core: &Arc<Core>) -> Value {
        let (how, reach) = (self.how(core), self.reach(core));
        let s = self.saved.lock().unwrap();
        let rules: Vec<Value> = s.rules.iter().map(|r| json!({ "id": r.id, "kind": r.kind, "target": r.target, "keys": r.keys, "at": r.at, "vm": s.vms.iter().find(|v| v.id == r.vm).map(|v| &v.name) })).collect();
        let mut live: Vec<Value> = self.live.lock().unwrap().iter().map(|(id, l)| json!({ "id": id, "kind": l.kind, "who": l.who, "target": l.target, "keys": l.keys, "at": l.at })).collect();
        live.sort_by_key(|l| l["at"].as_u64());
        let log: Vec<Event> = self.log.lock().unwrap().iter().rev().take(60).cloned().collect();
        let (vms, pairing) = self.vm_state(&s);
        json!({ "vms": vms, "pairing": pairing, "on": s.on, "places": how, "items": reach, "rules": rules, "live": live, "log": log, "program": self.helper, "moved": self.moved.load(std::sync::atomic::Ordering::Relaxed), "unsaved": *self.unsaved.lock().unwrap() })
    }
    pub fn set(&self, core: &Arc<Core>, on: bool) -> Result<()> {
        if on && !self.helper.is_file() { return Err("The agent folder is missing beside the app.".into()) }
        {
            let mut s = self.saved.lock().unwrap();
            s.on = on;
            self.save(&s)?;
        }
        if on { listen(core.clone()) } else {
            self.brief.lock().unwrap().clear();
            for l in self.live.lock().unwrap().values() { (l.stop)() }
        }
        // a missing VMware must not get in the way of agents on this PC
        let _ = self.vm_look(core);
        Ok(())
    }
    pub fn share(&self, side: Side, on: bool) -> Result<()> {
        let mut s = self.saved.lock().unwrap();
        s.places.retain(|p| *p != side);
        if !on { for v in &mut s.vms { v.places.retain(|p| *p != side) } }
        let acc = side.acc.clone();
        if on { s.places.push(side) }
        self.save(&s)?;
        self.look(&acc);
        Ok(())
    }
    /// Puts several on the list at once, and leaves those that are there already.
    fn share_more(&self, sides: &[Side]) -> Result<()> {
        let mut s = self.saved.lock().unwrap();
        let mut accs = std::collections::BTreeSet::new();
        for x in sides { if !s.places.contains(x) { s.places.push(x.clone()); accs.insert(x.acc.clone()); } }
        if accs.is_empty() { return Ok(()) }
        self.save(&s)?;
        drop(s);
        for a in &accs { self.look(a) }
        Ok(())
    }
    /// Takes several off the list at once.
    pub fn unshare(&self, sides: &[Side]) -> Result<()> {
        let mut s = self.saved.lock().unwrap();
        s.places.retain(|p| !sides.contains(p));
        for v in &mut s.vms { v.places.retain(|p| !sides.contains(p)) }
        self.save(&s)?;
        drop(s);
        let accs: std::collections::BTreeSet<&str> = sides.iter().map(|x| x.acc.as_str()).collect();
        for a in accs { self.look(a) }
        Ok(())
    }
    pub fn drop_rule(&self, id: &str) -> Result<()> {
        let mut s = self.saved.lock().unwrap();
        if let Some(n) = s.rules.iter().position(|r| r.id == id) {
            let r = s.rules.remove(n);
            self.brief.lock().unwrap().retain(|b| !(b.vm == r.vm && b.kind == r.kind && b.target == r.target && b.keys == r.keys));
        }
        self.save(&s)
    }
    pub fn stop(&self, id: &str) {
        if let Some(l) = self.live.lock().unwrap().get(id) { (l.stop)() }
    }
    /// The app is closing.
    pub fn stop_all(&self) {
        for l in self.live.lock().unwrap().values() { (l.stop)() }
    }
    /// An account was removed.
    pub fn forget(&self, acc: &str) -> Result<()> {
        for l in self.live.lock().unwrap().values().filter(|l| l.keys.iter().any(|k| k.acc == acc)) { (l.stop)() }
        let mut s = self.saved.lock().unwrap();
        s.places.retain(|p| p.acc != acc);
        for v in &mut s.vms { v.places.retain(|p| p.acc != acc) }
        s.base.remove(acc);
        s.rules.retain(|r| r.keys.iter().all(|k| k.acc != acc));
        let mut l = self.log.lock().unwrap();
        l.retain(|e| e.keys.iter().all(|k| k.acc != acc));
        let _ = serde_json::to_vec(&*l).map(|b| self.write("agents-log.json", b));
        self.save(&s)
    }
    pub fn prompt(&self) -> Option<Prompt> {
        self.now.lock().unwrap().prompt.clone()
    }
    pub fn answer(&self, id: &str, how: Option<String>) {
        let mut n = self.now.lock().unwrap();
        if n.prompt.as_ref().is_some_and(|p| p.id == id) {
            n.cancelled = how.is_none();
            n.answer = how;
            self.changed.notify_all();
        }
    }
    fn begin(&self, c: &Call, u: &Use, stop: Box<dyn Fn() + Send>) -> String {
        let id = random();
        self.live.lock().unwrap().insert(id.clone(), Live { kind: u.kind, who: c.who.clone(), target: u.target.clone(), keys: u.keys.clone(), at: now(), vm: c.vm_id(), stop });
        id
    }
    fn end(&self, id: &str) {
        self.live.lock().unwrap().remove(id);
    }
}

fn pipe_name() -> String {
    let v = |k| std::env::var(k).unwrap_or_default();
    format!(r"\\.\pipe\vault-desktop-agents{}-{}-{}", if cfg!(debug_assertions) { format!("-dev{}", v("VAULT_DESKTOP_PIPE")) } else { String::new() }, v("USERDOMAIN"), v("USERNAME"))
}
/// The program at the other end and those that started it, nearest first: process and name, in small letters.
fn ancestors(f: &File) -> Vec<(u32, String)> {
    let mut pid = 0;
    unsafe { let _ = GetNamedPipeClientProcessId(HANDLE(f.as_raw_handle()), &mut pid); }
    common::ancestors(pid)
}
fn listen(core: Arc<Core>) {
    if std::mem::replace(&mut *core.agents.listening.lock().unwrap(), true) { return }
    thread::spawn(move || {
        let name = HSTRING::from(pipe_name());
        let mut first = FILE_FLAG_FIRST_PIPE_INSTANCE;
        loop {
            let h = unsafe { CreateNamedPipeW(&name, PIPE_ACCESS_DUPLEX | first, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, None) };
            if h.is_invalid() { thread::sleep(Duration::from_secs(5)); continue }
            first = FILE_FLAGS_AND_ATTRIBUTES(0);
            let f = unsafe { File::from_raw_handle(h.0) };
            match unsafe { ConnectNamedPipe(h, None) } {
                Err(e) if e.code() != ERROR_PIPE_CONNECTED.to_hresult() => continue,
                _ => {}
            }
            let core = core.clone();
            thread::spawn(move || {
                let g = &core.agents;
                let old = g.beside != g.helper && is_helper(&f, &g.beside);
                if old { g.moved.store(true, std::sync::atomic::Ordering::Relaxed) }
                if old || home::ours(&g.helper).iter().any(|p| is_helper(&f, p)) {
                    handle(&core, &f);
                    unsafe { let _ = FlushFileBuffers(HANDLE(f.as_raw_handle())); }
                }
            });
        }
    });
}
fn handle(core: &Arc<Core>, f: &File) {
    let mut lines = BufReader::new(f);
    let mut l = String::new();
    let Some(q) = lines.by_ref().take(16 << 20).read_line(&mut l).ok().and_then(|_| serde_json::from_str::<Value>(&l).ok()) else { return };
    let text = |k: &str| q[k].as_str().unwrap_or_default();
    if q["ask"] == "browser" { return browser::handle(core, f, &q) }
    if q["ask"] == "feed" { return feed(core, text("ticket"), lines) }
    let c = Call { core, pipe: f, who: common::caller(&ancestors(f), q["claude"] == true), vm: None };
    if !core.agents.saved.lock().unwrap().on {
        return c.say(&json!({ "error": "Agent access is turned off. The person can turn it on in Vault Desktop, under Settings." }));
    }
    let r = match q["ask"].as_str() {
        Some("find") => Ok(Some(c.find(text("query")))),
        Some("request") => c.request(&q).map(Some),
        Some("login") => c.login(&q).map(Some),
        Some("names") => c.names(&q).map(Some),
        Some("import") => c.import(&q).map(Some),
        Some("switch") => c.switch(&q).map(Some),
        Some("move") => c.move_all(&q).map(Some),
        Some("clean") => c.clean(&q).map(Some),
        // these two keep talking on this connection, and answer for themselves
        Some("connect") => c.connect(&q).map(|_| None),
        Some("run") => c.run(&q).map(|_| None),
        Some("fnox") => c.fnox(&q).map(|_| None),
        Some("fnox-read") => c.fnox_read(&q).map(|_| None),
        _ => Err("This version of Vault Desktop can't do that.".into()),
    };
    match r {
        Ok(Some(v)) => c.say(&v),
        Ok(None) => {}
        Err(e) => c.say(&json!({ "error": e })),
    }
}
/// Carries what the agent sends to something that is running. Reading and writing need separate connections, because
/// Windows does one thing at a time on each.
fn feed(core: &Arc<Core>, ticket: &str, mut lines: BufReader<&File>) {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let Some(to) = core.agents.tickets.lock().unwrap().remove(ticket) else { return };
    let mut l = String::new();
    loop {
        l.clear();
        let v: Value = match lines.read_line(&mut l) { Ok(n) if n > 0 => serde_json::from_str(&l).unwrap_or_default(), _ => break };
        let sent = match (v["in"].as_str().and_then(|s| STANDARD.decode(s).ok()), v["end"] == true) {
            (Some(b), _) => to.send(Up::Data(b)),
            (_, true) => to.send(Up::End),
            _ => continue,
        };
        if sent.is_err() { return }
    }
    let _ = to.send(Up::Stop);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_blanked_in_every_form_it_travels_in() {
        let b = Blank::new(["p\"w/+é 1"]);
        for s in ["p\"w/+é 1", "cCJ3LyvDqSAx", "p\\\"w/+é 1", "p%22w%2F%2B%C3%A9%201"] {
            assert_eq!(b.text(&format!("<{s}>")), "<[hidden]>", "{s}");
        }
        assert_eq!(Blank::new(["ab"]).text("abc"), "abc"); // too short to look for
        assert_eq!(Blank::new(["-----BEGIN-----\nAAAABBBBCCCCDDDD\n"]).text("x AAAABBBBCCCCDDDD"), "x [hidden]");
    }
    #[test]
    fn a_rule_only_fits_the_same_use_and_the_same_secret() {
        let k = |f: &str| vec![Key::read(&format!("1:a/{f}")).unwrap()];
        let v = |s: &str| vec![Secret::new(s.into())];
        let m = seal("salt", "request", "https://a.example", &k("password"), &v("x"));
        assert_eq!(m, seal("salt", "request", "https://a.example", &k("password"), &v("x")));
        assert_ne!(m, seal("salt", "request", "https://b.example", &k("password"), &v("x")));
        assert_ne!(m, seal("salt", "request", "https://a.example", &k("password"), &v("y")));
        assert_ne!(m, seal("salt", "run", "https://a.example", &k("password"), &v("x")));
    }
    #[test]
    fn a_folder_covers_what_is_below_it_and_not_its_neighbours() {
        assert!(within("Keys", "Keys") && within("Keys/MCP", "Keys") && !within("Keys2", "Keys") && !within("Home/Keys", "Keys"));
        assert!(Key::read("abc").is_err() && Key::read("1:").is_err());
    }
}

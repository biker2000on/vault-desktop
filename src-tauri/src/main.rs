#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod alias;
mod clipboard;
mod dupes;
mod engine;
mod files;
mod health;
mod hello;
mod package;
mod pairs;
mod passkeys;
mod portable;
mod quick;
mod startup;
mod totp;
mod tray;
mod typing;
mod update;
mod vault;

use engine::{bw::Bw, rbw::Rbw, Account, Backend, Caps, CodeKind, Result, Secret, Step};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager, State};
use vault::{Draft, Item, Vault, View};

struct Open {
    session: Arc<Secret>,
    vault: Vault,
    /// The one item whose master password question has been answered. Agents, passkeys and folder sync never see this copy.
    item: Option<Item>,
}
#[derive(Default)]
struct Slot {
    /// Goes up on every unlock and lock. Slow work only lands if the number has not moved.
    turn: u64,
    open: Option<Open>,
}
struct Core {
    dir: PathBuf,
    backends: Vec<Box<dyn Backend>>,
    accounts: Mutex<Vec<Account>>,
    slots: Mutex<HashMap<String, Slot>>,
    /// One client process at a time per account data folder.
    queues: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    passkeys: Arc<passkeys::Passkeys>,
    pairs: pairs::Pairs,
    agents: Arc<agents::Agents>,
    news: Mutex<Option<Box<dyn Fn(News) + Send + Sync>>>,
    /// A file picked for a new Send. Only its name goes to the window.
    picked: Mutex<Option<PathBuf>>,
    /// What was read from a file, until the person says where it goes.
    import: Mutex<Option<portable::Import>>,
}
/// Something changed that the window did not ask for.
#[derive(Clone, Serialize)]
struct News {
    text: Option<String>,
    acc: Option<String>,
    vault: Option<View>,
    /// Done by folder sync, so it is no reason to sync folders again.
    pair: bool,
}
type App<'a> = State<'a, Arc<Core>>;

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Reply {
    Open { vault: View },
    Code { kind: CodeKind },
    Method,
}
#[derive(Serialize)]
struct Boot {
    accounts: Vec<Account>,
    engines: Vec<Engine>,
}
#[derive(Serialize)]
struct Engine {
    name: &'static str,
    caps: Caps,
    version: Option<String>,
    problem: Option<String>,
}
#[derive(Serialize)]
struct Changed {
    vault: View,
    made: HashMap<String, String>,
    error: Option<String>,
}
#[derive(Serialize)]
struct Moved {
    /// Missing when nothing changed there, or when both ends are the same vault.
    from: Option<View>,
    to: View,
    /// Old ids to new ones, for every item that arrived complete.
    made: HashMap<String, String>,
    /// Whether the originals went to the trash.
    trashed: bool,
    error: Option<String>,
}
#[derive(Deserialize)]
struct Target {
    folder: Option<String>,
    org: Option<String>,
    cols: Vec<String>,
}
#[derive(Serialize)]
struct CodeNow {
    code: String,
    left: u64,
}

const LOCKED: &str = "That vault is locked.";

impl Core {
    fn new(dir: PathBuf, backends: Vec<Box<dyn Backend>>) -> Self {
        let accounts = fs::read(dir.join("accounts.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let passkeys = Arc::new(passkeys::Passkeys::new(&dir));
        let pairs = pairs::Pairs::new(&dir);
        let agents = Arc::new(agents::Agents::new(&dir));
        Self { dir, backends, passkeys, pairs, agents, news: Mutex::default(), picked: Mutex::default(), import: Mutex::default(), accounts: Mutex::new(accounts), slots: Mutex::default(), queues: Mutex::default() }
    }
    fn engine(&self, a: &Account) -> &dyn Backend {
        self.backends.iter().find(|b| b.name() == a.engine).unwrap_or(&self.backends[0]).as_ref()
    }
    fn account(&self, id: &str) -> Result<Account> {
        self.accounts.lock().unwrap().iter().find(|a| a.id == id).cloned().ok_or("That account is no longer here.".into())
    }
    fn save(&self, list: &[Account]) -> Result<()> {
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(&self.dir)?;
            let part = self.dir.join("accounts.part");
            fs::write(&part, serde_json::to_vec_pretty(list)?)?;
            fs::rename(part, self.dir.join("accounts.json"))
        };
        write().map_err(|e| format!("Could not save the account list: {e}"))
    }
    fn queue(&self, id: &str) -> Arc<Mutex<()>> {
        self.queues.lock().unwrap().entry(id.into()).or_default().clone()
    }
    fn turn(&self, id: &str) -> u64 {
        self.slots.lock().unwrap().get(id).map_or(0, |s| s.turn)
    }
    /// Starts a new turn, dropping whatever was open.
    fn next(&self, id: &str) -> u64 {
        let mut slots = self.slots.lock().unwrap();
        let s = slots.entry(id.into()).or_default();
        s.open = None;
        s.turn += 1;
        s.turn
    }
    fn store(&self, id: &str, turn: u64, session: Arc<Secret>, vault: Vault) -> Result<()> {
        let mut slots = self.slots.lock().unwrap();
        let s = slots.entry(id.into()).or_default();
        if s.turn != turn {
            return Err(LOCKED.into());
        }
        let keys = vault.passkeys();
        // a changed item closes again
        let item = s.open.take().and_then(|o| o.item).filter(|i| vault.item(&i.id).is_ok_and(|n| n.rev == i.rev && n.deleted.is_none()));
        s.open = Some(Open { session, vault, item });
        drop(slots);
        self.passkeys.learned(id, self.vault_label(id), keys);
        self.agents.look(id);
        Ok(())
    }
    fn finish(&self, a: &Account, turn: u64, step: Step) -> Result<Reply> {
        Ok(match step {
            Step::NeedCode(kind) => Reply::Code { kind },
            Step::NeedMethod => Reply::Method,
            Step::Open(session) => {
                let (v, view) = Vault::read(self.engine(a).load(a, &session)?);
                self.store(&a.id, turn, Arc::new(session), v)?;
                Reply::Open { vault: view }
            }
        })
    }
    fn unlock(&self, id: &str, password: Secret, method: Option<u8>) -> Result<Reply> {
        let a = self.account(id)?;
        let turn = self.next(id);
        let q = self.queue(id);
        let _one = q.lock().unwrap();
        let step = self.engine(&a).unlock(&a, &password, method)?;
        drop(password);
        self.finish(&a, turn, step)
    }
    fn answer(&self, id: &str, code: &str) -> Result<Reply> {
        let (a, turn, q) = (self.account(id)?, self.turn(id), self.queue(id));
        let _one = q.lock().unwrap();
        let step = self.engine(&a).answer(&a, code)?;
        self.finish(&a, turn, step)
    }
    /// Runs something against an open vault, then reads the vault again.
    fn refresh<T>(&self, id: &str, f: impl FnOnce(&dyn Backend, &Account, &Secret) -> Result<T>) -> Result<(View, T)> {
        let (a, q) = (self.account(id)?, self.queue(id));
        let _one = q.lock().unwrap();
        let (turn, session) = {
            let slots = self.slots.lock().unwrap();
            let s = slots.get(id).ok_or(LOCKED)?;
            (s.turn, s.open.as_ref().ok_or(LOCKED)?.session.clone())
        };
        let b = self.engine(&a);
        let done = f(b, &a, &session).and_then(|t| Ok((Vault::read(b.load(&a, &session)?), t)));
        let ((v, mut view), t) = done.inspect_err(|e| if e == engine::SELF_LOCKED { self.next(id); })?;
        self.store(id, turn, session, v)?;
        if let Some(i) = self.slots.lock().unwrap().get(id).and_then(|s| s.open.as_ref()?.item.as_ref().map(Item::masked)) {
            if let Some(x) = view.items.iter_mut().find(|x| x.id == i.id) { *x = i }
        }
        Ok((view, t))
    }
    fn sync(&self, id: &str) -> Result<View> {
        self.refresh(id, |b, a, s| b.sync(a, s)).map(|r| r.0)
    }
    fn change(&self, id: &str, ops: &serde_json::Value) -> Result<Changed> {
        self.refresh(id, |b, a, _| b.change(a, ops)).map(|(vault, c)| Changed { vault, made: c.made, error: c.error })
    }
    fn peek<T>(&self, id: &str, f: impl FnOnce(&Vault) -> Result<T>) -> Result<T> {
        f(&self.slots.lock().unwrap().get(id).and_then(|s| s.open.as_ref()).ok_or(LOCKED)?.vault)
    }
    /// The same for one item, using the opened copy when there is one. Only for what the person does in the window.
    fn look<T>(&self, id: &str, item: &str, f: impl FnOnce(&Item) -> Result<T>) -> Result<T> {
        let slots = self.slots.lock().unwrap();
        let o = slots.get(id).and_then(|s| s.open.as_ref()).ok_or(LOCKED)?;
        f(match &o.item { Some(i) if i.id == item => i, _ => o.vault.item(item)? })
    }
    /// Opens an item that asks for the master password again. Another one that was open closes.
    fn open_item(&self, id: &str, item: &str, password: &Secret) -> Result<Item> {
        let turn = self.turn(id);
        let mut raw = self.export_open(id, &[item.into()], password, false)?;
        let mut slots = self.slots.lock().unwrap();
        let s = slots.entry(id.into()).or_default();
        let o = s.open.as_mut().filter(|_| s.turn == turn).ok_or(LOCKED)?;
        let i = raw.first().and_then(|v| o.vault.item(item).ok()?.open(v)).ok_or("That item could not be read.");
        raw.iter_mut().for_each(vault::wipe);
        let i = i?;
        let shown = i.masked();
        o.item = Some(i);
        Ok(shown)
    }
    fn close_item(&self, id: &str) {
        if let Some(o) = self.slots.lock().unwrap().get_mut(id).and_then(|s| s.open.as_mut()) { o.item = None }
    }
    fn export_open(&self, id: &str, items: &[String], password: &Secret, skip: bool) -> Result<Vec<serde_json::Value>> {
        let (a, q) = (self.account(id)?, self.queue(id));
        let _one = q.lock().unwrap();
        self.peek(id, |_| Ok(()))?;
        self.engine(&a).export_open(&a, items, password, skip)
    }
    /// Adds an item, or saves changes to one. The new item's id comes back as `new`.
    fn save_item(&self, id: &str, item: Option<&str>, draft: &Draft) -> Result<Changed> {
        let ops = match item {
            None => draft.create()?,
            Some(i) => self.look(id, i, |x| x.edit(draft))?,
        };
        self.change(id, &ops)
    }
    /// Copies items to another vault or organization. Originals go to the trash only once their copies have been read back and match.
    fn transfer(&self, from: &str, ids: &[String], to: &str, at: &Target, keep: bool) -> Result<Moved> {
        self.peek(from, |v| ids.iter().try_for_each(|i| v.item(i)?.stuck(keep).map_or(Ok(()), Err)))?;
        let items = self.refresh(from, |b, a, _| b.export(a, ids))?.1;
        let ops: Vec<_> = items.into_iter().enumerate().map(|(n, item)| json!({ "op": "create", "ref": n.to_string(), "item": item, "folder": at.folder, "org": at.org, "cols": at.cols })).collect();
        let done = self.change(to, &ops.into())?;
        let mut error = done.error;
        let made: HashMap<_, _> = ids.iter().enumerate().filter_map(|(n, old)| Some((old.clone(), done.made.get(&n.to_string())?.clone()))).filter(|(old, new)| {
            // one vault at a time: both may be the same
            let copy = self.peek(to, |v| v.item(new).cloned());
            copy.is_ok_and(|c| self.peek(from, |v| Ok(v.item(old)?.same_contents(&c))).unwrap_or(false))
        }).collect();
        if error.is_none() && made.len() < ids.len() {
            error = Some("Some copies did not match their originals, so those originals were left alone.".into());
        }
        let mut out = Moved { from: None, to: done.vault, made, trashed: false, error };
        if !keep && !out.made.is_empty() {
            let old: Vec<_> = out.made.keys().collect();
            match self.change(from, &json!([{ "op": "trash", "ids": old }])) {
                Ok(c) => {
                    out.trashed = c.error.is_none();
                    out.error = out.error.or(c.error.map(|e| format!("The copies were made, but not every original could be removed: {e}")));
                    if from == to { out.to = c.vault } else { out.from = Some(c.vault) }
                }
                Err(e) => out.error = Some(format!("The copies were made, but the originals are still there: {e}")),
            }
        }
        Ok(out)
    }
    /// The passkeys in every open vault that can use them.
    /// The vault's name, when there is more than one to tell apart.
    fn vault_label(&self, id: &str) -> String {
        let l = self.accounts.lock().unwrap();
        if l.len() < 2 { return String::new() }
        l.iter().find(|a| a.id == id).map(|a| a.name.clone()).unwrap_or_default()
    }
    fn passkeys_open(&self) -> Vec<(String, Vec<vault::Passkey>)> {
        self.slots.lock().unwrap().iter().filter_map(|(id, s)| Some((id.clone(), s.open.as_ref()?.vault.passkeys()))).collect()
    }
    fn is_open(&self, id: &str) -> bool {
        self.slots.lock().unwrap().get(id).is_some_and(|s| s.open.is_some())
    }
    /// Changes whenever any vault opens or locks.
    fn turns(&self) -> Vec<(String, u64, bool)> {
        let mut v: Vec<_> = self.slots.lock().unwrap().iter().map(|(id, s)| (id.clone(), s.turn, s.open.is_some())).collect();
        v.sort();
        v
    }
    fn writable(&self) -> Vec<String> {
        self.accounts.lock().unwrap().iter().filter(|a| self.engine(a).caps().write).map(|a| a.id.clone()).collect()
    }
    fn export_one(&self, id: &str, item: &str) -> Result<serde_json::Value> {
        self.export(id, &[item.into()])?.pop().ok_or("That item is no longer there.".into())
    }
    /// Whole items, without reading the vault again.
    fn export(&self, id: &str, items: &[String]) -> Result<Vec<serde_json::Value>> {
        let (a, q) = (self.account(id)?, self.queue(id));
        let _one = q.lock().unwrap();
        self.peek(id, |_| Ok(()))?;
        self.engine(&a).export(&a, items)
    }
    /// A change the window did not ask for, so it is sent the vault as it is afterwards.
    fn change_told(&self, id: &str, ops: &serde_json::Value) -> Result<Option<String>> {
        let c = self.change(id, ops)?;
        self.tell(News { text: None, acc: Some(id.into()), vault: Some(c.vault), pair: false });
        Ok(c.error)
    }
    fn tell(&self, n: News) {
        if let Some(f) = self.news.lock().unwrap().as_ref() { f(n) }
    }
    fn passkey_news(&self, text: &str) {
        self.tell(News { text: Some(text.into()), acc: None, vault: None, pair: false });
    }
    /// Tells every open vault's client that the app is still here.
    fn keep(&self) {
        let open: Vec<_> = self.slots.lock().unwrap().iter().filter(|s| s.1.open.is_some()).map(|s| s.0.clone()).collect();
        for a in open.iter().filter_map(|id| self.account(id).ok()) {
            self.engine(&a).keep(&a);
        }
    }
    /// The app is closing, so nothing may stay unlocked behind it.
    fn close(self: &Arc<Self>) {
        self.agents.stop_all();
        let ids: Vec<_> = self.slots.lock().unwrap().iter().filter(|s| s.1.open.is_some()).map(|s| s.0.clone()).collect();
        // bw forgets its session with the app, and takes seconds to say so
        let ids = ids.into_iter().filter(|id| self.account(id).is_ok_and(|a| a.engine == "rbw"));
        ids.filter_map(|id| self.lock(&id)).collect::<Vec<_>>().into_iter().for_each(|t| { let _ = t.join(); });
    }
    fn set_engine(self: &Arc<Self>, id: &str, engine: &str) -> Result<()> {
        if !self.backends.iter().any(|b| b.name() == engine) {
            return Err("There is no such engine.".into());
        }
        if let Some(t) = self.lock(id) {
            let _ = t.join();
        }
        let mut list = self.accounts.lock().unwrap();
        let mut next = list.clone();
        next.iter_mut().filter(|a| a.id == id).for_each(|a| a.engine = engine.into());
        self.save(&next)?;
        *list = next;
        Ok(())
    }
    /// Forgets the vault at once, then tells the client in the background.
    fn lock(self: &Arc<Self>, id: &str) -> Option<thread::JoinHandle<()>> {
        let a = self.account(id).ok()?;
        let turn = self.next(id);
        let me = self.clone();
        Some(thread::spawn(move || {
            let q = me.queue(&a.id);
            let _one = q.lock().unwrap();
            if me.turn(&a.id) == turn {
                me.engine(&a).lock(&a);
            }
        }))
    }
    fn secret(&self, id: &str, item: &str, key: &str) -> Result<Secret> {
        self.look(id, item, |i| i.secret(key))
    }
    fn code(&self, id: &str, item: &str) -> Result<CodeNow> {
        let key = self.secret(id, item, "totp")?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
        totp::at(&key, now).map(|c| CodeNow { code: c.code, left: c.left }).ok_or("The authenticator key on this item is not valid.".into())
    }
    fn add(&self, name: String, email: String, server: String, line: String, engine: String) -> Result<Account> {
        let server = engine::server(&server)?;
        if !email.contains('@') || email.starts_with('-') {
            return Err("Check the email address.".into());
        }
        let mut list = self.accounts.lock().unwrap();
        if list.iter().any(|a| a.email.eq_ignore_ascii_case(&email) && a.server == server) {
            return Err(format!("{email} is already here."));
        }
        let id = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos().to_string();
        let a = Account { id, name, email, server, line, engine };
        let mut next = list.clone();
        next.push(a.clone());
        self.save(&next)?;
        *list = next;
        Ok(a)
    }
    fn remove(&self, id: &str) -> Result<()> {
        let a = self.account(id)?;
        self.next(id);
        let q = self.queue(id);
        let _one = q.lock().unwrap();
        // it may have been used with either
        self.backends.iter().try_for_each(|b| b.sign_out(&a))?;
        self.hello_forget(id);
        self.passkeys.forget(id);
        self.pairs.forget(id)?;
        self.agents.forget(id)?;
        let mut list = self.accounts.lock().unwrap();
        list.retain(|x| x.id != id);
        self.save(&list)
    }
}

async fn slow<T: Send + 'static>(app: &App<'_>, f: impl FnOnce(Arc<Core>) -> Result<T> + Send + 'static) -> Result<T> {
    let core = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || f(core)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn boot(app: App<'_>) -> Result<Boot> {
    slow(&app, |c| {
        let engines = c.backends.iter().map(|b| { let r = b.ready(); Engine { name: b.name(), caps: b.caps(), version: r.as_ref().ok().cloned(), problem: r.err() } }).collect();
        Ok(Boot { accounts: c.accounts.lock().unwrap().clone(), engines })
    }).await
}
#[tauri::command]
async fn add_account(app: App<'_>, name: String, email: String, server: String, line: String, engine: String) -> Result<Account> {
    slow(&app, move |c| c.add(name, email, server, line, engine)).await
}
#[tauri::command]
async fn remove_account(app: App<'_>, id: String) -> Result<()> {
    slow(&app, move |c| c.remove(&id)).await
}
#[tauri::command]
async fn unlock(app: App<'_>, id: String, password: String, method: Option<u8>) -> Result<Reply> {
    let password = Secret::new(password);
    slow(&app, move |c| c.unlock(&id, password, method)).await
}
#[tauri::command]
async fn answer(app: App<'_>, id: String, code: String) -> Result<Reply> {
    slow(&app, move |c| c.answer(&id, &code)).await
}
#[tauri::command]
async fn cancel(app: App<'_>, id: String) -> Result<()> {
    slow(&app, move |c| { let a = c.account(&id)?; c.engine(&a).cancel(&a); Ok(()) }).await
}
#[tauri::command]
async fn sync(app: App<'_>, id: String) -> Result<View> {
    slow(&app, move |c| c.sync(&id)).await
}
#[tauri::command]
async fn change(app: App<'_>, id: String, ops: serde_json::Value) -> Result<Changed> {
    slow(&app, move |c| c.change(&id, &ops)).await
}
#[tauri::command]
async fn save_item(app: App<'_>, id: String, item: Option<String>, draft: Draft) -> Result<Changed> {
    slow(&app, move |c| c.save_item(&id, item.as_deref(), &draft)).await
}
#[tauri::command]
async fn item_open(app: App<'_>, id: String, item: String, password: String) -> Result<Item> {
    let password = Secret::new(password);
    slow(&app, move |c| c.open_item(&id, &item, &password)).await
}
#[tauri::command]
fn item_close(app: App<'_>, id: String) {
    app.close_item(&id);
}
#[tauri::command]
async fn transfer(app: App<'_>, from: String, ids: Vec<String>, to: String, at: Target, keep: bool) -> Result<Moved> {
    slow(&app, move |c| c.transfer(&from, &ids, &to, &at, keep)).await
}
#[tauri::command]
async fn set_engine(app: App<'_>, id: String, engine: String) -> Result<()> {
    slow(&app, move |c| c.set_engine(&id, &engine)).await
}
#[tauri::command]
fn lock(app: App<'_>, ids: Vec<String>) {
    ids.iter().for_each(|id| { app.lock(id); });
}
/// Shows one value on screen, only when asked.
#[tauri::command]
fn reveal(app: App<'_>, id: String, item: String, key: String) -> Result<String> {
    app.secret(&id, &item, &key).map(|s| s.to_string())
}
#[tauri::command]
fn code(app: App<'_>, id: String, item: String) -> Result<CodeNow> {
    app.code(&id, &item)
}
/// Copies a hidden value without it ever reaching the window.
#[tauri::command]
fn copy_held(app: App<'_>, id: String, item: String, key: String, clear_after: u64) -> Result<()> {
    let text = if key == "totp" { Secret::new(app.code(&id, &item)?.code) } else { app.secret(&id, &item, &key)? };
    clipboard::copy(text, clear_after)
}
#[tauri::command]
fn copy_secret(text: String, clear_after: u64) -> Result<()> {
    clipboard::copy(text.into(), clear_after)
}

#[tauri::command]
fn pairs(app: App<'_>) -> Vec<pairs::Shown> {
    app.pairs.shown()
}
/// What syncing two folders would do. Changes nothing.
#[tauri::command]
async fn pair_preview(app: App<'_>, sides: [pairs::Side; 2]) -> Result<pairs::Report> {
    slow(&app, move |c| c.pair_preview(&sides)).await
}
#[tauri::command]
async fn pair_add(app: App<'_>, sides: [pairs::Side; 2]) -> Result<String> {
    slow(&app, move |c| c.pair_add(sides)).await
}
#[tauri::command]
async fn pair_run(app: App<'_>, id: String, sure: bool) -> Result<pairs::Report> {
    slow(&app, move |c| c.pair_run(&id, sure)).await
}
#[tauri::command]
async fn pair_remove(app: App<'_>, id: String) -> Result<()> {
    slow(&app, move |c| c.pairs.remove(&id)).await
}

/// What agents may do, what they are doing, and what they did.
#[tauri::command]
fn agents_state(app: App<'_>) -> serde_json::Value {
    app.agents.state(&app)
}
#[tauri::command]
fn agents_set(app: App<'_>, on: bool) -> Result<()> {
    app.agents.set(&app, on)
}
#[tauri::command]
fn agents_share(app: App<'_>, side: pairs::Side, on: bool) -> Result<()> {
    app.agents.share(side, on)
}
/// How to ask before agents use something that is shared with them.
#[tauri::command]
async fn agents_ask(app: App<'_>, sides: Vec<pairs::Side>, ask: agents::shared::Mode) -> Result<()> {
    slow(&app, move |c| c.agents.ask(&c, &sides, ask)).await
}
#[tauri::command]
fn agents_unshare(app: App<'_>, sides: Vec<pairs::Side>) -> Result<()> {
    app.agents.unshare(&sides)
}
#[tauri::command]
fn agents_drop_rule(app: App<'_>, id: String) -> Result<()> {
    app.agents.drop_rule(&id)
}
#[tauri::command]
fn agents_stop(app: App<'_>, id: String) {
    app.agents.stop(&id);
}
/// Virtual machines that use this PC's vault.
#[tauri::command]
fn vm_pair(app: App<'_>, name: String) -> Result<()> {
    app.agents.vm_pair(&app, &name)
}
#[tauri::command]
fn vm_cancel(app: App<'_>) -> Result<()> {
    app.agents.vm_cancel(&app)
}
#[tauri::command]
fn vm_share(app: App<'_>, id: String, side: pairs::Side, on: bool) -> Result<()> {
    app.agents.vm_share(&id, side, on)
}
#[tauri::command]
async fn vm_quiet(app: App<'_>, id: String, on: bool) -> Result<()> {
    slow(&app, move |c| c.agents.vm_quiet(&id, on)).await
}
#[tauri::command]
fn vm_forget(app: App<'_>, id: String) -> Result<()> {
    app.agents.vm_forget(&app, &id)
}
#[tauri::command]
fn agent_prompt(app: App<'_>) -> Option<agents::Prompt> {
    app.agents.prompt()
}
#[tauri::command]
fn agent_answer(app: App<'_>, id: String, how: Option<String>) {
    app.agents.answer(&id, how);
}

#[tauri::command]
async fn passkeys_state(app: App<'_>) -> Result<String> {
    slow(&app, |c| c.passkeys.state()).await
}
#[tauri::command]
async fn passkeys_set(app: App<'_>, on: bool) -> Result<String> {
    slow(&app, move |c| c.passkeys.set(&c, on)).await
}
/// Opens the page in Windows Settings where the last switch is.
#[tauri::command]
fn passkeys_settings() -> Result<()> {
    std::process::Command::new("explorer.exe").arg("ms-settings:passkeys-advancedoptions").spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// Opens a website in the person's own browser. Only web addresses, because Windows would also start programs.
#[tauri::command]
fn open_website(url: String) -> Result<()> {
    if !is_web(&url) { return Err("Only web addresses can be opened.".into()) }
    // tests look at what would have opened
    #[cfg(debug_assertions)]
    if let Ok(f) = std::env::var("VAULT_DESKTOP_BROWSER") { return std::fs::write(f, url).map_err(|e| e.to_string()) }
    use windows::{core::{w, HSTRING, PCWSTR}, Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}};
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as usize > 32 { Ok(()) } else { Err("Windows couldn't open your browser. Check the default browser in Windows Settings.".into()) }
}
fn is_web(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return false };
    rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '[') && url.chars().all(|c| c.is_ascii_graphic() && !"\"<>\\^`{|}".contains(c))
}
/// What a passkey request is waiting for, for a window that opened after it arrived.
#[tauri::command]
fn passkey_prompt(app: App<'_>) -> Option<passkeys::Prompt> {
    app.passkeys.prompt()
}
#[tauri::command]
fn passkey_answer(app: App<'_>, id: String, answer: Option<passkeys::Answer>) {
    app.passkeys.answer(&id, answer);
}

fn backends(dir: PathBuf) -> Vec<Box<dyn Backend>> {
    // Test builds can swap in a stand-in client. Release builds cannot.
    #[cfg(debug_assertions)]
    if let Some(script) = std::env::var_os("VAULT_DESKTOP_FAKE_BW") {
        return vec![Box::new(Bw::with_exe(dir, "node".into(), vec![script.to_string_lossy().into()])), Box::new(Rbw::new())];
    }
    vec![Box::new(Bw::new(dir)), Box::new(Rbw::new())]
}

fn main() {
    let app = tauri::Builder::default().plugin(quick::plugin());
    // Two copies would share the programs that hold the vaults open. Test builds must be able to run next to the real app.
    #[cfg(not(debug_assertions))]
    let app = app.plugin(tauri_plugin_single_instance::init(|app, args, _| if !args.iter().any(|a| a == startup::HIDDEN) { tray::open(app) }));
    app.setup(|app| {
            #[allow(unused_mut)]
            let mut dir = app.path().app_local_data_dir()?.join("vaults");
            #[cfg(debug_assertions)]
            if let Some(d) = std::env::var_os("VAULT_DESKTOP_DIR") {
                dir = d.into();
            }
            let core = Arc::new(Core::new(dir.clone(), backends(dir)));
            app.manage(core.clone());
            let w = app.get_webview_window("main").ok_or("no window")?;
            tray::setup(app, &w)?;
            if !std::env::args().any(|a| a == startup::HIDDEN) { tray::first(&w)? }
            startup::mend();
            let (to, hwnd) = (app.handle().clone(), w.hwnd().map_or(0, |h| h.0 as usize));
            *core.news.lock().unwrap() = Some(Box::new(move |n| { let _ = to.emit("news", n); }));
            let to = app.handle().clone();
            *core.agents.up.lock().unwrap() = Some(Box::new(move || tray::open(&to)));
            let (to, front) = (app.handle().clone(), w.clone());
            core.agents.start(&core, hwnd, Box::new(move |p, raise| {
                let _ = to.emit("agent", p);
                match p {
                    Some(_) if raise => tray::borrow(&front),
                    None => tray::give_back(&front),
                    _ => {}
                }
            }));
            let to = app.handle().clone();
            core.passkeys.start(&core, hwnd, Box::new(move |p, front| {
                let _ = to.emit("passkey", p);
                match p {
                    Some(_) if front => tray::borrow(&w),
                    None => tray::give_back(&w),
                    _ => {}
                }
            }));
            thread::spawn(move || loop {
                thread::sleep(Duration::from_secs(120));
                core.keep();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![typing::type_at_click, typing::typer_state, typing::typer_set, hello::hello_state, hello::hello_set, hello::hello_unlock, quick::quick_set, quick::quick_show, quick::quick_hide, quick::quick_list, quick::quick_do, quick::quick_unlock, update::update_check, dupes::dupes_find, dupes::dupes_merge, dupes::dupes_picked, dupes::passkey_drop, boot, add_account, remove_account, unlock, answer, cancel, sync, change, save_item, transfer, set_engine, lock, reveal, code, copy_held, copy_secret, passkeys_state, passkeys_set, passkeys_settings, open_website, passkey_prompt, passkey_answer, tray::stay_in_tray, pairs, pair_preview, pair_add, pair_run, pair_remove, agents_state, agents_set, agents_share, agents_ask, agents_unshare, agents_drop_rule, agents_stop, agent_prompt, vm_pair, vm_cancel, vm_share, vm_quiet, vm_forget, agent_answer, item_open, item_close, files::file_save, files::file_add, files::file_remove, files::send_pick, files::send_save, files::send_text, files::send_copy, startup::starts_with_windows, startup::start_with_windows, health::health_check, health::health_leaks, portable::export_vault, portable::import_read, portable::import_unlock, portable::import_run, portable::import_cancel, alias::alias_make, agents::browser::browser_state, agents::browser::browser_set, agents::browser::browser_forget, agents::browser::browser_folder])
        .build(tauri::generate_context!())
        .expect("error while running Vault Desktop")
        .run(|app, e| if let tauri::RunEvent::Exit = e { app.state::<Arc<Core>>().close() });
}

#[cfg(test)]
mod tests;

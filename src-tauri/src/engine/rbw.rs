//! Adapter for our Windows build of rbw (../rbw-windows), which ships in the `rbw` folder beside the app.
//!
//! - Each account is its own rbw profile, with its own background agent. The agent holds the keys; locking stops it.
//! - Passwords, codes and changes go in through standard input, never arguments or the environment.
//! - If the app dies, the agent locks itself within `IDLE` seconds, because nothing is left to call `keep`.
use super::*;
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

const IDLE: &str = "600";
const LIMIT: Duration = Duration::from_secs(90);
/// Big batches send one request per item, and stopping halfway would leave the job half done.
const LONG: Duration = Duration::from_secs(900);

struct Pending {
    password: Secret,
    kind: CodeKind,
    method: Option<u8>,
}

pub struct Rbw {
    exe: PathBuf,
    prefix: String,
    server: Option<String>,
    pending: Mutex<HashMap<String, Pending>>,
}

impl Rbw {
    pub fn new() -> Self {
        let exe = std::env::current_exe().unwrap_or_default().with_file_name("rbw").join("rbw.exe");
        #[allow(unused_mut)]
        let mut me = Self { exe, prefix: "vault-desktop-".into(), server: None, pending: Mutex::default() };
        #[cfg(debug_assertions)]
        if let (Ok(p), Ok(s)) = (std::env::var("VAULT_DESKTOP_RBW_PREFIX"), std::env::var("VAULT_DESKTOP_RBW_SERVER")) {
            (me.prefix, me.server) = (p, Some(s));
        }
        me
    }

    fn run(&self, a: &Account, args: &[&str], input: &str) -> Result<Secret> {
        let mut c = Command::new(&self.exe);
        c.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().to_uppercase().starts_with("RBW_") {
                c.env_remove(k);
            }
        }
        c.env("RBW_PROFILE", format!("{}{}", self.prefix, a.id)).env("RBW_NO_PROMPT", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut p = c.spawn().map_err(|e| format!("Could not start rbw: {e}"))?;
        let (mut i, mut o, mut e) = (p.stdin.take().unwrap(), p.stdout.take().unwrap(), p.stderr.take().unwrap());
        let (done, out, err) = thread::scope(|t| {
            t.spawn(move || i.write_all(input.as_bytes()));
            let out = t.spawn(move || { let mut s = Secret::default(); o.read_to_string(&mut s).map(|_| s) });
            let err = t.spawn(move || { let mut s = String::new(); let _ = e.read_to_string(&mut s); s });
            let end = Instant::now() + if ["apply", "export", "file"].contains(&args[0]) { LONG } else { LIMIT };
            let done = loop {
                match p.try_wait() {
                    Ok(Some(s)) => break Some(s.success()),
                    Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(3)),
                    _ => { let _ = p.kill(); let _ = p.wait(); break None }
                }
            };
            (done, out.join(), err.join().unwrap_or_default())
        });
        match (done, out) {
            (Some(true), Ok(Ok(out))) => Ok(out),
            (None, _) => Err("rbw took too long and was stopped.".into()),
            _ => {
                let e = err.trim();
                // "rbw open: what went wrong"
                let e = e.strip_prefix("rbw ").and_then(|e| e.split_once(": ")).map_or(e, |x| x.1);
                if e.contains("certificate") { return Err("Windows doesn't trust your server's certificate. Install its certificate authority in Windows, then try again.".into()) }
                Err(if e.contains("agent is locked") || e.contains("agent not running") { SELF_LOCKED.into() } else { e.to_string() })
            }
        }
    }
    fn json(&self, a: &Account, args: &[&str], input: &str) -> Result<Value> {
        serde_json::from_str(&self.run(a, args, input)?).map_err(|_| "rbw gave an answer the app could not read.".into())
    }

    fn job(&self, a: &Account, verb: &str, what: &Value) -> Result<Change> {
        let r = self.json(a, &[verb], &Secret::new(what.to_string()))?;
        Ok(Change { made: serde_json::from_value(r["made"].clone()).unwrap_or_default(), error: r["error"].as_str().map(str::to_string) })
    }

    fn dirs(&self, a: &Account) -> [Option<PathBuf>; 2] {
        ["APPDATA", "LOCALAPPDATA"].map(|v| std::env::var_os(v).map(|d| PathBuf::from(d).join(format!("rbw-{}{}", self.prefix, a.id))))
    }
    fn set_up(&self, a: &Account) -> Result<()> {
        if self.dirs(a)[0].as_ref().is_some_and(|d| d.join("config/config.json").exists()) {
            return Ok(());
        }
        let eu = (a.server == "bitwarden.eu").then(|| "https://api.bitwarden.eu".to_string());
        let own = a.server.contains("://").then(|| a.server.clone());
        if let Some(url) = own.or(self.server.as_ref().map(|s| s.replace("{email}", &a.email))).or(eu) {
            self.run(a, &["config", "set", "base_url", &url], "")?;
        }
        self.run(a, &["config", "set", "lock_timeout", IDLE], "")?;
        // last, so an interrupted set-up is not mistaken for a finished one by rbw, which needs the email
        self.run(a, &["config", "set", "email", &a.email], "").map(|_| ())
    }

    fn open(&self, a: &Account, p: Pending, code: Option<&str>) -> Result<Step> {
        let device = p.kind == CodeKind::Device;
        let body = Secret::new(serde_json::json!({
            "password": p.password.as_str(), "method": p.method,
            "code": code.filter(|_| !device), "device_code": code.filter(|_| device),
        }).to_string());
        let r = self.json(a, &["open"], &body)?;
        let (kind, method) = match r["need"].as_str() {
            None => return Ok(Step::Open(Secret::default())),
            Some("method") => return Ok(Step::NeedMethod),
            Some("device") => (CodeKind::Device, None),
            Some(s) => (CodeKind::Twostep, s.strip_prefix("code:").and_then(|n| n.parse().ok())),
        };
        self.pending.lock().unwrap().insert(a.id.clone(), Pending { password: p.password, kind, method });
        Ok(Step::NeedCode(kind))
    }
}

impl Backend for Rbw {
    fn name(&self) -> &'static str {
        "rbw"
    }
    fn caps(&self) -> Caps {
        Caps { collections: true, write: true }
    }
    fn ready(&self) -> Result<String> {
        if !self.exe.is_file() || !self.exe.with_file_name("rbw-agent.exe").is_file() {
            return Err("The rbw folder is missing beside the app, so vaults that use it can't open.".into());
        }
        Ok("1.15.0".into())
    }
    fn unlock(&self, a: &Account, password: &Secret, method: Option<u8>) -> Result<Step> {
        self.cancel(a);
        self.set_up(a)?;
        self.open(a, Pending { password: password.clone(), kind: CodeKind::Twostep, method }, None)
    }
    fn key(&self, a: &Account, password: &Secret) -> Result<Secret> {
        let mut r = self.json(a, &["key"], &Secret::new(serde_json::json!({ "password": password.as_str() }).to_string()))?;
        match r["key"].take() { Value::String(k) => Ok(Secret::new(k)), _ => Err("rbw gave an answer the app could not read.".into()) }
    }
    fn open_key(&self, a: &Account, key: &Secret) -> Result<Step> {
        self.cancel(a);
        let r = self.json(a, &["open"], &Secret::new(serde_json::json!({ "key": key.as_str() }).to_string()))?;
        if r["need"].is_null() { Ok(Step::Open(Secret::default())) } else { Err("Bitwarden wants you to sign in again. Type your master password.".into()) }
    }
    fn answer(&self, a: &Account, code: &str) -> Result<Step> {
        let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if code.is_empty() {
            return Err("Enter the code first.".into());
        }
        let p = self.pending.lock().unwrap().remove(&a.id).ok_or("That sign-in has ended. Start again.")?;
        self.open(a, p, Some(&code))
    }
    fn cancel(&self, a: &Account) {
        self.pending.lock().unwrap().remove(&a.id);
    }
    fn sync(&self, a: &Account, _: &Secret) -> Result<()> {
        self.run(a, &["sync"], "").map(|_| ())
    }
    fn load(&self, a: &Account, _: &Secret) -> Result<Raw> {
        let mut v = self.json(a, &["vault"], "")?;
        let premium = v["premium"] == true;
        let mut take = |k: &str| match v[k].take() { Value::Array(a) => a, _ => vec![] };
        Ok(Raw { items: take("items"), folders: take("folders"), collections: take("collections"), orgs: take("organizations"), sends: take("sends"), premium })
    }
    fn change(&self, a: &Account, ops: &Value) -> Result<Change> {
        self.job(a, "apply", ops)
    }
    fn file(&self, a: &Account, job: &Value) -> Result<Change> {
        self.job(a, "file", job)
    }
    fn export_open(&self, a: &Account, ids: &[String], password: &Secret, skip: bool) -> Result<Vec<Value>> {
        let mut ask = serde_json::json!({ "ids": ids, "password": password.as_str(), "skip": skip });
        let text = Secret::new(ask.to_string());
        crate::vault::wipe(&mut ask);
        match self.json(a, &["export"], &text)? {
            Value::Array(v) if skip || v.len() == ids.len() => Ok(v),
            _ => Err("rbw did not return every item.".into()),
        }
    }
    fn export(&self, a: &Account, ids: &[String]) -> Result<Vec<Value>> {
        match self.json(a, &["export"], &serde_json::json!(ids).to_string())? {
            Value::Array(v) if v.len() == ids.len() => Ok(v),
            _ => Err("rbw did not return every item.".into()),
        }
    }
    fn keep(&self, a: &Account) {
        let _ = self.run(a, &["keep-open"], "");
    }
    fn lock(&self, a: &Account) {
        self.cancel(a);
        let _ = self.run(a, &["stop-agent"], "");
    }
    fn sign_out(&self, a: &Account) -> Result<()> {
        let dirs = self.dirs(a);
        if dirs.iter().flatten().all(|d| !d.exists()) {
            return Ok(());
        }
        self.lock(a);
        for d in dirs.into_iter().flatten().filter(|d| d.exists()) {
            fs::remove_dir_all(&d).map_err(|e| format!("Signed out, but its folder could not be removed: {e}"))?;
        }
        Ok(())
    }
}

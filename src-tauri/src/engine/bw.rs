//! Adapter for the official Bitwarden CLI.
//!
//! - Runs the app's own copy of one exact, hash-checked version. Scoop's copy cannot be used directly: a
//!   `bw-data` folder beside `bw.exe` overrides the per-account data folder, so all accounts would share one login.
//! - The master password goes in through the child's environment, never its arguments. Session keys do too.
//! - Reads run side by side on throwaway copies of the encrypted data file, with networking pointed at a dead proxy.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        mpsc::{channel, Receiver},
        Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

const VERSION: &str = "2026.11.2";
const SHA256: &str = "b113bfffa79ce8ad18a30039b2dd80209fdecc47f7cbf6d7dd0127f259c7c4a1";
const PW: &str = "VAULT_DESKTOP_PW";
const LIMIT: Duration = Duration::from_secs(120);
const SNAP: &str = "read-";

enum Msg {
    Err(Vec<u8>),
    Done(Vec<u8>),
}
struct Login {
    child: Child,
    rx: Receiver<Msg>,
    seen: Vec<u8>,
    asked: Vec<CodeKind>,
}

pub struct Bw {
    dir: PathBuf,
    exe: OnceLock<(PathBuf, Vec<String>)>,
    logins: Mutex<HashMap<String, Login>>,
}

fn hash(p: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn parse(out: &[u8]) -> Result<Value> {
    let v: Value = serde_json::from_slice(out).map_err(|_| "Bitwarden's tool gave an answer the app could not read.".to_string())?;
    if v["success"] == true {
        Ok(v["data"].clone())
    } else {
        Err(v["message"].as_str().unwrap_or("Bitwarden's tool failed without saying why.").trim().to_string())
    }
}

fn session(data: &Value) -> Result<Step> {
    match data["raw"].as_str() {
        Some(s) if !s.is_empty() => Ok(Step::Open(Secret::new(s.to_string()))),
        _ => Err("Bitwarden's tool did not return a session.".into()),
    }
}

impl Bw {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, exe: OnceLock::new(), logins: Mutex::default() }
    }
    #[cfg(debug_assertions)]
    pub fn with_exe(dir: PathBuf, exe: PathBuf, args: Vec<String>) -> Self {
        let me = Self::new(dir);
        let _ = me.exe.set((exe, args));
        me
    }

    /// Finds the pinned version, copying it from a Scoop install the first time.
    fn exe(&self) -> Result<&(PathBuf, Vec<String>)> {
        if let Some(e) = self.exe.get() {
            return Ok(e);
        }
        let home = self.dir.join("engine").join(format!("bw-{VERSION}"));
        let own = home.join("bw.exe");
        if hash(&own).ok().as_deref() != Some(SHA256) {
            let root = std::env::var_os("SCOOP").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|h| Path::new(&h).join("scoop")));
            let from = root.map(|r| r.join("apps/bitwarden-cli").join(VERSION).join("bw.exe")).filter(|p| p.is_file());
            let from = from.ok_or(format!("Bitwarden's command-line tool {VERSION} is not installed. Run: scoop install bitwarden-cli@{VERSION}"))?;
            fs::create_dir_all(&home).map_err(|e| e.to_string())?;
            let part = home.join("bw.part");
            fs::copy(&from, &part).map_err(|e| e.to_string())?;
            // Check the copy that will run, not the original.
            if hash(&part).map_err(|e| e.to_string())? != SHA256 {
                let _ = fs::remove_file(&part);
                return Err(format!("The installed Bitwarden tool does not match the official {VERSION} release, so it was not used."));
            }
            fs::rename(&part, &own).map_err(|e| e.to_string())?;
        }
        if home.join("bw-data").exists() {
            return Err("There is an unexpected bw-data folder beside the app's Bitwarden tool, which would mix accounts together.".into());
        }
        Ok(self.exe.get_or_init(|| (own, vec![])))
    }

    fn home(&self, a: &Account) -> PathBuf {
        self.dir.join("accounts").join(&a.id)
    }

    fn cmd(&self, data: &Path, args: &[&str]) -> Result<Command> {
        let (exe, pre) = self.exe()?;
        fs::create_dir_all(data).map_err(|e| e.to_string())?;
        let mut c = Command::new(exe);
        c.args(pre).arg("--response").args(args);
        // Nothing from the user's own bw setup may leak in.
        for (k, _) in std::env::vars_os() {
            let u = k.to_string_lossy().to_uppercase();
            if u.starts_with("BW_") || u.starts_with("BITWARDENCLI_") || u == "NODE_OPTIONS" {
                c.env_remove(k);
            }
        }
        c.env("BITWARDENCLI_APPDATA_DIR", data).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        Ok(c)
    }

    fn start(mut c: Command) -> Result<Login> {
        let mut child = c.spawn().map_err(|e| format!("Could not start Bitwarden's tool: {e}"))?;
        let (tx, rx) = channel();
        let (mut out, mut err, tx2) = (child.stdout.take().unwrap(), child.stderr.take().unwrap(), tx.clone());
        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 || tx2.send(Msg::Err(buf[..n].to_vec())).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            let mut all = vec![];
            let _ = out.read_to_end(&mut all);
            let _ = tx.send(Msg::Done(all));
        });
        Ok(Login { child, rx, seen: vec![], asked: vec![] })
    }

    fn run(&self, data: &Path, args: &[&str], env: &[(&str, &str)]) -> Result<Value> {
        let mut c = self.cmd(data, args)?;
        c.env("BW_NOINTERACTION", "true").envs(env.iter().copied());
        let mut p = Self::start(c)?;
        let end = Instant::now() + LIMIT;
        loop {
            match p.rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(Msg::Done(out)) => {
                    let _ = p.child.wait();
                    return parse(&out);
                }
                Ok(Msg::Err(_)) => {}
                Err(_) => {
                    let _ = p.child.kill();
                    let _ = p.child.wait();
                    return Err("Bitwarden's tool took too long and was stopped.".into());
                }
            }
        }
    }

    /// Follows a sign-in until it finishes or asks for something new.
    fn follow(&self, a: &Account, mut p: Login) -> Result<Step> {
        let end = Instant::now() + LIMIT;
        loop {
            match p.rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(Msg::Done(out)) => {
                    let _ = p.child.wait();
                    return session(&parse(&out)?);
                }
                Ok(Msg::Err(b)) => {
                    p.seen.extend(b);
                    let text = String::from_utf8_lossy(&p.seen).into_owned();
                    if text.contains("Two-step login method:") {
                        let _ = p.child.kill();
                        let _ = p.child.wait();
                        return Ok(Step::NeedMethod);
                    }
                    // Answered prompts are printed again, so each kind counts once.
                    for (mark, kind) in [("New device verification required", CodeKind::Device), ("Two-step login code:", CodeKind::Twostep)] {
                        if text.contains(mark) && !p.asked.contains(&kind) {
                            p.asked.push(kind);
                            self.logins.lock().unwrap().insert(a.id.clone(), p);
                            return Ok(Step::NeedCode(kind));
                        }
                    }
                }
                Err(_) => {
                    let _ = p.child.kill();
                    let _ = p.child.wait();
                    return Err("Signing in took too long and was stopped.".into());
                }
            }
        }
    }

    fn sign_in(&self, a: &Account, password: &Secret, method: Option<u8>) -> Result<Step> {
        let home = self.home(a);
        self.run(&home, &["config", "server", &if a.server.contains("://") { a.server.clone() } else { format!("https://vault.{}", a.server) }], &[])?;
        let m = method.map(|m| m.to_string());
        let mut args = vec!["login", a.email.as_str(), "--passwordenv", PW];
        if let Some(m) = &m {
            args.extend(["--method", m]);
        }
        let mut c = self.cmd(&home, &args)?;
        c.env(PW, password.as_str()).stdin(Stdio::piped());
        self.follow(a, Self::start(c)?)
    }

    fn list(&self, data: &Path, s: &Secret, args: &[&str], extra: &[(&str, &str)]) -> Result<Vec<Value>> {
        let mut env = vec![("BW_SESSION", s.as_str())];
        env.extend(extra);
        match self.run(data, args, &env)?["data"].take() {
            Value::Array(v) => Ok(v),
            _ => Err("Bitwarden's tool returned a list the app could not read.".into()),
        }
    }

    fn clean(home: &Path) {
        for e in fs::read_dir(home).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(SNAP) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
}

const LISTS: [&[&str]; 6] = [&["list", "items"], &["list", "items", "--trash"], &["list", "items", "--archived"], &["list", "folders"], &["list", "collections"], &["list", "organizations"]];

impl Backend for Bw {
    fn name(&self) -> &'static str {
        "bw"
    }
    fn caps(&self) -> Caps {
        Caps { collections: true, write: false }
    }
    fn ready(&self) -> Result<String> {
        self.exe().map(|_| VERSION.to_string())
    }

    fn unlock(&self, a: &Account, password: &Secret, method: Option<u8>) -> Result<Step> {
        self.cancel(a);
        let home = self.home(a);
        if method.is_some() || !home.join("data.json").exists() {
            return self.sign_in(a, password, method);
        }
        match self.run(&home, &["unlock", "--passwordenv", PW], &[(PW, password.as_str())]) {
            Ok(d) => session(&d),
            Err(e) if e.contains("not logged in") || e.contains("No active account") => self.sign_in(a, password, None),
            Err(e) => Err(e),
        }
    }

    fn answer(&self, a: &Account, code: &str) -> Result<Step> {
        let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if code.is_empty() {
            return Err("Enter the code first.".into());
        }
        let mut p = self.logins.lock().unwrap().remove(&a.id).ok_or("That sign-in has ended. Start again.")?;
        let sent = p.child.stdin.as_mut().map(|i| i.write_all(format!("{code}\n").as_bytes()).and_then(|_| i.flush()));
        if !matches!(sent, Some(Ok(()))) {
            let _ = p.child.kill();
            return Err("That sign-in has ended. Start again.".into());
        }
        self.follow(a, p)
    }

    fn cancel(&self, a: &Account) {
        if let Some(mut p) = self.logins.lock().unwrap().remove(&a.id) {
            let _ = p.child.kill();
            let _ = p.child.wait();
        }
    }

    fn sync(&self, a: &Account, s: &Secret) -> Result<()> {
        self.run(&self.home(a), &["sync"], &[("BW_SESSION", s.as_str())]).map(|_| ())
    }

    fn load(&self, a: &Account, s: &Secret) -> Result<Raw> {
        let home = self.home(a);
        Self::clean(&home);
        let dead = [("HTTPS_PROXY", "http://127.0.0.1:9"), ("HTTP_PROXY", "http://127.0.0.1:9")];
        let side: Result<Vec<_>> = thread::scope(|t| {
            let jobs: Vec<_> = LISTS
                .iter()
                .enumerate()
                .map(|(n, args)| {
                    let (dir, from) = (home.join(format!("{SNAP}{n}")), home.join("data.json"));
                    t.spawn(move || {
                        fs::create_dir_all(&dir).and_then(|_| fs::copy(from, dir.join("data.json"))).map_err(|e| e.to_string())?;
                        self.list(&dir, s, args, &dead)
                    })
                })
                .collect();
            // Wait for every job before returning, so clean-up never races one.
            let done: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err("A read failed.".into()))).collect();
            done.into_iter().collect()
        });
        Self::clean(&home);
        let mut l = match side {
            Ok(l) => l,
            // Slower, but uses the real data folder with networking on.
            Err(_) => LISTS.iter().map(|args| self.list(&home, s, args, &[])).collect::<Result<Vec<_>>>()?,
        };
        let (orgs, collections, folders) = (l.pop().unwrap(), l.pop().unwrap(), l.pop().unwrap());
        Ok(Raw { items: l.into_iter().flatten().collect(), folders, collections, orgs, ..Default::default() })
    }

    fn lock(&self, a: &Account) {
        self.cancel(a);
        let _ = self.run(&self.home(a), &["lock"], &[]);
    }

    fn sign_out(&self, a: &Account) -> Result<()> {
        self.cancel(a);
        let home = self.home(a);
        if !home.exists() {
            return Ok(());
        }
        let _ = self.run(&home, &["logout"], &[]);
        if home.exists() {
            fs::remove_dir_all(&home).map_err(|e| format!("Signed out, but its folder could not be removed: {e}"))?;
        }
        Ok(())
    }
}

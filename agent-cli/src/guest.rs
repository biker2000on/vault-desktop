//! In a virtual machine: there is no Vault Desktop here, so requests go to the one on the host PC, over `link`.
//!
//! Programs that need a key are started here, because the host can't. The key is in this program's memory for that, and
//! what the program prints is searched for it like the app does.
use crate::{answer, ask, common::{self, Blank}, link::{self, Line}, open, send, Res};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Map, Value};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    os::windows::{io::FromRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    thread,
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{LocalFree, HANDLE, HLOCAL},
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
        Storage::FileSystem::{FlushFileBuffers, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND},
        System::Pipes::*,
    },
};
use zeroize::Zeroizing;

/// Tells our own `fnox-read` where the keys are that the person already allowed.
const GIVEN: &str = "VAULT_AGENT_GIVEN";

fn file() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("VAULT_AGENT_HOME") { return Some(PathBuf::from(d).join("link.json")) }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("vault-agent").join("link.json"))
}
/// Whether this is a virtual machine that was paired.
pub fn linked() -> bool {
    file().is_some_and(|f| f.is_file())
}
/// Protects or opens something for this Windows account.
fn own(data: &[u8], seal: bool) -> Option<Zeroizing<Vec<u8>>> {
    let i = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as _ };
    let mut o = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if seal { CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) } else { CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o) }.ok()?;
        let v = Zeroizing::new(std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec());
        std::slice::from_raw_parts_mut(o.pbData, o.cbData as usize).fill(0);
        LocalFree(Some(HLOCAL(o.pbData as _)));
        Some(v)
    }
}
pub fn dial() -> Res<Line> {
    let read = || -> Option<(String, [u8; 32])> {
        let v: Value = serde_json::from_slice(&fs::read(file()?).ok()?).ok()?;
        Some((v["id"].as_str()?.into(), own(&STANDARD.decode(v["key"].as_str()?).ok()?, false)?.as_slice().try_into().ok()?))
    };
    let (id, key) = read().ok_or("The key of this virtual machine can't be read. Pair it again.")?;
    Line::dial(&id, &key)
}
pub fn who() -> String {
    common::caller(&common::ancestors(std::process::id()), common::by_claude())
}
pub fn pair(code: &str) -> Res<i32> {
    let f = file().ok_or("Your user folder was not found.")?;
    let line = Line::dial(link::NEW, &link::secret_of(code))?;
    let mut r = BufReader::new(&line);
    let mut l = Zeroizing::new(String::new());
    r.by_ref().take(4096).read_line(&mut l).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&l).map_err(|_| "The host PC stopped answering. Get a new code and try again.")?;
    let key = Zeroizing::new(v["key"].as_str().and_then(|k| STANDARD.decode(k).ok()).ok_or("The host PC sent no key.")?);
    let kept = json!({ "id": v["id"], "key": STANDARD.encode(&*own(&key, true).ok_or("Windows could not protect the key.")?) });
    let part = f.with_extension("part");
    fs::create_dir_all(f.parent().unwrap()).and_then(|_| fs::write(&part, kept.to_string())).map_err(|e| format!("{} can't be saved: {e}", f.display()))?;
    let mut end = String::new();
    let ok = (&line).write_all(b"ok\n").is_ok() && r.take(10).read_line(&mut end).is_ok() && end.trim() == "ok";
    // only now, so that a pairing that failed leaves an earlier one alone
    if !ok || fs::rename(&part, &f).is_err() { let _ = fs::remove_file(&part); return Err("The host PC could not finish. Get a new code and try again.".into()) }
    println!("Paired as {}. In Vault Desktop on the host PC, pick what this virtual machine may use.\n\nFor Claude Code, run this once:\nclaude mcp add --scope user vault -- \"{}\" mcp\n\nFor fnox, run this once:\n& \"{}\" fnox-setup", v["name"].as_str().unwrap_or("a virtual machine"), me(), me());
    Ok(0)
}
pub fn unpair() -> Res<i32> {
    let f = file().filter(|f| f.is_file()).ok_or("This virtual machine isn't paired.")?;
    fs::remove_file(f).map_err(|e| e.to_string())?;
    println!("This virtual machine no longer uses the vault. Remove it in Vault Desktop on the host PC as well.");
    Ok(0)
}
fn me() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or("vault-agent".into())
}

/// Asks for keys, and keeps the line for as long as they are in use.
fn keys(mut q: Value) -> Res<(crate::Wire, Map<String, Value>)> {
    q["who"] = json!(who());
    let w = open()?;
    send(&w, &q)?;
    let mut v = answer(&mut BufReader::new(&w))?;
    let m = std::mem::take(v["values"].as_object_mut().ok_or("The host PC runs another version of Vault Desktop.")?);
    Ok((w, m))
}
fn text(v: &Value) -> &str { v.as_str().unwrap_or_default() }
fn words(command: &[String]) -> Res<(&String, &[String])> {
    command.split_first().ok_or("Say which command to run, after two dashes.".into())
}

pub fn run(command: &[String], env: Map<String, Value>, set: Map<String, Value>) -> Res<i32> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let (name, args) = words(command)?;
    let exe = common::resolve(name, &cwd)?;
    if let Some(b) = env.keys().chain(set.keys()).find(|n| !common::good_name(n)) { return Err(format!("{b} can't be used as a variable name here.")) }
    let mut line = common::line(&exe, args);
    for (k, v) in &set { line.push_str(&format!("\n{k}={}", text(v))) }
    let (wire, values) = keys(json!({ "ask": "vm-run", "env": env, "target": format!("{line}\nin {}", cwd.display()) }))?;
    let mut c = Command::new(&exe);
    c.args(args).current_dir(&cwd).envs(set.iter().map(|(k, v)| (k, text(v)))).envs(values.iter().map(|(k, v)| (k, text(v))));
    start(name, c, wire, Blank::new(values.values().map(text)))
}
/// Runs it with our own input, and hides keys in what it prints. Ends it when the person stops it on the host. A line
/// that just breaks, as when the machine sleeps, changes nothing.
fn start(name: &str, mut c: Command, wire: crate::Wire, blank: Blank) -> Res<i32> {
    let mut p = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not start {name}: {e}"))?;
    drop(c);
    let job = Arc::new(common::Job::around(&p).inspect_err(|_| { let _ = p.kill(); })?);
    let stop = job.clone();
    thread::spawn(move || {
        let mut l = String::new();
        let mut r = BufReader::new(&wire);
        while r.read_line(&mut l).unwrap_or(0) > 0 {
            if serde_json::from_str::<Value>(&l).is_ok_and(|v| v["stop"] == true) { stop.end() }
            l.clear();
        }
        // kept until we end, because closing it means the keys are no longer in use
        loop { thread::park() }
    });
    fn pass(r: impl Read, mut w: impl Write, blank: &Blank) {
        let mut r = BufReader::new(r);
        let mut l = vec![];
        // whole lines, so a secret can't slip through in two halves
        while r.read_until(b'\n', &mut l).unwrap_or(0) > 0 {
            if w.write_all(&blank.bytes(&l)).and_then(|_| w.flush()).is_err() { return }
            l.clear();
        }
    }
    let (o, e) = (p.stdout.take().unwrap(), p.stderr.take().unwrap());
    Ok(thread::scope(|t| {
        t.spawn(|| pass(o, std::io::stdout(), &blank));
        t.spawn(|| pass(e, std::io::stderr(), &blank));
        let code = p.wait().ok().and_then(|s| s.code()).unwrap_or(1);
        // anything it left behind still has the key, and would hold these pipes open
        job.end();
        code
    }))
}

/// Runs a command through fnox with the keys that the fnox settings in this folder take from the vault.
pub fn fnox(command: &[String], profile: Option<&str>) -> Res<i32> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let (name, rest) = words(command)?;
    let exe = common::resolve("fnox", &cwd).map_err(|_| "fnox isn't installed in this virtual machine.")?;
    let mut args = vec!["--no-daemon".to_string()];
    if let Some(p) = profile { args.extend(["--profile".into(), p.into()]) }
    let list = Command::new(&exe).args(&args).args(["--non-interactive", "--no-color", "list", "--full"]).stdin(Stdio::null()).creation_flags(0x0800_0000).output().map_err(|e| format!("Could not start fnox: {e}"))?;
    if !list.status.success() { return Err(format!("fnox can't read its settings here: {}", String::from_utf8_lossy(&list.stderr).trim())) }
    let refs = common::listed(&String::from_utf8_lossy(&list.stdout));
    if refs.is_empty() { return Err(format!("The fnox settings for this folder take nothing from Vault Desktop. Secrets need provider = \"{}\".", common::PROVIDER)) }
    args.extend(["--if-missing".into(), "error".into(), "exec".into(), "--redact".into(), "--".into(), common::resolve(name, &cwd)?.display().to_string()]);
    args.extend(rest.iter().cloned());
    let (wire, values) = keys(json!({ "ask": "vm-fnox", "refs": refs, "target": format!("{}\nin {}", common::line(&exe, &args), cwd.display()) }))?;
    let blank = Blank::new(values.values().map(text));
    let mut c = Command::new(&exe);
    c.args(&args).env(GIVEN, hand_out(values)?);
    start("fnox", c, wire, blank)
}
/// A pipe that gives the allowed keys to what we started, and to nothing else.
fn hand_out(values: Map<String, Value>) -> Res<String> {
    let name = format!(r"\\.\pipe\vault-agent-{}", std::process::id());
    let make = |first| unsafe { CreateNamedPipeW(&HSTRING::from(&name), PIPE_ACCESS_OUTBOUND | first, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 65536, 0, 0, None) };
    let h = make(FILE_FLAG_FIRST_PIPE_INSTANCE);
    if h.is_invalid() { return Err("Could not pass the keys to fnox.".into()) }
    let h = h.0 as usize;
    thread::spawn(move || {
        let h = HANDLE(h as _);
        let mut f = unsafe { File::from_raw_handle(h.0) };
        let all = Zeroizing::new(format!("{}\n", Value::Object(values)));
        loop {
            // failing also means that someone is already there
            let _ = unsafe { ConnectNamedPipe(h, None) };
            let mut pid = 0;
            let ours = unsafe { GetNamedPipeClientProcessId(h, &mut pid) }.is_ok() && common::ancestors(pid).iter().skip(1).any(|p| p.0 == std::process::id());
            if ours && f.write_all(all.as_bytes()).is_ok() { unsafe { let _ = FlushFileBuffers(h); } }
            unsafe { let _ = DisconnectNamedPipe(h); }
        }
    });
    Ok(name)
}
fn given(name: &str) -> Option<Map<String, Value>> {
    if !name.starts_with(r"\\.\pipe\vault-agent-") { return None }
    for _ in 0..100 {
        match File::open(name) {
            Ok(f) => { let mut l = Zeroizing::new(String::new()); BufReader::new(f).read_line(&mut l).ok()?; return serde_json::from_str(&l).ok() }
            // someone else is being served
            Err(e) if e.raw_os_error() == Some(231) => thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
    None
}
/// fnox itself asks, through its plugin. The same rules as on the host: a person's fnox after a question, an agent's never.
pub fn fnox_read(refs: Vec<String>) -> Res<Value> {
    if refs.is_empty() { return Err("Say which items.".into()) }
    if let Some(all) = std::env::var(GIVEN).ok().and_then(|n| given(&n)) {
        let v: Option<Map<String, Value>> = refs.iter().map(|r| Some((r.clone(), all.get(r)?.clone()))).collect();
        return Ok(json!({ "values": v.ok_or("fnox.toml asks for a key that was not part of what the person allowed.")? }));
    }
    let up = common::ancestors(std::process::id());
    let (pid, _) = up.iter().find(|p| p.1 != "vault-agent").filter(|p| p.1 == "fnox").ok_or("Only fnox can ask for this.")?;
    let asked = up.iter().position(|p| p.1 == "fnox").unwrap_or(0);
    if common::by_claude() || up[asked..].iter().any(|p| p.1 == "vault-agent" || common::is_agent(&p.1, || common::about(p.0).map(|a| a.args.join(" ")).unwrap_or_default())) {
        return Err(format!("Agents can't use fnox directly, because it could show them the keys. Use this instead: \"{}\" fnox -- COMMAND", me()));
    }
    let a = common::about(*pid).ok_or("Could not see how fnox was started.")?;
    let pairs: Vec<(&str, &String)> = refs.iter().map(|r| ("", r)).collect();
    ask(&json!({ "ask": "vm-fnox", "direct": true, "once": !common::passes_on(&a.args), "refs": pairs, "who": "fnox", "target": format!("{}\nin {}", common::line(Path::new(&a.exe), &a.args), a.cwd) }))
}

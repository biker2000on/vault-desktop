//! Agents and fnox in virtual machines, which use this PC's vault over `link`.
//!
//! Each machine is paired once and gets only what the person picked for it, out of what is shared with agents. Every use
//! goes through the same question as on this PC. What differs is that a program in a machine has to be started there, so
//! its key travels there too, and that we can't check what the machine says about itself.
use super::{link::{self, Line, Listener}, *};
use crate::vault::wipe;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::{net::TcpStream, sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}};

const CODE_LASTS: Duration = Duration::from_secs(600);
const MOST_LINES: usize = 64;

#[derive(Clone, Serialize, Deserialize)]
pub struct Vm {
    pub id: String,
    pub name: String,
    /// The shared key, protected for this Windows account.
    key: String,
    at: u64,
    pub places: Vec<Side>,
    /// "Don't ask" counts for this machine too.
    #[serde(default)]
    pub quiet: bool,
}
struct Pairing { code: String, name: String, end: Instant }
#[derive(Default)]
pub struct Host {
    pairing: Mutex<Option<Pairing>>,
    open: Mutex<Option<Arc<Listener>>>,
    lines: AtomicUsize,
}
/// Letters and digits that can't be mistaken for each other.
fn new_code() -> String {
    const SIGNS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut b = [0u8; 20];
    OsRng.fill_bytes(&mut b);
    b.chunks(5).map(|c| c.iter().map(|x| SIGNS[*x as usize % 32] as char).collect::<String>()).collect::<Vec<_>>().join("-")
}

impl Agents {
    fn pairing(&self) -> std::sync::MutexGuard<'_, Option<Pairing>> {
        let mut p = self.vms.pairing.lock().unwrap();
        if p.as_ref().is_some_and(|p| Instant::now() > p.end) { *p = None }
        p
    }
    pub(super) fn vm_state(&self, s: &Saved) -> (Value, Value) {
        let vms = s.vms.iter().map(|v| json!({ "id": v.id, "name": v.name, "at": v.at, "places": v.places, "quiet": v.quiet })).collect();
        (vms, self.pairing().as_ref().map_or(Value::Null, |p| json!({ "code": p.code, "name": p.name, "left": p.end.saturating_duration_since(Instant::now()).as_secs() })))
    }
    /// Listens for machines while there are any, and not otherwise.
    pub fn vm_look(&self, core: &Arc<Core>) -> Result<()> {
        let wanted = { let s = self.saved.lock().unwrap(); s.on && (!s.vms.is_empty() || self.pairing().is_some()) };
        let mut open = self.vms.open.lock().unwrap();
        if !wanted { if let Some(l) = open.take() { l.close() } return Ok(()) }
        if open.is_some() { return Ok(()) }
        let l = Arc::new(Listener::open()?);
        *open = Some(l.clone());
        let core = core.clone();
        thread::spawn(move || while let Some(s) = l.accept() {
            let core = core.clone();
            if core.agents.vms.lines.fetch_add(1, SeqCst) >= MOST_LINES { core.agents.vms.lines.fetch_sub(1, SeqCst); continue }
            thread::spawn(move || {
                // a mistake on one line must not use up a place for good
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| arrive(&core, s)));
                core.agents.vms.lines.fetch_sub(1, SeqCst);
            });
        });
        Ok(())
    }
    pub fn vm_pair(&self, core: &Arc<Core>, name: &str) -> Result<()> {
        let name = tidy(name);
        if name.is_empty() { return Err("Give the virtual machine a name.".into()) }
        {
            let s = self.saved.lock().unwrap();
            if !s.on { return Err("Turn on agent access first.".into()) }
            if s.vms.iter().any(|v| v.name.eq_ignore_ascii_case(&name)) { return Err(format!("There already is a virtual machine called {name}.")) }
        }
        *self.pairing() = Some(Pairing { code: new_code(), name, end: Instant::now() + CODE_LASTS });
        self.vm_look(core).inspect_err(|_| *self.pairing() = None)
    }
    pub fn vm_cancel(&self, core: &Arc<Core>) -> Result<()> {
        *self.pairing() = None;
        self.vm_look(core)
    }
    /// What a machine may ask for. Only what is shared with agents counts, also later on.
    pub fn vm_share(&self, id: &str, side: Side, on: bool) -> Result<()> {
        let mut s = self.saved.lock().unwrap();
        if on && !s.places.contains(&side) { return Err("Share this with agents first.".into()) }
        let v = s.vms.iter_mut().find(|v| v.id == id).ok_or("That virtual machine is no longer paired.")?;
        v.places.retain(|p| *p != side);
        if on { v.places.push(side) }
        self.save(&s)
    }
    /// Whether what is set to "Don't ask" goes without asking for this machine too. Turning it on takes Windows Hello.
    pub fn vm_quiet(&self, id: &str, on: bool) -> Result<()> {
        let gone = "That virtual machine is no longer paired.";
        let name = self.saved.lock().unwrap().vms.iter().find(|v| v.id == id).ok_or(gone)?.name.clone();
        if on && !hello(*self.hwnd.lock().unwrap(), &format!("Let {name} use keys without asking you"))? { return Err("You didn't confirm this with Windows Hello, so nothing changed.".into()) }
        let mut s = self.saved.lock().unwrap();
        s.vms.iter_mut().find(|v| v.id == id).ok_or(gone)?.quiet = on;
        self.save(&s)
    }
    pub fn vm_forget(&self, core: &Arc<Core>, id: &str) -> Result<()> {
        {
            let mut s = self.saved.lock().unwrap();
            s.vms.retain(|v| v.id != id);
            s.rules.retain(|r| r.vm != id);
            self.save(&s)?;
        }
        self.brief.lock().unwrap().retain(|b| b.vm != id);
        for l in self.live.lock().unwrap().values().filter(|l| l.vm == id) { (l.stop)() }
        self.vm_look(core)
    }
    fn vm_key(&self, id: &str) -> Option<[u8; 32]> {
        if id == link::NEW { return self.pairing().as_ref().map(|p| link::secret_of(&p.code)) }
        let s = self.saved.lock().unwrap();
        let k = STANDARD.decode(&s.vms.iter().find(|v| v.id == id)?.key).ok()?;
        crate::hello::own(&k, false).ok()?.as_slice().try_into().ok()
    }
}
/// A name to show, from somewhere we can't trust.
fn tidy(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric() || " -_.()".contains(*c)).take(40).collect::<String>().trim().into()
}
fn arrive(core: &Arc<Core>, s: TcpStream) {
    let g = &core.agents;
    let Ok((line, id)) = Line::answer(s, |id| g.vm_key(id)) else { return };
    if id == link::NEW { return pair(core, &line) }
    let line = Arc::new(line);
    if let Some((f, client)) = inside() { bridge(core, &line, &id, f, client) }
    line.close();
}
/// Gives a machine that knew the code a key of its own.
fn pair(core: &Arc<Core>, line: &Line) {
    let g = &core.agents;
    // the code works once
    let Some(p) = g.pairing().take() else { return };
    let mut key = zeroize::Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut *key);
    let go = || -> Result<()> {
        let vm = Vm { id: random(), name: p.name.clone(), key: STANDARD.encode(&*crate::hello::own(&*key, true)?), at: now(), places: vec![], quiet: false };
        let mut say = json!({ "id": vm.id, "name": vm.name, "key": STANDARD.encode(*key) });
        let mut w = line;
        let sent = w.write_all(format!("{say}\n").as_bytes());
        wipe(&mut say);
        sent.map_err(|e| e.to_string())?;
        let mut l = String::new();
        BufReader::new(line).take(100).read_line(&mut l).map_err(|e| e.to_string())?;
        if l.trim() != "ok" { return Err("The virtual machine could not save its key.".into()) }
        let mut s = g.saved.lock().unwrap();
        s.vms.push(vm);
        g.save(&s)
    };
    if go().is_ok() { let _ = (&*line).write_all(b"ok\n"); }
    line.finish();
    let _ = g.vm_look(core);
}
/// A pipe with both ends in this program, so that a machine's request looks like any other to the code that answers it.
fn inside() -> Option<(File, File)> {
    let name = format!(r"\\.\pipe\vault-desktop-inside-{}", random());
    let h = unsafe { CreateNamedPipeW(&HSTRING::from(&name), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 65536, 65536, 0, None) };
    if h.is_invalid() { return None }
    let f = unsafe { File::from_raw_handle(h.0) };
    let client = fs::OpenOptions::new().read(true).write(true).open(&name).ok()?;
    let mut pid = 0;
    // whoever got in first is the only one there can be
    (unsafe { GetNamedPipeClientProcessId(h, &mut pid) }.is_ok() && pid == std::process::id()).then_some((f, client))
}
fn bridge(core: &Arc<Core>, line: &Arc<Line>, id: &str, f: File, client: File) {
    let mut lines = BufReader::new(&**line);
    let mut first = String::new();
    if lines.by_ref().take(16 << 20).read_line(&mut first).unwrap_or(0) == 0 { return }
    let feeds = serde_json::from_str::<Value>(&first).is_ok_and(|q| q["ask"] == "feed");
    let dead = AtomicBool::new(false);
    thread::scope(|t| {
        let server = t.spawn(|| { let f = f; answer(core, &f, id); unsafe { let _ = FlushFileBuffers(HANDLE(f.as_raw_handle())); } });
        let mut c = &client;
        let sent = c.write_all(first.as_bytes()).is_ok();
        if feeds {
            // only this way: Windows does one thing at a time on a pipe
            let mut b = vec![0u8; 32768];
            while sent { match lines.read(&mut b) { Ok(n) if n > 0 && c.write_all(&b[..n]).is_ok() => {} _ => break } }
            drop(client);
            let _ = server.join();
            return;
        }
        t.spawn(|| {
            // notices that the machine is gone, or hears it close once we are done
            let mut b = [0u8; 256];
            while matches!(lines.read(&mut b), Ok(n) if n > 0) {}
            dead.store(true, SeqCst);
        });
        let mut b = zeroize::Zeroizing::new(vec![0u8; 32768]);
        while sent && !dead.load(SeqCst) {
            let mut n = 0u32;
            if unsafe { PeekNamedPipe(HANDLE(client.as_raw_handle()), None, 0, None, Some(&mut n), None) }.is_err() { break }
            if n == 0 { thread::sleep(Duration::from_millis(4)); continue }
            let Ok(n) = c.read(&mut b) else { break };
            if (&**line).write_all(&b[..n]).is_err() { break }
        }
        drop(client);
        line.finish();
        let _ = server.join();
        // a machine that never closes its side must not keep the line
        let end = Instant::now() + Duration::from_secs(3);
        while !dead.load(SeqCst) && Instant::now() < end { thread::sleep(Duration::from_millis(10)) }
        line.close();
    });
}
fn answer(core: &Arc<Core>, f: &File, id: &str) {
    let mut lines = BufReader::new(f);
    let mut l = String::new();
    let Some(q) = lines.by_ref().take(16 << 20).read_line(&mut l).ok().and_then(|_| serde_json::from_str::<Value>(&l).ok()) else { return };
    let text = |k: &str| q[k].as_str().unwrap_or_default();
    if q["ask"] == "feed" { return feed(core, text("ticket"), lines) }
    let Some(vm) = core.agents.saved.lock().unwrap().vms.iter().find(|v| v.id == id).cloned() else { return };
    let who = Some(tidy(text("who"))).filter(|w| !w.is_empty()).unwrap_or("A program".into());
    let c = Call { core, pipe: f, who: format!("{who} in {}", vm.name), vm: Some(&vm) };
    if !core.agents.saved.lock().unwrap().on { return c.say(&json!({ "error": "Agent access is turned off on the host PC." })) }
    let r = match text("ask") {
        "find" => Ok(Some(c.find(text("query")))),
        "request" => c.request(&q).map(Some),
        "connect" => c.connect(&q).map(|_| None),
        "vm-run" => c.vm_run(&q).map(|_| None),
        "vm-fnox" => c.vm_fnox(&q).map(|_| None),
        _ => Err("This can't be done from a virtual machine. Do it on the PC that Vault Desktop runs on.".into()),
    };
    match r {
        Ok(Some(v)) => c.say(&v),
        Ok(None) => {}
        Err(e) => c.say(&json!({ "error": e })),
    }
}

impl Call<'_> {
    /// Hands over what was allowed. While the program runs, the line stays open and it is on the list of what is in use.
    fn hand_over(&self, u: &Use, names: Vec<String>, values: Vec<Secret>, stays: bool) {
        let mut v = json!({ "values": names.into_iter().zip(&values).map(|(n, v)| (n, json!(v.as_str()))).collect::<serde_json::Map<_, _>>() });
        drop(values);
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let id = stays.then(|| self.agents().begin(self, u, Box::new(move || s.store(true, SeqCst))));
        self.say(&v);
        wipe(&mut v);
        let Some(id) = id else { return };
        while !gone(self.pipe) {
            if stop.swap(false, SeqCst) { self.say(&json!({ "stop": true })) }
            thread::sleep(Duration::from_millis(100));
        }
        self.agents().end(&id);
    }
    /// A program in the machine needs keys in its environment.
    fn vm_run(&self, q: &Value) -> Result<()> {
        let mut keys = vec![];
        for (n, r) in q["env"].as_object().into_iter().flatten() {
            if !common::good_name(n) { return Err(format!("{n} can't be used as a variable name here.")) }
            keys.push(Key { name: n.clone(), ..Key::read(r.as_str().unwrap_or_default())? });
        }
        if keys.is_empty() { return Err("Say which key goes in which variable, with --env NAME=reference.".into()) }
        let mut u = Use { kind: "run", target: said(q)?, keys, ..Default::default() };
        let values = self.allow(&mut u)?;
        let names = u.keys.iter().map(|k| k.name.clone()).collect();
        self.hand_over(&u, names, values, true);
        Ok(())
    }
    /// fnox in the machine needs the keys its settings name. `direct` when a person ran it, `once` when it prints them.
    fn vm_fnox(&self, q: &Value) -> Result<()> {
        let refs: Vec<(String, String)> = q["refs"].as_array().into_iter().flatten().filter_map(|r| Some((r[0].as_str()?.to_string(), r[1].as_str()?.to_string()))).collect();
        if refs.is_empty() { return Err("Say which items.".into()) }
        let direct = q["direct"] == true;
        let mut u = Use { kind: "fnox", target: said(q)?, once: direct && q["once"] != false, detail: if direct { "direct".into() } else { String::new() }, ..Default::default() };
        self.at_home(&mut u, &refs)?;
        let values = self.allow(&mut u)?;
        self.hand_over(&u, refs.into_iter().map(|r| r.1).collect(), values, !direct);
        Ok(())
    }
}
/// The command, as the machine tells it.
fn said(q: &Value) -> Result<String> {
    q["target"].as_str().filter(|t| !t.trim().is_empty() && t.len() < 20_000).map(str::to_string).ok_or("Say which command to run.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_long_and_names_are_plain() {
        let c = new_code();
        assert!(c.len() == 23 && c != new_code() && c.split('-').all(|p| p.len() == 5));
        assert_eq!(tidy("  Oxy\n<b>(2)\u{202e} "), "Oxyb(2)");
    }
}

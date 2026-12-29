//! Starts a program that needs a key, with the key in its environment. The agent talks to it through us.
use super::*;
use super::common::{good_name, line, resolve, Job};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::{os::windows::process::CommandExt, process::{Command, Stdio}, sync::mpsc};

pub fn folder(q: &Value) -> Result<PathBuf> {
    let cwd = PathBuf::from(q["cwd"].as_str().unwrap_or_default());
    if cwd.is_absolute() && cwd.is_dir() { Ok(cwd) } else { Err("That folder doesn't exist.".into()) }
}
impl Call<'_> {
    pub(super) fn run(&self, q: &Value) -> Result<()> {
        let cwd = folder(q)?;
        let words: Vec<&str> = q["command"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let (name, args) = words.split_first().ok_or("Say which command to run.")?;
        let exe = resolve(name, &cwd)?;
        let mut keys = vec![];
        for (n, r) in q["env"].as_object().into_iter().flatten() {
            if !good_name(n) { return Err(format!("{n} can't be used as a variable name here.")) }
            keys.push(Key { name: n.clone(), ..Key::read(r.as_str().unwrap_or_default())? });
        }
        if keys.is_empty() { return Err("Say which key goes in which variable, with --env NAME=reference.".into()) }
        let set: Vec<(String, String)> = q["set"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
        if let Some(b) = set.iter().find(|s| !good_name(&s.0)) { return Err(format!("{} can't be set here.", b.0)) }
        // everything that decides what happens is part of what gets approved
        let mut line = line(&exe, args);
        for (k, v) in &set { line.push_str(&format!("\n{k}={v}")) }
        let mut u = Use { kind: "run", target: format!("{line}\nin {}", cwd.display()), detail: String::new(), open: false, keys, ..Default::default() };
        let values = self.allow(&mut u)?;
        let blank = Blank::new(values.iter().map(|v| v.as_str()));
        let mut c = Command::new(&exe);
        // the app's own environment, because the agent could have planted something in its
        c.args(args).current_dir(&cwd).envs(set);
        for (k, v) in u.keys.iter().zip(&values) { c.env(&k.name, v.as_str()); }
        drop(values);
        self.start(name, c, &u, blank, fnox::Given::new())
    }
    /// Runs what was allowed, joined to the agent, until one of them ends. `given` is what fnox may still ask for.
    pub(super) fn start(&self, name: &str, mut c: Command, u: &Use, blank: Blank, given: fnox::Given) -> Result<()> {
        c.creation_flags(0x0800_0000).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // held until it is on the list, because fnox asks as soon as it runs
        let mut list = self.agents().given.lock().unwrap();
        let mut p = c.spawn().map_err(|e| format!("Could not start {name}: {e}"))?;
        drop(c);
        let pid = p.id();
        if !given.is_empty() { list.insert(pid, given); }
        drop(list);
        let job = Arc::new(Job::around(&p).inspect_err(|_| { let _ = p.kill(); self.agents().given.lock().unwrap().remove(&pid); })?);
        let (tx, rx) = mpsc::channel();
        let ticket = random();
        self.agents().tickets.lock().unwrap().insert(ticket.clone(), tx);
        let stop = job.clone();
        let id = self.agents().begin(self, u, Box::new(move || stop.end()));
        self.say(&json!({ "ok": true, "ticket": ticket }));
        let mut stdin = p.stdin.take();
        let ending = job.clone();
        thread::spawn(move || loop {
            match rx.recv() {
                Ok(Up::Data(b)) => if let Some(i) = &mut stdin { if i.write_all(&b).and_then(|_| i.flush()).is_err() { stdin = None } },
                Ok(Up::End) => stdin = None,
                Ok(Up::Stop) => { ending.end(); return }
                Err(_) => return,
            }
        });
        let (o, e) = (p.stdout.take().unwrap(), p.stderr.take().unwrap());
        let pass = |r: Box<dyn Read + Send>, name: &'static str| {
            let mut r = BufReader::new(r);
            let mut l = vec![];
            // whole lines, so a secret can't slip through in two halves
            while r.read_until(b'\n', &mut l).unwrap_or(0) > 0 {
                let mut f = self.pipe;
                if f.write_all(format!("{}\n", json!({ name: STANDARD.encode(blank.bytes(&l)) })).as_bytes()).is_err() { job.end() }
                l.clear();
            }
        };
        let code = thread::scope(|t| {
            t.spawn(|| pass(Box::new(o), "out"));
            t.spawn(|| pass(Box::new(e), "err"));
            let code = loop {
                match p.try_wait() {
                    Ok(Some(s)) => break s.code().unwrap_or(1),
                    // the agent can disappear before its second connection is there to notice
                    Ok(None) => { if gone(self.pipe) { job.end() } thread::sleep(Duration::from_millis(60)) }
                    Err(_) => break 1,
                }
            };
            // anything it left behind still has the key, and would hold these pipes open
            job.end();
            code
        });
        self.agents().given.lock().unwrap().remove(&pid);
        self.agents().tickets.lock().unwrap().remove(&ticket);
        self.agents().end(&id);
        self.say(&json!({ "exit": code }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_pinned_to_a_file() {
        let here = std::env::temp_dir();
        assert!(resolve("cmd", &here).unwrap().is_absolute());
        assert!(resolve("no-such-program-here", &here).is_err() && resolve("./cmd", &here).is_err());
        assert!(good_name("GITHUB_TOKEN") && !good_name("Path") && !good_name("NODE_OPTIONS") && !good_name("A=B"));
    }
}

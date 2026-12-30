//! Keys for fnox, a program that puts secrets in the environment of commands.
//!
//! fnox needs the real value, so who started it decides what happens. A person's fnox gets the keys after a yes for that
//! exact command. An agent's own fnox gets nothing, because `fnox get` would print the key to the agent. An agent asks
//! us to run fnox instead (`fnox`), and gets the output with the keys blanked, like in `run`.
use super::*;
use crate::vault::wipe;
use super::common::{about, is_agent, listed, passes_on, PROVIDER};
use std::{os::windows::process::CommandExt, process::{Command, Stdio}};

/// What we started fnox for: the keys the person allowed, by the reference fnox will ask with.
pub type Given = HashMap<String, Secret>;

impl Call<'_> {
    /// Turns references into keys. They hold no account, because that name differs between computers. An account in front,
    /// as `find_secrets` gives it, is ignored. Asks to unlock only while an item can't be found.
    pub(super) fn at_home(&self, u: &mut Use, refs: &[(String, String)]) -> Result<()> {
        loop {
            let places = self.places();
            let mut accs: Vec<String> = places.iter().map(|p| p.acc.clone()).collect();
            accs.sort();
            accs.dedup();
            let find = |r: &str| {
                let (id, field) = r.split_once('/').unwrap_or((r, ""));
                let id = id.rsplit(':').next().unwrap_or_default();
                accs.iter().find(|a| self.core.peek(a, |v| Ok(visible(v, a, &places).iter().any(|i| i.id == id))).unwrap_or(false)).map(|a| Key { acc: a.clone(), item: id.into(), field: field.into(), name: String::new() })
            };
            let keys: Option<Vec<Key>> = refs.iter().map(|(n, r)| Some(Key { name: n.clone(), ..find(r)? })).collect();
            if let Some(k) = keys { u.keys = k; return Ok(()) }
            let shut: Vec<String> = accs.iter().filter(|a| !self.core.is_open(a) && self.core.account(a).is_ok()).cloned().collect();
            if shut.is_empty() {
                let lost: Vec<&str> = refs.iter().filter(|(_, r)| find(r).is_none()).map(|(n, r)| if n.is_empty() { r.as_str() } else { n.as_str() }).collect();
                return Err(format!("No item shared with agents was found for {}. Share the item in Vault Desktop, or correct its reference in fnox.toml.", lost.join(", ")));
            }
            self.in_turn(|| self.wait("unlock", u, shut, true))?;
        }
    }
    /// fnox itself asks, through its plugin.
    pub(super) fn fnox_read(&self, q: &Value) -> Result<()> {
        let mut refs: Vec<(String, String)> = q["names"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|r| (String::new(), r.to_string())).collect();
        refs.sort();
        refs.dedup();
        if refs.is_empty() { return Err("Say which items.".into()) }
        let up = ancestors(self.pipe);
        let (pid, _) = up.iter().find(|p| p.1 != "vault-agent").filter(|p| p.1 == "fnox").ok_or("Only fnox can ask for this.")?;
        let give = |values: Vec<Secret>| {
            let mut v = json!({ "values": refs.iter().zip(&values).map(|(r, v)| (r.1.clone(), json!(v.as_str()))).collect::<serde_json::Map<_, _>>() });
            self.say(&v);
            wipe(&mut v);
        };
        {
            let given = self.agents().given.lock().unwrap();
            if let Some(g) = up.iter().find_map(|p| given.get(&p.0)) {
                give(refs.iter().map(|r| g.get(&r.1).cloned()).collect::<Option<_>>().ok_or("fnox.toml asks for a key that was not part of what the person allowed.")?);
                return Ok(());
            }
        }
        // anything else we started belongs to an agent as well
        if q["claude"] == true || up.iter().any(|p| p.0 == std::process::id() || is_agent(&p.1, || about(p.0).map(|a| a.args.join(" ")).unwrap_or_default())) {
            return Err(format!("Agents can't use fnox directly, because it could show them the keys. Use this instead: \"{}\" fnox -- COMMAND", self.agents().helper.display()));
        }
        let a = about(*pid).ok_or("Could not see how fnox was started.")?;
        let c = Call { who: "fnox".into(), ..*self };
        let mut u = Use { kind: "fnox", target: format!("{}\nin {}", common::line(&a.exe, &a.args), a.cwd), once: !passes_on(&a.args), detail: "direct".into(), ..Default::default() };
        c.at_home(&mut u, &refs)?;
        give(c.allow(&mut u)?);
        Ok(())
    }
    /// An agent wants a command run with the keys that the fnox settings in a folder name.
    pub(super) fn fnox(&self, q: &Value) -> Result<()> {
        let cwd = run::folder(q)?;
        let words: Vec<&str> = q["command"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let (name, rest) = words.split_first().ok_or("Say which command to run, after two dashes.")?;
        let exe = common::resolve("fnox", &cwd).map_err(|_| "fnox isn't installed, or Vault Desktop was started before it was.")?;
        let mut args = vec!["--no-daemon".to_string()];
        if let Some(p) = q["profile"].as_str() { args.extend(["--profile".into(), p.into()]) }
        let list = Command::new(&exe).args(&args).args(["--non-interactive", "--no-color", "list", "--full"]).current_dir(&cwd).stdin(Stdio::null()).creation_flags(0x0800_0000).output().map_err(|e| format!("Could not start fnox: {e}"))?;
        if !list.status.success() { return Err(format!("fnox can't read its settings here: {}", String::from_utf8_lossy(&list.stderr).trim())) }
        let refs = listed(&String::from_utf8_lossy(&list.stdout));
        if refs.is_empty() { return Err(format!("The fnox settings for this folder take nothing from Vault Desktop. Secrets need provider = \"{PROVIDER}\".")) }
        // otherwise fnox would start the command without a key it could not get
        args.extend(["--if-missing".into(), "error".into(), "exec".into(), "--redact".into(), "--".into(), common::resolve(name, &cwd)?.display().to_string()]);
        args.extend(rest.iter().map(|s| s.to_string()));
        let mut u = Use { kind: "fnox", target: format!("{}\nin {}", common::line(&exe, &args), cwd.display()), ..Default::default() };
        self.at_home(&mut u, &refs)?;
        let values = self.allow(&mut u)?;
        let mut c = Command::new(&exe);
        c.args(&args).current_dir(&cwd);
        let blank = Blank::new(values.iter().map(|v| v.as_str()));
        self.start("fnox", c, &u, blank, refs.into_iter().map(|r| r.1).zip(values).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_secrets_are_found_in_the_table() {
        let t = " Key  Type                      Provider Key  Description \n Ä    provider (vault-desktop)  id1/a field   why\n B    provider (other)          id2                       \n C    default value                                       \n D    provider (vault-desktop)  id3                       \n";
        assert_eq!(listed(t), [("Ä".to_string(), "id1/a field".to_string()), ("D".into(), "id3".into())]);
        assert!(listed("No secrets").is_empty());
    }
    #[test]
    fn printing_a_key_is_not_passing_it_on() {
        let f = |s: &str| passes_on(&s.split(' ').map(str::to_string).collect::<Vec<_>>());
        assert!(f("exec -- npm test") && f("-P prod --no-daemon exec -- x") && f("--profile=prod x -- y"));
        assert!(!f("get KEY") && !f("get exec") && !f("-c exec get KEY") && !f("export") && !f("-v"));
    }
    #[test]
    fn agents_are_recognised() {
        assert!(is_agent("claude", String::new) && is_agent("node", || r"C:\x\node_modules\@openai\codex\bin\codex.js".into()));
        assert!(!is_agent("node", || "server.js".into()) && !is_agent("pwsh", || "claude".into()));
    }
    #[test]
    fn a_program_tells_how_it_was_started() {
        let dir = fs::canonicalize(std::env::temp_dir()).unwrap();
        let mut c = Command::new("ping").args(["-n", "9", "127.0.0.1", "-l", "1"]).current_dir(std::env::temp_dir()).stdout(Stdio::null()).spawn().unwrap();
        thread::sleep(Duration::from_millis(300));
        let a = about(c.id());
        let _ = c.kill();
        let a = a.unwrap();
        assert_eq!(a.args, ["-n", "9", "127.0.0.1", "-l", "1"]);
        assert!(a.exe.ends_with("ping.exe") || a.exe.ends_with("PING.EXE"));
        assert_eq!(fs::canonicalize(a.cwd).unwrap(), dir);
    }
}

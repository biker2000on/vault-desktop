//! What the app and `vault-agent` both need: seeing who asks, starting programs and hiding keys in what they print.
//! `vault-agent` does these itself only in a virtual machine, where the app can't reach.
use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}, Engine as _};
use serde_json::json;
use std::{collections::HashMap, os::windows::io::AsRawHandle, path::{Path, PathBuf}, process::Child};
use windows::{
    core::{PCWSTR, PWSTR},
    Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation},
    Win32::{
        Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL},
        System::{Diagnostics::{Debug::ReadProcessMemory, ToolHelp::*}, JobObjects::*, Threading::*},
        UI::Shell::CommandLineToArgvW,
    },
};
type Result<T> = std::result::Result<T, String>;

/// The name `fnox-setup` gives us in fnox's settings.
pub const PROVIDER: &str = "vault-desktop";
/// Programs that show what they read to a language model.
const AGENTS: [&str; 12] = ["claude", "codex", "gemini", "opencode", "goose", "aider", "grok", "agy", "antigravity", "copilot", "cursor-agent", "amp"];

pub struct About {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub cwd: String,
    /// The names of its environment variables, in capitals.
    pub vars: Vec<String>,
}
/// How a program was started. Windows only keeps this in the program's own memory.
pub fn about(pid: u32) -> Option<About> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;
        let bytes = |at: usize, n: usize| { let mut b = vec![0u8; n]; ReadProcessMemory(p, at as _, b.as_mut_ptr() as _, n, None).ok().map(|_| b) };
        let number = |at: usize| Some(usize::from_le_bytes(bytes(at, 8)?.try_into().ok()?));
        let text = |at: usize| { let n = u16::from_le_bytes(bytes(at, 2)?.try_into().ok()?); let b = bytes(number(at + 8)?, n as usize)?; Some(String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())) };
        let read = || {
            let mut i = [0usize; 6];
            NtQueryInformationProcess(p, ProcessBasicInformation, i.as_mut_ptr() as _, 48, std::ptr::null_mut()).ok().ok()?;
            let own = number(i[1] + 0x20)?;
            let (mut b, mut n) = ([0u16; 1024], 1024);
            QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
            let line: Vec<u16> = text(own + 0x70)?.encode_utf16().chain([0]).collect();
            let mut n_args = 0;
            let list = CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut n_args);
            if list.is_null() { return None }
            let args = (1..n_args as usize).map(|n| (*list.add(n)).to_string().unwrap_or_default()).collect();
            LocalFree(Some(HLOCAL(list as _)));
            let size = number(own + 0x3f0).filter(|n| *n <= 1 << 20)?;
            let block = zeroize::Zeroizing::new(bytes(number(own + 0x80)?, size)?);
            let wide = zeroize::Zeroizing::new(block.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<u16>>());
            let vars = wide.split(|c| *c == 0).filter_map(|v| v.iter().position(|c| *c == b'=' as u16).filter(|n| *n > 0).map(|n| String::from_utf16_lossy(&v[..n]).to_uppercase())).collect();
            Some(About { vars, exe: PathBuf::from(String::from_utf16_lossy(&b[..n as usize])), args, cwd: text(own + 0x38)?.trim_end_matches('\\').into() })
        };
        let r = read();
        let _ = CloseHandle(p);
        r
    }
}
/// Whether fnox passes the keys on to a command, instead of handing them to whoever asked.
pub fn passes_on(args: &[String]) -> bool {
    let mut a = args.iter();
    while let Some(x) = a.next() {
        match x.as_str() {
            "-c" | "--config" | "-P" | "--profile" | "--age-key-file" | "--if-missing" | "--write-profile" => { a.next(); }
            x if x.starts_with('-') => {}
            x => return ["exec", "x", "run", "proxy", "check"].contains(&x),
        }
    }
    false
}
pub fn is_agent(name: &str, line: impl FnOnce() -> String) -> bool {
    AGENTS.contains(&name) || (["node", "bun", "deno", "python", "python3", "uv"].contains(&name) && {
        let l = line().to_lowercase().replace('\\', "/");
        ["@anthropic-ai/", "@openai/codex", "@google/gemini-cli", "@github/copilot", "opencode-ai", "aider"].iter().any(|w| l.contains(w))
    })
}
/// The secrets in fnox's own table that come from us: variable and reference. Only names, fnox reads no values for it.
pub fn listed(table: &str) -> Vec<(String, String)> {
    let mut lines = table.lines();
    let Some(head) = lines.next() else { return vec![] };
    let at = |w: &str| head.find(w).map(|n| head[..n].chars().count());
    let (Some(kind), Some(key), Some(end)) = (at("Type"), at("Provider Key"), at("Description")) else { return vec![] };
    let cut = |l: &str, a: usize, b: usize| l.chars().skip(a).take(b - a).collect::<String>().trim().to_string();
    lines.filter(|l| cut(l, kind, key) == format!("provider ({PROVIDER})")).map(|l| (cut(l, 0, kind), cut(l, key, end))).collect()
}

/// A program and those that started it, nearest first: process and name, in small letters.
pub fn ancestors(mut pid: u32) -> Vec<(u32, String)> {
    let mut all: HashMap<u32, (u32, String)> = HashMap::new();
    unsafe {
        if let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(h, &mut e).is_ok();
            while ok {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                all.insert(e.th32ProcessID, (e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
                ok = Process32NextW(h, &mut e).is_ok();
            }
            let _ = CloseHandle(h);
        }
    }
    let mut out: Vec<(u32, String)> = vec![];
    while let Some((up, exe)) = all.get(&pid).filter(|_| out.len() < 40 && out.iter().all(|x| x.0 != pid)) {
        out.push((pid, exe.rsplit_once('.').map_or(exe.as_str(), |x| x.0).to_lowercase()));
        pid = *up;
    }
    out
}
/// The program that started `vault-agent`, for the person to recognise. Shells in between say nothing useful.
/// Git Bash loses track of who started what, so then `claude`, which Claude Code leaves in the environment, has to do.
pub fn caller(up: &[(u32, String)], claude: bool) -> String {
    let dull = ["vault-agent", "cmd", "powershell", "pwsh", "bash", "sh", "conhost", "timeout", "env", "nohup"];
    up.iter().find(|p| !dull.contains(&p.1.as_str())).map_or(if claude { "claude" } else { "A program in a terminal" }.into(), |p| p.1.clone())
}
/// Claude Code sets this for every command it runs.
pub fn by_claude() -> bool { std::env::var_os("CLAUDECODE").is_some_and(|v| !v.is_empty()) }

/// Ends a program together with everything it started.
pub struct Job(HANDLE);
unsafe impl Send for Job {}
unsafe impl Sync for Job {}
impl Job {
    pub fn around(c: &Child) -> Result<Job> {
        let make = || unsafe {
            let j = Job(CreateJobObjectW(None, None)?);
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(j.0, JobObjectExtendedLimitInformation, &i as *const _ as *const _, size_of_val(&i) as u32)?;
            AssignProcessToJobObject(j.0, HANDLE(c.as_raw_handle()))?;
            windows::core::Result::Ok(j)
        };
        make().map_err(|e| format!("Could not start it safely: {}", e.message()))
    }
    pub fn end(&self) {
        unsafe { let _ = TerminateJobObject(self.0, 1); }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.0); }
    }
}
/// The file a command name stands for, so that the person approves exactly that file.
pub fn resolve(name: &str, cwd: &Path) -> Result<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = if name.contains(['/', '\\']) { vec![cwd.into()] } else { std::env::split_paths(&path).collect() };
    let has = Path::new(name).extension().is_some_and(|e| ["exe", "cmd", "bat", "com"].contains(&e.to_string_lossy().to_lowercase().as_str()));
    let ends: &[&str] = if has { &[""] } else { &[".exe", ".cmd", ".bat"] };
    dirs.iter().flat_map(|d| ends.iter().map(move |e| d.join(format!("{name}{e}")))).find(|p| p.is_file()).ok_or(format!("The program {name} was not found."))
}
/// A command the way the person gets to see it.
pub fn line(exe: &Path, args: &[impl AsRef<str>]) -> String {
    let show = |w: &str| if w.is_empty() || w.contains([' ', '"', '\t', '\n']) { format!("{w:?}") } else { w.to_string() };
    std::iter::once(show(&exe.to_string_lossy())).chain(args.iter().map(|a| show(a.as_ref()))).collect::<Vec<_>>().join(" ")
}
pub fn good_name(n: &str) -> bool {
    // these decide what other programs load or where they look, so they can't be a place for a key
    let risky = ["path", "pathext", "comspec", "systemroot", "node_options", "pythonpath", "pythonstartup"];
    !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && !risky.contains(&n.to_lowercase().as_str())
}

/// Blanks out a secret in anything on its way to an agent, also in the forms it takes in transit.
#[derive(Clone, Default)]
pub struct Blank(Vec<zeroize::Zeroizing<Vec<u8>>>);
impl Blank {
    pub fn new<'a>(values: impl IntoIterator<Item = &'a str>) -> Self {
        let mut all: Vec<String> = vec![];
        for v in values {
            all.extend([v.to_string(), STANDARD.encode(v), URL_SAFE_NO_PAD.encode(v), escape(v)]);
            let j = json!(v).to_string();
            all.push(j[1..j.len() - 1].to_string());
            // a key file can come back one line at a time
            if v.contains('\n') { all.extend(v.lines().map(|l| l.trim().to_string()).filter(|l| l.len() >= 12)) }
        }
        all.retain(|x| x.len() >= 4);
        all.sort_by_key(|x| std::cmp::Reverse(x.len()));
        all.dedup();
        Blank(all.into_iter().map(|x| zeroize::Zeroizing::new(x.into_bytes())).collect())
    }
    pub fn bytes(&self, b: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            match self.0.iter().find(|n| b[i..].starts_with(n)) {
                Some(n) => { out.extend(b"[hidden]"); i += n.len() }
                None => { out.push(b[i]); i += 1 }
            }
        }
        out
    }
    pub fn text(&self, s: &str) -> String {
        String::from_utf8_lossy(&self.bytes(s.as_bytes())).into_owned()
    }
}

pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_asks_gets_a_name_the_person_knows() {
        let up = |l: &[&str]| l.iter().enumerate().map(|(n, x)| (n as u32, x.to_string())).collect::<Vec<_>>();
        assert_eq!(caller(&up(&["vault-agent", "timeout", "bash", "codex", "explorer"]), true), "codex");
        assert_eq!(caller(&up(&["vault-agent", "timeout", "timeout"]), true), "claude");
        assert_eq!(caller(&up(&["vault-agent", "timeout"]), false), "A program in a terminal");
    }
}

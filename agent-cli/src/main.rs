//! What agents talk to. Passes their requests to Vault Desktop, which does everything that needs a secret itself.
//! No secret reaches this program, except on its way to fnox when the person allowed that.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Map, Value};
use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    process::{exit, Command},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[path = "../../src-tauri/src/agents/common.rs"]
#[allow(dead_code)] // the app uses the rest
mod common;
mod guest;
#[path = "../../src-tauri/src/agents/link.rs"]
#[allow(dead_code)]
mod link;

const HELP: &str = "Uses keys and logins from Vault Desktop without showing them.

  vault-agent find [words]
      Lists what is shared with agents, with a reference for each item.
  vault-agent run --env NAME=REFERENCE [--set NAME=VALUE] -- COMMAND [ARGUMENTS]
      Runs a command with a key in an environment variable. Also starts MCP servers that need one.
  vault-agent connect ADDRESS --item REFERENCE [--header NAME | --query NAME | --basic] [--with 'Name: value']
      Connects to an MCP server on the web with a key. Without an option the key is sent as a bearer token.
  vault-agent request METHOD ADDRESS --item REFERENCE [--header NAME | --query NAME | --basic] [--with 'Name: value'] [--body TEXT]
      Makes one web request with a key.
  vault-agent names FILE
      Lists the names of the keys in a .env file or in MCP settings, without what they hold.
  vault-agent import FILE [NAME ...] [--folder PATH]
      Saves keys from such a file to the vault. Without names, those that look secret.
  vault-agent switch FILE NAME=REFERENCE [NAME=REFERENCE ...]
      Makes the MCP servers in a settings file take these keys from the vault. For a .env file, writes a fnox.toml beside it.
  vault-agent move FILE [FILE ...] [--folder PATH]
      Moves the keys in many .env files to the vault with one question, and writes a fnox.toml beside each. The files
      stay as they are. A .json file can hold the list instead: [{ \"file\": \"C:/x/.env\", \"names\": [\"KEY\"], \"folder\": \"Client\" }].
      Names and folder can be left out. The folder is made inside the shared folder the person picks.
  vault-agent clean FILE [FILE ...]
      Takes keys out of such files again, after checking that the vault holds them. Takes the same kind of list.
  vault-agent fnox [--profile NAME] -- COMMAND [ARGUMENTS]
      Runs a command with the keys that fnox.toml in this folder takes from the vault, and hides them in the output.
  vault-agent fnox-setup
      Tells fnox about Vault Desktop, once on each computer.
  vault-agent mcp
      The MCP server that gives agents these tools.
  vault-agent pair CODE
      In a VMware virtual machine: uses the vault on the host PC, with a code from Vault Desktop there.
  vault-agent unpair
      Stops that.

A reference looks like 123:abc/password. The part after the slash can also be username, totp, notes or the name of a
custom field. Without it, a login gives its password and a note gives its text.";

type Res<T> = Result<T, String>;

/// Where Vault Desktop is reached: a pipe on the same PC, or the line from a virtual machine to its host.
enum Wire { Pipe(File), Link(link::Line) }
impl Read for &Wire {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> { match self { Wire::Pipe(f) => (&*f).read(b), Wire::Link(l) => (&*l).read(b) } }
}
impl Write for &Wire {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> { match self { Wire::Pipe(f) => (&*f).write(b), Wire::Link(l) => (&*l).write(b) } }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
fn open() -> Res<Wire> {
    if guest::linked() { return guest::dial().map(Wire::Link) }
    let v = |k| std::env::var(k).unwrap_or_default();
    let name = format!(r"\\.\pipe\vault-desktop-agents{}-{}-{}", if cfg!(debug_assertions) { format!("-dev{}", v("VAULT_DESKTOP_PIPE")) } else { String::new() }, v("USERDOMAIN"), v("USERNAME"));
    let end = Instant::now() + Duration::from_secs(12);
    let mut started = cfg!(debug_assertions);
    loop {
        match OpenOptions::new().read(true).write(true).open(&name) {
            Ok(f) => return Ok(Wire::Pipe(f)),
            Err(e) => {
                // 231: every line is busy for a moment
                if e.raw_os_error() != Some(231) && !started {
                    started = true;
                    let app = std::env::current_exe().ok().and_then(|p| {
                        let beside = p.parent()?.parent()?.join("vault-desktop.exe");
                        // the app keeps a copy of us elsewhere, with its own place written down
                        if beside.is_file() { Some(beside) } else { std::fs::read_to_string(p.with_file_name("app.txt")).ok().map(Into::into) }
                    });
                    if let Some(a) = app.filter(|a: &std::path::PathBuf| a.is_file()) { let _ = Command::new(a).spawn(); }
                }
                if Instant::now() > end || (cfg!(debug_assertions) && e.raw_os_error() != Some(231)) { return Err("Vault Desktop isn't running, or agent access is turned off in its settings.".into()) }
                thread::sleep(Duration::from_millis(150));
            }
        }
    }
}
fn send(mut f: &Wire, v: &Value) -> Res<()> {
    f.write_all(format!("{v}\n").as_bytes()).map_err(|_| "Vault Desktop closed the connection.".into())
}
fn answer(r: &mut impl BufRead) -> Res<Value> {
    let mut l = String::new();
    r.read_line(&mut l).map_err(|_| "Vault Desktop closed the connection.")?;
    let v: Value = serde_json::from_str(&l).map_err(|_| "Vault Desktop closed the connection.")?;
    v["error"].as_str().map_or(Ok(v.clone()), |e| Err(e.into()))
}
/// The host can't see who asks in a virtual machine, so there we say it.
fn signed(v: &Value) -> Value {
    let mut v = v.clone();
    if common::by_claude() { v["claude"] = json!(true) }
    if guest::linked() && v["who"].is_null() { v["who"] = json!(guest::who()) }
    v
}
fn ask(v: &Value) -> Res<Value> {
    let f = open()?;
    send(&f, &signed(v))?;
    answer(&mut BufReader::new(&f))
}
/// Joins our own input and output to something Vault Desktop runs for us.
fn join(v: &Value) -> Res<i32> {
    let f = open()?;
    send(&f, &signed(v))?;
    let mut down = BufReader::new(&f);
    let ticket = answer(&mut down)?["ticket"].clone();
    let up = open()?;
    send(&up, &json!({ "ask": "feed", "ticket": ticket }))?;
    thread::spawn(move || {
        let mut b = [0u8; 32768];
        while let Ok(n) = io::stdin().read(&mut b) {
            if n == 0 { break }
            if send(&up, &json!({ "in": STANDARD.encode(&b[..n]) })).is_err() { return }
        }
        let _ = send(&up, &json!({ "end": true }));
        // kept open, because closing it means we are gone
        loop { thread::park() }
    });
    let mut l = String::new();
    loop {
        l.clear();
        if down.read_line(&mut l).unwrap_or(0) == 0 { return Ok(0) }
        let v: Value = serde_json::from_str(&l).unwrap_or_default();
        let b = |k: &str| v[k].as_str().and_then(|s| STANDARD.decode(s).ok());
        if let Some(b) = b("out") { let mut o = io::stdout().lock(); if o.write_all(&b).and_then(|_| o.flush()).is_err() { return Ok(1) } }
        if let Some(b) = b("err") { let _ = io::stderr().lock().write_all(&b); }
        if let Some(c) = v["exit"].as_i64() { return Ok(c as i32) }
    }
}

fn tools() -> Value {
    let item = json!({ "type": "string", "description": "Reference from find_secrets, optionally with a field: 123:abc or 123:abc/field name. Without a field, a login gives its password and a note its text." });
    let file = json!({ "type": "string", "description": "Full path of the file." });
    let files = json!({ "type": "array", "items": { "type": "object", "required": ["file"], "properties": { "file": file, "names": { "type": "array", "items": { "type": "string" }, "description": "Leave out for all that look secret." }, "folder": { "type": "string", "description": "Only for moving: a folder for new items, like a client's name. It is made inside the shared folder the person picks." } } } });
    let mut all = json!([
        { "name": "find_secrets", "description": "Lists the logins, API keys and notes the person has shared with agents: names, usernames, websites and which fields they have. Never returns a secret value.",
          "inputSchema": { "type": "object", "properties": { "query": { "type": "string", "description": "Words to look for in the name, username, website or folder. Leave out to list everything." } } }, "annotations": { "readOnlyHint": true } },
        { "name": "http_request", "description": "Makes a web request with a key from the vault attached. You get the answer, not the key. The person approves each new website, so this can take a while. Redirects are not followed.",
          "inputSchema": { "type": "object", "required": ["url", "item"], "properties": { "url": { "type": "string" }, "method": { "type": "string", "default": "GET" }, "item": item,
            "auth": { "type": "object", "description": "Where the key goes. Default: an Authorization bearer header.", "properties": { "type": { "enum": ["bearer", "basic", "header", "query"] }, "name": { "type": "string", "description": "Name of the header or query parameter." } } },
            "headers": { "type": "object", "additionalProperties": { "type": "string" } }, "body": { "description": "Text, or an object to send as JSON." } } } },
        { "name": "web_login", "description": "Signs in to a website with a login from the vault, in a separate browser window. You never see the password. Returns a CDP address to connect a browser tool to once the login is done.",
          "inputSchema": { "type": "object", "required": ["item"], "properties": { "item": item, "url": { "type": "string", "description": "Address of the login page, if it isn't the one saved with the item. Must be on the same website." } } } },
        { "name": "list_key_names", "description": "Lists the names of the keys in a .env file or in MCP settings (.claude.json, .mcp.json, claude_desktop_config.json), without what they hold. Use this instead of opening such a file, because reading it would put the keys in the conversation.",
          "inputSchema": { "type": "object", "required": ["file"], "properties": { "file": file } }, "annotations": { "readOnlyHint": true } },
        { "name": "import_keys", "description": "Saves keys from a .env file or MCP settings to the person's vault. The person sees the list, can leave some out, picks the folder and confirms. Returns a reference for each saved key, never the key. The file is not changed. Safe to repeat: a key that is anywhere in an open vault is used from there, if the person agrees, instead of being saved again.",
          "inputSchema": { "type": "object", "required": ["file"], "properties": { "file": file, "names": { "type": "array", "items": { "type": "string" }, "description": "Names exactly as list_key_names gives them. Leave out for all that look secret." }, "folder": { "type": "string", "description": "Path of a shared folder to suggest, like Agents/MCP." } } } },
        { "name": "switch_mcp_settings", "description": "Changes MCP servers in a settings file so they take their keys from the vault instead of from the file. For a .env file, writes a fnox.toml beside it with references to the keys, and leaves the .env file alone. Import the keys first. Only do this when the person has asked for it. Keeps a copy of the file. Never delete that copy or the keys in other files without asking.",
          "inputSchema": { "type": "object", "required": ["file", "keys"], "properties": { "file": file, "keys": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Each key's name as list_key_names gives it, with its reference from import_keys." } } } },
        { "name": "move_env_files", "description": "Moves the keys of many .env files to the person's vault at once: the person sees one list, confirms once, and a fnox.toml with references is written beside each file. Keys that are in the vault already are used from there. The .env files stay as they are. Use this instead of import_keys when there is more than one file. Look at the names with list_key_names first. Never include payment cards.",
          "inputSchema": { "type": "object", "required": ["files"], "properties": { "files": files } } },
        { "name": "remove_moved_keys", "description": "Deletes the lines of keys from .env files, only those that Bitwarden holds at that moment. No copy is kept. The person sees the list and confirms. Only do this when the person has asked for it, and after checking that whatever reads these files works through fnox.",
          "inputSchema": { "type": "object", "required": ["files"], "properties": { "files": files } }, "annotations": { "destructiveHint": true } },
    ]);
    // the rest works on files and browsers of the host PC
    if guest::linked() { all.as_array_mut().unwrap().retain(|t| t["name"] == "find_secrets" || t["name"] == "http_request") }
    all
}
fn guide() -> String {
    let me = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or("vault-agent".into());
    format!("Uses the person's keys and logins without revealing them. Start with find_secrets. Never ask the person to paste a password or key into the chat, and never try to read one another way.\n\nTo run a command that needs a key: \"{me}\" run --env NAME=REFERENCE -- command arguments\nTo set up an MCP server that needs a key, use one of these as its command:\n\"{me}\" run --env API_KEY=REFERENCE -- npx some-mcp-server\n\"{me}\" connect https://example.com/mcp --item REFERENCE\n\nTo run a command in a project with a fnox.toml: \"{me}\" fnox -- command arguments\nDon't run fnox yourself, because it could show you the keys.\n\n{}\n\nThe person approves each new use in Vault Desktop.", if guest::linked() { "This is a virtual machine. The vault is on the host PC, and the person approves there. Web requests with http_request are sent from the host PC, so they can't reach what only this virtual machine can. Moving keys out of files and signing in to websites is only possible on the host PC." } else { "To move keys out of .env files or MCP settings, use list_key_names, then import_keys. Don't open those files yourself." })
}
fn mcp() -> Res<i32> {
    let out = Arc::new(Mutex::new(io::stdout()));
    let mut jobs = vec![];
    for l in io::stdin().lock().lines() {
        let Ok(l) = l else { break };
        let Ok(m) = serde_json::from_str::<Value>(&l) else { continue };
        if m["id"].is_null() || m["method"].is_null() { continue }
        let out = out.clone();
        // a question to the person must not hold up the rest
        jobs.push(thread::spawn(move || {
            let mut r = json!({ "jsonrpc": "2.0", "id": m["id"] });
            match m["method"].as_str().unwrap_or_default() {
                "initialize" => {
                    let known = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
                    let v = m["params"]["protocolVersion"].as_str().filter(|v| known.contains(v)).unwrap_or(known[0]);
                    r["result"] = json!({ "protocolVersion": v, "capabilities": { "tools": {} }, "serverInfo": { "name": "vault-desktop", "version": env!("CARGO_PKG_VERSION") }, "instructions": guide() });
                }
                "ping" => r["result"] = json!({}),
                "tools/list" => r["result"] = json!({ "tools": tools() }),
                "tools/call" => {
                    let mut q = m["params"]["arguments"].as_object().cloned().unwrap_or_default();
                    let kind = match m["params"]["name"].as_str() { Some("find_secrets") => "find", Some("http_request") => "request", Some("web_login") => "login", Some("list_key_names") => "names", Some("import_keys") => "import", Some("switch_mcp_settings") => "switch", Some("move_env_files") => "move", Some("remove_moved_keys") => "clean", _ => "" };
                    q.insert("ask".into(), json!(kind));
                    let (text, bad) = match ask(&Value::Object(q)) { Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false), Err(e) => (e, true) };
                    r["result"] = json!({ "content": [{ "type": "text", "text": text }], "isError": bad });
                }
                _ => r["error"] = json!({ "code": -32601, "message": "Method not found" }),
            }
            let mut o = out.lock().unwrap();
            let _ = writeln!(o, "{r}").and_then(|_| o.flush());
        }));
        jobs.retain(|j| !j.is_finished());
    }
    // The agent has gone. What is nearly done may still finish, but a question to the person is pointless now.
    let end = Instant::now() + Duration::from_secs(2);
    while jobs.iter().any(|j| !j.is_finished()) && Instant::now() < end { thread::sleep(Duration::from_millis(10)) }
    Ok(0)
}

fn pair(s: &str, by: char, what: &str) -> Res<(String, Value)> {
    s.split_once(by).map(|(a, b)| (a.trim().into(), json!(b.trim()))).ok_or(format!("{what} should look like NAME{by}VALUE."))
}
/// Adds us to fnox's own settings, or corrects where we are.
fn setup() -> Res<i32> {
    use std::{fs, path::PathBuf};
    let v = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    // the same places, in the same order, as fnox itself looks on Windows
    let dir = v("FNOX_CONFIG_DIR").or(v("XDG_CONFIG_HOME").or(v("USERPROFILE").map(|h| h.join("AppData").join("Local"))).map(|d| d.join("fnox"))).ok_or("Your user folder was not found.")?;
    let file = dir.join("config.toml");
    let here = std::env::current_exe().map_err(|e| e.to_string())?.parent().unwrap().to_path_buf();
    if !here.join("provider.lua").is_file() { return Err("provider.lua is missing beside this program.".into()) }
    let old = if file.exists() { fs::read_to_string(&file).map_err(|e| format!("{} can't be read: {e}", file.display()))? } else { String::new() };
    let new = with_us(&old, &here.display().to_string());
    let part = dir.join("config.toml.part");
    fs::create_dir_all(&dir).and_then(|_| fs::write(&part, new)).and_then(|_| fs::rename(&part, &file)).map_err(|e| format!("{} can't be saved: {e}", file.display()))?;
    println!("fnox can now use Vault Desktop. Saved in {}\n\nIn a project's fnox.toml, a secret looks like this:\n\n[secrets]\nAPI_KEY = {{ provider = \"vault-desktop\", value = \"REFERENCE\", if_missing = \"error\" }}\n\nRight-click an item in Vault Desktop to copy its reference.", file.display());
    Ok(0)
}
fn with_us(old: &str, dir: &str) -> String {
    const HEAD: &str = "[providers.vault-desktop]";
    let mut keep: Vec<&str> = vec![];
    let mut ours = false;
    for l in old.lines() {
        if l.trim_start().starts_with('[') { ours = l.trim() == HEAD }
        if !ours { keep.push(l) }
    }
    while keep.last().is_some_and(|l| l.trim().is_empty()) { keep.pop(); }
    let mut s = keep.join("\n");
    if !s.is_empty() { s.push_str("\n\n") }
    // fnox's own memory would hand the keys to anyone who asks
    s + &format!("{HEAD}\ntype = \"lua\"\nplugin = {}\ndaemon_cache = false\n", json!(dir))
}
#[cfg(test)]
#[test]
fn setup_only_touches_our_part() {
    let a = with_us("[providers.x]\ntype = \"plain\"\n", r"C:\a b");
    assert_eq!(a, "[providers.x]\ntype = \"plain\"\n\n[providers.vault-desktop]\ntype = \"lua\"\nplugin = \"C:\\\\a b\"\ndaemon_cache = false\n");
    assert_eq!(with_us(&(a.clone() + "\n[z]\nq = 1\n"), r"D:\n"), "[providers.x]\ntype = \"plain\"\n\n[z]\nq = 1\n\n[providers.vault-desktop]\ntype = \"lua\"\nplugin = \"D:\\\\n\"\ndaemon_cache = false\n");
}
fn go() -> Res<i32> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    if a.is_empty() || ["-h", "--help", "help"].contains(&a[0].as_str()) { println!("{HELP}"); return Ok(0) }
    let what = a.remove(0);
    let rest = a.iter().position(|x| x == "--").map(|n| { let r = a.split_off(n + 1); a.pop(); r }).unwrap_or_default();
    let (mut free, mut env, mut set, mut with) = (vec![], Map::new(), Map::new(), Map::new());
    let mut q = json!({ "ask": what });
    let mut i = a.into_iter();
    while let Some(x) = i.next() {
        let mut next = || i.next().ok_or(format!("{x} needs something after it."));
        match x.as_str() {
            "--env" => { let (k, v) = pair(&next()?, '=', "--env")?; env.insert(k, v); }
            "--set" => { let (k, v) = pair(&next()?, '=', "--set")?; set.insert(k, v); }
            "--with" => { let (k, v) = pair(&next()?, ':', "--with")?; with.insert(k, v); }
            "--profile" => q["profile"] = json!(next()?),
            "--folder" => q["folder"] = json!(next()?),
            "--item" => q["item"] = json!(next()?),
            "--body" => q["body"] = json!(next()?),
            "--header" => q["auth"] = json!({ "type": "header", "name": next()? }),
            "--query" => q["auth"] = json!({ "type": "query", "name": next()? }),
            "--basic" => q["auth"] = json!({ "type": "basic" }),
            _ if x.starts_with("--") => return Err(format!("There is no option {x}.")),
            _ => free.push(x),
        }
    }
    q["headers"] = Value::Object(with);
    let print = |v: Value| { println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()); Ok(0) };
    match what.as_str() {
        "mcp" => mcp(),
        "pair" => guest::pair(&free.concat()),
        "unpair" => guest::unpair(),
        "find" => { q["query"] = json!(free.join(" ")); print(ask(&q)?) }
        "names" | "import" | "switch" => {
            let f = free.first().ok_or("Say which file.")?;
            q["file"] = json!(std::path::absolute(f).map_err(|e| e.to_string())?);
            q["names"] = json!(free[1..]);
            // names can hold an equals sign, references can't
            if what == "switch" { q["keys"] = Value::Object(free[1..].iter().map(|x| x.rsplit_once('=').map(|(a, b)| (a.to_string(), json!(b))).ok_or(format!("{x} should look like NAME=REFERENCE."))).collect::<Res<_>>()?) }
            print(ask(&q)?)
        }
        "move" | "clean" => {
            let full = |f: &str| std::path::absolute(f).map(|p| json!(p)).map_err(|e| e.to_string());
            let mut files = vec![];
            for f in &free {
                if f.to_lowercase().ends_with(".json") {
                    let t = std::fs::read_to_string(f).map_err(|_| format!("{f} can't be read."))?;
                    let l: Vec<Value> = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|_| format!("{f} isn't a list of files."))?;
                    for mut x in l { x["file"] = full(x["file"].as_str().ok_or(format!("Every entry in {f} needs a file."))?)?; files.push(x) }
                } else { files.push(json!({ "file": full(f)?, "folder": q["folder"] })) }
            }
            if files.is_empty() { return Err("Say which files.".into()) }
            q["files"] = json!(files);
            print(ask(&q)?)
        }
        "fnox-setup" => setup(),
        "fnox-read" if guest::linked() => { println!("{}", guest::fnox_read(free)?); Ok(0) }
        "run" if guest::linked() => guest::run(&rest, env, set),
        "fnox" if guest::linked() => guest::fnox(&rest, q["profile"].as_str()),
        "fnox-read" => { q["names"] = json!(free); println!("{}", ask(&q)?); Ok(0) }
        "run" | "fnox" => {
            q["command"] = json!(rest);
            q["cwd"] = json!(std::env::current_dir().map_err(|e| e.to_string())?);
            q["env"] = Value::Object(env);
            q["set"] = Value::Object(set);
            join(&q)
        }
        "connect" => { q["url"] = json!(free.first().ok_or("Say which address to connect to.")?); join(&q) }
        "request" => { let [m, u] = &free[..] else { return Err("Say the method and the address, like GET https://api.example.com/me.".into()) }; q["method"] = json!(m); q["url"] = json!(u); print(ask(&q)?) }
        _ => Err(format!("There is no command {what}. Try vault-agent --help.")),
    }
}
/// The browser starts us and talks in its own way: the length of each message in four bytes, then the message.
fn browser(origin: &str) {
    let (mut i, mut o) = (io::stdin().lock(), io::stdout().lock());
    let mut n = [0u8; 4];
    while i.read_exact(&mut n).is_ok() {
        let n = u32::from_ne_bytes(n) as usize;
        let mut b = vec![0u8; n.min(1 << 20)];
        if n > 1 << 20 || i.read_exact(&mut b).is_err() { return }
        let Ok(msg) = serde_json::from_slice::<Value>(&b) else { return };
        let r = match open() {
            Err(_) => json!({ "need": "app" }),
            Ok(f) => send(&f, &json!({ "ask": "browser", "origin": origin, "msg": msg })).and_then(|()| answer(&mut BufReader::new(&f))).unwrap_or_else(|e| json!({ "error": e })),
        };
        let r = r.to_string();
        if o.write_all(&(r.len() as u32).to_ne_bytes()).and_then(|()| o.write_all(r.as_bytes())).and_then(|()| o.flush()).is_err() { return }
    }
}
fn main() {
    if let Some(o) = std::env::args().nth(1).filter(|a| a.starts_with("chrome-extension://")) { return browser(&o) }
    // Firefox gives the path of its own settings file for us, then the extension's name
    if let (Some(m), Some(o)) = (std::env::args().nth(1), std::env::args().nth(2)) {
        if m.ends_with("browser-host-firefox.json") { return browser(&o) }
    }
    match go() {
        Ok(c) => exit(c),
        Err(e) => { eprintln!("{e}"); exit(1) }
    }
}

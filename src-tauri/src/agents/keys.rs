//! Moves keys out of files and into the vault. The agent names a file and gets names back; only we read the values.
//!
//! `names` lists what a file holds, `import` saves chosen keys as new items, and `switch` makes MCP settings use the
//! items instead. Nothing is ever overwritten in the vault, and a file only changes in `switch`.
//! For a `.env` file, `switch` writes a `fnox.toml` beside it and leaves the file itself alone.
use super::*;
use crate::vault::wipe;
use std::ops::Range;

mod bulk;

const MOST: u64 = 16 << 20;
/// Bitwarden refuses longer values once they are encrypted.
const LONGEST: usize = 3000;
const EMPTY: &str = "It is empty.";

/// A key waiting for the person's yes.
#[derive(Clone, Default, Serialize)]
pub struct Entry {
    name: String,
    title: String,
    /// Items that hold this key already, anywhere in an open vault.
    have: Vec<Have>,
    /// The one of those that is most likely meant.
    pick: Option<usize>,
    /// Notes that have it somewhere among other text, which can't be used from there.
    notes: Vec<String>,
    /// An earlier key in the same file that is the same.
    twin: Option<String>,
    /// For many files at once: which one it is in, the folder a new item goes in, and whether the file is an old copy.
    file: String,
    into: String,
    copy: bool,
}
#[derive(Clone, Default, Serialize)]
pub struct Have {
    #[serde(skip)]
    key: Key,
    name: String,
    place: String,
    /// Agents may use it already.
    shared: bool,
}
/// Which existing item to suggest. Sharing the wrong login with agents is worse than one key too many, so a short value,
/// or one that several unrelated items have, is left to the person.
fn suggest(have: &[Have], name: &str, value: &str) -> Option<usize> {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !["api", "key", "token", "secret", "password", "pass", "env", "url", "auth", "the", "app", "item"].contains(w)).map(String::from).collect::<Vec<_>>();
    let mine = words(name);
    have.iter().position(|h| h.shared)
        .or_else(|| have.iter().position(|h| words(&format!("{} {}", h.name, h.key.field)).iter().any(|w| mine.contains(w))))
        .or((have.len() == 1 && value.chars().count() >= 12).then_some(0))
}
/// Where in an MCP server's settings a value sits.
#[derive(Clone, PartialEq, Debug)]
enum Spot {
    Env(String),
    /// `true` when "Bearer " was in front of the value.
    Header(String, bool),
    Query(String),
    Arg,
}
struct Found {
    name: String,
    title: String,
    value: Secret,
    /// Path to the server in the file, for MCP settings.
    at: Option<(Vec<String>, Spot)>,
    /// Why it can't be used, if it can't.
    skip: Option<&'static str>,
}
impl Found {
    fn new(name: String, title: String, value: &str, at: Option<(Vec<String>, Spot)>) -> Found {
        let skip = if value.trim().is_empty() { Some(EMPTY) }
            else if value.contains("${") { Some("It points to another variable instead of holding a key.") }
            else if value.len() > LONGEST { Some("It is too long for Bitwarden.") }
            else { None };
        Found { name, title, value: Secret::new(value.into()), at, skip }
    }
    fn likely(&self) -> bool {
        let n = self.name.rsplit('/').next().unwrap_or_default().to_lowercase();
        let v = &self.value;
        // names like KEYCLOAK_URL or AUTH_CLIENT_ID say where or who, not how to get in
        let plain = ["_url", "_uri", "_realm", "_client_id", "_username", "_user", "_host", "_server", "_provider", "_issuer", "_scope"].iter().any(|w| n.ends_with(w));
        let word = n.split(|c: char| !c.is_alphabetic()).any(|w| ["pass", "pat", "pwd"].contains(&w));
        self.skip.is_none() && (!plain && (word || ["key", "token", "secret", "passw", "pwd", "credential", "auth", "dsn"].iter().any(|w| n.contains(w))) || v.split_once("://").is_some_and(|x| x.1.split('/').next().is_some_and(|h| h.contains('@'))))
    }
}
fn secretish(flag: &str) -> bool {
    let f = flag.to_lowercase();
    f.starts_with('-') && ["key", "token", "secret", "passw"].iter().any(|w| f.contains(w))
}

/// A `.env` file, read the way dotenv does. The last of two equal names wins.
fn dotenv(text: &str) -> Vec<(String, Secret)> {
    let mut out: Vec<(String, Secret)> = vec![];
    for (n, v, _) in dotenv_at(text) { out.retain(|x| x.0 != n); out.push((n, v)) }
    out
}
/// The same with every line, and where it is. A value can run over several lines.
fn dotenv_at(text: &str) -> Vec<(String, Secret, Range<usize>)> {
    let mut out = vec![];
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find('\n').map_or(rest.len(), |n| n + 1);
        let line = &rest[..end];
        let l = line.trim_start();
        let l = l.strip_prefix("export ").unwrap_or(l);
        let name = l.split_once('=').map(|x| x.0.trim()).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)));
        let Some(name) = name else { rest = &rest[end..]; continue };
        // where the value starts, counted in the whole rest, because a quoted one can run over several lines
        let from = line.len() - l.len() + l.find('=').unwrap() + 1;
        let v = rest[from..].trim_start_matches([' ', '\t']);
        let quote = v.chars().next().filter(|c| "\"'`".contains(*c));
        let close = quote.and_then(|q| {
            let mut skip = false;
            v[1..].char_indices().find(|(_, c)| { let hit = *c == q && !skip; skip = *c == '\\' && !skip && q == '"'; hit }).map(|x| x.0 + 1)
        });
        let (value, used) = match (quote, close) {
            (Some(q), Some(n)) => {
                let raw = &v[1..n];
                let val = if q != '"' { raw.to_string() } else {
                    let (mut s, mut c) = (String::with_capacity(raw.len()), raw.chars());
                    while let Some(x) = c.next() {
                        if x != '\\' { s.push(x); continue }
                        match c.next() { Some('n') => s.push('\n'), Some('r') => s.push('\r'), Some('t') => s.push('\t'), Some(y @ ('"' | '\\' | '$')) => s.push(y), Some(y) => { s.push('\\'); s.push(y) } None => s.push('\\') }
                    }
                    s
                };
                let after = rest.len() - v.len() + n + 1;
                (val, rest[after..].find('\n').map_or(rest.len(), |x| after + x + 1))
            }
            _ => {
                let v = line[from..].trim();
                let cut = v.char_indices().find(|(i, c)| *c == '#' && (*i == 0 || v[..*i].ends_with([' ', '\t']))).map_or(v.len(), |x| x.0);
                (v[..cut].trim_end().to_string(), end)
            }
        };
        let at = text.len() - rest.len();
        out.push((name.into(), Secret::new(value), at..at + used));
        rest = &rest[used..];
    }
    out
}
/// Every MCP server in Claude's settings: for the user, for single projects, or in a project's own file.
fn servers(v: &Value) -> Vec<(Vec<String>, &Value)> {
    let list = |at: Vec<String>, v: &'_ Value| -> Vec<Vec<String>> { v["mcpServers"].as_object().into_iter().flatten().map(|(k, _)| [at.clone(), vec!["mcpServers".into(), k.clone()]].concat()).collect() };
    let mut all = list(vec![], v);
    for (p, x) in v["projects"].as_object().into_iter().flatten() { all.extend(list(vec!["projects".into(), p.clone()], x)) }
    all.into_iter().map(|p| { let s = p.iter().fold(v, |v, k| &v[k.as_str()]); (p, s) }).collect()
}
fn mcp(v: &Value) -> Vec<Found> {
    let mut out = vec![];
    for (path, s) in servers(v) {
        let server = path.last().unwrap().clone();
        let lead = if path.len() > 2 { format!("{}: {server}", path[1]) } else { server.clone() };
        let mut add = |n: &str, value: &str, spot: Spot| {
            let title = if n.eq_ignore_ascii_case("authorization") { format!("{server} key") } else { format!("{server} {}", n.trim_start_matches(['-', '?'])) };
            out.push(Found::new(format!("{lead}/{n}"), title, value, Some((path.clone(), spot))));
        };
        let header = |v: &str| -> (bool, usize) { let b = v.get(..7).is_some_and(|x| x.eq_ignore_ascii_case("bearer ")); (b, if b { 7 } else { 0 }) };
        for (k, v) in s["env"].as_object().into_iter().flatten() { if let Some(v) = v.as_str() { add(k, v, Spot::Env(k.clone())) } }
        for (k, v) in s["headers"].as_object().into_iter().flatten() {
            if let Some(v) = v.as_str() { let (b, n) = header(v); let b = b && k.eq_ignore_ascii_case("authorization"); add(k, if b { v[n..].trim() } else { v }, Spot::Header(k.clone(), b)) }
        }
        if let Some(u) = s["url"].as_str().and_then(|u| tauri::Url::parse(u).ok()) { for (k, v) in u.query_pairs() { add(&format!("?{k}"), &v, Spot::Query(k.to_string())) } }
        let args: Vec<&str> = s["args"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        for (i, a) in args.iter().enumerate() {
            if let Some((k, v)) = a.split_once('=').filter(|x| secretish(x.0)) { add(k, v, Spot::Arg) }
            else if secretish(a) && !a.contains('=') { if let Some(v) = args.get(i + 1).filter(|v| !v.starts_with('-')) { add(a, v, Spot::Arg) } }
            else if let Some((k, v)) = a.split_once(':').filter(|x| ["authorization", "x-api-key"].contains(&x.0.trim().to_lowercase().as_str())) { let v = v.trim(); add(k.trim(), &v[header(v).1..], Spot::Arg) }
        }
    }
    out
}
struct Source {
    path: PathBuf,
    text: Secret,
    found: Vec<Found>,
}
impl Source {
    fn open(file: &str) -> Result<Source> {
        let p = Path::new(file);
        // a network address could send this PC's sign-in to a stranger
        if !p.is_absolute() || file.starts_with(r"\\") || file.starts_with("//") { return Err("Give the full path of a file on this PC.".into()) }
        // follows links, so that a changed file is replaced where it really is
        let real = fs::canonicalize(p).map_err(|_| "That file was not found.")?;
        let path = real.to_str().and_then(|s| s.strip_prefix(r"\\?\")).filter(|s| !s.starts_with("UNC")).map(PathBuf::from).unwrap_or(real);
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let env = name.starts_with(".env") || name.ends_with(".env");
        if !env && !name.ends_with(".json") { return Err("Only .env files and MCP settings in .json files can be read.".into()) }
        let m = fs::metadata(&path).map_err(|_| "That file can't be read.")?;
        if !m.is_file() || m.len() > MOST { return Err("That file can't be read.".into()) }
        let text = Secret::new(fs::read_to_string(&path).map_err(|_| "That file can't be read as text.")?);
        let plain = text.trim_start_matches('\u{feff}');
        let found = if env {
            let place = path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned();
            dotenv(plain).into_iter().map(|(n, v)| Found::new(n.clone(), if place.is_empty() { n } else { format!("{n} ({place})") }, &v, None)).collect()
        } else {
            // the reader's own words could quote the file
            let mut v: Value = serde_json::from_str(plain).map_err(|_| "That file isn't valid JSON.")?;
            let f = mcp(&v);
            if servers(&v).is_empty() { wipe(&mut v); return Err("That file has no MCP servers in it.".into()) }
            wipe(&mut v);
            f
        };
        Ok(Source { path, text, found })
    }
    fn get(&self, name: &str) -> Result<&Found> {
        let f = self.found.iter().find(|f| f.name == name).ok_or(format!("There is no {name} in that file."))?;
        f.skip.map_or(Ok(f), |why| Err(format!("{name} can't be used. {why}")))
    }
}

/// The bytes of one value in a JSON text, so that everything around it can stay exactly as it was.
fn locate(t: &str, from: usize, path: &[String]) -> Option<Range<usize>> {
    let b = t.as_bytes();
    let ws = |mut i: usize| { while b.get(i).is_some_and(|c| c.is_ascii_whitespace()) { i += 1 } i };
    let string = |i: usize| { let mut j = i + 1; while *b.get(j)? != b'"' { j += if b[j] == b'\\' { 2 } else { 1 } } Some(j + 1) };
    let value = |i: usize| -> Option<usize> {
        let (mut j, mut depth) = (i, 0);
        loop {
            match *b.get(j)? {
                b'"' => { j = string(j)?; if depth == 0 { return Some(j) } continue }
                b'{' | b'[' => depth += 1,
                b'}' | b']' => { if depth == 0 { return Some(j) } depth -= 1; if depth == 0 { return Some(j + 1) } }
                b',' if depth == 0 => return Some(j),
                c if c.is_ascii_whitespace() && depth == 0 => return Some(j),
                _ => {}
            }
            j += 1;
        }
    };
    let mut i = ws(from);
    if *b.get(i)? != b'{' { return None }
    let mut hit = None;
    i = ws(i + 1);
    while *b.get(i)? == b'"' {
        let e = string(i)?;
        let k: String = serde_json::from_str(&t[i..e]).ok()?;
        let s = ws(ws(e) + 1);
        let end = value(s)?;
        if k == path[0] { hit = if path.len() == 1 { Some(s..end) } else { locate(t, s, &path[1..]) } }
        i = ws(end);
        if b.get(i) == Some(&b',') { i = ws(i + 1) }
    }
    hit
}
/// A server's settings with its keys taken from the vault instead.
fn rewire(s: &Value, helper: &str, keys: &[(Spot, String)]) -> Result<Value> {
    let mut new = s.as_object().cloned().ok_or("Those settings can't be read.")?;
    let mut args: Vec<String> = vec![];
    if s["command"].is_string() {
        if keys.iter().any(|k| !matches!(k.0, Spot::Env(_))) { return Err("its key is part of the command, which can't be done yet".into()) }
        args.push("run".into());
        for (k, r) in keys { if let Spot::Env(n) = k { if !common::good_name(n) { return Err(format!("{n} can't hold a key here")) } args.extend(["--env".into(), format!("{n}={r}")]) } }
        for (n, v) in s["env"].as_object().into_iter().flatten().filter(|(n, _)| !keys.iter().any(|k| k.0 == Spot::Env(n.to_string()))) {
            if !common::good_name(n) { return Err(format!("it sets {n}, which can't be passed on")) }
            args.extend(["--set".into(), format!("{n}={}", v.as_str().ok_or("one of its settings isn't text")?)]);
        }
        args.extend(["--".into(), s["command"].as_str().unwrap().into()]);
        for a in s["args"].as_array().into_iter().flatten() { args.push(a.as_str().ok_or("one of its arguments isn't text")?.into()) }
    } else {
        let mut url = tauri::Url::parse(s["url"].as_str().unwrap_or_default()).map_err(|_| "its address can't be read")?;
        if s["type"] == "sse" || !s["headersHelper"].is_null() { return Err("it connects in a way that isn't supported".into()) }
        let [(spot, r)] = keys else { return Err("it needs more than one key, which can't be done yet".into()) };
        let mut how = vec!["--item".to_string(), r.clone()];
        let mut used = "";
        match spot {
            Spot::Header(n, bearer) => { used = n; if !bearer { how.extend(["--header".into(), n.clone()]) } }
            Spot::Query(n) => {
                let left: Vec<(String, String)> = url.query_pairs().filter(|x| x.0 != *n).map(|x| (x.0.into(), x.1.into())).collect();
                url.set_query(None);
                if !left.is_empty() { url.query_pairs_mut().extend_pairs(left); }
                how.extend(["--query".into(), n.clone()]);
            }
            _ => return Err("its key can't be moved".into()),
        }
        for (n, v) in s["headers"].as_object().into_iter().flatten().filter(|x| x.0 != used) { how.extend(["--with".into(), format!("{n}: {}", v.as_str().unwrap_or_default())]) }
        args.extend(["connect".into(), url.to_string()]);
        args.extend(how);
    }
    for k in ["env", "url", "headers"] { new.remove(k); }
    new.insert("type".into(), json!("stdio"));
    new.insert("command".into(), json!(helper));
    new.insert("args".into(), json!(args));
    Ok(Value::Object(new))
}

/// The window's answer to an import.
#[derive(Deserialize)]
struct Chosen {
    /// Keys to save as new items.
    take: Vec<usize>,
    /// Keys to use from an existing item: which key, and which of its items.
    #[serde(default)]
    reuse: Vec<(usize, usize)>,
    /// Where new items go. Not needed when there are none.
    to: Option<Side>,
}

impl Call<'_> {
    pub(super) fn names(&self, q: &Value) -> Result<Value> {
        let s = Source::open(q["file"].as_str().unwrap_or_default())?;
        let list: Vec<Value> = s.found.iter().map(|f| { let mut v = json!({ "name": f.name, "looks_secret": f.likely() }); if let Some(w) = f.skip { v["note"] = json!(w) } v }).collect();
        Ok(json!({ "file": s.path, "names": list }))
    }
    /// Asks one thing in the window, after any other question, and puts the window back afterwards.
    pub(super) fn in_turn<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let g = self.agents();
        let _one = g.one.lock().unwrap_or_else(|e| e.into_inner());
        let r = f();
        *g.now.lock().unwrap() = Now::default();
        g.tell_window(None, false);
        r
    }
    /// Where each key is already, in every vault that is open.
    fn already(&self, keys: &[&Found]) -> Vec<Entry> {
        let places = self.places();
        let accounts = self.core.accounts.lock().unwrap().clone();
        let mut out: Vec<Entry> = keys.iter().enumerate().map(|(n, f)| Entry { name: f.name.clone(), title: f.title.clone(), twin: keys[..n].iter().find(|o| *o.value == *f.value).map(|o| o.name.clone()), ..Default::default() }).collect();
        for a in &accounts {
            let _ = self.core.peek(&a.id, |v| {
                let seen: std::collections::HashSet<&str> = visible(v, &a.id, &places).into_iter().map(|i| i.id.as_str()).collect();
                for i in v.items.iter().filter(|i| !shared::is_note(i)) {
                    for (f, e) in keys.iter().zip(&mut out) {
                        if let Some(field) = i.holding(&f.value) {
                            let at = v.places.iter().find(|p| i.folder.as_deref() == Some(&p.id) || i.cols.contains(&p.id)).map_or("No folder", |p| p.path.as_str());
                            e.have.push(Have { key: Key { acc: a.id.clone(), item: i.id.clone(), field: field.into(), name: String::new() }, name: i.name.clone(), place: format!("{}: {at}", a.name), shared: seen.contains(i.id.as_str()) });
                        } else if f.value.chars().count() >= 12 && i.mentions(&f.value) {
                            e.notes.push(i.name.clone());
                        }
                    }
                }
                Ok(())
            });
        }
        for (f, e) in keys.iter().zip(&mut out) {
            e.have.sort_by_key(|h| (!h.shared, h.name.to_lowercase()));
            e.pick = suggest(&e.have, &f.title, &f.value);
        }
        out
    }
    pub(super) fn import(&self, q: &Value) -> Result<Value> {
        let g = self.agents();
        let s = Source::open(q["file"].as_str().unwrap_or_default())?;
        let wanted: Vec<&str> = q["names"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let keys: Vec<&Found> = if wanted.is_empty() { s.found.iter().filter(|f| f.likely()).collect() } else { wanted.iter().map(|n| s.get(n)).collect::<Result<_>>()? };
        if keys.is_empty() { return Err("Nothing in that file looks like a key. Name the ones to import.".into()) }
        let can = self.core.writable();
        let mut homes: Vec<String> = g.saved.lock().unwrap().places.iter().filter(|p| p.kind != "item").map(|p| p.acc.clone()).filter(|a| can.contains(a)).collect();
        homes.sort();
        homes.dedup();
        if homes.is_empty() { return Err("No folder is shared with agents yet. The person can right-click a folder in Vault Desktop and choose \"Let agents use this\".".into()) }
        let mut u = Use { kind: "import", target: s.path.display().to_string(), detail: q["folder"].as_str().unwrap_or_default().into(), entries: keys.iter().map(|f| Entry { name: f.name.clone(), title: f.title.clone(), ..Default::default() }).collect(), ..Default::default() };
        let (chosen, turns) = self.in_turn(|| {
            let shut = !homes.iter().any(|a| self.core.is_open(a));
            if shut { self.wait("unlock", &u, homes.clone(), true)?; }
            u.entries = self.already(&keys);
            u.unchecked = self.core.accounts.lock().unwrap().clone().into_iter().filter(|a| !self.core.is_open(&a.id)).map(|a| a.name).collect();
            let c: Chosen = serde_json::from_str(&self.wait("allow", &u, homes.clone(), !shut).inspect_err(|_| g.note(self, &u, "declined"))?).map_err(|_| "The window gave an answer that can't be read.")?;
            let uses: Vec<(usize, Have)> = c.reuse.iter().map(|(n, m)| u.entries.get(*n).and_then(|e| e.have.get(*m)).map(|h| (*n, h.clone())).ok_or("The window gave an answer that can't be read.".to_string())).collect::<Result<_>>()?;
            if c.take.iter().any(|n| *n >= keys.len() || uses.iter().any(|x| x.0 == *n)) || (c.take.is_empty() && uses.is_empty()) { return Err("The window gave an answer that can't be read.".into()) }
            let accs: Vec<String> = c.to.iter().map(|t| t.acc.clone()).chain(uses.iter().map(|x| x.1.key.acc.clone())).collect();
            let turns: Vec<_> = accs.into_iter().map(|a| { let t = self.core.turn(&a); (a, t) }).collect();
            let some = |n: usize| if n == 1 { "a key".to_string() } else { format!("{n} keys") };
            let mut open: Vec<_> = uses.iter().filter(|x| !x.1.shared).map(|x| (&x.1.key.acc, &x.1.key.item)).collect();
            open.sort();
            open.dedup();
            let what = match (c.take.len(), open.len()) {
                (0, 0) => format!("Use {} from your vault", some(uses.len())),
                (0, n) => format!("Let agents use {}", if n == 1 { "an item in your vault".into() } else { format!("{n} items in your vault") }),
                (t, 0) => format!("Save {} to your vault", some(t)),
                (t, n) => format!("Save {} and let agents use {}", some(t), if n == 1 { "an item".into() } else { format!("{n} items") }),
            };
            if !hello(*g.hwnd.lock().unwrap(), &what)? {
                g.note(self, &u, "declined");
                return Err("The person did not confirm this with Windows Hello.".into());
            }
            Ok(((c, uses), turns))
        })?;
        let (chosen, uses) = chosen;
        if turns.iter().any(|(a, t)| self.core.turn(a) != *t) { return Err(crate::LOCKED.into()) }
        let (mut saved, mut missing, mut problem) = (vec![], vec![], None);
        // existing items first: they only have to be shared, and must still hold the key
        for (n, h) in &uses {
            let (f, k) = (keys[*n], &h.key);
            if !self.core.peek(&k.acc, |v| Ok(v.item(&k.item)?.agent_value(&k.field)? == f.value)).unwrap_or(false) { missing.push(f.name.clone()); continue }
            let side = Side { acc: k.acc.clone(), kind: "item".into(), place: k.item.clone() };
            if !h.shared && !g.saved.lock().unwrap().places.contains(&side) {
                if let Err(e) = g.share(side, true) { problem = Some(e); missing.push(f.name.clone()); continue }
            }
            u.keys.push(k.clone());
            saved.push((*n, json!({ "name": f.name, "item": format!("{}:{}/{}", k.acc, k.item, k.field), "was_there_already": true })));
        }
        let old = saved.len();
        if let Some(to) = chosen.to.as_ref().filter(|_| !chosen.take.is_empty()) {
            if !can.contains(&to.acc) { return Err("That vault is read-only.".into()) }
            let field = |f: &Found| if f.value.contains('\n') { "value" } else { "password" };
            // what is there already is used again, so a second try makes no doubles
            let find = |f: &Found, title: &str| self.core.peek(&to.acc, |v| Ok(v.items.iter().find(|i| i.deleted.is_none() && i.name == title && (i.folder.as_deref() == Some(&to.place) || i.cols.contains(&to.place)) && i.agent_value(field(f)).is_ok_and(|x| x == f.value)).map(|i| i.id.clone())));
            let shared = g.saved.lock().unwrap().places.clone();
            let org = self.core.peek(&to.acc, |v| {
                let p = inside(v, &to.acc, &shared).into_iter().find(|p| p.id == to.place && p.kind == to.kind).ok_or("That folder isn't shared with agents.")?;
                if p.read_only { return Err("That collection is read-only.".into()) }
                Ok(if p.kind == "col" { p.owner.clone() } else { None })
            })?;
            // the same key twice in the file becomes one item, under the first name
            let take: Vec<(usize, &Found, &str)> = chosen.take.iter().map(|n| { let f = keys[*n]; (*n, f, chosen.take.iter().map(|m| keys[*m]).find(|o| *o.value == *f.value).unwrap_or(f).title.as_str()) }).collect();
            let mut had = vec![];
            for (_, f, title) in &take { had.push(find(f, title)?.is_some()) }
            let file = s.path.display().to_string();
            let mut ops: Value = take.iter().enumerate().filter(|(n, x)| !had[*n] && !take[..*n].iter().any(|o| *o.1.value == *x.1.value)).map(|(n, (_, f, title))| {
                let from = json!({ "type": 0, "name": "Imported from", "value": file });
                let item = if field(f) == "value" { json!({ "type": 2, "name": title, "secureNote": { "type": 0 }, "fields": [{ "type": 1, "name": "value", "value": f.value.as_str() }, from] }) }
                    else { json!({ "type": 1, "name": title, "login": { "password": f.value.as_str() }, "fields": [from] }) };
                json!({ "op": "create", "ref": n.to_string(), "folder": if org.is_none() { Some(&to.place) } else { None }, "org": org, "cols": if org.is_some() { vec![&to.place] } else { vec![] }, "item": item })
            }).collect::<Vec<_>>().into();
            if ops.as_array().is_some_and(|o| !o.is_empty()) {
                let r = self.core.change(&to.acc, &ops);
                wipe(&mut ops);
                match r {
                    Ok(c) => { problem = c.error.or(problem); self.core.tell(crate::News { text: None, acc: Some(to.acc.clone()), vault: Some(c.vault), pair: false }) }
                    Err(e) => problem = Some(e),
                }
            }
            // only what can be read back from the vault, and is equal, counts as saved
            for ((n, f, title), had) in take.iter().zip(had) {
                match find(f, title).ok().flatten() {
                    Some(id) => {
                        u.keys.push(Key { acc: to.acc.clone(), item: id.clone(), field: field(f).into(), name: String::new() });
                        saved.push((*n, json!({ "name": f.name, "item": format!("{}:{id}/{}", to.acc, field(f)), "was_there_already": had })));
                    }
                    None => missing.push(f.name.clone()),
                }
            }
        } else if !chosen.take.is_empty() { return Err("No folder was chosen to save in.".into()) }
        saved.sort_by_key(|x| x.0);
        let new = saved.len() - old;
        let saved: Vec<Value> = saved.into_iter().map(|x| x.1).collect();
        g.note(self, &u, "allowed");
        let some = |n: usize| if n == 1 { "1 key".to_string() } else { format!("{n} keys") };
        self.core.passkey_news(&if !missing.is_empty() { format!("{} of {} keys can be used", saved.len(), saved.len() + missing.len()) }
            else { let file = s.path.file_name().unwrap_or_default().to_string_lossy(); match (new, old) { (n, 0) => format!("{} saved from {file}", some(n)), (0, o) => format!("{} from {file} used from your vault", some(o)), (n, o) => format!("{} saved from {file}, {o} used from your vault", some(n)) } });
        let left: Vec<&str> = keys.iter().enumerate().filter(|(n, _)| !chosen.take.contains(n) && !uses.iter().any(|x| x.0 == *n)).map(|x| x.1.name.as_str()).collect();
        let mut out = json!({ "saved": saved, "note": "The file still holds these keys. Using one still asks the person first." });
        if !left.is_empty() { out["left_out_by_the_person"] = json!(left) }
        if !missing.is_empty() { out["not_saved"] = json!(missing); out["problem"] = json!(problem.unwrap_or("They could not be read back from the vault.".into())) }
        Ok(out)
    }

    /// Makes MCP servers get their keys from the vault. Only for keys that are in the vault already, exactly as in the file.
    pub(super) fn switch(&self, q: &Value) -> Result<Value> {
        let g = self.agents();
        let s = Source::open(q["file"].as_str().unwrap_or_default())?;
        let mut want: Vec<(&Found, Key)> = vec![];
        for (n, r) in q["keys"].as_object().into_iter().flatten() { want.push((s.get(n)?, Key::read(r.as_str().unwrap_or_default())?)) }
        if want.is_empty() { return Err("Say which keys to take from the vault.".into()) }
        if want.iter().all(|w| w.0.at.is_none()) { return self.to_fnox(&s, &want) }
        let mut by: Vec<(Vec<String>, Vec<(Spot, String)>)> = vec![];
        for (f, k) in &want {
            let Some((path, spot)) = &f.at else { return Err("Only MCP settings can be switched.".into()) };
            let part = (spot.clone(), format!("{}:{}/{}", k.acc, k.item, if k.field.is_empty() { "password" } else { &k.field }));
            match by.iter_mut().find(|b| b.0 == *path) { Some(b) => b.1.push(part), None => by.push((path.clone(), vec![part])) }
        }
        let mut text = s.text.clone();
        let mark = text.len() - text.trim_start_matches('\u{feff}').len();
        let helper = g.helper.display().to_string();
        for (path, keys) in &by {
            let at = locate(&text, mark, path).ok_or("Those settings can't be changed safely.")?;
            let mut old: Value = serde_json::from_str(&text[at.clone()]).map_err(|_| "Those settings can't be changed safely.")?;
            let new = rewire(&old, &helper, keys).map_err(|e| format!("{} was not changed: {e}.", path.last().unwrap()));
            wipe(&mut old);
            let start = text[..at.start].rfind('\n').map_or(0, |n| n + 1);
            let pad: String = text[start..].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
            let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let new = serde_json::to_string_pretty(&new?).map_err(|e| e.to_string())?.replace('\n', &format!("{nl}{pad}"));
            text.replace_range(at, &new);
        }
        serde_json::from_str::<serde::de::IgnoredAny>(&text[mark..]).map_err(|_| "Those settings can't be changed safely.")?;
        let mut u = Use { kind: "switch", target: s.path.display().to_string(), entries: by.iter().map(|b| Entry { name: b.0.last().unwrap().clone(), title: if b.0.len() > 2 { b.0[1].clone() } else { String::new() }, ..Default::default() }).collect(), keys: want.iter().map(|w| w.1.clone()).collect(), ..Default::default() };
        let backup = self.replace(&mut u, &want, || {
            let lost = |e: std::io::Error| format!("The settings could not be saved: {e}");
            // Claude rewrites this file often, and its changes must not be lost
            if fs::read_to_string(&s.path).map_err(lost)? != *s.text { return Err("The file changed in the meantime, so nothing was done. Try again.".into()) }
            let dir = g.dir.join("agent-backups");
            fs::create_dir_all(&dir).map_err(lost)?;
            let backup = dir.join(format!("{}-{}", now(), s.path.file_name().unwrap_or_default().to_string_lossy()));
            fs::write(&backup, s.text.as_bytes()).map_err(lost)?;
            put(&s.path, &text)?;
            Ok(backup)
        })?;
        g.note(self, &u, "allowed");
        Ok(json!({ "switched": by.iter().map(|b| b.0.last().unwrap()).collect::<Vec<_>>(), "backup": backup, "note": "Claude Code has to be restarted. The first start of each server asks the person for permission. The backup still holds the keys in plain text, so it should be deleted once everything works, but only when the person says so." }))
    }
    /// Checks that the vault holds the same keys as the file, asks, and only then changes something.
    fn replace<T>(&self, u: &mut Use, want: &[(&Found, Key)], change: impl FnOnce() -> Result<T>) -> Result<T> {
        let g = self.agents();
        self.in_turn(|| {
            let mut shut: Vec<String> = u.keys.iter().map(|k| k.acc.clone()).filter(|a| !self.core.is_open(a)).collect();
            if shut.iter().any(|a| self.core.account(a).is_err()) { return Err("No item with that reference is shared with agents.".into()) }
            shut.sort();
            shut.dedup();
            let asked = !shut.is_empty();
            if asked { self.wait("unlock", u, shut, true)?; }
            let values = self.read(&mut u.keys)?.1;
            if let Some(n) = want.iter().zip(&values).position(|((f, _), v)| f.value != *v) { return Err(format!("The item for {} doesn't hold the same key as the file. Import it first.", want[n].0.name)) }
            self.wait("allow", u, vec![], !asked).inspect_err(|_| g.note(self, u, "declined"))?;
            if !hello(*g.hwnd.lock().unwrap(), "Change your settings")? {
                g.note(self, u, "declined");
                return Err("The person did not confirm this with Windows Hello.".into());
            }
            change()
        })
    }
    /// Writes a `fnox.toml` beside a `.env` file. It only holds references, so it can go in git.
    fn to_fnox(&self, s: &Source, want: &[(&Found, Key)]) -> Result<Value> {
        let path = s.path.with_file_name("fnox.toml");
        let old = if path.exists() { fs::read_to_string(&path).map_err(|_| "The fnox.toml in that folder can't be read.")? } else { String::new() };
        let refs: Vec<(&str, String)> = want.iter().map(|(f, k)| (f.name.as_str(), if k.field.is_empty() { k.item.clone() } else { format!("{}/{}", k.item, k.field) })).collect();
        let text = with_secrets(&old, &refs)?;
        let mut u = Use { kind: "switch", target: path.display().to_string(), detail: "fnox".into(), entries: want.iter().map(|w| Entry { name: w.0.name.clone(), title: String::new(), ..Default::default() }).collect(), keys: want.iter().map(|w| w.1.clone()).collect(), ..Default::default() };
        self.replace(&mut u, want, || {
            if fs::read_to_string(&path).unwrap_or_default() != old { return Err("fnox.toml changed in the meantime, so nothing was done. Try again.".into()) }
            put(&path, &text)
        })?;
        self.agents().note(self, &u, "allowed");
        let left: Vec<&str> = s.found.iter().filter(|f| !want.iter().any(|w| w.0.name == f.name)).map(|f| f.name.as_str()).collect();
        Ok(json!({ "written": path, "keys": refs.iter().map(|r| r.0).collect::<Vec<_>>(), "not_moved": left, "note": "The .env file is unchanged and still holds the keys in plain text. Only delete it, or keys in it, when the person says so. fnox has to know Vault Desktop: the person sets that up once with vault-agent fnox-setup. Run commands with: vault-agent fnox -- COMMAND" }))
    }
}
/// Replaces a file in one step, so that it is never half written.
fn put(path: &Path, text: &str) -> Result<()> {
    let mut part = path.to_path_buf().into_os_string();
    part.push(".vault-part");
    fs::write(&part, text.as_bytes()).and_then(|_| fs::rename(&part, path)).map_err(|e| { let _ = fs::remove_file(&part); format!("The settings could not be saved: {e}") })
}
fn with_secrets(old: &str, refs: &[(&str, String)]) -> Result<String> {
    use toml_edit::{table, value, DocumentMut, InlineTable};
    let mut d: DocumentMut = old.parse().map_err(|_| "The fnox.toml in that folder isn't valid.")?;
    let all = d.entry("secrets").or_insert(table()).as_table_like_mut().ok_or("The fnox.toml in that folder isn't valid.")?;
    for (n, r) in refs {
        if all.contains_key(n) { return Err(format!("fnox.toml already has {n}, so nothing was changed.")) }
        let mut t = InlineTable::new();
        t.insert("provider", common::PROVIDER.into());
        t.insert("value", r.as_str().into());
        // the default is to run the command without the key
        t.insert("if_missing", "error".into());
        all.insert(n, value(t));
    }
    Ok(d.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_existing_item_is_suggested_only_when_it_fits() {
        let h = |name: &str, shared| Have { name: name.into(), shared, ..Default::default() };
        let long = "0123456789abcdef";
        assert_eq!(suggest(&[], "RADARR_API_KEY (movies)", long), None);
        assert_eq!(suggest(&[h("Bank", false), h("Agents", true)], "RADARR_API_KEY", "x"), Some(1));
        assert_eq!(suggest(&[h("Bank", false), h("Radarr on the NAS", false)], "RADARR_API_KEY", "x"), Some(1));
        assert_eq!(suggest(&[h("Something", false)], "RADARR_API_KEY", long), Some(0));
        assert_eq!(suggest(&[h("Bank", false)], "DB_PASSWORD", "postgres"), None);
        assert_eq!(suggest(&[h("Bank", false), h("Mail api key", false)], "DB_API_KEY", long), None);
    }

    #[test]
    fn env_files_are_read_like_dotenv() {
        let t = "\u{feff}# note\r\nA=1\r\nexport B = two words # why\nC='it''s'\nD=\"x\\n\\\"y\\\" # no\" # yes\nE=\"line 1\nF=not a key\nline 2\"\nG=a#b\nH=\nA=3\nnot a line\nI='open\nJ=last";
        let v: Vec<(String, String)> = dotenv(t.trim_start_matches('\u{feff}')).into_iter().map(|(a, b)| (a, b.to_string())).collect();
        let want = [("B", "two words"), ("C", "it"), ("D", "x\n\"y\" # no"), ("E", "line 1\nF=not a key\nline 2"), ("G", "a#b"), ("H", ""), ("A", "3"), ("I", "'open"), ("J", "last")];
        assert_eq!(v, want.map(|(a, b)| (a.to_string(), b.to_string())));
    }
    #[test]
    fn fnox_settings_keep_what_was_there() {
        let old = "# mine\nroot = true\n\n[secrets]\nA = { default = \"1\" } # why\n\n[providers.x]\ntype = \"plain\"\n";
        let new = with_secrets(old, &[("B", "id/password".into())]).unwrap();
        assert_eq!(new, old.replace("# why\n", "# why\nB = { provider = \"vault-desktop\", value = \"id/password\", if_missing = \"error\" }\n"));
        assert!(with_secrets(old, &[("A", "id".into())]).is_err() && with_secrets("[", &[]).is_err());
        assert_eq!(with_secrets("", &[("B", "id".into())]).unwrap(), "[secrets]\nB = { provider = \"vault-desktop\", value = \"id\", if_missing = \"error\" }\n");
    }
    #[test]
    fn mcp_keys_are_found_wherever_they_are() {
        let v = json!({ "mcpServers": { "a": { "command": "npx", "args": ["x", "--api-key", "K1", "--token=K2", "--header", "Authorization: Bearer K3"], "env": { "T": "K4", "R": "${HOME_TOKEN}" } } }, "projects": { "C:/p": { "mcpServers": { "b": { "url": "https://x.example/mcp?key=K5&v=1", "headers": { "Authorization": "bearer K6", "X-Key": "Bearer K7" } } } } } });
        let f: Vec<(String, String)> = mcp(&v).iter().filter(|f| f.skip.is_none()).map(|f| (f.name.clone(), f.value.to_string())).collect();
        let want = [("a/T", "K4"), ("a/--api-key", "K1"), ("a/--token", "K2"), ("a/Authorization", "K3"), ("C:/p: b/Authorization", "K6"), ("C:/p: b/X-Key", "Bearer K7"), ("C:/p: b/?key", "K5"), ("C:/p: b/?v", "1")];
        assert_eq!(f, want.map(|(a, b)| (a.to_string(), b.to_string())));
    }
    #[test]
    fn a_change_touches_only_its_own_server() {
        let t = "{ \"n\": 1.50, \"s\": \"}\\\"{\",\n  \"mcpServers\": {\"x\": {\"a\": [1, {\"b\": \"]\"}]}, \"y\" : { \"command\": \"z\" } }, \"end\": [ ] }";
        let r = locate(t, 0, &["mcpServers".into(), "y".into()]).unwrap();
        assert_eq!(&t[r], "{ \"command\": \"z\" }");
        assert!(locate(t, 0, &["mcpServers".into(), "q".into()]).is_none() && locate("{\"a\":", 0, &["a".into()]).is_none());
    }
    #[test]
    fn servers_are_rewired_without_losing_settings() {
        let s = json!({ "type": "stdio", "command": "npx", "args": ["-y", "s"], "env": { "K": "v", "HOST": "h" }, "timeout": 5 });
        assert_eq!(rewire(&s, "va", &[(Spot::Env("K".into()), "1:a/password".into())]).unwrap(), json!({ "type": "stdio", "command": "va", "args": ["run", "--env", "K=1:a/password", "--set", "HOST=h", "--", "npx", "-y", "s"], "timeout": 5 }));
        let s = json!({ "type": "http", "url": "https://x.example/mcp?k=v&z=1", "headers": { "Authorization": "Bearer v", "X": "1" } });
        assert_eq!(rewire(&s, "va", &[(Spot::Header("Authorization".into(), true), "r".into())]).unwrap()["args"], json!(["connect", "https://x.example/mcp?k=v&z=1", "--item", "r", "--with", "X: 1"]));
        assert_eq!(rewire(&s, "va", &[(Spot::Query("k".into()), "r".into())]).unwrap()["args"], json!(["connect", "https://x.example/mcp?z=1", "--item", "r", "--query", "k", "--with", "Authorization: Bearer v", "--with", "X: 1"]));
        assert!(rewire(&json!({ "command": "x", "env": { "PATH": "p", "K": "v" } }), "va", &[(Spot::Env("K".into()), "r".into())]).is_err());
    }
}

//! Web requests made for an agent: single calls to an API, and a standing connection to an MCP server.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::sync::{atomic::{AtomicUsize, Ordering::SeqCst}, mpsc};
use tauri::Url;
use ureq::{http::{self, HeaderMap}, tls::{RootCerts, TlsConfig}, Agent};

const MOST: u64 = 8 << 20;
/// Longer answers would only fill up the agent's memory.
const SHOWN: usize = 200_000;

pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn local(u: &Url) -> bool {
    matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}
fn address(s: &str) -> Result<Url> {
    let u = Url::parse(s).map_err(|_| "That is not a full web address.")?;
    if !["https", "http"].contains(&u.scheme()) || u.host_str().is_none() { return Err("Only http and https addresses work.".into()) }
    if !u.username().is_empty() || u.password().is_some() { return Err("Leave the username and password out of the address.".into()) }
    Ok(u)
}
pub fn agent(limit: Option<Duration>) -> Agent {
    Agent::new_with_config(Agent::config_builder()
        // a redirect could carry the secret to a website nobody approved
        .max_redirects(0).http_status_as_error(false).proxy(None).allow_non_standard_methods(true)
        .timeout_connect(Some(Duration::from_secs(20))).timeout_global(limit)
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build()).build())
}
/// Where a fixed address really leads. Tests stand in for the websites.
pub fn seam(url: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(to) = std::env::var("VAULT_DESKTOP_NET") { return url.replacen("https:/", &to, 1) }
    url.into()
}
/// How the secret is attached.
#[derive(Clone)]
struct Auth {
    header: Option<(String, Secret)>,
    query: Option<(String, Secret)>,
}
impl Auth {
    /// The way is `bearer`, `basic`, `header` or `query`; the last two need a name.
    fn new(way: &str, name: &str, value: &Secret, user: Option<&str>) -> Result<Auth> {
        let v = value.trim();
        let named = || if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) { Err("Say which header or parameter the key goes in.".to_string()) } else { Ok(name.to_string()) };
        let header = |n: String, v: String| Ok(Auth { header: Some((n, Secret::new(v))), query: None });
        match way {
            "" | "bearer" => header("Authorization".into(), format!("Bearer {v}")),
            "basic" => header("Authorization".into(), format!("Basic {}", STANDARD.encode(format!("{}:{v}", user.unwrap_or_default())))),
            "header" => header(named()?, v.to_string()),
            "query" => Ok(Auth { header: None, query: Some((named()?, Secret::new(v.to_string()))) }),
            _ => Err("The key can go in as bearer, basic, header or query.".into()),
        }
    }
    fn blank(&self, value: &Secret) -> Blank {
        let sent = self.header.as_ref().map(|h| h.1.trim_start_matches("Basic ").trim_start_matches("Bearer ").to_string());
        Blank::new([value.as_str(), value.trim()].into_iter().chain(sent.as_deref()))
    }
    fn send(&self, a: &Agent, method: &str, url: &Url, headers: &[(String, String)], body: Option<&str>) -> Result<http::Response<ureq::Body>> {
        let mut u = url.clone();
        if let Some((n, v)) = &self.query { u.query_pairs_mut().append_pair(n, v); }
        let mut r = http::Request::builder().method(method).uri(u.as_str());
        for (k, v) in headers {
            let k = k.to_lowercase();
            // these would change who the request goes to, or replace the key
            if k == "host" || k == "content-length" || k == "transfer-encoding" || self.header.as_ref().is_some_and(|h| h.0.eq_ignore_ascii_case(&k)) { continue }
            r = r.header(k, v);
        }
        if let Some((n, v)) = &self.header {
            if !v.bytes().all(|b| (32..127).contains(&b)) { return Err("This key has a character that can't be sent in a web header, such as an accent or a line break.".into()) }
            r = r.header(n, v.as_bytes());
        }
        let bad = |_| "That request has a method, header or address that isn't allowed.".to_string();
        // an error's text could hold the address, and with it the key
        let failed = |e: ureq::Error| match e { ureq::Error::Timeout(_) => "The website took too long.".to_string(), ureq::Error::HostNotFound => "That website can't be found.".into(), _ => "Could not reach that website.".into() };
        match body {
            Some(b) => a.run(r.body(b.to_string()).map_err(bad)?),
            None => a.run(r.body(()).map_err(bad)?),
        }.map_err(failed)
    }
}
fn pairs(v: &Value) -> Vec<(String, String)> {
    v.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
}

impl Call<'_> {
    /// The username that goes with the key, for `basic`.
    fn user_of(&self, k: &Key) -> Option<Secret> {
        self.core.peek(&k.acc, |v| v.item(&k.item)?.agent_value("username")).ok()
    }
    pub(super) fn request(&self, q: &Value) -> Result<Value> {
        let url = address(q["url"].as_str().unwrap_or_default())?;
        let method = q["method"].as_str().unwrap_or("GET").to_uppercase();
        let mut u = Use { kind: "request", target: url.origin().ascii_serialization(), detail: format!("{method} {}", url.path()), open: url.scheme() == "http" && !local(&url), keys: vec![Key::read(q["item"].as_str().unwrap_or_default())?], ..Default::default() };
        let value = self.allow(&mut u)?.remove(0);
        let user = self.user_of(&u.keys[0]);
        let auth = Auth::new(q["auth"]["type"].as_str().unwrap_or_default(), q["auth"]["name"].as_str().unwrap_or_default(), &value, user.as_ref().map(|s| s.as_str()))?;
        let blank = auth.blank(&value);
        let body = match &q["body"] { Value::Null => None, Value::String(s) => Some(s.clone()), v => Some(v.to_string()) };
        let mut headers = pairs(&q["headers"]);
        if body.is_some() && !q["body"].is_string() && !headers.iter().any(|h| h.0.eq_ignore_ascii_case("content-type")) { headers.push(("content-type".into(), "application/json".into())) }
        let r = auth.send(&agent(Some(Duration::from_secs(120))), &method, &url, &headers, body.as_deref())?;
        let status = r.status().as_u16();
        let head: serde_json::Map<String, Value> = r.headers().iter().filter(|(k, _)| *k != "set-cookie").filter_map(|(k, v)| Some((k.to_string(), json!(blank.text(v.to_str().ok()?))))).collect();
        let mut b = vec![];
        r.into_body().into_reader().take(MOST).read_to_end(&mut b).map_err(|_| "The answer stopped partway.")?;
        let mut out = json!({ "status": status, "headers": head });
        match std::str::from_utf8(&b) {
            Ok(t) => {
                let t = blank.text(t);
                let cut = t.char_indices().nth(SHOWN).map(|x| x.0);
                out["body"] = json!(&t[..cut.unwrap_or(t.len())]);
                if cut.is_some() { out["note"] = json!("The answer was longer and has been cut off.") }
            }
            Err(_) => out["note"] = json!(format!("The answer is {} bytes of something that isn't text.", b.len())),
        }
        if (300..400).contains(&status) { out["note"] = json!("This is a redirect. It was not followed, so the key only went where it was allowed.") }
        Ok(out)
    }

    /// Stands between an agent that speaks MCP over stdin and an MCP server on the web, and adds the key on the way.
    pub(super) fn connect(&self, q: &Value) -> Result<()> {
        let url = address(q["url"].as_str().unwrap_or_default())?;
        let mut shown = url.clone();
        shown.set_query(None);
        let mut u = Use { kind: "connect", target: shown.to_string(), detail: String::new(), open: url.scheme() == "http" && !local(&url), keys: vec![Key::read(q["item"].as_str().unwrap_or_default())?], ..Default::default() };
        let value = self.allow(&mut u)?.remove(0);
        let user = self.user_of(&u.keys[0]);
        let auth = Auth::new(q["auth"]["type"].as_str().unwrap_or_default(), q["auth"]["name"].as_str().unwrap_or_default(), &value, user.as_ref().map(|s| s.as_str()))?;
        let (tx, rx) = mpsc::channel();
        let ticket = random();
        self.agents().tickets.lock().unwrap().insert(ticket.clone(), tx.clone());
        let id = self.agents().begin(self, &u, Box::new(move || { let _ = tx.send(Up::Stop); }));
        self.say(&json!({ "ok": true, "ticket": ticket }));
        let b = Bridge { agent: agent(None), blank: auth.blank(&value), auth, url, extra: pairs(&q["headers"]), pipe: self.pipe, state: Mutex::default(), busy: AtomicUsize::new(0) };
        b.go(rx);
        self.agents().tickets.lock().unwrap().remove(&ticket);
        self.agents().end(&id);
        Ok(())
    }
}

#[derive(Default)]
struct Session {
    id: Option<String>,
    version: Option<String>,
    /// Which arguments of which tools a server wants repeated in headers.
    params: HashMap<String, Vec<(Vec<String>, String)>>,
}
struct Bridge<'a> {
    agent: Agent,
    auth: Auth,
    blank: Blank,
    url: Url,
    extra: Vec<(String, String)>,
    pipe: &'a File,
    state: Mutex<Session>,
    busy: AtomicUsize,
}
/// Plain when it can be, base64 when a header can't hold it.
fn header_text(s: &str) -> String {
    let plain = !s.is_empty() && s.trim() == s && s.bytes().all(|b| (0x20..0x7f).contains(&b)) && !(s.starts_with("=?base64?") && s.ends_with("?="));
    if plain { s.into() } else { format!("=?base64?{}?=", STANDARD.encode(s)) }
}
fn marked(schema: &Value, at: &mut Vec<String>, out: &mut Vec<(Vec<String>, String)>) {
    for (k, v) in schema["properties"].as_object().into_iter().flatten() {
        at.push(k.clone());
        if let Some(h) = v["x-mcp-header"].as_str() { out.push((at.clone(), h.into())) }
        marked(v, at, out);
        at.pop();
    }
}
impl Bridge<'_> {
    fn go(&self, rx: mpsc::Receiver<Up>) {
        thread::scope(|t| {
            let mut text: Vec<u8> = vec![];
            loop {
                match rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(Up::Data(b)) => text.extend(b),
                    Err(mpsc::RecvTimeoutError::Timeout) if !gone(self.pipe) => continue,
                    _ => break,
                }
                while let Some(n) = text.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = text.drain(..=n).collect();
                    let Ok(m) = serde_json::from_slice::<Value>(&line) else { continue };
                    // Answers may arrive in any order, but what has none must be delivered before what follows it.
                    if m["id"].is_null() || m["method"].is_null() { self.pass(&m) } else {
                        self.busy.fetch_add(1, SeqCst);
                        t.spawn(move || { self.pass(&m); self.busy.fetch_sub(1, SeqCst); });
                    }
                }
            }
            // let answers that are nearly here arrive
            let end = Instant::now() + Duration::from_secs(5);
            while self.busy.load(SeqCst) > 0 && Instant::now() < end && !gone(self.pipe) { thread::sleep(Duration::from_millis(50)) }
            let s = self.state.lock().unwrap();
            if let Some(id) = &s.id {
                let _ = self.auth.send(&agent(Some(Duration::from_secs(5))), "DELETE", &self.url, &[("mcp-session-id".into(), id.clone())], None);
            }
            unsafe { let _ = DisconnectNamedPipe(HANDLE(self.pipe.as_raw_handle())); }
        });
    }
    fn down(&self, line: &str) {
        let mut l = self.blank.text(line.trim()).replace(['\n', '\r'], " ");
        l.push('\n');
        let mut f = self.pipe;
        let _ = f.write_all(format!("{}\n", json!({ "out": STANDARD.encode(l) })).as_bytes());
    }
    fn headers(&self, m: &Value) -> Vec<(String, String)> {
        let s = self.state.lock().unwrap();
        let mut h = self.extra.clone();
        h.extend([("content-type".into(), "application/json".into()), ("accept".into(), "application/json, text/event-stream".into())]);
        let version = m["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str().map(str::to_string).or(s.version.clone());
        if let Some(v) = version { h.push(("mcp-protocol-version".into(), v)) }
        if let Some(i) = &s.id { h.push(("mcp-session-id".into(), i.clone())) }
        let Some(method) = m["method"].as_str() else { return h };
        h.push(("mcp-method".into(), header_text(method)));
        let p = &m["params"];
        let name = match method { "tools/call" | "prompts/get" => p["name"].as_str(), "resources/read" => p["uri"].as_str(), _ => None };
        if let Some(n) = name { h.push(("mcp-name".into(), header_text(n))) }
        if method == "tools/call" {
            for (path, header) in s.params.get(name.unwrap_or_default()).into_iter().flatten() {
                let v = path.iter().fold(&p["arguments"], |v, k| &v[k.as_str()]);
                let v = match v { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), Value::Bool(b) => b.to_string(), _ => continue };
                h.push((format!("mcp-param-{}", header.to_lowercase()), header_text(&v)));
            }
        }
        h
    }
    /// Remembers what later requests have to repeat.
    fn learn(&self, asked: &Value, h: &HeaderMap, answer: Option<&Value>) {
        let mut s = self.state.lock().unwrap();
        if let Some(i) = h.get("mcp-session-id").and_then(|v| v.to_str().ok()) { s.id = Some(i.into()) }
        let Some(r) = answer.map(|a| &a["result"]) else { return };
        if asked["method"] == "initialize" { if let Some(v) = r["protocolVersion"].as_str() { s.version = Some(v.into()) } }
        if asked["method"] == "tools/list" {
            for t in r["tools"].as_array().into_iter().flatten() {
                let mut found = vec![];
                marked(&t["inputSchema"], &mut vec![], &mut found);
                s.params.insert(t["name"].as_str().unwrap_or_default().into(), found);
            }
        }
    }
    fn pass(&self, m: &Value) {
        let wants = !m["id"].is_null() && !m["method"].is_null();
        let fail = |text: String| if wants { self.down(&json!({ "jsonrpc": "2.0", "id": m["id"], "error": { "code": -32000, "message": text } }).to_string()) };
        let r = match self.auth.send(&self.agent, "POST", &self.url, &self.headers(m), Some(&m.to_string())) { Ok(r) => r, Err(e) => return fail(e) };
        let (status, head) = (r.status().as_u16(), r.headers().clone());
        self.learn(m, &head, None);
        let kind = head.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_lowercase();
        let mut body = BufReader::new(r.into_body().into_reader());
        if status < 300 && kind.starts_with("text/event-stream") {
            let (mut data, mut l, mut done) = (String::new(), String::new(), false);
            loop {
                l.clear();
                let n = body.read_line(&mut l).unwrap_or(0);
                let t = l.trim_end_matches(['\n', '\r']);
                if let Some(d) = t.strip_prefix("data:") {
                    if !data.is_empty() { data.push('\n') }
                    data.push_str(d.strip_prefix(' ').unwrap_or(d));
                } else if t.is_empty() && !data.is_empty() {
                    if let Ok(v) = serde_json::from_str::<Value>(&data) {
                        if v["id"] == m["id"] && v["method"].is_null() { done = true; self.learn(m, &head, Some(&v)) }
                        self.down(&v.to_string());
                    }
                    data.clear();
                }
                if n == 0 { break }
            }
            if !done { fail("The server closed the connection before it answered.".into()) }
            return;
        }
        let mut b = vec![];
        let _ = body.take(64 << 20).read_to_end(&mut b);
        match serde_json::from_slice::<Value>(&b) {
            Ok(v) if v["jsonrpc"] == "2.0" => {
                self.learn(m, &head, Some(&v));
                // an error about a request that could not be read comes without its number
                if wants && v["id"].is_null() && !v["error"].is_null() { self.down(&json!({ "jsonrpc": "2.0", "id": m["id"], "error": v["error"] }).to_string()) } else { self.down(&v.to_string()) }
            }
            _ if status < 300 => if wants { fail("The server gave an answer that isn't MCP.".into()) },
            _ => fail(match status {
                401 | 403 => format!("The server refused the key ({status}). Check the item in Vault Desktop."),
                404 if self.state.lock().unwrap().id.is_some() => "The server ended this session. Reconnect to it.".into(),
                300..=399 => "The server sent a redirect. Use the address it points to.".into(),
                _ => format!("The server answered with error {status}."),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_values_follow_the_mcp_rules() {
        for (a, b) in [("us-west1", "us-west1"), ("Hello, 世界", "=?base64?SGVsbG8sIOS4lueVjA==?="), (" padded ", "=?base64?IHBhZGRlZCA=?="), ("=?base64?literal?=", "=?base64?PT9iYXNlNjQ/bGl0ZXJhbD89?=")] {
            assert_eq!(header_text(a), b);
        }
        let mut out = vec![];
        marked(&json!({ "properties": { "a": { "properties": { "b": { "type": "string", "x-mcp-header": "Region" } } }, "c": {} } }), &mut vec![], &mut out);
        assert_eq!(out, [(vec!["a".to_string(), "b".into()], "Region".to_string())]);
    }
    #[test]
    fn addresses_that_hide_something_are_refused() {
        assert!(address("https://user:pw@a.example").is_err() && address("file:///c:/x").is_err() && address("a.example").is_err());
        assert_eq!(address("https://A.example:443/x").unwrap().origin().ascii_serialization(), "https://a.example");
    }
}

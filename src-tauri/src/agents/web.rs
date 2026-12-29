//! Signs in to a website in a browser window of its own. The agent only gets that browser once the password is gone from
//! the page.
use super::*;
use std::{net::TcpStream, process::Command};
use tauri::Url;
use tungstenite::{Message, WebSocket};

/// Fields are found and filled in a world of their own, which the page's scripts can't look into. Every call checks the
/// address first, in the same breath as the filling.
const PAGE: &str = r#"function (o) {
  const L = location
  if (!o.at.some((a) => L.protocol === a.scheme && L.port === a.port && (L.hostname === a.host || L.hostname.endsWith('.' + a.host)))) return { away: L.host }
  const all = [], walk = (r) => { for (const e of r.querySelectorAll('*')) { if (e.localName === 'input') all.push(e); if (e.shadowRoot) walk(e.shadowRoot) } }
  walk(document)
  const seen = (e) => { const r = e.getBoundingClientRect(), s = getComputedStyle(e); return r.width > 4 && r.height > 4 && s.visibility === 'visible' && +s.opacity > 0 && !e.disabled && !e.readOnly }
  const about = (e) => [e.name, e.id, e.autocomplete, e.placeholder, e.getAttribute('aria-label'), ...[...(e.labels || [])].map((l) => l.textContent)].join(' ').toLowerCase()
  const aside = (e) => { const f = e.form; return !!f && /newsletter|subscribe|search/.test([f.id, f.className, f.getAttribute('action'), f.getAttribute('role')].join(' ').toLowerCase()) }
  const shown = all.filter((e) => seen(e) && !aside(e))
  const otp = shown.find((e) => /^(text|tel|number|password)$/.test(e.type) && (e.autocomplete === 'one-time-code' || /otp|2fa|mfa|two.?factor|one.?time|authenticat|verification|security code|\bcode\b/.test(about(e))))
  const pass = shown.find((e) => e.type === 'password' && e !== otp && e.autocomplete !== 'new-password')
  const names = shown.filter((e) => /^(text|email|tel)$/.test(e.type) && e !== otp)
  const user = names.find((e) => /user|e-?mail|login|account|identifier/.test(about(e))) || (pass && names.filter((e) => e.compareDocumentPosition(pass) & 4).pop())
  const put = (e, v) => { e.focus(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, v); e.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText' })); e.dispatchEvent(new Event('change', { bubbles: true })); globalThis.last = e }
  if (o.do === 'user' && user) put(user, o.user)
  if (o.do === 'pass' && pass) { if (user && o.user && user.value !== o.user) put(user, o.user); put(pass, o.value) }
  if (o.do === 'code' && otp) put(otp, o.value)
  if (o.do === 'clear') for (const e of all) if (o.value.includes(e.value) && e.value) put(e, '')
  if (o.do === 'go' && globalThis.last) {
    const e = globalThis.last, root = e.form || document, can = [...root.querySelectorAll('button, input[type=submit], [role=button]')].filter((b) => seen(b))
    const words = (b) => (b.textContent || b.value || b.getAttribute('aria-label') || '').trim(), yes = /^(sign.?in|log.?in|continue|next|verify|submit|confirm)\b/i
    const b = can.find((b) => yes.test(words(b))) || (e.form && can.find((b) => b.type === 'submit' && !/forgot|show|create|sign.?up/i.test(words(b))))
    if (b) b.click(); else if (e.form) e.form.requestSubmit(); else return { stuck: true }
  }
  return { user: !!user, pass: !!pass, code: !!otp, ready: document.readyState === 'complete', url: L.origin + L.pathname, title: document.title }
}"#;

struct Page {
    ws: WebSocket<TcpStream>,
    n: u64,
}
impl Page {
    fn open(port: u16) -> Result<Page> {
        let lost = "The browser window did not answer.";
        let list: Value = serde_json::from_reader(net::agent(Some(Duration::from_secs(10))).get(format!("http://127.0.0.1:{port}/json/list")).call().map_err(|_| lost)?.into_body().into_reader()).map_err(|_| lost)?;
        let to = list.as_array().into_iter().flatten().find(|t| t["type"] == "page").and_then(|t| t["webSocketDebuggerUrl"].as_str()).ok_or(lost)?.to_string();
        let s = TcpStream::connect(("127.0.0.1", port)).map_err(|_| lost)?;
        s.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
        Ok(Page { ws: tungstenite::client(to, s).map_err(|_| lost)?.0, n: 0 })
    }
    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.n += 1;
        let gone = |_| "The browser window was closed.".to_string();
        let mut q = json!({ "id": self.n, "method": method, "params": params });
        let text = q.to_string();
        crate::vault::wipe(&mut q);
        self.ws.send(Message::Text(text.into())).map_err(gone)?;
        loop {
            if let Message::Text(t) = self.ws.read().map_err(gone)? {
                let v: Value = serde_json::from_str(&t).unwrap_or_default();
                if v["id"] == self.n {
                    // the browser's own words could repeat what was typed
                    return if v["error"].is_null() { Ok(v["result"].clone()) } else { Err("The page changed.".into()) };
                }
            }
        }
    }
    fn step(&mut self, o: Value) -> Result<Value> {
        let frame = self.call("Page.getFrameTree", json!({}))?["frameTree"]["frame"]["id"].clone();
        let world = self.call("Page.createIsolatedWorld", json!({ "frameId": frame, "worldName": "vault" }))?["executionContextId"].clone();
        let r = self.call("Runtime.callFunctionOn", json!({ "functionDeclaration": PAGE, "executionContextId": world, "arguments": [{ "value": o }], "returnByValue": true }))?;
        if r["exceptionDetails"].is_null() { Ok(r["result"]["value"].clone()) } else { Err("The page changed.".into()) }
    }
}
fn browser() -> Result<PathBuf> {
    let v = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let places = [(v("ProgramFiles"), r"Google\Chrome\Application\chrome.exe"), (v("ProgramFiles(x86)"), r"Google\Chrome\Application\chrome.exe"), (v("LOCALAPPDATA"), r"Google\Chrome\Application\chrome.exe"), (v("ProgramFiles(x86)"), r"Microsoft\Edge\Application\msedge.exe"), (v("ProgramFiles"), r"Microsoft\Edge\Application\msedge.exe")];
    places.into_iter().filter_map(|(a, b)| Some(a?.join(b))).find(|p| p.is_file()).ok_or("Signing in needs Chrome or Edge.".into())
}
/// A saved address, as the page function compares it. `www` is left off so a login on another part of the site counts.
fn place(u: &str) -> Option<(Url, Value)> {
    let u = Url::parse(&if u.contains("://") { u.to_string() } else { format!("https://{u}") }).ok()?;
    if !["http", "https"].contains(&u.scheme()) { return None }
    let h = u.host_str()?.trim_start_matches("www.").to_string();
    let v = json!({ "scheme": format!("{}:", u.scheme()), "host": h, "port": u.port().map(|p| p.to_string()).unwrap_or_default() });
    Some((u, v))
}
fn fits(u: &Url, at: &[Value]) -> bool {
    let (h, p) = (u.host_str().unwrap_or_default(), u.port().map(|p| p.to_string()).unwrap_or_default());
    at.iter().any(|a| a["scheme"] == format!("{}:", u.scheme()) && a["port"] == p && a["host"].as_str().is_some_and(|x| h == x || h.ends_with(&format!(".{x}"))))
}

impl Call<'_> {
    pub(super) fn login(&self, q: &Value) -> Result<Value> {
        let mut key = Key::read(q["item"].as_str().unwrap_or_default())?;
        key.field = "password".into();
        // the address has to be known before asking, so a locked vault is opened first
        let mut u = Use { kind: "login", target: q["url"].as_str().and_then(|s| Url::parse(s).ok()).map(|u| u.origin().ascii_serialization()).unwrap_or_default(), detail: String::new(), open: false, keys: vec![key], ..Default::default() };
        self.open_first(&u)?;
        let k = &u.keys[0];
        let places = self.agents().saved.lock().unwrap().places.clone();
        let (user, totp, sites) = self.core.peek(&k.acc, |v| {
            let i = visible(v, &k.acc, &places).into_iter().find(|i| i.id == k.item).ok_or("No item with that reference is shared with agents.")?;
            Ok((i.agent_value("username").unwrap_or_default(), i.agent_value("totp").is_ok(), i.addresses().iter().filter_map(|u| place(u)).collect::<Vec<_>>()))
        })?;
        let at: Vec<Value> = sites.iter().map(|s| s.1.clone()).collect();
        let go = match q["url"].as_str() {
            Some(s) => Url::parse(s).ok().filter(|u| fits(u, &at)).ok_or("That address isn't on a website saved with this item. The person can add it to the item in Vault Desktop.")?,
            None => sites.first().map(|s| s.0.clone()).ok_or("This item has no website saved with it.")?,
        };
        u.target = go.origin().ascii_serialization();
        u.open = go.scheme() == "http" && !net::local(&go);
        if totp { u.keys.push(Key { field: "totp".into(), ..u.keys[0].clone() }) }
        let value = self.allow(&mut u)?.remove(0);

        // a browser that is still open for this item would keep the new one from starting
        let old: Vec<String> = self.agents().live.lock().unwrap().iter().filter(|(_, l)| l.kind == "login" && l.keys[0].item == u.keys[0].item).map(|x| x.0.clone()).collect();
        old.iter().for_each(|o| self.agents().stop(o));
        for _ in 0..50 { if old.iter().any(|o| self.agents().live.lock().unwrap().contains_key(o)) { thread::sleep(Duration::from_millis(100)) } }
        // each login has its own profile, so an agent let into one site isn't signed in to the others
        let dir = self.agents().dir.join("agent-browser").join(format!("{}-{}", u.keys[0].acc, u.keys[0].item));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let port_file = dir.join("DevToolsActivePort");
        let _ = fs::remove_file(&port_file);
        let mut c = Command::new(browser()?);
        c.arg(format!("--user-data-dir={}", dir.display())).args(["--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-save-password-bubble", "--disable-sync", "--disable-features=PasswordManagerOnboarding,msEdgePasswordSaving"]);
        #[cfg(debug_assertions)]
        if std::env::var_os("VAULT_DESKTOP_HEADLESS").is_some() { c.arg("--headless=new"); }
        let mut child = c.arg("about:blank").spawn().map_err(|e| format!("Could not open the browser: {e}"))?;
        let job = Arc::new(common::Job::around(&child)?);
        let stop = job.clone();
        let id = self.agents().begin(self, &u, Box::new(move || stop.end()));
        let (core, me) = (self.core.clone(), id.clone());
        thread::spawn(move || { let _ = child.wait(); core.agents.end(&me); drop(job); });

        let port = (0..100).find_map(|_| { thread::sleep(Duration::from_millis(100)); fs::read_to_string(&port_file).ok()?.lines().next()?.parse::<u16>().ok() }).ok_or("The browser did not start.")?;
        let mut page = Page::open(port)?;
        let r = self.sign_in(&mut page, &go, &at, &user, &value, u.keys.get(1));
        // whatever happened, nothing may be left in a field
        let left = [value.as_str().to_string()];
        let cleared = page.step(json!({ "at": at, "do": "clear", "value": left })).is_ok();
        match r {
            Ok(mut v) if cleared || v["away"] == true => {
                v["browser"] = json!(format!("http://127.0.0.1:{port}"));
                v["note"] = json!("Connect a browser tool to this address over CDP, for example Playwright's connectOverCDP. Check that the page really is signed in.");
                Ok(v)
            }
            Ok(_) => { self.agents().stop(&id); Err("The page could not be cleared after signing in, so the browser was closed.".into()) }
            Err(e) => Err(e),
        }
    }
    fn open_first(&self, u: &Use) -> Result<()> {
        let g = self.agents();
        let acc = u.keys[0].acc.clone();
        if self.core.is_open(&acc) { return Ok(()) }
        if !g.saved.lock().unwrap().places.iter().any(|p| p.acc == acc) { return Err("No item with that reference is shared with agents.".into()) }
        let _one = g.one.lock().unwrap_or_else(|e| e.into_inner());
        let r = self.wait("unlock", u, vec![acc], true);
        *g.now.lock().unwrap() = Now::default();
        g.tell_window(None, false);
        r.map(|_| ())
    }
    fn sign_in(&self, page: &mut Page, go: &Url, at: &[Value], user: &Secret, value: &Secret, totp: Option<&Key>) -> Result<Value> {
        page.call("Page.enable", json!({}))?;
        page.call("Page.navigate", json!({ "url": go.as_str() }))?;
        let (mut asked_user, mut asked_pass, mut asked_code) = (false, false, 0);
        let (mut moved, mut quiet, mut told) = (Instant::now(), 0, false);
        let end = Instant::now() + PATIENCE;
        loop {
            thread::sleep(Duration::from_millis(400));
            if Instant::now() > end || gone(self.pipe) { return Err("Signing in did not finish. The browser window is still open for the person.".into()) }
            let now_ = match page.step(json!({ "at": at })) { Ok(v) => v, Err(e) if e == "The page changed." => { quiet = 0; continue } Err(e) => return Err(e) };
            let is = |k: &str| now_[k] == true;
            let act = if now_["away"].is_string() {
                // sent on to another website after the password: that is where the login leads
                if asked_pass { quiet += 1; if quiet > 5 { return Ok(json!({ "away": true, "url": now_["away"] })) } } else { quiet = 0 }
                None
            } else if !is("ready") { quiet = 0; None }
                else if is("pass") && !asked_pass { asked_pass = true; Some(("pass", value.clone())) }
                else if is("code") && asked_pass && asked_code < 2 && totp.is_some() && (asked_code == 0 || moved.elapsed() > Duration::from_secs(31)) { asked_code += 1; Some(("code", self.read(&mut [totp.unwrap().clone()])?.0.remove(0))) }
                else if is("user") && !is("pass") && !asked_user && !asked_pass && !user.is_empty() { asked_user = true; Some(("user", Secret::default())) }
                else {
                    if asked_pass && !is("pass") && !is("code") { quiet += 1; if quiet > 5 { return Ok(json!({ "url": now_["url"], "title": now_["title"] })) } } else { quiet = 0 }
                    None
                };
            if let Some((what, v)) = act {
                (moved, quiet) = (Instant::now(), 0);
                if page.step(json!({ "at": at, "do": what, "user": user.as_str(), "value": v.as_str() })).is_ok() {
                    thread::sleep(Duration::from_millis(250));
                    let _ = page.step(json!({ "at": at, "do": "go" }));
                }
            }
            if !told && moved.elapsed() > Duration::from_secs(12) {
                told = true;
                self.core.passkey_news("A login needs your help. Finish it in the browser window that opened.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_only_fits_its_own_website() {
        let at: Vec<Value> = ["https://www.site.example/login", "http://192.168.1.5:8123"].iter().filter_map(|u| place(u)).map(|x| x.1).collect();
        let ok = |u: &str| fits(&Url::parse(u).unwrap(), &at);
        assert!(ok("https://site.example/x") && ok("https://accounts.site.example") && ok("http://192.168.1.5:8123/auth"));
        assert!(!ok("http://site.example") && !ok("https://evilsite.example") && !ok("https://site.example.evil.example") && !ok("https://site.example:8443") && !ok("http://192.168.1.5"));
    }
}

//! Filling logins in the person's own browser. Our extension talks to `vault-agent`, which the browser starts, and that
//! passes each request on to us.
//!
//! - A browser profile has to be connected once, approved in the window with Windows Hello. It then proves itself with a
//!   random key of its own, of which we keep only the fingerprint.
//! - Only logins saved for the page's website exist for it, and nothing leaves without a click in the extension.
//! - Only a browser may ask, and not one that another program steers, because that program could read the page.
use super::*;
use crate::{engine::Result, health::host, slow, startup::{key, lasting}, vault::Login, App};
use sha2::{Digest, Sha256};
use tauri::Url;

/// Fixed by the public key in the extension's manifest.
/// Firefox names an extension itself instead.
const FOX: &str = "vault-desktop@biker2000on.github.io";
const FOX_MANIFEST: &[u8] = include_bytes!("../../../browser-extension/manifest.firefox.json");
const ID: &str = include_str!("../../../browser-extension/id.txt");
const HOST: &str = "com.vaultdesktop.fill";
const FILES: [(&str, &[u8]); 8] = [
    ("manifest.json", include_bytes!("../../../browser-extension/manifest.json")),
    ("worker.js", include_bytes!("../../../browser-extension/worker.js")),
    ("fill.js", include_bytes!("../../../browser-extension/fill.js")),
    ("watch.js", include_bytes!("../../../browser-extension/watch.js")),
    ("popup.html", include_bytes!("../../../browser-extension/popup.html")),
    ("popup.css", include_bytes!("../../../browser-extension/popup.css")),
    ("popup.js", include_bytes!("../../../browser-extension/popup.js")),
    ("icon.png", include_bytes!("../../../browser-extension/icon.png")),
];
const BROWSERS: [(&str, &str); 5] = [("chrome", "Chrome"), ("msedge", "Edge"), ("brave", "Brave"), ("vivaldi", "Vivaldi"), ("firefox", "Firefox")];

#[derive(Clone, Serialize, Deserialize)]
pub struct Paired {
    id: String,
    name: String,
    at: u64,
    print: String,
}
/// Whether a browser was started so that another program can drive it. Windows programs take `-x`, `--x` and `/x` alike.
fn steered(args: &[String], vars: &[String]) -> bool {
    const FLAGS: [&str; 7] = ["remote-debugging", "remote-allow", "headless", "enable-automation", "marionette", "juggler", "start-debugger-server"];
    let flag = |x: &String| { let l = x.to_lowercase(); let name = l.trim_start_matches(['-', '/']); name.len() < l.len() && FLAGS.iter().any(|f| name.starts_with(f)) };
    args.iter().any(flag) || vars.iter().any(|v| ["MOZ_MARIONETTE", "MOZ_HEADLESS", "MOZ_REMOTE_ALLOW_SYSTEM_ACCESS"].contains(&v.as_str()))
}
fn print(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether a saved address is meant for this page, by the rules Bitwarden uses.
fn fits(saved: &str, rule: Option<u64>, page: &Url) -> bool {
    let full = |s: &str| Url::parse(&if s.contains("://") { s.to_string() } else { format!("https://{s}") }).ok().filter(|u| ["http", "https"].contains(&u.scheme()) && u.host_str().is_some());
    // a site saved with https must not get its password over an open connection
    if page.scheme() == "http" && !net::local(page) && !saved.starts_with("http://") { return false }
    match rule.unwrap_or(0) {
        0 => full(saved).is_some() && host(saved).is_some() && host(saved) == host(page.as_str()),
        1 => full(saved).is_some_and(|u| u.host_str() == page.host_str() && u.port_or_known_default() == page.port_or_known_default()),
        // the host has to be complete, or https://bank.example would also open https://bank.example.evil.example
        2 => full(saved).is_some_and(|u| u.origin() == page.origin()) && page.as_str().starts_with(saved),
        3 => page.as_str() == saved || full(saved).is_some_and(|u| u == *page),
        // patterns can match far more than their owner meant, and 5 means never
        _ => false,
    }
}
fn matches(l: &Login, page: &Url) -> bool {
    !l.archived && l.uris.iter().any(|(u, r)| fits(u, *r, page))
}

pub fn handle(core: &Arc<Core>, f: &File, q: &Value) {
    let c = Call { core, pipe: f, who: String::new(), vm: None };
    c.say(&answer(core, f, q).unwrap_or_else(|e| json!({ "error": e })));
}
fn answer(core: &Arc<Core>, f: &File, q: &Value) -> Result<Value> {
    let g = &core.agents;
    if !g.saved.lock().unwrap().browser { return Ok(json!({ "need": "on" })) }
    let up = ancestors(f);
    // the browser starts it, sometimes through cmd
    let (pid, exe) = up.iter().skip(1).find(|p| p.1 != "cmd").cloned().unwrap_or_default();
    let test = cfg!(debug_assertions) && std::env::var("VAULT_DESKTOP_STEERED").is_ok_and(|f| fs::exists(f).unwrap_or(false));
    let name = BROWSERS.iter().find(|b| b.0 == exe).map(|b| b.1).ok_or("Only a browser can ask for this.")?;
    if !test && common::about(pid).is_none_or(|a| steered(&a.args, &a.vars)) {
        return Err("Another program controls this browser, so nothing is filled here.".into());
    }
    if q["origin"] != if exe == "firefox" { FOX.into() } else { format!("chrome-extension://{}/", ID.trim()) } { return Err("Only the Vault Desktop extension can ask for this.".into()) }
    let m = &q["msg"];
    let text = |k: &str| m[k].as_str().unwrap_or_default();
    if m["do"] == "connect" { return pair(core, f, name) }
    let mine = print(text("token"));
    if !g.saved.lock().unwrap().browsers.iter().any(|b| b.print == mine) { return Ok(json!({ "need": "connect" })) }
    if m["do"] == "show" { core.agents.raise(); return Ok(json!({ "ok": true })) }
    let page = Url::parse(text("url")).ok().filter(|u| ["http", "https"].contains(&u.scheme())).ok_or("Logins can only be filled on websites.")?;
    let accounts = core.accounts.lock().unwrap().clone();
    match text("do") {
        "list" => {
            let (mut items, mut locked) = (vec![], vec![]);
            for a in &accounts {
                let found = core.peek(&a.id, |v| Ok(v.items.iter().filter_map(|i| {
                    let l = i.login()?;
                    matches(&l, &page).then(|| json!({ "ref": format!("{}:{}", a.id, i.id), "name": l.name, "username": l.user, "vault": a.name, "code": !l.totp.is_empty(), "closed": l.closed }))
                }).collect::<Vec<_>>()));
                match found { Ok(f) => items.extend(f), Err(_) => locked.push(a.name.clone()) }
            }
            items.sort_by_key(|i| (i["closed"] == true, i["name"].as_str().unwrap_or_default().to_lowercase()));
            Ok(json!({ "items": items, "locked": locked, "site": page.host_str() }))
        }
        // for the number on the extension's button
        "count" => Ok(json!({ "count": accounts.iter().filter_map(|a| core.peek(&a.id, |v| Ok(v.items.iter().filter_map(|i| i.login()).filter(|l| matches(l, &page)).count())).ok()).sum::<usize>() })),
        "get" => {
            let (acc, item) = text("ref").split_once(':').ok_or("That login is no longer there.")?;
            core.peek(acc, |v| {
                let l = v.item(item)?.login().filter(|l| matches(l, &page)).ok_or("That login isn't saved for this website.")?;
                if l.closed { return Err("This login asks for your master password again. Open it in Vault Desktop.".into()) }
                let code = totp::at(l.totp, now()).map(|c| c.code);
                Ok(json!({ "username": l.user, "password": l.password, "code": code }))
            })
        }
        "offer" => {
            let (user, password) = (text("username").trim(), text("password"));
            if password.is_empty() { return Ok(json!({ "state": "same" })) }
            let (mut items, mut vaults, mut locked) = (vec![], vec![], vec![]);
            let writable = core.writable();
            for a in &accounts {
                let seen = core.peek(&a.id, |v| {
                    let on: Vec<_> = v.items.iter().filter_map(|i| i.login().filter(|l| matches(l, &page)).map(|l| (i, l))).collect();
                    let mine = |l: &Login| l.user.trim().eq_ignore_ascii_case(user) || user.is_empty();
                    if on.iter().any(|(_, l)| mine(l) && !l.closed && l.password == password) { return Ok(true) }
                    if writable.contains(&a.id) {
                        vaults.push(json!({ "id": a.id, "name": a.name }));
                        items.extend(on.iter().filter(|(i, l)| mine(l) && !l.closed && i.new_password("").is_ok()).map(|(i, l)| json!({ "ref": format!("{}:{}", a.id, i.id), "name": l.name, "username": l.user, "vault": a.name })));
                    }
                    Ok(false)
                });
                match seen { Ok(true) => return Ok(json!({ "state": "same" })), Ok(false) => {} Err(_) => locked.push(a.name.clone()) }
            }
            Ok(json!({ "state": "new", "items": items, "vaults": vaults, "locked": locked, "site": page.host_str() }))
        }
        "save" => {
            let (user, password) = (text("username").trim(), text("password"));
            if password.is_empty() || password.len() > 5000 || user.len() > 1000 { return Err("There is no password to save.".into()) }
            let (acc, ops) = if let Some((acc, item)) = text("ref").split_once(':') {
                (acc, core.peek(acc, |v| {
                    let i = v.item(item)?;
                    i.login().filter(|l| matches(l, &page)).ok_or("That login isn't saved for this website.")?;
                    i.new_password(password)
                })?)
            } else {
                let acc = text("acc");
                if !core.writable().iter().any(|a| a == acc) { return Err("Logins can't be saved in that vault.".into()) }
                let name = page.host_str().unwrap_or_default().trim_start_matches("www.");
                (acc, json!([{ "op": "create", "ref": "new", "folder": null, "org": null, "cols": [], "item": { "type": 1, "name": name, "notes": "", "favorite": false, "fields": [], "login": { "username": user, "password": password, "uris": [{ "uri": page.origin().ascii_serialization() }] } } }]))
            };
            match core.change_told(acc, &ops)? { None => Ok(json!({ "ok": true })), Some(e) => Err(e) }
        }
        _ => Err("This version of Vault Desktop can't do that.".into()),
    }
}
fn pair(core: &Arc<Core>, f: &File, name: &str) -> Result<Value> {
    let g = core.agents.clone();
    let c = Call { core, pipe: f, who: name.into(), vm: None };
    let _one = g.one.lock().unwrap_or_else(|e| e.into_inner());
    let r = c.wait("allow", &Use { kind: "browser", target: name.into(), once: true, ..Default::default() }, vec![], true);
    let r = r.and_then(|_| if hello(*g.hwnd.lock().unwrap(), &format!("Let {name} fill logins from your vaults"))? { Ok(()) } else { Err("This was not confirmed with Windows Hello.".into()) });
    *g.now.lock().unwrap() = Now::default();
    g.tell_window(None, false);
    r?;
    let token = format!("{}{}", random(), random());
    let mut s = g.saved.lock().unwrap();
    s.browsers.push(Paired { id: random(), name: name.into(), at: now(), print: print(&token) });
    g.save(&s)?;
    Ok(json!({ "token": token }))
}

impl Agents {
    /// The person wants to see the app.
    fn raise(&self) {
        if let Some(f) = self.up.lock().unwrap().as_ref() { f() }
    }
    fn extension(&self, fox: bool) -> PathBuf {
        self.dir.join(if fox { "browser-extension-firefox" } else { "browser-extension" })
    }
    /// Puts the extension where the browser loads it from, and tells browsers how to reach us.
    pub(super) fn install(&self) -> Result<()> {
        let bad = |e: std::io::Error| format!("The browser extension could not be saved: {e}");
        for fox in [false, true] {
            let to = self.extension(fox);
            fs::create_dir_all(&to).map_err(bad)?;
            for (n, b) in FILES {
                let b = if fox && n == "manifest.json" { FOX_MANIFEST } else { b };
                if fs::read(to.join(n)).ok().as_deref() != Some(b) { fs::write(to.join(n), b).map_err(bad)? }
            }
            let host = self.dir.join(if fox { "browser-host-firefox.json" } else { "browser-host.json" });
            let mut what = json!({ "name": HOST, "description": "Vault Desktop", "path": lasting(self.helper.clone()), "type": "stdio" });
            if fox { what["allowed_extensions"] = json!([FOX]) } else { what["allowed_origins"] = json!([format!("chrome-extension://{}/", ID.trim())]) }
            fs::write(&host, serde_json::to_vec_pretty(&what).map_err(|e| e.to_string())?).map_err(bad)?;
            for k in places().iter().filter(|k| k.contains("Mozilla") == fox) { key(k)?.set_string("", host.to_string_lossy()).map_err(|e| format!("Windows did not save the setting: {}", e.message()))? }
        }
        Ok(())
    }
}
fn places() -> Vec<String> {
    let mut l = vec!["Google\\Chrome", "Microsoft\\Edge", "BraveSoftware\\Brave-Browser", "Mozilla"];
    if cfg!(debug_assertions) { l.extend(["Chromium", "Google\\Chrome for Testing"]) }
    l.iter().map(|b| format!(r"Software\{b}\NativeMessagingHosts\{HOST}")).collect()
}

#[tauri::command]
pub fn browser_state(app: App<'_>) -> Value {
    let s = app.agents.saved.lock().unwrap();
    json!({ "on": s.browser, "folder": app.agents.extension(false), "firefoxFolder": app.agents.extension(true), "browsers": s.browsers.iter().map(|b| json!({ "id": b.id, "name": b.name, "at": b.at })).collect::<Vec<_>>() })
}
#[tauri::command]
pub async fn browser_set(app: App<'_>, on: bool) -> Result<()> {
    slow(&app, move |c| {
        let g = &c.agents;
        if on {
            if !g.helper.is_file() { return Err("The agent folder is missing beside the app.".into()) }
            g.install()?;
        } else {
            for k in places() { let (up, name) = k.rsplit_once('\\').unwrap(); let _ = key(up)?.remove_tree(name); }
        }
        let mut s = g.saved.lock().unwrap();
        s.browser = on;
        if !on { s.browsers.clear() }
        g.save(&s)?;
        drop(s);
        if on { listen(c.clone()) }
        Ok(())
    }).await
}
#[tauri::command]
pub fn browser_forget(app: App<'_>, id: String) -> Result<()> {
    let mut s = app.agents.saved.lock().unwrap();
    s.browsers.retain(|b| b.id != id);
    app.agents.save(&s)
}
/// Shows the extension's folder, which the person has to give to the browser.
#[tauri::command]
pub fn browser_folder(app: App<'_>, firefox: bool) -> Result<()> {
    std::process::Command::new("explorer.exe").arg(app.agents.extension(firefox)).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
#[test]
fn a_steered_browser_is_noticed() {
    let l = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    for a in ["--remote-debugging-port=9", "-remote-debugging-pipe", "/Remote-Debugging-Port=9", "/marionette", "-juggler-pipe", "--headless=new"] { assert!(steered(&l(&[a]), &[]), "{a}"); }
    assert!(steered(&[], &l(&["MOZ_MARIONETTE"])));
    assert!(!steered(&l(&["--profile-directory=Default", "https://a.example/headless", "--single-argument"]), &l(&["PATH"])));
    assert!(common::about(std::process::id()).unwrap().vars.contains(&"PATH".to_string()));
}
#[cfg(test)]
#[test]
fn a_login_is_only_for_its_website() {
    let page = |u: &str| Url::parse(u).unwrap();
    let yes = |s: &str, r: Option<u64>, p: &str| assert!(fits(s, r, &page(p)), "{s} {p}");
    let no = |s: &str, r: Option<u64>, p: &str| assert!(!fits(s, r, &page(p)), "{s} {p}");
    yes("https://www.bank.co.uk/login", None, "https://secure.bank.co.uk/x");
    yes("bank.example", None, "https://bank.example/");
    yes("http://192.168.1.1", None, "http://192.168.1.1/login");
    yes("http://localhost:3000", None, "http://localhost:3000/");
    no("https://bank.co.uk", None, "https://evil.co.uk/");
    no("https://bank.example", None, "https://bank.example.evil.example/");
    no("https://a.github.io", None, "https://b.github.io/");
    no("https://bank.example", None, "http://bank.example/");
    no("https://192.168.1.1", None, "https://192.168.1.2/");
    no("http://192.168.1.1", None, "http://10.0.1.1/");
    no("https://[fe80::1]", None, "https://[fe80::2]/");
    no("androidapp://com.bank", None, "https://bank.com/");
    yes("https://a.example:8443", Some(1), "https://a.example:8443/x");
    no("https://a.example", Some(1), "https://b.a.example/");
    yes("https://a.example/app", Some(2), "https://a.example/app/login");
    no("https://a.example", Some(2), "https://a.example.evil.example/");
    yes("https://a.example/x", Some(3), "https://a.example/x");
    no("https://a.example/x", Some(3), "https://a.example/y");
    no(".*", Some(4), "https://a.example/");
    no("https://a.example", Some(5), "https://a.example/");
}

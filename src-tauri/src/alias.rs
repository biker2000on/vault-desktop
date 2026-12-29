//! Makes email aliases with the services people have an account at. The key for the service is an item in a vault.
use crate::{agents::{common, net}, engine::{Result, Secret}, slow, App};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Deserialize)]
pub struct Wish {
    service: String,
    /// The vault and item that hold the key.
    acc: String,
    item: String,
    /// For the services people can run themselves.
    #[serde(default)]
    server: String,
    #[serde(default)]
    domain: String,
    /// What the alias is for.
    #[serde(default)]
    site: String,
}
fn base(own: &str, usual: &str) -> Result<String> {
    let own = own.trim().trim_end_matches('/');
    if own.is_empty() { return Ok(usual.into()) }
    let u = tauri::Url::parse(own).map_err(|_| "The server should look like https://mail.example.com.")?;
    // the key goes there
    if u.scheme() != "https" && !net::local(&u) { return Err("The server's address has to start with https.".into()) }
    Ok(own.into())
}
fn make(w: &Wish, key: &str) -> Result<String> {
    let web = net::agent(Some(Duration::from_secs(30)));
    let call = |url: &str, name: &str, auth: String, body: Option<Value>| -> Result<Value> {
        let auth = Secret::new(auth);
        if !auth.bytes().all(|b| (32..127).contains(&b)) { return Err("That key has a character that no key has. Check the item.".into()) }
        let url = net::seam(url);
        let r = match body {
            None if url.ends_with("/session") => web.get(url).header(name, auth.as_str()).call(),
            None => web.post(url).header(name, auth.as_str()).send_empty(),
            Some(b) => web.post(url).header(name, auth.as_str()).header("Accept", "application/json").header("Content-Type", "application/json").send(b.to_string()),
        }.map_err(|_| "The alias service could not be reached.")?;
        let status = r.status().as_u16();
        let v: Value = r.into_body().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        match status {
            200 | 201 => Ok(v),
            401 | 403 => Err("The alias service did not accept the key. Check the key and what your plan allows.".into()),
            429 => Err("The alias service says that's too many for now. Try again later.".into()),
            _ => {
                let why = ["message", "error", "detail"].iter().find_map(|k| v[*k].as_str()).unwrap_or_default();
                Err(format!("The alias service refused ({status}). {}", why.chars().take(200).collect::<String>()).trim().into())
            }
        }
    };
    let note = if w.site.is_empty() { "Made in Vault Desktop".to_string() } else { w.site.clone() };
    let domain = w.domain.trim();
    let bearer = || format!("Bearer {key}");
    let (v, at) = match w.service.as_str() {
        "addy" => {
            if domain.is_empty() { return Err("Enter the domain your aliases use, like anonaddy.me.".into()) }
            (call(&format!("{}/api/v1/aliases", base(&w.server, "https://app.addy.io")?), "Authorization", bearer(), Some(json!({ "domain": domain, "description": note })))?, "/data/email")
        }
        "simplelogin" => {
            let q = if w.site.is_empty() { String::new() } else { format!("?hostname={}", common::escape(&w.site)) };
            (call(&format!("{}/api/alias/random/new{q}", base(&w.server, "https://app.simplelogin.io")?), "Authentication", key.into(), Some(json!({ "note": note })))?, "/alias")
        }
        "duck" => (call("https://quack.duckduckgo.com/api/email/addresses", "Authorization", bearer(), None)?, "/address"),
        "relay" => (call("https://relay.firefox.com/api/v1/relayaddresses/", "Authorization", format!("Token {key}"), Some(json!({ "enabled": true, "generated_for": w.site, "description": note.chars().take(64).collect::<String>() })))?, "/full_address"),
        "forwardemail" => {
            if domain.is_empty() { return Err("Enter your domain at Forward Email.".into()) }
            let v = call(&format!("https://api.forwardemail.net/v1/domains/{}/aliases", common::escape(domain)), "Authorization", format!("Basic {}", STANDARD.encode(format!("{key}:"))), Some(json!({ "labels": w.site, "description": note })))?;
            let name = v["name"].as_str().ok_or("The alias service gave an answer the app could not read.")?;
            return Ok(format!("{name}@{}", v["domain"]["name"].as_str().unwrap_or(domain)));
        }
        "fastmail" => {
            const MASKED: &str = "https://www.fastmail.com/dev/maskedemail";
            let s = call("https://api.fastmail.com/jmap/session", "Authorization", bearer(), None)?;
            let id = s["primaryAccounts"][MASKED].as_str().ok_or("This Fastmail key can't make masked email addresses. Give it that permission first.")?;
            let site = if w.site.is_empty() { String::new() } else { format!("https://{}", w.site) };
            (call("https://api.fastmail.com/jmap/api/", "Authorization", bearer(), Some(json!({
                "using": ["urn:ietf:params:jmap:core", MASKED],
                "methodCalls": [["MaskedEmail/set", { "accountId": id, "create": { "new-masked-email": { "state": "enabled", "description": note, "forDomain": site } } }, "0"]],
            })))?, "/methodResponses/0/1/created/new-masked-email/email")
        }
        _ => return Err("There is no such alias service.".into()),
    };
    let a = v.pointer(at).and_then(Value::as_str).filter(|a| !a.is_empty()).ok_or("The alias service gave an answer the app could not read.")?;
    Ok(if w.service == "duck" { format!("{a}@duck.com") } else { a.into() })
}
#[tauri::command]
pub async fn alias_make(app: App<'_>, wish: Wish) -> Result<String> {
    slow(&app, move |c| {
        let key = c.look(&wish.acc, &wish.item, |i| i.agent_value(i.agent_field()))?;
        make(&wish, key.trim())
    }).await
}

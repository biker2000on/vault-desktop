//! Tells the person about a newer version. It only asks GitHub which release is the latest, and installs nothing.
use crate::{agents::net, engine::Result, slow, App};
use serde::Serialize;
use std::time::Duration;

const REPO: &str = "biker2000on/vault-desktop";

#[derive(Serialize)]
pub struct Newer {
    version: String,
    url: String,
    /// Installed with Scoop, which can update it.
    scoop: bool,
}
fn numbers(s: &str) -> Option<[u32; 3]> {
    let mut p = s.trim_start_matches('v').split('.').map(|n| n.parse().ok());
    let v = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(v)
}
#[tauri::command]
pub async fn update_check(app: App<'_>) -> Result<Option<Newer>> {
    slow(&app, |_| {
        let bad = "GitHub didn't say which version is the latest. Try again later.";
        let r = net::agent(Some(Duration::from_secs(20))).get(net::seam(&format!("https://api.github.com/repos/{REPO}/releases/latest"))).header("User-Agent", "vault-desktop").header("Accept", "application/vnd.github+json").call().map_err(|_| bad)?;
        if r.status() != 200 { return Err(bad.into()) }
        let v: serde_json::Value = serde_json::from_str(&r.into_body().read_to_string().map_err(|_| bad)?).map_err(|_| bad)?;
        // the address is made here, so an answer can only ever name a version
        let new = numbers(v["tag_name"].as_str().unwrap_or_default()).ok_or(bad)?;
        let version = new.map(|n| n.to_string()).join(".");
        let scoop = std::env::current_exe().is_ok_and(|p| p.to_string_lossy().to_lowercase().contains(r"\scoop\apps\vault-desktop\"));
        Ok((Some(new) > numbers(env!("CARGO_PKG_VERSION"))).then(|| Newer { url: format!("https://github.com/{REPO}/releases/tag/v{version}"), version, scoop }))
    }).await
}
#[cfg(test)]
#[test]
fn versions_compare_as_numbers() {
    assert!(numbers("v0.10.0") > numbers("0.9.9"));
    assert_eq!(numbers("v1.2"), None);
    assert_eq!(numbers("v1.2.3-beta"), None);
}

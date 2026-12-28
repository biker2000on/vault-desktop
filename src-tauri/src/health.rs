//! Finds passwords worth changing. Everything is worked out on this computer; only the check for leaks asks a website,
//! and that one is told the first 5 of 40 characters of a password's fingerprint, which thousands of passwords share.
use crate::{agents::net, engine::{Result, Secret}, slow, App, Core};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex},
    thread,
    time::Duration,
};

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct At {
    acc: String,
    item: String,
}
#[derive(Serialize)]
pub struct Weak {
    #[serde(flatten)]
    at: At,
    /// From 0, guessed at once, to 2.
    score: u8,
}
#[derive(Serialize)]
pub struct Report {
    weak: Vec<Weak>,
    reused: Vec<Vec<At>>,
    /// Saved for a website without encryption.
    open: Vec<At>,
    checked: usize,
    /// Logins that ask for the master password again or hide their password.
    skipped: usize,
}
#[derive(Serialize)]
pub struct Leak {
    #[serde(flatten)]
    at: At,
    count: u64,
}
struct Seen {
    at: At,
    name: String,
    user: String,
    password: Secret,
    hosts: BTreeSet<String>,
    open: bool,
}
pub fn host(uri: &str) -> Option<String> {
    let full = if uri.contains("://") { uri.to_string() } else { format!("https://{uri}") };
    let u = tauri::Url::parse(&full).ok()?;
    let h = u.host_str()?.trim_end_matches('.').to_lowercase();
    // the end of an IP address says nothing about who owns it: 192.168.1.1 and 10.0.1.1 are different machines
    if h.starts_with('[') || h.parse::<std::net::IpAddr>().is_ok() { return Some(h) }
    Some(psl::domain_str(&h).map_or(h.clone(), str::to_string))
}
impl Core {
    fn passwords(&self) -> (Vec<Seen>, usize) {
        let (mut all, mut skipped) = (vec![], 0);
        for (acc, s) in self.slots.lock().unwrap().iter() {
            let Some(o) = &s.open else { continue };
            for i in &o.vault.items {
                let Some(l) = i.login() else { continue };
                if l.closed { skipped += 1; continue }
                if l.password.is_empty() { continue }
                let plain = |u: &str| u.to_lowercase().strip_prefix("http://").is_some_and(|r| {
                    let h = r.split(['/', ':', '?']).next().unwrap_or_default();
                    // devices at home rarely have a certificate
                    h.contains('.') && h.parse::<std::net::Ipv4Addr>().is_err() && !["local", "lan", "home", "internal", "arpa"].contains(&h.rsplit('.').next().unwrap_or_default())
                });
                all.push(Seen { at: At { acc: acc.clone(), item: i.id.clone() }, name: l.name.into(), user: l.user.to_lowercase(), password: Secret::new(l.password.into()), hosts: l.uris.iter().filter_map(|u| host(u.0)).collect(), open: l.uris.iter().any(|u| plain(u.0)) });
            }
        }
        all.sort_by(|a, b| (a.name.to_lowercase(), &a.at.item).cmp(&(b.name.to_lowercase(), &b.at.item)));
        (all, skipped)
    }
    fn health(&self) -> Report {
        let (all, skipped) = self.passwords();
        let mut weak: Vec<Weak> = all.iter().filter_map(|s| {
            let score = u8::from(zxcvbn::zxcvbn(&s.password, &[&s.user, &s.name]).score());
            (score < 3).then(|| Weak { at: s.at.clone(), score })
        }).collect();
        weak.sort_by_key(|w| w.score);
        let mut same: BTreeMap<&str, Vec<&Seen>> = BTreeMap::new();
        for s in &all { same.entry(s.password.as_str()).or_default().push(s) }
        // the same login kept in two vaults, or for two addresses of one website, is not reuse
        let mut reused: Vec<Vec<At>> = same.into_values().filter(|g| g.len() > 1 && g.iter().any(|s| !(s.user == g[0].user && (!s.hosts.is_disjoint(&g[0].hosts) || s.hosts.is_empty() && g[0].hosts.is_empty() && s.name == g[0].name)))).map(|g| g.into_iter().map(|s| s.at.clone()).collect()).collect();
        reused.sort_by_key(|g| std::cmp::Reverse(g.len()));
        Report { weak, reused, open: all.iter().filter(|s| s.open).map(|s| s.at.clone()).collect(), checked: all.len(), skipped }
    }
    fn leaks(&self) -> Result<Vec<Leak>> {
        use sha1::{Digest, Sha1};
        let mut by: HashMap<String, Vec<(String, At)>> = HashMap::new();
        for s in self.passwords().0 {
            let h: String = Sha1::digest(s.password.as_bytes()).iter().map(|b| format!("{b:02X}")).collect();
            by.entry(h[..5].into()).or_default().push((h[5..].into(), s.at));
        }
        let (list, next): (Vec<_>, _) = (by.into_iter().collect(), AtomicUsize::new(0));
        let (found, failed) = (Mutex::new(vec![]), Mutex::new(None));
        let web = net::agent(Some(Duration::from_secs(20)));
        thread::scope(|t| for _ in 0..8 {
            t.spawn(|| while let Some((start, mine)) = list.get(next.fetch_add(1, Relaxed)) {
                if failed.lock().unwrap().is_some() { return }
                // padding makes every answer look alike to someone watching the connection
                let r = web.get(net::seam(&format!("https://api.pwnedpasswords.com/range/{start}"))).header("Add-Padding", "true").header("User-Agent", "vault-desktop").call();
                let text = r.ok().filter(|r| r.status() == 200).and_then(|r| r.into_body().read_to_string().ok());
                let Some(text) = text else { *failed.lock().unwrap() = Some("Have I Been Pwned didn't answer. Check your connection and try again.".to_string()); return };
                for (end, count) in text.lines().filter_map(|l| l.trim().split_once(':')) {
                    let count = count.parse().unwrap_or(0);
                    if count > 0 { found.lock().unwrap().extend(mine.iter().filter(|m| m.0 == end).map(|m| Leak { at: m.1.clone(), count })) }
                }
            });
        });
        if let Some(e) = failed.into_inner().unwrap() { return Err(e) }
        let mut f = found.into_inner().unwrap();
        f.sort_by_key(|l| std::cmp::Reverse(l.count));
        Ok(f)
    }
}
#[tauri::command]
pub async fn health_check(app: App<'_>) -> Result<Report> {
    slow(&app, |c| Ok(c.health())).await
}
#[tauri::command]
pub async fn health_leaks(app: App<'_>) -> Result<Vec<Leak>> {
    slow(&app, |c| c.leaks()).await
}

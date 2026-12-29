//! Finds logins that were saved twice, and makes one of them without losing anything.
use crate::{engine::Result, slow, vault::Item, App, Changed, Core};
use serde::Serialize;
use serde_json::json;

#[derive(Serialize)]
pub struct Group {
    acc: String,
    /// The best one to keep comes first.
    items: Vec<String>,
    /// All have the same password.
    same: bool,
    /// Why the first can't take in the others.
    clash: Option<String>,
}
impl Group {
    fn new(acc: &str, mut items: Vec<&Item>) -> Self {
        items.sort_by(|a, b| b.weight().cmp(&a.weight()));
        let (keep, rest) = items.split_first().unwrap();
        Self { acc: acc.into(), same: rest.iter().all(|i| i.same_password(keep)), clash: keep.merge(rest).err(), items: items.iter().map(|i| i.id.clone()).collect() }
    }
}
impl Core {
    /// Logins the person picked, whether or not they look alike.
    fn picked_dupes(&self, acc: &str, ids: &[String]) -> Result<Group> {
        self.peek(acc, |v| {
            let items = ids.iter().map(|i| v.item(i)).collect::<std::result::Result<Vec<_>, _>>()?;
            if items.len() < 2 { return Err("Select two or more logins to merge.".into()) }
            if let Some(i) = items.iter().find(|i| !i.can_merge()) { return Err(format!("{} can't be merged from here.", i.name)) }
            if items.iter().any(|i| !i.same_owner(items[0])) { return Err("These belong to different owners. Merge works within your own logins, or within one organization.".into()) }
            Ok(Group::new(acc, items))
        })
    }
    fn dupes(&self) -> Vec<Group> {
        let mut out = vec![];
        for (acc, s) in self.slots.lock().unwrap().iter() {
            let Some(o) = &s.open else { continue };
            let list: Vec<&Item> = o.vault.items.iter().filter(|i| i.can_merge()).collect();
            let mut left: Vec<bool> = vec![true; list.len()];
            for n in 0..list.len() {
                if !left[n] { continue }
                let mut g = vec![n];
                let mut at = 0;
                // one that matches any member belongs to the group
                while at < g.len() {
                    for m in n + 1..list.len() { if left[m] && !g.contains(&m) && list[g[at]].twin(list[m]) { g.push(m) } }
                    at += 1;
                }
                if g.len() < 2 { continue }
                g.iter().for_each(|m| left[*m] = false);
                out.push(Group::new(acc, g.iter().map(|m| list[*m]).collect()));
            }
        }
        out.sort_by_key(|g| (g.acc.clone(), g.items[0].clone()));
        out
    }
    fn merge(&self, id: &str, keep: &str, others: &[String]) -> Result<Changed> {
        // someone may have changed one of them since they were compared
        self.sync(id)?;
        let ops = self.peek(id, |v| {
            let k = v.item(keep)?;
            let rest = others.iter().map(|o| v.item(o)).collect::<std::result::Result<Vec<_>, _>>()?;
            if rest.is_empty() || !k.can_merge() || rest.iter().any(|o| o.id == k.id || !o.can_merge() || !o.same_owner(k)) { return Err("These can't be merged any more. Look again.".into()) }
            k.merge(&rest)
        })?;
        // the others go only once the first has everything
        if ops.as_array().is_some_and(|o| !o.is_empty()) {
            let c = self.change(id, &ops)?;
            if c.error.is_some() { return Ok(c) }
        }
        self.change(id, &json!([{ "op": "trash", "ids": others }]))
    }
}
#[tauri::command]
pub async fn dupes_find(app: App<'_>) -> Result<Vec<Group>> {
    slow(&app, |c| Ok(c.dupes())).await
}
#[tauri::command]
pub async fn dupes_picked(app: App<'_>, id: String, items: Vec<String>) -> Result<Group> {
    slow(&app, move |c| c.picked_dupes(&id, &items)).await
}
/// Takes one passkey out of a login, for good.
#[tauri::command]
pub async fn passkey_drop(app: App<'_>, id: String, item: String, key: String) -> Result<Changed> {
    slow(&app, move |c| { let ops = c.look(&id, &item, |i| i.drop_passkey(&key))?; c.change(&id, &ops) }).await
}
#[tauri::command]
pub async fn dupes_merge(app: App<'_>, id: String, keep: String, others: Vec<String>) -> Result<Changed> {
    slow(&app, move |c| c.merge(&id, &keep, &others)).await
}

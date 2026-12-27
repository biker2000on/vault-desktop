//! Keeps the list of what agents may use the same on every computer, in a note in the vault it is about.
//!
//! Only the list travels. Turning agents on, and every approval, stays with the computer it was done on.
use super::*;
use crate::vault::Item;
use std::{collections::BTreeSet, sync::mpsc};

pub const NOTE: &str = "Vault Desktop settings";
const INTRO: &str = "Vault Desktop keeps this note so all your computers share the same settings. If you delete it, agents can no longer use anything in this vault.\n\nAgents may use:\n";
/// Bitwarden refuses notes that are longer than 10,000 characters once encrypted.
const LONGEST: usize = 7000;
type List = BTreeSet<(String, String)>;

/// Our own note. Never one from an organization, because others could write it.
pub(super) fn is_note(i: &Item) -> bool {
    i.name == NOTE && i.personal_note().is_some()
}
fn read(text: &str) -> List {
    text.lines().filter_map(|l| l.trim().split_once(' ')).filter(|(k, id)| ["folder", "col", "item"].contains(k) && !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).map(|(k, id)| (k.into(), id.into())).collect()
}
fn write(l: &List) -> String {
    INTRO.to_string() + &l.iter().map(|(k, id)| format!("{k} {id}\n")).collect::<String>()
}
/// What this computer changed since `base`, done to what the vault has now.
fn merge(base: &List, here: &List, vault: &List) -> List {
    vault.iter().filter(|x| here.contains(*x) || !base.contains(*x)).chain(here.difference(base)).cloned().collect()
}

impl Agents {
    pub(super) fn follow(&self, core: &Arc<Core>) {
        let (tx, rx) = mpsc::channel::<String>();
        *self.opened.lock().unwrap() = Some(tx);
        let core = Arc::downgrade(core);
        thread::spawn(move || for acc in rx { let Some(c) = core.upgrade() else { return }; c.agents.clone().meet(&c, &acc) });
    }
    /// A vault was just read, or its list was changed here.
    pub fn look(&self, acc: &str) {
        if let Some(tx) = self.opened.lock().unwrap().as_ref() { let _ = tx.send(acc.into()); }
    }
    fn here(s: &Saved, acc: &str) -> List {
        s.places.iter().filter(|p| p.acc == acc).map(|p| (p.kind.clone(), p.place.clone())).collect()
    }
    fn meet(&self, core: &Arc<Core>, acc: &str) {
        // a refused save also reads the vault again, and must not be tried again at once, over and over
        if self.skip.lock().unwrap().remove(acc) { return }
        let Ok(note) = core.peek(acc, |v| Ok(v.items.iter().filter(|i| i.deleted.is_none() && is_note(i)).min_by(|a, b| a.id.cmp(&b.id)).map(|i| (i.id.clone(), i.rev.clone(), i.place(), read(i.personal_note().unwrap_or_default()))))) else { return };
        let vault = note.as_ref().map(|n| n.3.clone()).unwrap_or_default();
        let (all, changed) = {
            let mut s = self.saved.lock().unwrap();
            let here = Self::here(&s, acc);
            let base: List = s.base.get(acc).cloned().unwrap_or_default();
            let all = merge(&base, &here, &vault);
            let changed = all != here;
            if changed {
                s.places.retain(|p| p.acc != acc);
                s.places.extend(all.iter().map(|(k, id)| Side { acc: acc.into(), kind: k.clone(), place: id.clone() }));
            }
            let settled = all == vault && base != all;
            if settled { s.base.insert(acc.into(), all.clone()); }
            if changed || settled { let _ = self.save(&s); }
            (all, changed)
        };
        let tell = |vault| core.tell(crate::News { text: None, acc: Some(acc.into()), vault, pair: true });
        if changed { tell(None) }
        if all == vault { if self.unsaved.lock().unwrap().remove(acc).is_some() { tell(None) } return }
        let r = (|| {
            if !core.writable().contains(&acc.to_string()) { return Err("This vault is read-only here, so the list stays on this computer.".to_string()) }
            let text = write(&all);
            if text.len() > LONGEST { return Err("The list is too long to save in Bitwarden. Share folders instead of single items.".into()) }
            let op = match &note {
                None => json!({ "op": "create", "ref": "0", "folder": null, "org": null, "cols": [], "item": { "type": 2, "name": NOTE, "notes": text, "secureNote": { "type": 0 } } }),
                Some((id, rev, (folder, fav), _)) => json!({ "op": "edit", "id": id, "revision": rev, "set": { "/notes": text }, "history": [], "folder": folder, "favorite": fav }),
            };
            let c = core.change(acc, &json!([op]))?;
            if c.error.is_some() { self.skip.lock().unwrap().insert(acc.into()); }
            tell(Some(c.vault));
            c.error.map_or(Ok(()), Err)
        })();
        let mut s = self.saved.lock().unwrap();
        match r {
            Ok(()) => { s.base.insert(acc.into(), all); self.unsaved.lock().unwrap().remove(acc); let _ = self.save(&s); }
            Err(e) => { self.unsaved.lock().unwrap().insert(acc.into(), e); }
        }
        drop(s);
        tell(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(s: &str) -> List { s.split_whitespace().map(|x| ("item".to_string(), x.to_string())).collect() }

    #[test]
    fn changes_from_two_computers_come_together() {
        assert_eq!(merge(&l("a b"), &l("a b"), &l("a c")), l("a c"));
        assert_eq!(merge(&l("a b"), &l("b d"), &l("a b c")), l("b c d"));
        assert_eq!(merge(&l(""), &l("a"), &l("")), l("a"));
        assert_eq!(merge(&l("a b"), &l("a b"), &l("")), l(""));
        assert_eq!(merge(&l(""), &l(""), &l("a")), l("a"));
    }
    #[test]
    fn the_note_holds_the_list_and_ignores_the_rest() {
        let a: List = [("folder", "1-a"), ("item", "2"), ("col", "3")].map(|x| (x.0.to_string(), x.1.to_string())).into();
        assert_eq!(read(&write(&a)), a);
        assert_eq!(read("item\nitem a b\nitem ../x\nrule 5\n  item 7\r\n"), [("item".to_string(), "7".to_string())].into());
    }
}

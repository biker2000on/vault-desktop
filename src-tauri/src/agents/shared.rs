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
/// How much the person wants to be asked about something they share. It is kept in the note and only ever read from there,
/// because agents can't see the note, while any program could change a file on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Asks, and confirms with Windows Hello.
    Hello,
    /// Asks, and a click is enough.
    Click,
    /// Doesn't ask.
    Quiet,
}
const MODES: [(&str, Mode); 3] = [("ask-hello", Mode::Hello), ("ask-click", Mode::Click), ("no-asking", Mode::Quiet)];
type Modes = std::collections::BTreeMap<(String, String), Mode>;

/// Our own note. Never one from an organization, because others could write it.
pub(super) fn is_note(i: &Item) -> bool {
    i.name == NOTE && i.personal_note().is_some()
}
fn read(text: &str) -> List {
    text.lines().filter_map(|l| l.trim().split_once(' ')).filter(|(k, id)| ["folder", "col", "item"].contains(k) && !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).map(|(k, id)| (k.into(), id.into())).collect()
}
/// Older versions skip these lines, and leave them out when they save, which goes back to asking.
fn modes(text: &str) -> Modes {
    text.lines().filter_map(|l| {
        let (word, rest) = l.trim().split_once(' ')?;
        let m = MODES.iter().find(|m| m.0 == word)?.1;
        Some((read(rest).into_iter().next()?, m))
    }).collect()
}
fn write(l: &List, m: &Modes) -> String {
    let how: String = m.iter().filter(|x| l.contains(x.0)).map(|((k, id), m)| format!("{} {k} {id}\n", MODES.iter().find(|x| x.1 == *m).unwrap().0)).collect();
    INTRO.to_string() + &l.iter().map(|(k, id)| format!("{k} {id}\n")).collect::<String>() + &if how.is_empty() { how } else { format!("\nHow to ask:\n{how}") }
}
fn note(v: &Vault) -> Option<&Item> {
    v.items.iter().filter(|i| i.deleted.is_none() && is_note(i)).min_by(|a, b| a.id.cmp(&b.id))
}
/// What was chosen closest to it: for the item itself, else for the nearest folder above it. In doubt, the one that asks more.
fn nearest(found: impl Iterator<Item = (usize, Mode)>) -> Mode {
    found.fold(None, |a: Option<(usize, Mode)>, b| match a { Some(a) if a.0 > b.0 || (a.0 == b.0 && a.1 <= b.1) => Some(a), _ => Some(b) }).map_or(Mode::Hello, |x| x.1)
}
fn above<'a>(v: &'a Vault, places: &'a [Side], m: &'a Modes, acc: &'a str, at: Vec<&'a str>) -> impl Iterator<Item = (usize, Mode)> + 'a {
    places.iter().filter(move |s| s.acc == acc && s.kind != "item").filter_map(move |s| {
        let mode = *m.get(&(s.kind.clone(), s.place.clone()))?;
        let top = v.places.iter().find(|p| p.id == s.place && p.kind == s.kind)?;
        v.places.iter().any(|p| at.contains(&p.id.as_str()) && p.kind == top.kind && p.owner == top.owner && within(&p.path, &top.path)).then_some((top.path.len(), mode))
    })
}
/// How to ask about one item.
pub(super) fn mode_of(v: &Vault, acc: &str, places: &[Side], item: &str) -> Mode {
    let m = note(v).map(|n| modes(n.personal_note().unwrap_or_default())).unwrap_or_default();
    let Some(i) = v.items.iter().find(|i| i.id == item) else { return Mode::Hello };
    let own = places.iter().any(|s| s.acc == acc && s.kind == "item" && s.place == item).then(|| m.get(&("item".into(), item.into())).map(|m| (usize::MAX, *m))).flatten();
    nearest(own.into_iter().chain(above(v, places, &m, acc, i.folder.iter().chain(&i.cols).map(|s| s.as_str()).collect())))
}
/// How to ask about something on the list, for the settings.
fn mode_for(v: &Vault, places: &[Side], s: &Side) -> Mode {
    if s.kind == "item" { return mode_of(v, &s.acc, places, &s.place) }
    let m = note(v).map(|n| modes(n.personal_note().unwrap_or_default())).unwrap_or_default();
    let r = nearest(above(v, places, &m, &s.acc, vec![s.place.as_str()])); r
}
/// What this computer changed since `base`, done to what the vault has now.
fn merge(base: &List, here: &List, vault: &List) -> List {
    vault.iter().filter(|x| here.contains(*x) || !base.contains(*x)).chain(here.difference(base)).cloned().collect()
}

impl Agents {
    /// The list with how to ask about each. Nothing for a locked vault.
    pub(super) fn how(&self, core: &Arc<Core>) -> Vec<Value> {
        let places = self.saved.lock().unwrap().places.clone();
        places.iter().map(|s| { let m = core.peek(&s.acc, |v| Ok(mode_for(v, &places, s))).ok(); json!({ "acc": s.acc, "kind": s.kind, "place": s.place, "ask": m }) }).collect()
    }
    /// Every item agents can reach, with how it asks. Nothing for a locked vault.
    pub(super) fn reach(&self, core: &Arc<Core>) -> Vec<Value> {
        let places = self.saved.lock().unwrap().places.clone();
        let mut accs: Vec<&str> = places.iter().map(|s| s.acc.as_str()).collect();
        accs.sort();
        accs.dedup();
        accs.into_iter().filter_map(|a| core.peek(a, |v| Ok(visible(v, a, &places).into_iter().filter_map(|i| {
            let about = i.for_agents()?;
            Some(json!({ "acc": a, "item": i.id, "ask": mode_of(v, a, &places, &i.id), "own": places.iter().any(|s| s.acc == a && s.kind == "item" && s.place == i.id), "usable": about["note"].is_null() }))
        }).collect::<Vec<_>>())).ok()).flatten().collect()
    }
    /// Changes how to ask about several at once. Asking less takes Windows Hello, so that an agent can't do it.
    /// An item that is only shared through its folder gets an entry of its own.
    pub fn ask(&self, core: &Arc<Core>, sides: &[Side], to: Mode) -> Result<()> {
        let places = self.saved.lock().unwrap().places.clone();
        let mut by: std::collections::BTreeMap<&str, Vec<&Side>> = Default::default();
        for s in sides { let l = by.entry(&s.acc).or_default(); if !l.contains(&s) { l.push(s) } }
        let mut less = false;
        for (acc, l) in &by {
            if !core.writable().iter().any(|a| a == acc) { return Err("This vault is read-only here, so this can't be changed. Open it with rbw first.".into()) }
            less |= core.peek(acc, |v| {
                let seen: BTreeSet<&str> = visible(v, acc, &places).into_iter().map(|i| i.id.as_str()).collect();
                let mut less = false;
                for s in l {
                    if !places.contains(s) && !(s.kind == "item" && seen.contains(s.place.as_str())) { return Err("That isn't shared with agents.".into()) }
                    less |= to > if s.kind == "item" { mode_of(v, acc, &places, &s.place) } else { mode_for(v, &places, s) };
                }
                // before anything changes
                let old = note(v).map(|n| n.personal_note().unwrap_or_default().to_string()).unwrap_or_default();
                let (mut all, mut m) = (read(&old), modes(&old));
                for s in l { let k = (s.kind.clone(), s.place.clone()); all.insert(k.clone()); m.insert(k, to); }
                if write(&all, &m).len() > LONGEST { return Err("That is too long a list to save in Bitwarden. Choose whole folders instead of single items.".into()) }
                Ok(less)
            })?;
        }
        if less && !hello(*self.hwnd.lock().unwrap(), if to == Mode::Quiet { "Let agents use these keys without asking you" } else { "Let agents use these keys with one click from you" })? {
            return Err("You didn't confirm this with Windows Hello, so nothing changed.".into());
        }
        {
            let mut s = self.saved.lock().unwrap();
            let new: Vec<Side> = by.values().flatten().filter(|x| !s.places.contains(x)).map(|x| (*x).clone()).collect();
            if !new.is_empty() { s.places.extend(new); self.save(&s)?; }
        }
        for (acc, l) in &by {
            let keys: Vec<(String, String)> = l.iter().map(|s| (s.kind.clone(), s.place.clone())).collect();
            let listed = |v: &Vault| note(v).filter(|i| { let r = read(i.personal_note().unwrap_or_default()); keys.iter().all(|k| r.contains(k)) }).cloned();
            if !core.peek(acc, |v| Ok(listed(v).is_some()))? { self.look(acc) }
            // it may have been shared a moment ago, and still be on its way to Bitwarden
            for _ in 0..40 {
                if core.peek(acc, |v| Ok(listed(v).is_some()))? { break }
                thread::sleep(Duration::from_millis(200));
            }
            let op = core.peek(acc, |v| {
                let i = listed(v).ok_or("This list isn't saved in Bitwarden yet. Sync, then try again.")?;
                let text = i.personal_note().unwrap_or_default();
                let mut m = modes(text);
                for k in &keys { m.insert(k.clone(), to); }
                let (folder, fav) = i.place();
                Ok(json!({ "op": "edit", "id": i.id, "revision": i.rev, "set": { "/notes": write(&read(text), &m) }, "history": [], "folder": folder, "favorite": fav }))
            })?;
            let c = core.change(acc, &json!([op]))?;
            core.tell(crate::News { text: None, acc: Some(acc.to_string()), vault: Some(c.vault), pair: true });
            if let Some(e) = c.error { return Err(e) }
        }
        Ok(())
    }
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
        let Ok(note) = core.peek(acc, |v| Ok(note(v).map(|i| (i.id.clone(), i.rev.clone(), i.place(), read(i.personal_note().unwrap_or_default()), modes(i.personal_note().unwrap_or_default()))))) else { return };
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
            let text = write(&all, &note.as_ref().map(|n| n.4.clone()).unwrap_or_default());
            if text.len() > LONGEST { return Err("The list is too long to save in Bitwarden. Share folders instead of single items.".into()) }
            let op = match &note {
                None => json!({ "op": "create", "ref": "0", "folder": null, "org": null, "cols": [], "item": { "type": 2, "name": NOTE, "notes": text, "secureNote": { "type": 0 } } }),
                Some((id, rev, (folder, fav), _, _)) => json!({ "op": "edit", "id": id, "revision": rev, "set": { "/notes": text }, "history": [], "folder": folder, "favorite": fav }),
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
    fn the_closest_choice_counts_and_asking_wins_a_tie() {
        use Mode::*;
        assert_eq!(nearest([].into_iter()), Hello);
        assert_eq!(nearest([(3, Quiet)].into_iter()), Quiet);
        for x in [vec![(3, Quiet), (9, Click)], vec![(9, Click), (3, Quiet)], vec![(9, Quiet), (9, Click)], vec![(9, Click), (9, Quiet)]] { assert_eq!(nearest(x.into_iter()), Click) }
        assert_eq!(nearest([(3, Quiet), (usize::MAX, Hello)].into_iter()), Hello);
    }
    #[test]
    fn the_note_holds_the_list_and_ignores_the_rest() {
        let a: List = [("folder", "1-a"), ("item", "2"), ("col", "3")].map(|x| (x.0.to_string(), x.1.to_string())).into();
        assert_eq!(read(&write(&a, &Modes::new())), a);
        let m: Modes = [(("folder".to_string(), "1-a".to_string()), Mode::Quiet), (("item".to_string(), "2".to_string()), Mode::Hello), (("item".to_string(), "gone".to_string()), Mode::Quiet)].into();
        let t = write(&a, &m);
        assert_eq!(read(&t), a);
        assert_eq!(modes(&t), m.into_iter().filter(|x| x.0.1 != "gone").collect());
        assert_eq!(modes("no-asking everything\nno-asking item ../x\nno-asking\nquiet item 2"), Modes::new());
        assert_eq!(read("item\nitem a b\nitem ../x\nrule 5\n  item 7\r\n"), [("item".to_string(), "7".to_string())].into());
    }
}

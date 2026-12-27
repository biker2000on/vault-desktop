//! Keeps a folder or collection in one vault the same as one in another vault.
//!
//! `plan` decides what to do and changes nothing. `run` does it through the same checked changes the window uses, then
//! looks at both vaults again: two copies only count as matched once they have been read back and are equal.
//! The file on disk holds ids, dates and hashed folder names. No names, no contents.
use crate::{engine::Result, vault::{wipe, Item, Vault}, Core};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeSet, HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::Mutex, time::{SystemTime, UNIX_EPOCH}};

/// This many deletions at once wait for a person.
const MANY: usize = 5;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Side {
    pub acc: String,
    /// `folder` or `col`, and for agents also `item`: a single item, wherever it is.
    pub kind: String,
    /// Empty for a folder that is still to be made, in a preview.
    pub place: String,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
struct Link {
    ids: [String; 2],
    /// Each copy's revision when they last matched.
    revs: [String; 2],
    /// Which subfolder they were in then.
    at: String,
    /// One copy was moved out of its folder, so both are left alone until it is moved back.
    #[serde(default)]
    apart: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Pair {
    pub id: String,
    pub sides: [Side; 2],
    #[serde(default)]
    links: Vec<Link>,
    /// Seconds since 1970.
    #[serde(default)]
    last: u64,
    #[serde(default)]
    problem: Option<String>,
    /// Deletions that wait for a person.
    #[serde(default)]
    waiting: usize,
}
/// What the window is told about a pair.
#[derive(Serialize)]
pub struct Shown {
    id: String,
    sides: [Side; 2],
    items: usize,
    last: u64,
    problem: Option<String>,
    waiting: usize,
}
impl Pair {
    fn shown(&self) -> Shown {
        Shown { id: self.id.clone(), sides: self.sides.clone(), items: self.links.iter().filter(|l| !l.apart).count(), last: self.last, problem: self.problem.clone(), waiting: self.waiting }
    }
}
/// Numbers for the window. In pairs, the first is what arrives in the first side.
#[derive(Default, Serialize)]
pub struct Report {
    copied: [usize; 2],
    updated: [usize; 2],
    moved: [usize; 2],
    trashed: [usize; 2],
    matched: usize,
    /// Changed on both sides, so the newer one is kept.
    clashes: Vec<String>,
    /// Can't be read in full or changed here.
    skipped: usize,
    /// Copied without their attached files.
    files: usize,
    waiting: usize,
    problem: Option<String>,
}

/// One side while planning: its items, and where the folder is.
pub struct Where<'a> {
    vault: &'a Vault,
    /// Folder or collection ids, and their path below the one being synced.
    places: Vec<(String, String)>,
    root: String,
    org: Option<String>,
    is_col: bool,
    read_only: bool,
}
impl<'a> Where<'a> {
    fn new(vault: &'a Vault, s: &Side) -> Result<Self> {
        let is_col = s.kind == "col";
        if s.place.is_empty() {
            return Ok(Self { vault, places: vec![], root: String::new(), org: None, is_col, read_only: false });
        }
        let top = vault.places.iter().find(|p| p.id == s.place && p.kind == s.kind).ok_or("One of the two folders no longer exists, so nothing was synced.")?;
        let below = |path: &str| if path == top.path { Some(String::new()) } else { path.strip_prefix(&top.path)?.strip_prefix('/').map(str::to_string) };
        // the chosen one first, in case another has the same name
        let mut places = vec![(top.id.clone(), String::new())];
        places.extend(vault.places.iter().filter(|p| p.id != top.id && p.kind == s.kind && p.owner == top.owner).filter_map(|p| Some((p.id.clone(), below(&p.path)?))));
        Ok(Self { vault, places, root: top.path.clone(), org: top.owner.clone(), is_col, read_only: top.read_only })
    }
    /// The subfolder an item is in, or nothing when it is outside the folder or in the trash.
    fn rel(&self, i: &Item) -> Option<&str> {
        if i.deleted.is_some() {
            return None;
        }
        let at = |id: &String| self.places.iter().find(|p| p.0 == *id).map(|p| p.1.as_str());
        if self.is_col { i.cols.iter().find_map(at) } else { i.folder.as_ref().and_then(at) }
    }
    fn get(&self, id: &str) -> Option<&'a Item> {
        self.vault.items.iter().find(|i| i.id == id)
    }
}

/// In every list, the first position is what comes from the first side.
#[derive(Default, Debug)]
struct Plan {
    copy: [Vec<(String, String)>; 2],
    /// Source, then the copy to bring up to date.
    update: [Vec<(String, String)>; 2],
    /// The copy to move, and the subfolder it goes to.
    shift: [Vec<(String, String)>; 2],
    /// Copies whose other half was deleted.
    trash: [Vec<String>; 2],
    /// Of those, the ones whose other half is gone without having been in the trash. That can also mean lost access.
    vanished: usize,
    links: Vec<Link>,
    matched: usize,
    clashes: Vec<String>,
    skipped: usize,
    files: usize,
}
fn hash(rel: &str) -> String {
    Sha256::digest(rel).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn plan(sides: [&Where; 2], links: &[Link]) -> Plan {
    let mut p = Plan::default();
    let update = |p: &mut Plan, x: &Item, y: &Item, d: usize| {
        let (from, to) = if d == 0 { (x, y) } else { (y, x) };
        if to.edit { p.update[d].push((from.id.clone(), to.id.clone())) } else { p.skipped += 1 }
    };
    let newer = |x: &Item, y: &Item| usize::from(y.rev > x.rev);
    let mut done: [HashSet<&str>; 2] = Default::default();
    for l in links {
        let i = [0, 1].map(|n| sides[n].get(&l.ids[n]));
        let rel = [0, 1].map(|n| i[n].and_then(|i| sides[n].rel(i)));
        let mut l = l.clone();
        match (i, rel) {
            ([Some(x), Some(y)], [Some(a), Some(b)]) => {
                l.apart = false;
                if x.fixed.is_some() || y.fixed.is_some() {
                    p.skipped += 1;
                } else if x.in_step(y) {
                    if a == b {
                        l.revs = [x.rev.clone(), y.rev.clone()];
                        l.at = hash(a);
                    }
                    p.matched += 1;
                } else {
                    let changed = [x.rev != l.revs[0], y.rev != l.revs[1]];
                    let d = match changed { [true, false] => 0, [false, true] => 1, _ => newer(x, y) };
                    if changed == [true, true] { p.clashes.push(x.name.clone()) }
                    update(&mut p, x, y, d);
                }
                if a != b {
                    // the one that is not where it was
                    let d = usize::from(hash(a) == l.at);
                    let (to, at) = if d == 0 { (y, a) } else { (x, b) };
                    p.shift[d].push((to.id.clone(), at.to_string()));
                }
                p.links.push(l);
            }
            (_, [None, None]) => {}
            (_, _) => {
                let here = usize::from(rel[0].is_none());
                let (Some(have), Some(at)) = (i[here], rel[here]) else { continue };
                if i[1 - here].is_some_and(|o| o.deleted.is_none()) || l.apart {
                    l.apart = true;
                    p.links.push(l);
                } else if have.fixed.is_some() || !have.edit {
                    p.skipped += 1;
                    p.links.push(l);
                } else if have.rev != l.revs[here] {
                    // changed after the other copy was deleted, so somebody still wants it
                    p.copy[here].push((have.id.clone(), at.to_string()));
                    p.files += usize::from(have.files > 0);
                    done[here].insert(&have.id);
                    continue;
                } else {
                    p.trash[1 - here].push(have.id.clone());
                    p.vanished += usize::from(i[1 - here].is_none());
                    p.links.push(l);
                }
            }
        }
    }
    let kept = p.links.clone();
    let mut free = [0, 1].map(|n| -> Vec<(&Item, &str)> {
        // an item both people can reach is the same item, not two copies
        sides[n].vault.items.iter().filter(|i| !kept.iter().any(|l| l.ids[n] == i.id) && !done[n].contains(i.id.as_str()) && sides[1 - n].get(&i.id).is_none()).filter_map(|i| Some((i, sides[n].rel(i)?))).collect()
    });
    for f in &mut free {
        let all = f.len();
        f.retain(|(i, _)| i.fixed.is_none());
        p.skipped += all - f.len();
    }
    let [first, mut second] = free;
    let mut alone = vec![];
    for exact in [true, false] {
        let from = if exact { first.clone() } else { std::mem::take(&mut alone) };
        for (x, a) in from {
            let hit = second.iter().position(|(y, _)| if exact { x.in_step(y) } else { x.looks_like(y) });
            let Some(n) = hit else { alone.push((x, a)); continue };
            let (y, b) = second.remove(n);
            let mut l = Link { ids: [x.id.clone(), y.id.clone()], ..Default::default() };
            if exact {
                p.matched += 1;
                if a == b { l.revs = [x.rev.clone(), y.rev.clone()]; l.at = hash(a) }
            } else {
                p.clashes.push(x.name.clone());
                update(&mut p, x, y, newer(x, y));
            }
            if a != b {
                let d = newer(x, y);
                let (to, at) = if d == 0 { (y, a) } else { (x, b) };
                p.shift[d].push((to.id.clone(), at.to_string()));
            }
            p.links.push(l);
        }
    }
    for (d, list) in [alone, second].into_iter().enumerate() {
        for (i, at) in list {
            p.files += usize::from(i.files > 0);
            p.copy[d].push((i.id.clone(), at.to_string()));
        }
    }
    p
}
impl Plan {
    fn report(&self) -> Report {
        // plans say where a change comes from, people want to know where it arrives
        let into = |l: [usize; 2]| [l[1], l[0]];
        Report {
            copied: into([self.copy[0].len(), self.copy[1].len()]), updated: into([self.update[0].len(), self.update[1].len()]), moved: into([self.shift[0].len(), self.shift[1].len()]),
            trashed: into([self.trash[0].len(), self.trash[1].len()]), matched: self.matched, clashes: self.clashes.clone(), skipped: self.skipped, files: self.files, waiting: 0, problem: None,
        }
    }
}

/// Every new link and every changed one is checked against both vaults as they are now.
fn settle(sides: [&Where; 2], links: &mut Vec<Link>) -> usize {
    let mut off = 0;
    links.retain_mut(|l| {
        let i = [0, 1].map(|n| sides[n].get(&l.ids[n]));
        let rel = [0, 1].map(|n| i[n].and_then(|i| sides[n].rel(i)));
        match (i, rel) {
            ([Some(x), Some(y)], [Some(a), Some(b)]) => {
                if x.in_step(y) && a == b {
                    l.revs = [x.rev.clone(), y.rev.clone()];
                    l.at = hash(a);
                } else if x.fixed.is_none() && y.fixed.is_none() && x.edit && y.edit {
                    off += 1;
                }
                true
            }
            (_, [None, None]) => false,
            _ => true,
        }
    });
    off
}

pub struct Pairs {
    file: PathBuf,
    list: Mutex<Vec<Pair>>,
    /// One at a time, so two runs can't copy the same item twice.
    one: Mutex<()>,
}
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
impl Pairs {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("folder-sync.json");
        let list = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { file, list: Mutex::new(list), one: Mutex::default() }
    }
    /// Saves first, so what is in memory is never ahead of the disk.
    fn change<T>(&self, f: impl FnOnce(&mut Vec<Pair>) -> T) -> Result<T> {
        let mut list = self.list.lock().unwrap();
        let mut next = list.clone();
        let out = f(&mut next);
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(self.file.parent().unwrap())?;
            let part = self.file.with_extension("part");
            fs::write(&part, serde_json::to_vec(&next)?)?;
            fs::rename(part, &self.file)
        };
        write().map_err(|e| format!("Could not save the folder sync list: {e}"))?;
        *list = next;
        Ok(out)
    }
    pub fn shown(&self) -> Vec<Shown> {
        self.list.lock().unwrap().iter().map(Pair::shown).collect()
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        let _one = self.one.lock().unwrap();
        self.change(|l| l.retain(|p| p.id != id))
    }
    pub fn forget(&self, acc: &str) -> Result<()> {
        let _one = self.one.lock().unwrap();
        self.change(|l| l.retain(|p| p.sides.iter().all(|s| s.acc != acc)))
    }
}

impl Core {
    fn both<T>(&self, sides: &[Side; 2], f: impl FnOnce([&Where; 2]) -> Result<T>) -> Result<T> {
        let slots = self.slots.lock().unwrap();
        let open = |s: &Side| slots.get(&s.acc).and_then(|x| x.open.as_ref()).map(|o| &o.vault).ok_or("Both vaults have to be unlocked.");
        f([&Where::new(open(&sides[0])?, &sides[0])?, &Where::new(open(&sides[1])?, &sides[1])?])
    }
    fn can_pair(&self, sides: &[Side; 2]) -> Result<()> {
        if sides[0].acc == sides[1].acc {
            return Err("Choose a folder in another vault.".into());
        }
        let ok = self.writable();
        if let Some(s) = sides.iter().find(|s| !ok.contains(&s.acc)) {
            return Err(format!("{} is read-only through bw. Switch it to rbw in Settings to sync folders.", self.account(&s.acc)?.name));
        }
        self.both(sides, |w| {
            if w.iter().any(|w| w.read_only) {
                return Err("You can only view one of the two, so changes could not be saved there.".into());
            }
            // the same item reached through two pairs of the same vaults would be copied over and over
            for p in self.pairs.list.lock().unwrap().iter() {
                for (n, s) in sides.iter().enumerate() {
                    let Some(m) = p.sides.iter().position(|x| x.acc == s.acc && x.kind == s.kind) else { continue };
                    if p.sides[1 - m].acc != sides[1 - n].acc || s.place.is_empty() { continue }
                    let inside = w[n].places.iter().any(|x| x.0 == p.sides[m].place) || Where::new(w[n].vault, &p.sides[m]).is_ok_and(|o| o.places.iter().any(|x| x.0 == s.place));
                    if inside {
                        return Err(format!("{} already syncs with that vault, or is inside a folder that does.", w[n].root));
                    }
                }
            }
            Ok(())
        })
    }
    pub fn pair_preview(&self, sides: &[Side; 2]) -> Result<Report> {
        self.can_pair(sides)?;
        self.both(sides, |w| Ok(plan(w, &[]).report()))
    }
    pub fn pair_add(&self, sides: [Side; 2]) -> Result<String> {
        if sides.iter().any(|s| s.place.is_empty()) {
            return Err("Choose a folder first.".into());
        }
        self.can_pair(&sides)?;
        let id = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()).to_string();
        self.pairs.change(|l| l.push(Pair { id: id.clone(), sides, links: vec![], last: 0, problem: None, waiting: 0 }))?;
        Ok(id)
    }
    /// `sure` lets a large number of deletions through.
    pub fn pair_run(&self, id: &str, sure: bool) -> Result<Report> {
        let _one = self.pairs.one.lock().unwrap();
        let pair = self.pairs.list.lock().unwrap().iter().find(|p| p.id == id).cloned().ok_or("Those folders are no longer synced.")?;
        let mut links = pair.links.clone();
        let done = self.pair_work(&pair.sides, &mut links, sure);
        let (problem, waiting) = match &done { Ok(r) => (r.problem.clone(), r.waiting), Err(e) => (Some(e.clone()), pair.waiting) };
        self.pairs.change(|l| if let Some(p) = l.iter_mut().find(|p| p.id == id) {
            // even after a failure, because some of it may have been done
            p.links = links;
            if problem.is_none() { p.last = now() }
            p.problem = problem;
            p.waiting = waiting;
        })?;
        done
    }
    fn pair_work(&self, sides: &[Side; 2], links: &mut Vec<Link>, sure: bool) -> Result<Report> {
        let ok = self.writable();
        if !sides.iter().all(|s| ok.contains(&s.acc)) {
            return Err("One of the vaults is read-only through bw. Switch it to rbw in Settings.".into());
        }
        let mut p = self.both(sides, |w| Ok(plan(w, links)))?;
        if p.trash.iter().any(|t| !t.is_empty()) || p.copy.iter().any(|c| !c.is_empty()) {
            // An old copy of a vault could make doubles, or delete something that is still wanted.
            for s in sides {
                let vault = self.sync(&s.acc)?;
                self.tell(crate::News { text: None, acc: Some(s.acc.clone()), vault: Some(vault), pair: true });
            }
            p = self.both(sides, |w| Ok(plan(w, links)))?;
        }
        let mut r = p.report();
        *links = std::mem::take(&mut p.links);
        let gone = p.trash[0].len() + p.trash[1].len();
        if (gone >= MANY || p.vanished > 0) && !sure {
            p.trash = Default::default();
            r.trashed = [0, 0];
            r.waiting = gone;
        }
        for d in 0..2 {
            // a failure in one direction does not stop the other
            if let Err(e) = self.pair_send(sides, d, &p, links) {
                r.problem.get_or_insert(e);
            }
        }
        let off = self.both(sides, |w| Ok(settle(w, links)))?;
        if off > 0 && r.problem.is_none() {
            r.problem = Some(format!("{off} {} did not match after syncing. Nothing was deleted.", if off == 1 { "item" } else { "items" }));
        }
        Ok(r)
    }
    /// Carries out everything that comes from side `d` and lands in the other one.
    fn pair_send(&self, sides: &[Side; 2], d: usize, p: &Plan, links: &mut Vec<Link>) -> Result<()> {
        let (from, to) = (&sides[d], &sides[1 - d]);
        if p.copy[d].is_empty() && p.update[d].is_empty() && p.shift[d].is_empty() && p.trash[d].is_empty() {
            return Ok(());
        }
        let told = |ops: Value| -> Result<_> {
            let mut ops = ops;
            let c = self.change(&to.acc, &ops);
            wipe(&mut ops);
            let c = c?;
            self.tell(crate::News { text: None, acc: Some(to.acc.clone()), vault: Some(c.vault), pair: true });
            Ok((c.made, c.error))
        };
        let (mut places, root, org) = self.both(sides, |w| { let w = w[1 - d]; Ok((w.places.iter().rev().map(|p| (p.1.clone(), p.0.clone())).collect::<HashMap<_, _>>(), w.root.clone(), w.org.clone())) })?;
        let missing: BTreeSet<&String> = p.copy[d].iter().chain(&p.shift[d]).map(|x| &x.1).filter(|r| !places.contains_key(*r)).collect();
        if !missing.is_empty() {
            let ops: Vec<_> = missing.iter().map(|r| { let path = format!("{root}/{r}"); if to.kind == "col" { json!({ "op": "addCollection", "ref": r, "org": org, "path": path, "like": to.place }) } else { json!({ "op": "addFolder", "ref": r, "path": path }) } }).collect();
            let (made, error) = told(ops.into())?;
            if let Some(e) = error { return Err(e) }
            places.extend(made);
        }
        let place = |rel: &str| places.get(rel).cloned().ok_or("A subfolder could not be created.");
        let ids: Vec<String> = p.copy[d].iter().chain(&p.update[d]).map(|x| x.0.clone()).collect();
        let mut whole = if ids.is_empty() { vec![] } else { self.export(&from.acc, &ids)? }.into_iter();
        let mut ops = vec![];
        for (n, (_, rel)) in p.copy[d].iter().enumerate() {
            let mut item = whole.next().ok_or("An item could not be read.")?;
            item["favorite"] = false.into(); // a personal mark, not part of the item
            let at = place(rel)?;
            ops.push(if to.kind == "col" { json!({ "op": "create", "ref": n.to_string(), "item": item, "folder": null, "org": org, "cols": [at] }) } else { json!({ "op": "create", "ref": n.to_string(), "item": item, "folder": at, "org": null, "cols": [] }) });
        }
        let (revs, now_in) = self.both(sides, |w| {
            let w = w[1 - d];
            let revs: HashMap<String, String> = p.update[d].iter().filter_map(|u| Some((u.1.clone(), w.get(&u.1)?.rev.clone()))).collect();
            // the collections inside the synced one that an item leaves when it moves
            let now_in: HashMap<String, Vec<String>> = p.shift[d].iter().filter_map(|s| Some((s.0.clone(), w.get(&s.0)?.cols.iter().filter(|c| w.places.iter().any(|x| x.0 == **c)).cloned().collect()))).collect();
            Ok((revs, now_in))
        })?;
        for (_, id) in &p.update[d] {
            ops.push(json!({ "op": "replace", "id": id, "revision": revs.get(id), "item": whole.next().ok_or("An item could not be read.")? }));
        }
        for (id, rel) in &p.shift[d] {
            let at = place(rel)?;
            ops.push(if to.kind == "col" { json!({ "op": "collections", "org": org, "ids": [id], "add": [at], "remove": now_in.get(id).into_iter().flatten().filter(|c| **c != at).collect::<Vec<_>>() }) } else { json!({ "op": "move", "ids": [id], "folder": at }) });
        }
        if !p.trash[d].is_empty() {
            ops.push(json!({ "op": "trash", "ids": p.trash[d] }));
        }
        let (made, error) = told(ops.into())?;
        for (n, (id, _)) in p.copy[d].iter().enumerate() {
            if let Some(new) = made.get(&n.to_string()) {
                links.push(Link { ids: if d == 0 { [id.clone(), new.clone()] } else { [new.clone(), id.clone()] }, ..Default::default() });
            }
        }
        error.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Raw;

    type I = (&'static str, &'static str, &'static str, Option<&'static str>, &'static str);
    /// id, name, password, folder (or none), revision. A folder of "trash" means deleted.
    fn vault(items: &[I]) -> Vault {
        let folders = ["w", "w/sub", "other"].map(|p| json!({ "id": p, "name": p })).to_vec();
        let items = items.iter().map(|(id, name, pw, f, rev)| json!({ "id": id, "type": 1, "name": name, "folderId": f.filter(|f| *f != "trash"), "deletedDate": (*f == Some("trash")).then_some("2026-01-01"), "revisionDate": rev, "login": { "username": "me", "password": pw } })).collect();
        Vault::read(Raw { items, folders, ..Default::default() }).0
    }
    fn go(a: &[I], b: &[I], links: &[Link]) -> Plan {
        let (a, b, s) = (vault(a), vault(b), Side { acc: "x".into(), kind: "folder".into(), place: "w".into() });
        plan([&Where::new(&a, &s).unwrap(), &Where::new(&b, &s).unwrap()], links)
    }
    fn link(a: &str, b: &str) -> Link {
        Link { ids: [a.into(), b.into()], revs: ["1".into(), "1".into()], at: hash(""), apart: false }
    }
    fn ids(a: &str, b: &str) -> Vec<(String, String)> {
        vec![(a.into(), b.into())]
    }

    #[test]
    fn first_time_matches_what_is_there_and_copies_the_rest_both_ways() {
        let p = go(&[("a1", "Mail", "p", Some("w"), "1"), ("a2", "VPN", "old", Some("w"), "1"), ("a3", "Only A", "p", Some("w/sub"), "1"), ("a4", "Private", "p", Some("other"), "1")],
            &[("b1", "Mail", "p", Some("w"), "5"), ("b2", "vpn", "new", Some("w"), "2"), ("b3", "Only B", "p", Some("w"), "1")], &[]);
        assert_eq!((p.matched, &p.clashes[..]), (1, &["VPN".to_string()][..]));
        assert_eq!(p.update, [vec![], ids("b2", "a2")]);
        assert_eq!(p.copy, [ids("a3", "sub"), ids("b3", "")]);
        assert_eq!(p.trash, [Vec::<String>::new(), vec![]]);
    }
    #[test]
    fn a_change_goes_to_the_side_that_did_not_change_and_the_newer_wins_when_both_did() {
        let a = |rev| [("a", "Mail", "from-a", Some("w"), rev)];
        let b = |rev| [("b", "Mail", "from-b", Some("w"), rev)];
        assert_eq!(go(&a("2"), &b("1"), &[link("a", "b")]).update, [ids("a", "b"), vec![]]);
        assert_eq!(go(&a("1"), &b("2"), &[link("a", "b")]).update, [vec![], ids("b", "a")]);
        let both = go(&a("3"), &b("2"), &[link("a", "b")]);
        assert_eq!((both.update, both.clashes.len()), ([ids("a", "b"), vec![]], 1));
    }
    #[test]
    fn deleting_one_copy_trashes_the_other_unless_it_was_edited_since() {
        let b = |rev| [("b", "Mail", "p", Some("w"), rev)];
        for a in [&[][..], &[("a", "Mail", "p", Some("trash"), "1")][..]] {
            let p = go(a, &b("1"), &[link("a", "b")]);
            assert_eq!((&p.trash[0], &p.trash[1], p.vanished), (&vec!["b".to_string()], &vec![], usize::from(a.is_empty())));
            let p = go(a, &b("2"), &[link("a", "b")]);
            assert_eq!((p.trash[0].len(), &p.copy[1], p.links.len()), (0, &ids("b", ""), 0));
        }
    }
    #[test]
    fn moving_a_copy_out_leaves_both_alone_even_if_it_is_deleted_later() {
        let b = [("b", "Mail", "p", Some("w"), "1")];
        let nothing = |p: &Plan| p.trash.iter().all(Vec::is_empty) && p.copy.iter().all(Vec::is_empty) && p.update.iter().all(Vec::is_empty);
        let p = go(&[("a", "Mail", "changed", Some("other"), "9")], &b, &[link("a", "b")]);
        assert!(nothing(&p) && p.links[0].apart);
        let later = go(&[], &b, &p.links);
        assert!(nothing(&later) && later.links.len() == 1);
        let back = go(&[("a", "Mail", "changed", Some("w"), "9")], &b, &p.links);
        assert_eq!(back.update, [ids("a", "b"), vec![]]);
    }
    #[test]
    fn moving_to_a_subfolder_follows_the_one_that_moved() {
        let p = go(&[("a", "Mail", "p", Some("w"), "1")], &[("b", "Mail", "p", Some("w/sub"), "1")], &[link("a", "b")]);
        assert_eq!(p.shift, [vec![], ids("a", "sub")]);
        let p = go(&[("a", "Mail", "p", Some("w/sub"), "1")], &[("b", "Mail", "p", Some("w"), "1")], &[link("a", "b")]);
        assert_eq!(p.shift, [ids("b", "sub"), vec![]]);
    }
    #[test]
    fn a_missing_folder_is_an_error_not_a_reason_to_delete() {
        assert!(Where::new(&vault(&[]), &Side { acc: "x".into(), kind: "folder".into(), place: "gone".into() }).is_err());
    }
    #[test]
    fn nothing_to_do_twice() {
        let (a, b) = ([("a", "Mail", "p", Some("w/sub"), "7")], [("b", "Mail", "p", Some("w/sub"), "8")]);
        let p = go(&a, &b, &[]);
        let q = go(&a, &b, &p.links);
        assert_eq!((q.matched, q.copy[0].len() + q.copy[1].len() + q.update[0].len() + q.update[1].len() + q.shift[0].len() + q.shift[1].len()), (1, 0));
    }
}

//! Many `.env` files at once: `move` saves their keys and writes every `fnox.toml` after one yes, and `clean` takes the
//! keys out of the files after another. Nothing is taken out that the vault doesn't hold at that moment.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike};

/// Below this, the same value somewhere in the vault can be chance.
const SURE: usize = 8;

/// An old copy of a file, which no program reads.
fn is_copy(p: &Path) -> bool {
    let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    [".bak", ".old", ".orig", ".backup", "~"].iter().any(|w| n.contains(w))
}
/// What sets a file apart from the plain `.env` beside it, usable as the name of a fnox profile.
fn label(p: &Path) -> Option<String> {
    let n = p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let l = n.strip_prefix(".env").unwrap_or(n.strip_suffix(".env").unwrap_or(&n)).trim_matches('.');
    let l: String = l.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    (!l.is_empty()).then_some(l)
}
/// Where a file is, short but clear: `shop`, or `shop/api` when the folder's own name says little.
fn place(p: &Path) -> String {
    let up: Vec<String> = p.ancestors().skip(1).filter_map(|a| a.file_name()).map(|n| n.to_string_lossy().into_owned()).take(2).collect();
    match &up[..] {
        [a, b] if ["api", "app", "backend", "client", "config", "development", "docker", "frontend", "server", "src", "web"].contains(&a.to_lowercase().as_str()) => format!("{b}/{a}"),
        [a, ..] => a.clone(),
        [] => String::new(),
    }
}
/// The name that belongs to a password in the same file.
fn user<'a>(all: &'a [Found], name: &str) -> Option<&'a str> {
    let up = name.to_uppercase();
    ["PASSWORD", "PASSWD", "PASS", "PWD"].iter().filter_map(|w| up.rfind(w).map(|n| (n, w.len()))).next().and_then(|(n, len)| {
        ["USERNAME", "USER", "USER_NAME", "LOGIN"].iter().find_map(|u| {
            let want = format!("{}{u}{}", &up[..n], &up[n + len..]);
            all.iter().find(|f| f.skip.is_none() && f.name.eq_ignore_ascii_case(&want)).map(|f| f.value.as_str())
        })
    })
}
fn list(q: &Value) -> Result<Vec<(String, Vec<String>, String)>> {
    let l: Vec<_> = q["files"].as_array().into_iter().flatten().map(|f| (
        f["file"].as_str().unwrap_or_default().to_string(),
        f["names"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect(),
        f["folder"].as_str().unwrap_or_default().split('/').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("/"),
    )).collect();
    if l.is_empty() { return Err("Say which files.".into()) }
    let mut seen = BTreeSet::new();
    if let Some(d) = l.iter().find(|x| !seen.insert(x.0.to_lowercase())) { return Err(format!("{} is listed twice.", d.0)) }
    Ok(l)
}

// ---- fnox.toml
/// The reference in a secret that comes from us.
fn ours(i: &Item) -> Option<&str> {
    let t = i.as_table_like()?;
    (t.get("provider")?.as_str()? == common::PROVIDER).then_some(t.get("value")?.as_str()?)
}
fn quiet() -> Item {
    let mut t = Table::new();
    t.set_implicit(true);
    Item::Table(t)
}
fn bad() -> String { "The fnox.toml in that folder isn't valid.".into() }
/// Every reference to us, in any profile, by name.
fn refs(text: &str) -> Result<BTreeMap<String, Vec<String>>> {
    let d: DocumentMut = text.parse().map_err(|_| bad())?;
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add = |t: Option<&dyn TableLike>| for (n, i) in t.into_iter().flat_map(|t| t.iter()) { if let Some(r) = ours(i) { out.entry(n.into()).or_default().push(r.into()) } };
    add(d.get("secrets").and_then(Item::as_table_like));
    for (_, p) in d.get("profiles").and_then(Item::as_table_like).into_iter().flat_map(|t| t.iter()) { add(p.get("secrets").and_then(Item::as_table_like)) }
    Ok(out)
}
/// Adds references. A file beside another one gets a profile of its own, because both can use the same names.
/// Gives the profile, if there is one.
fn add_refs(d: &mut DocumentMut, label: Option<&str>, want: &[(&str, String)]) -> Result<Option<String>> {
    let fresh = d.as_table().is_empty();
    let top: BTreeMap<String, Option<String>> = d.get("secrets").and_then(Item::as_table_like).into_iter().flat_map(|t| t.iter()).map(|(n, i)| (n.to_string(), ours(i).map(String::from))).collect();
    let same = |n: &str, r: &str| top.get(n).map(|x| x.as_deref() == Some(r));
    let clash = want.iter().find(|(n, r)| same(n, r) == Some(false));
    let main = label.is_none() || clash.is_none() && (top.is_empty() || want.iter().any(|(n, r)| same(n, r) == Some(true)));
    if let Some((n, _)) = clash.filter(|_| main) { return Err(format!("its fnox.toml already has another {n}")) }
    // a project must not pick up keys from the folder above it, just as a .env file doesn't
    if fresh { d.insert("root", toml_edit::value(true)); }
    let part = if main { d.entry("secrets").or_insert(toml_edit::table()) } else {
        let p = d.entry("profiles").or_insert_with(quiet).as_table_like_mut().ok_or_else(bad)?;
        let p = p.entry(label.unwrap()).or_insert_with(quiet).as_table_like_mut().ok_or_else(bad)?;
        p.entry("secrets").or_insert(toml_edit::table())
    }.as_table_like_mut().ok_or_else(bad)?;
    for (n, r) in want {
        if !main && same(n, r) == Some(true) { continue }
        if let Some(i) = part.get(n) { if ours(i) == Some(r) { continue } return Err(format!("its fnox.toml already has another {n}")) }
        let mut t = InlineTable::new();
        t.insert("provider", common::PROVIDER.into());
        t.insert("value", r.as_str().into());
        t.insert("if_missing", "error".into());
        part.insert(n, toml_edit::value(t));
    }
    Ok(if main { None } else { label.map(String::from) })
}

// ---- taking keys out
fn without(text: &str, cut: &[Range<usize>]) -> String {
    let mut cut = cut.to_vec();
    cut.sort_by_key(|r| r.start);
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    for r in cut { out.push_str(&text[at..r.start]); at = r.end }
    out.push_str(&text[at..]);
    out
}
/// Names of keys in lines that are commented out. They are left alone, but still hold something.
fn asides(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.trim_start().strip_prefix('#')).flat_map(|l| dotenv(l.trim_start_matches(['#', ' ', '\t']))).filter(|(n, v)| Found::new(n.clone(), String::new(), v, None).likely()).map(|x| x.0).collect()
}

/// A file to clean, and its lines with keys the vault holds.
struct Dirty {
    s: Source,
    toml: BTreeMap<String, Vec<String>>,
    copy: bool,
    gone: Vec<(String, Vec<Range<usize>>)>,
    kept: Vec<(String, &'static str)>,
}

impl Call<'_> {
    /// Vaults a new key could go to.
    fn homes(&self) -> Result<Vec<String>> {
        let can = self.core.writable();
        let mut h: Vec<String> = self.agents().saved.lock().unwrap().places.iter().filter(|p| p.kind != "item").map(|p| p.acc.clone()).filter(|a| can.contains(a)).collect();
        h.sort();
        h.dedup();
        if h.is_empty() { return Err("No folder is shared with agents yet. The person can right-click a folder in Vault Desktop and choose \"Let agents use this\".".into()) }
        Ok(h)
    }
    fn locked(&self) -> Vec<String> {
        self.core.accounts.lock().unwrap().clone().into_iter().filter(|a| !self.core.is_open(&a.id)).map(|a| a.name).collect()
    }
    fn confirmed(&self, u: &Use, what: &str) -> Result<()> {
        let g = self.agents();
        if hello(*g.hwnd.lock().unwrap(), what)? { return Ok(()) }
        g.note(self, u, "declined");
        Err("The person did not confirm this with Windows Hello.".into())
    }

    pub(in crate::agents) fn move_all(&self, q: &Value) -> Result<Value> {
        let g = self.agents();
        let odd = || "The window gave an answer that can't be read.".to_string();
        let mut jobs: Vec<(Source, Vec<String>, String)> = vec![];
        for (file, names, folder) in list(q)? {
            let mut s = Source::open(&file).map_err(|e| format!("{file}: {e}"))?;
            if s.found.iter().any(|f| f.at.is_some()) { return Err(format!("{file}: Only .env files can be moved like this.")) }
            let l = label(&s.path).filter(|_| s.path.with_file_name(".env").exists() || s.path.with_file_name("fnox.toml").exists());
            for f in &mut s.found { f.title = format!("{} ({}{})", f.name, place(&s.path), l.as_ref().map(|l| format!(", {l}")).unwrap_or_default()) }
            let names = if names.is_empty() { s.found.iter().filter(|f| f.likely()).map(|f| f.name.clone()).collect() } else { names };
            for n in &names { s.get(n).map_err(|e| format!("{file}: {e}"))?; }
            jobs.push((s, names, folder));
        }
        let keys: Vec<(usize, &Found)> = jobs.iter().enumerate().flat_map(|(j, (s, n, _))| s.found.iter().filter(move |f| n.contains(&f.name)).map(move |f| (j, f))).collect();
        if keys.is_empty() { return Err("Nothing in those files looks like a key. Name the ones to move.".into()) }
        // the same key in several projects is one item, so it isn't named after one of them
        let first: Vec<usize> = keys.iter().enumerate().map(|(n, k)| keys[..n].iter().position(|o| *o.1.value == *k.1.value).unwrap_or(n)).collect();
        let titles: Vec<String> = keys.iter().enumerate().map(|(n, k)| {
            let spread = first.iter().zip(&keys).any(|(f, o)| *f == n && place(&jobs[o.0].0.path) != place(&jobs[k.0].0.path));
            let alone = keys.iter().all(|o| o.1.name != k.1.name || *o.1.value == *k.1.value);
            if spread && alone { k.1.name.clone() } else { k.1.title.clone() }
        }).collect();
        let homes = self.homes()?;
        let flat: Vec<&Found> = keys.iter().map(|k| k.1).collect();
        let mut u = Use { kind: "move", target: format!("{} files", jobs.len()), entries: flat.iter().map(|f| Entry { name: f.name.clone(), ..Default::default() }).collect(), ..Default::default() };
        if let [(s, ..)] = &jobs[..] { u.target = s.path.display().to_string() }
        let (c, uses, turns) = self.in_turn(|| {
            let shut = !homes.iter().any(|a| self.core.is_open(a));
            if shut { self.wait("unlock", &u, homes.clone(), true)?; }
            u.entries = self.already(&flat);
            for (n, e) in u.entries.iter_mut().enumerate() {
                let j = &jobs[keys[n].0];
                e.title = titles[first[n]].clone();
                e.file = j.0.path.display().to_string();
                e.into = j.2.clone();
                e.copy = is_copy(&j.0.path);
                e.twin = (first[n] != n).then(|| format!("{} in {}", keys[first[n]].1.name, place(&jobs[keys[first[n]].0].0.path)));
            }
            u.unchecked = self.locked();
            let c: Chosen = serde_json::from_str(&self.wait("allow", &u, homes.clone(), !shut).inspect_err(|_| g.note(self, &u, "declined"))?).map_err(|_| odd())?;
            let uses: Vec<(usize, Have)> = c.reuse.iter().map(|(n, m)| u.entries.get(*n).and_then(|e| e.have.get(*m)).map(|h| (*n, h.clone())).ok_or_else(odd)).collect::<Result<_>>()?;
            if c.take.iter().any(|n| *n >= keys.len() || uses.iter().any(|x| x.0 == *n)) || (c.take.is_empty() && uses.is_empty()) || (!c.take.is_empty() && c.to.is_none()) { return Err(odd()) }
            let accs: Vec<String> = c.to.iter().map(|t| t.acc.clone()).chain(uses.iter().map(|x| x.1.key.acc.clone())).collect();
            let turns: Vec<_> = accs.into_iter().map(|a| { let t = self.core.turn(&a); (a, t) }).collect();
            self.confirmed(&u, &format!("Move {} to your vault", if c.take.len() + uses.len() == 1 { "a key".into() } else { format!("{} keys", c.take.len() + uses.len()) }))?;
            Ok((c, uses, turns))
        })?;
        if turns.iter().any(|(a, t)| self.core.turn(a) != *t) { return Err(crate::LOCKED.into()) }

        let mut got: BTreeMap<usize, Key> = BTreeMap::new();
        let mut problem: Option<String> = None;
        let had: BTreeSet<usize> = uses.iter().map(|x| x.0).collect();
        let mut open: Vec<Side> = vec![];
        for (n, h) in &uses {
            let k = &h.key;
            if !self.core.peek(&k.acc, |v| Ok(v.item(&k.item)?.agent_value(&k.field)? == keys[*n].1.value)).unwrap_or(false) { continue }
            if !h.shared { open.push(Side { acc: k.acc.clone(), kind: "item".into(), place: k.item.clone() }) }
            got.insert(*n, k.clone());
        }
        if let Some(to) = c.to.as_ref().filter(|_| !c.take.is_empty()) {
            if !self.core.writable().contains(&to.acc) { return Err("That vault is read-only.".into()) }
            let shared = g.saved.lock().unwrap().places.clone();
            let (base, org) = self.core.peek(&to.acc, |v| {
                let p = inside(v, &to.acc, &shared).into_iter().find(|p| p.id == to.place && p.kind == to.kind).ok_or("That folder isn't shared with agents.")?;
                if p.read_only { return Err("That collection is read-only.".into()) }
                Ok((p.path.clone(), if p.kind == "col" { p.owner.clone() } else { None }))
            })?;
            let field = |f: &Found| if f.value.contains('\n') { "value" } else { "password" };
            // new folders are only made for the person's own items
            let path = |n: usize| { let sub = &jobs[keys[n].0].2; if org.is_some() || sub.is_empty() { base.clone() } else { format!("{base}/{sub}") } };
            let folder = |p: &str| -> Option<String> { if p == base { return Some(to.place.clone()) } self.core.peek(&to.acc, |v| Ok(v.places.iter().find(|x| x.kind == "folder" && x.path == p).map(|x| x.id.clone()))).ok().flatten() };
            // the first of equal keys that is to be new stands for all of them
            let lead = |n: usize| c.take.iter().copied().filter(|m| *keys[*m].1.value == *keys[n].1.value).min().unwrap_or(n);
            let find = |n: usize| -> Option<String> {
                let (at, f) = (folder(&path(n))?, keys[n].1);
                self.core.peek(&to.acc, |v| Ok(v.items.iter().find(|i| i.deleted.is_none() && i.name == titles[first[n]] && (i.folder.as_deref() == Some(&at) || i.cols.contains(&at)) && i.agent_value(field(f)).is_ok_and(|x| x == f.value)).map(|i| i.id.clone()))).ok().flatten()
            };
            let new: BTreeSet<usize> = c.take.iter().map(|n| lead(*n)).filter(|n| find(*n).is_none()).collect();
            let missing: BTreeSet<String> = new.iter().map(|n| path(*n)).filter(|p| folder(p).is_none()).collect();
            let missing: Vec<String> = missing.into_iter().collect();
            let mut ops: Vec<Value> = missing.iter().enumerate().map(|(n, p)| json!({ "op": "addFolder", "ref": format!("folder{n}"), "path": p })).collect();
            for n in &new {
                let (f, s) = (keys[*n].1, &jobs[keys[*n].0].0);
                let at = path(*n);
                let at = folder(&at).unwrap_or_else(|| format!("folder{}", missing.iter().position(|m| *m == at).unwrap_or_default()));
                let from = json!({ "type": 0, "name": "Imported from", "value": s.path.display().to_string() });
                let title = &titles[first[*n]];
                let item = if field(f) == "value" { json!({ "type": 2, "name": title, "secureNote": { "type": 0 }, "fields": [{ "type": 1, "name": "value", "value": f.value.as_str() }, from] }) }
                    else { json!({ "type": 1, "name": title, "login": { "username": user(&s.found, &f.name), "password": f.value.as_str() }, "fields": [from] }) };
                ops.push(json!({ "op": "create", "ref": n.to_string(), "folder": if org.is_none() { Some(&at) } else { None }, "org": org, "cols": if org.is_some() { vec![&at] } else { vec![] }, "item": item }));
            }
            if !ops.is_empty() {
                let mut ops = Value::from(ops);
                let r = self.core.change(&to.acc, &ops);
                wipe(&mut ops);
                match r {
                    Ok(x) => { problem = x.error; self.core.tell(crate::News { text: None, acc: Some(to.acc.clone()), vault: Some(x.vault), pair: false }) }
                    Err(e) => problem = Some(e),
                }
            }
            // only what can be read back from the vault, and is equal, counts as saved
            for n in &c.take {
                if let Some(id) = find(lead(*n)) { got.insert(*n, Key { acc: to.acc.clone(), item: id, field: field(keys[*n].1).into(), name: String::new() }); }
            }
            // each folder is on the list by itself, so that a virtual machine can be given just that one
            if org.is_none() { for p in c.take.iter().map(|n| path(*n)).collect::<BTreeSet<_>>() { if let Some(id) = folder(&p) { open.push(Side { acc: to.acc.clone(), kind: "folder".into(), place: id }) } } }
        }
        if let Err(e) = g.share_more(&open) {
            // without this, fnox could not use them
            for (n, h) in &uses { if !h.shared { got.remove(n); } }
            problem = Some(e);
        }

        // ---- the fnox.toml files, one for each folder
        let mut done: Vec<Value> = vec![Value::Null; jobs.len()];
        let mut by: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
        for (n, j) in jobs.iter().enumerate() { by.entry(j.0.path.with_file_name("fnox.toml")).or_default().push(n) }
        for (path, mut l) in by {
            l.sort_by_key(|n| { let x = label(&jobs[*n].0.path); (x.is_some(), x.as_deref() != Some("local"), x) });
            let old = if path.exists() { fs::read_to_string(&path).map_err(|_| "it can't be read".to_string()) } else { Ok(String::new()) };
            let doc = old.and_then(|o| o.parse::<DocumentMut>().map(|d| (o, d)).map_err(|_| "it isn't valid".into()));
            let mut wrote: Vec<(usize, Option<String>)> = vec![];
            let mut fail: Option<String> = None;
            match doc {
                Err(e) => fail = Some(format!("The fnox.toml beside it was not changed, because {e}.")),
                Ok((old, mut d)) => {
                    for n in &l {
                        let j = &jobs[*n];
                        if is_copy(&j.0.path) { continue }
                        let r: Vec<(&str, String)> = got.iter().filter(|x| keys[*x.0].0 == *n).map(|(k, v)| (keys[*k].1.name.as_str(), format!("{}/{}", v.item, v.field))).collect();
                        if r.is_empty() { continue }
                        let before = d.clone();
                        match add_refs(&mut d, label(&j.0.path).as_deref(), &r) {
                            Ok(p) => wrote.push((*n, p)),
                            Err(e) => { d = before; done[*n]["problem"] = json!(format!("Its keys are in the vault, but {e}.")) }
                        }
                    }
                    let new = d.to_string();
                    if new != old { if let Err(e) = put(&path, &new) { wrote.clear(); fail = Some(e) } }
                }
            }
            for n in l {
                let mine: Vec<usize> = (0..keys.len()).filter(|k| keys[*k].0 == n).collect();
                let names = |f: &dyn Fn(usize) -> bool| mine.iter().filter(|k| f(**k)).map(|k| keys[*k].1.name.as_str()).collect::<Vec<_>>();
                let asked = |k: usize| c.take.contains(&k) || had.contains(&k);
                let v = &mut done[n];
                v["file"] = json!(jobs[n].0.path);
                v["in_vault"] = json!(names(&|k| got.contains_key(&k)));
                for (what, l) in [("left_out_by_the_person", names(&|k| !asked(k))), ("not_saved", names(&|k| asked(k) && !got.contains_key(&k)))] { if !l.is_empty() { v[what] = json!(l) } }
                if let Some((_, p)) = wrote.iter().find(|w| w.0 == n) { v["fnox_toml"] = json!(path); if let Some(p) = p { v["profile"] = json!(p) } }
                else if is_copy(&jobs[n].0.path) { v["note"] = json!("An old copy, so no fnox.toml was written for it.") }
                if let Some(e) = &fail { if v["fnox_toml"].is_null() { v["problem"] = json!(e) } }
            }
        }
        u.keys = got.values().cloned().collect();
        u.keys.dedup();
        g.note(self, &u, "allowed");
        let all = c.take.len() + uses.len();
        self.core.passkey_news(&if got.len() < all { format!("{} of {all} keys are in your vault", got.len()) } else { format!("{all} keys from {} are in your vault", if jobs.len() == 1 { "1 file".into() } else { format!("{} files", jobs.len()) }) });
        let mut out = json!({ "files": done, "note": "The files still hold the keys in plain text. Check that each project works through fnox (vault-agent fnox -- COMMAND, with --profile NAME where a profile is given), then take them out with clean, which asks the person." });
        if let Some(e) = problem { out["problem"] = json!(e) }
        Ok(out)
    }

    /// Whether the vault holds a value now: in the item fnox.toml names, or for an old copy in any item.
    fn held(&self, d: &Dirty, name: &str, value: &Secret, anywhere: bool) -> bool {
        let accounts = self.core.accounts.lock().unwrap().clone();
        accounts.iter().any(|a| self.core.peek(&a.id, |v| Ok(
            d.toml.get(name).into_iter().flatten().any(|r| {
                let (id, field) = r.split_once('/').unwrap_or((r, ""));
                v.items.iter().find(|i| i.id == id && i.deleted.is_none() && !i.is_archived()).is_some_and(|i| i.agent_value(if field.is_empty() { i.agent_field() } else { field }).is_ok_and(|x| x == *value))
            }) || anywhere && value.chars().count() >= SURE && v.items.iter().any(|i| !shared::is_note(i) && i.holding(value).is_some())
        )).unwrap_or(false))
    }
    pub(in crate::agents) fn clean(&self, q: &Value) -> Result<Value> {
        let g = self.agents();
        let want = list(q)?;
        let homes = self.homes()?;
        let mut u = Use { kind: "clean", target: if want.len() == 1 { want[0].0.clone() } else { format!("{} files", want.len()) }, ..Default::default() };
        let (dirty, out) = self.in_turn(|| {
            let shut = !homes.iter().any(|a| self.core.is_open(a));
            if shut { self.wait("unlock", &u, homes.clone(), true)?; }
            // what counts is what Bitwarden has, not what this PC remembers
            let accounts = self.core.accounts.lock().unwrap().clone();
            for a in accounts.iter().filter(|a| self.core.is_open(&a.id)) {
                let v = self.core.sync(&a.id).map_err(|e| format!("{} could not be checked with Bitwarden, so nothing was removed. {e}", a.name))?;
                self.core.tell(crate::News { text: None, acc: Some(a.id.clone()), vault: Some(v), pair: false });
            }
            let mut dirty = vec![];
            for (file, names, _) in &want {
                let s = Source::open(file).map_err(|e| format!("{file}: {e}"))?;
                if s.found.iter().any(|f| f.at.is_some()) { return Err(format!("{file}: Only .env files can be cleaned like this.")) }
                for n in names { if !s.found.iter().any(|f| f.name == *n) { return Err(format!("{file}: There is no {n} in that file.")) } }
                let toml = s.path.with_file_name("fnox.toml");
                let toml = if toml.exists() { refs(&fs::read_to_string(&toml).map_err(|_| format!("{file}: The fnox.toml beside it can't be read."))?).map_err(|e| format!("{file}: {e}"))? } else { BTreeMap::new() };
                let copy = is_copy(&s.path);
                let mut d = Dirty { s, toml, copy, gone: vec![], kept: vec![] };
                let mark = d.s.text.len() - d.s.text.trim_start_matches('\u{feff}').len();
                let lines = dotenv_at(&d.s.text[mark..]);
                let (mut gone, mut kept) = (vec![], vec![]);
                for f in d.s.found.iter().filter(|f| if names.is_empty() { f.skip != Some(EMPTY) && (d.toml.contains_key(&f.name) || f.likely()) } else { names.contains(&f.name) }) {
                    let mine: Vec<_> = lines.iter().filter(|l| l.0 == f.name).collect();
                    let last = mine.len() - 1;
                    // the last line is the one that counts, and an earlier one must not hold something that would be lost
                    if mine.iter().enumerate().all(|(n, l)| l.1.is_empty() || self.held(&d, &f.name, &l.1, copy || n < last)) {
                        gone.push((f.name.clone(), mine.iter().map(|l| l.2.start + mark..l.2.end + mark).collect()));
                    } else {
                        kept.push((f.name.clone(), if copy { "It isn't in an unlocked vault." } else if d.toml.contains_key(&f.name) { "The vault holds something else, or that vault is locked." } else { "It isn't in the fnox.toml beside it." }));
                    }
                }
                (d.gone, d.kept) = (gone, kept);
                dirty.push(d);
            }
            u.entries = dirty.iter().flat_map(|d| d.gone.iter().map(|x| Entry { name: x.0.clone(), file: d.s.path.display().to_string(), copy: d.copy, ..Default::default() })).collect();
            u.unchecked = self.locked();
            if u.entries.is_empty() { return Ok((dirty, vec![])) }
            let c: Chosen = serde_json::from_str(&self.wait("allow", &u, vec![], !shut).inspect_err(|_| g.note(self, &u, "declined"))?).map_err(|_| "The window gave an answer that can't be read.")?;
            self.confirmed(&u, &format!("Remove {} from your files", if c.take.len() == 1 { "a key".into() } else { format!("{} keys", c.take.len()) }))?;
            Ok((dirty, c.take))
        })?;
        let (mut n, mut total, mut done) = (0, 0, vec![]);
        for d in &dirty {
            let mine: Vec<&(String, Vec<Range<usize>>)> = d.gone.iter().filter(|_| { n += 1; out.contains(&(n - 1)) }).collect();
            let mut v = json!({ "file": d.s.path });
            let mark = d.s.text.len() - d.s.text.trim_start_matches('\u{feff}').len();
            let lines = dotenv_at(&d.s.text[mark..]);
            let mut text = d.s.text.clone();
            let r = (|| -> Result<()> {
                if mine.is_empty() { return Ok(()) }
                if fs::read_to_string(&d.s.path).map_err(|_| "The file can't be read any more.")? != *d.s.text { return Err("The file changed in the meantime, so it was left alone.".into()) }
                // once more, because a vault can lock or change while the question is open
                for (name, _) in &mine {
                    let l: Vec<_> = lines.iter().filter(|l| l.0 == *name).collect();
                    let last = l.len() - 1;
                    if !l.iter().enumerate().all(|(n, l)| l.1.is_empty() || self.held(d, name, &l.1, d.copy || n < last)) { return Err(format!("{name} is no longer in an unlocked vault, so the file was left alone.")) }
                }
                let cut: Vec<Range<usize>> = mine.iter().flat_map(|m| m.1.clone()).collect();
                let new = Secret::new(without(&d.s.text, &cut));
                put(&d.s.path, &new)?;
                text = new;
                Ok(())
            })();
            match r {
                Ok(()) => {
                    total += mine.len();
                    v["removed"] = json!(mine.iter().map(|m| &m.0).collect::<Vec<_>>());
                    let again: BTreeSet<&str> = lines.iter().filter(|l| mine.iter().any(|m| m.0 == l.0) && l.1.chars().count() >= SURE && text.contains(l.1.as_str())).map(|l| l.0.as_str()).collect();
                    if !again.is_empty() { v["still_somewhere_in_the_file"] = json!(again) }
                }
                Err(e) => v["problem"] = json!(e),
            }
            if !d.kept.is_empty() { v["kept"] = json!(d.kept.iter().map(|k| json!({ "name": k.0, "why": k.1 })).collect::<Vec<_>>()) }
            let a = asides(&text);
            if !a.is_empty() { v["in_commented_out_lines"] = json!(a) }
            done.push(v);
        }
        if total > 0 {
            g.note(self, &u, "allowed");
            self.core.passkey_news(&format!("{total} {} removed from your files", if total == 1 { "key" } else { "keys" }));
        }
        Ok(json!({ "removed": total, "files": done }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn add(text: &str, label: Option<&str>, want: &[(&str, &str)]) -> Result<(String, Option<String>)> {
        let mut d: DocumentMut = text.parse().unwrap();
        let p = add_refs(&mut d, label, &want.iter().map(|x| (x.0, x.1.to_string())).collect::<Vec<_>>())?;
        Ok((d.to_string(), p))
    }
    #[test]
    fn files_side_by_side_get_a_profile() {
        let line = |n: &str, r: &str| format!("{n} = {{ provider = \"vault-desktop\", value = \"{r}\", if_missing = \"error\" }}\n");
        let (a, p) = add("", None, &[("A", "1/password"), ("B", "2/password")]).unwrap();
        assert_eq!((a.as_str(), p), (format!("root = true\n\n[secrets]\n{}{}", line("A", "1/password"), line("B", "2/password")).as_str(), None));
        // the same key is inherited, another one with the same name is not
        let (b, p) = add(&a, Some("test"), &[("A", "1/password"), ("B", "3/password")]).unwrap();
        // A is the same, but B differs, so this can't be the main list
        assert_eq!((b.clone(), p.as_deref()), (format!("{a}\n[profiles.test.secrets]\n{}", line("B", "3/password")), Some("test")));
        assert_eq!(add(&b, Some("test"), &[("A", "1/password"), ("B", "3/password")]).unwrap().0, b);
        assert_eq!(add(&b, None, &[("A", "1/password"), ("B", "2/password")]).unwrap().0, b);
        assert!(add(&b, None, &[("A", "9/password")]).is_err() && add(&b, Some("test"), &[("B", "9/password")]).is_err());
        // a file on its own is the main one, whatever it is called
        assert_eq!(add("", Some("local"), &[("A", "1/x")]).unwrap().1, None);
        assert_eq!(refs(&b).unwrap(), BTreeMap::from([("A".into(), vec!["1/password".into()]), ("B".into(), vec!["2/password".into(), "3/password".into()])]));
    }
    #[test]
    fn only_the_lines_of_a_key_are_cut() {
        let t = "# why\r\nA=1\r\nK=\"one\r\nPORT=5\"\r\nB=2\r\nexport K=x\r\nC=3";
        let l = dotenv_at(t);
        let cut: Vec<_> = l.iter().filter(|x| x.0 == "K").map(|x| x.2.clone()).collect();
        assert_eq!(without(t, &cut), "# why\r\nA=1\r\nB=2\r\nC=3");
        assert_eq!(without(t, &[l.last().unwrap().2.clone()]), t.trim_end_matches("C=3"));
        assert_eq!(asides("#OLD_PASSWORD=x\n# PORT=1\n## note about a key\nA=1\n#API_KEY="), ["OLD_PASSWORD"]);
    }
    #[test]
    fn files_and_passwords_are_named_after_their_place() {
        let l = |s: &str| label(Path::new(s));
        assert_eq!((l("C:/a/.env"), l("C:/a/.env.local"), l("C:/a/support.env"), l("C:/a/.env.test.local")), (None, Some("local".into()), Some("support".into()), Some("test-local".into())));
        assert!(is_copy(Path::new("C:/a/.env.bak-2026")) && is_copy(Path::new("C:/a/.env.bak.1")) && !is_copy(Path::new("C:/bak/.env")));
        assert_eq!((place(Path::new("C:/p/shop/.env")), place(Path::new("C:/p/shop/api/.env"))), ("shop".into(), "shop/api".into()));
        let f = |n: &str, v: &str| Found::new(n.into(), String::new(), v, None);
        let all = [f("X_USERNAME", "ann"), f("X_PASSWORD", "p"), f("Y_USER2", "bob"), f("USERNAME", "cy")];
        assert_eq!((user(&all, "X_PASSWORD"), user(&all, "Y_PASS2"), user(&all, "PASSWORD"), user(&all, "Z_PASSWORD"), user(&all, "API_KEY")), (Some("ann"), Some("bob"), Some("cy"), None, None));
    }
}

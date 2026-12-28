//! Export and import in the formats Bitwarden's own apps use, plus the CSV files other password managers write.
//! What was read stays here: the window learns how much there is, not what it says.
use crate::{engine::{Result, Secret}, files::{pick, place, Kinds}, slow, vault::{wipe, Item}, App, Changed, Core};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use hmac::{Hmac, Mac};
use p256::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeSet, HashMap}, fs, path::Path};
use tauri::WebviewWindow;
use zeroize::Zeroizing;

const ROUNDS: u32 = 600_000;
const MOST: u64 = 100 << 20;
const PARTS: [&str; 8] = ["login", "secureNote", "card", "identity", "sshKey", "bankAccount", "driversLicense", "passport"];

struct Keys {
    enc: Zeroizing<[u8; 32]>,
    mac: Zeroizing<[u8; 32]>,
}
impl Keys {
    fn stretch(k: &[u8]) -> Keys {
        let h = hkdf::Hkdf::<Sha256>::from_prk(k).expect("32 bytes are enough");
        let part = |n: &[u8]| { let mut b = Zeroizing::new([0u8; 32]); h.expand(n, &mut *b).expect("32 bytes are few enough"); b };
        Keys { enc: part(b"enc"), mac: part(b"mac") }
    }
    /// The file says how its key is made from the password.
    fn for_file(v: &Value, password: &str) -> Result<Keys> {
        let bad = "This file's encryption settings are damaged.";
        let salt = v["salt"].as_str().ok_or(bad)?;
        let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or(bad);
        let mut k = Zeroizing::new([0u8; 32]);
        match v["kdfType"].as_u64() {
            Some(0) => {
                let rounds = n("kdfIterations")?;
                if !(1..=10_000_000).contains(&rounds) { return Err(bad.into()) }
                pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt.as_bytes(), rounds, &mut *k)
            }
            Some(1) => {
                let mib = n("kdfMemory")?;
                if mib > 2048 { return Err(bad.into()) }
                let p = argon2::Params::new(mib * 1024, n("kdfIterations")?.min(100), n("kdfParallelism")?, Some(32)).map_err(|_| bad)?;
                argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, p).hash_password_into(password.as_bytes(), &Sha256::digest(salt.as_bytes()), &mut *k).map_err(|_| bad)?
            }
            _ => return Err("This file is encrypted in a way this app doesn't know.".into()),
        }
        Ok(Keys::stretch(&*k))
    }
    fn sum(&self, iv: &[u8], ct: &[u8]) -> Hmac<Sha256> {
        let mut m = Hmac::<Sha256>::new_from_slice(&*self.mac).expect("any length works");
        m.update(iv);
        m.update(ct);
        m
    }
    fn seal(&self, text: &str) -> String {
        use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
        let mut iv = [0u8; 16];
        OsRng.fill_bytes(&mut iv);
        let ct = cbc::Encryptor::<aes::Aes256>::new((&*self.enc).into(), &iv.into()).encrypt_padded_vec_mut::<Pkcs7>(text.as_bytes());
        format!("2.{}|{}|{}", STANDARD.encode(iv), STANDARD.encode(&ct), STANDARD.encode(self.sum(&iv, &ct).finalize().into_bytes()))
    }
    fn open(&self, s: &str) -> Option<Secret> {
        use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
        let p: Vec<Vec<u8>> = s.strip_prefix("2.")?.split('|').map(|x| STANDARD.decode(x).ok()).collect::<Option<_>>()?;
        let [iv, ct, mac] = &p[..] else { return None };
        let iv: [u8; 16] = iv.as_slice().try_into().ok()?;
        self.sum(&iv, ct).verify_slice(mac).ok()?;
        let b = cbc::Decryptor::<aes::Aes256>::new((&*self.enc).into(), &iv.into()).decrypt_padded_vec_mut::<Pkcs7>(ct).ok()?;
        String::from_utf8(b).ok().map(Secret::new)
    }
}
fn hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn protect(text: &str, password: &str) -> String {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let mut v = json!({ "encrypted": true, "passwordProtected": true, "salt": STANDARD.encode(salt), "kdfType": 0, "kdfIterations": ROUNDS, "kdfMemory": null, "kdfParallelism": null });
    let k = Keys::for_file(&v, password).expect("our own settings work");
    v["encKeyValidation_DO_NOT_EDIT"] = k.seal(&hex(16)).into();
    v["data"] = k.seal(text).into();
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// Bitwarden's plain JSON. `items` come from the client, whole.
fn to_json(items: &[Value], folders: &[(String, String)]) -> Secret {
    let keep = ["passwordHistory", "revisionDate", "creationDate", "deletedDate", "archivedDate", "id", "folderId", "type", "reprompt", "name", "notes", "favorite", "fields"];
    let mut v = json!({ "encrypted": false, "folders": folders.iter().map(|f| json!({ "id": f.0, "name": f.1 })).collect::<Vec<_>>(), "items": items.iter().map(|i| {
        let mut o: serde_json::Map<String, Value> = keep.iter().chain(&PARTS).filter(|k| !i[**k].is_null()).map(|k| (k.to_string(), i[*k].clone())).collect();
        o.insert("organizationId".into(), Value::Null);
        o.insert("collectionIds".into(), Value::Null);
        for k in ["folderId", "notes"] { o.entry(k).or_insert(Value::Null); }
        Value::Object(o)
    }).collect::<Vec<_>>() });
    let s = Secret::new(serde_json::to_string_pretty(&v).unwrap_or_default());
    wipe(&mut v);
    s
}
/// Bitwarden's CSV has room for logins and notes only.
fn to_csv(items: &[Value], folders: &[(String, String)]) -> Result<(Secret, usize)> {
    let mut w = csv::Writer::from_writer(vec![]);
    let bad = |e: csv::Error| e.to_string();
    w.write_record(["folder", "favorite", "type", "name", "notes", "fields", "reprompt", "login_uri", "login_username", "login_password", "login_totp"]).map_err(bad)?;
    let mut n = 0;
    for i in items {
        let kind = match i["type"].as_u64() { Some(1) => "login", Some(2) => "note", _ => continue };
        let t = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let join = |l: &Value, f: &dyn Fn(&Value) -> String, by: &str| l.as_array().into_iter().flatten().map(f).collect::<Vec<_>>().join(by);
        let l = &i["login"];
        let row = Zeroizing::new(vec![
            folders.iter().find(|f| i["folderId"] == f.0.as_str()).map_or(String::new(), |f| f.1.clone()), if i["favorite"] == true { "1".into() } else { String::new() }, kind.into(), t(&i["name"]), t(&i["notes"]),
            join(&i["fields"], &|f| format!("{}: {}", t(&f["name"]), t(&f["value"])), "\n"), i["reprompt"].as_u64().unwrap_or(0).to_string(), join(&l["uris"], &|u| t(&u["uri"]), ","), t(&l["username"]), t(&l["password"]), t(&l["totp"]),
        ]);
        w.write_record(row.iter()).map_err(bad)?;
        n += 1;
    }
    let b = w.into_inner().map_err(|e| e.to_string())?;
    Ok((Secret::new(String::from_utf8(b).map_err(|e| e.to_string())?), n))
}

/// What a file holds. Folders are paths, and items count into them.
struct Bundle {
    source: &'static str,
    folders: Vec<String>,
    items: Vec<(Value, Option<usize>)>,
    /// Sorts of things that can't come along.
    left: usize,
}
impl Drop for Bundle {
    fn drop(&mut self) {
        self.items.iter_mut().for_each(|i| wipe(&mut i.0));
    }
}
impl Bundle {
    fn from(source: &'static str) -> Bundle {
        Bundle { source, folders: vec![], items: vec![], left: 0 }
    }
    fn folder(&mut self, path: &str) -> Option<usize> {
        let p = path.split('/').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("/");
        if p.is_empty() { return None }
        Some(self.folders.iter().position(|f| *f == p).unwrap_or_else(|| { self.folders.push(p); self.folders.len() - 1 }))
    }
}
pub enum Import {
    Sealed(Value),
    Read(ReadyBundle),
}
pub struct ReadyBundle(Bundle);

fn read(text: &str) -> Result<Import> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim_start().starts_with('{') {
        let v: Value = serde_json::from_str(text).map_err(|_| "This JSON file is damaged.")?;
        if v["passwordProtected"] == true { return Ok(Import::Sealed(v)) }
        if v["encrypted"] == true { return Err("This file is locked to the Bitwarden account that made it, so it can't be opened here. Export it again with a password of its own.".into()) }
        return from_json(v).map(|b| Import::Read(ReadyBundle(b)));
    }
    from_csv(text).map(|b| Import::Read(ReadyBundle(b)))
}
fn from_json(mut v: Value) -> Result<Bundle> {
    if !v["items"].is_array() { return Err("This JSON file isn't a Bitwarden export. For another password manager, export as CSV.".into()) }
    let mut b = Bundle::from("Bitwarden");
    let mut places: HashMap<String, usize> = HashMap::new();
    for f in ["folders", "collections"].iter().filter_map(|k| v[*k].as_array()).flatten() {
        if let (Some(id), Some(n)) = (f["id"].as_str(), f["name"].as_str().and_then(|n| b.folder(n))) { places.insert(id.into(), n); }
    }
    for i in v["items"].as_array_mut().into_iter().flatten() {
        let ty = i["type"].as_u64().unwrap_or(0);
        if !(1..=5).contains(&ty) || !i["deletedDate"].is_null() { b.left += 1; wipe(i); continue }
        let at = i["folderId"].as_str().or(i["collectionIds"][0].as_str()).and_then(|id| places.get(id).copied());
        let o = ["type", "name", "notes", "favorite", "reprompt", "fields", "passwordHistory"].iter().chain(&PARTS[..5]).map(|k| (k.to_string(), i[*k].take())).filter(|x| !x.1.is_null()).collect();
        b.items.push((Value::Object(o), at));
        wipe(i);
    }
    Ok(b)
}
fn from_csv(text: &str) -> Result<Bundle> {
    let mut r = csv::ReaderBuilder::new().flexible(true).from_reader(text.as_bytes());
    let head: Vec<String> = r.headers().map_err(|_| "This file could not be read.")?.iter().map(|h| h.trim().to_lowercase()).collect();
    let has = |n: &str| head.iter().any(|h| h == n);
    let source = if has("login_password") { "Bitwarden" } else if has("grouping") && has("extra") { "LastPass" } else if has("httprealm") || has("formactionorigin") { "Firefox" } else if has("otpauth") { "1Password" }
        else if has("group") && has("title") { "KeePass" } else if has("username2") || has("otpurl") { "Dashlane" } else if has("name") && has("url") && has("password") { "Chrome or Edge" } else { "CSV file" };
    let col = |names: &[&str]| names.iter().filter_map(|n| head.iter().position(|h| h == n)).next();
    let (name, url, user, pass, totp, notes, folder, fav, kind, fields, ask) = (col(&["name", "title"]), col(&["login_uri", "url", "urls", "website", "web site"]), col(&["login_username", "username", "user name", "login", "email"]), col(&["login_password", "password"]),
        col(&["login_totp", "totp", "otpauth", "otpurl", "otpsecret"]), col(&["notes", "note", "extra", "comments"]), col(&["folder", "grouping", "group", "category", "tags"]), col(&["favorite", "fav"]), col(&["type"]), col(&["fields"]), col(&["reprompt"]));
    if pass.is_none() && notes.is_none() { return Err("This file has no column for passwords or notes, so there's nothing to import.".into()) }
    let used = [name, url, user, pass, totp, notes, folder, fav, kind, fields, ask];
    // what browsers and KeePass keep for themselves
    let dull = ["httprealm", "formactionorigin", "guid", "timecreated", "timelastused", "timepasswordchanged", "icon", "last modified", "created", "archived", "collections"];
    let mut b = Bundle::from(source);
    for row in r.records() {
        let row = row.map_err(|_| "A row in this file could not be read.")?;
        let get = |c: Option<usize>| c.and_then(|n| row.get(n)).unwrap_or_default().trim();
        if row.iter().all(|x| x.trim().is_empty()) { continue }
        let (u, p) = (get(url), pass.and_then(|n| row.get(n)).unwrap_or_default());
        // LastPass writes notes as logins for this address
        let note = u == "http://sn" || get(kind) == "note" || (kind.is_none() && u.is_empty() && p.is_empty() && get(user).is_empty() && get(totp).is_empty());
        let mut extra: Vec<Value> = get(fields).lines().filter(|l| !l.is_empty()).map(|l| { let (k, v) = l.split_once(": ").unwrap_or(("", l)); json!({ "type": 0, "name": k, "value": v }) }).collect();
        extra.extend(head.iter().enumerate().filter(|(n, h)| !used.contains(&Some(*n)) && !dull.contains(&h.as_str())).filter_map(|(n, h)| row.get(n).map(str::trim).filter(|x| !x.is_empty()).map(|x| json!({ "type": 1, "name": h, "value": x }))));
        let urls: Vec<&str> = if source == "Bitwarden" { u.split(',').collect() } else { vec![u] };
        let urls: Vec<Value> = urls.into_iter().map(str::trim).filter(|x| !x.is_empty() && *x != "http://sn" && *x != "http://").map(|x| json!({ "uri": x })).collect();
        let shown = Some(get(name)).filter(|n| !n.is_empty()).map(str::to_string).or_else(|| crate::health::host(u)).unwrap_or("Untitled".into());
        let yes = |s: &str| ["1", "true", "yes"].contains(&s.to_lowercase().as_str());
        let mut i = json!({ "type": if note { 2 } else { 1 }, "name": shown, "notes": get(notes), "favorite": yes(get(fav)), "reprompt": u8::from(yes(get(ask))), "fields": extra });
        if note { i["secureNote"] = json!({ "type": 0 }) } else { i["login"] = json!({ "username": get(user), "password": p, "totp": get(totp), "uris": urls }) }
        let mut path = get(folder).to_string();
        if source == "LastPass" { path = path.replace('\\', "/") }
        if source == "KeePass" { path = path.strip_prefix("Root").map_or(path.clone(), |r| r.trim_start_matches('/').to_string()) }
        if source == "1Password" { path = path.split([',', ';']).next().unwrap_or_default().to_string() }
        let at = b.folder(&path);
        b.items.push((i, at));
    }
    if b.items.is_empty() { return Err("This file has no items in it.".into()) }
    Ok(b)
}

#[derive(Serialize)]
pub struct Preview {
    source: String,
    /// It has a password of its own, which has to come first.
    sealed: bool,
    total: usize,
    /// Already in the vault, word for word.
    doubles: usize,
    /// Those of them that ask for the master password again, so their hidden parts could not be compared.
    unsure: usize,
    folders: usize,
    left: usize,
}
impl Core {
    /// Which items of the bundle to add, and which folders are missing.
    fn plan(&self, id: &str, b: &Bundle) -> Result<(Vec<usize>, BTreeSet<usize>)> {
        self.peek(id, |v| {
            let mut by: HashMap<&str, Vec<&Item>> = HashMap::new();
            for i in v.items.iter().filter(|i| i.is_personal() && i.deleted.is_none()) { by.entry(i.name.as_str()).or_default().push(i) }
            let fresh: Vec<usize> = b.items.iter().enumerate().filter(|(_, (x, _))| Item::from_file(x).is_some_and(|n| !by.get(n.name.as_str()).is_some_and(|l| l.iter().any(|o| o.repeats(&n))))).map(|x| x.0).collect();
            let have: BTreeSet<&str> = v.places.iter().filter(|p| p.kind == "folder").map(|p| p.path.as_str()).collect();
            let folders = fresh.iter().filter_map(|n| b.items[*n].1).filter(|f| !have.contains(b.folders[*f].as_str())).collect();
            Ok((fresh, folders))
        })
    }
    fn preview(&self, id: &str) -> Result<Preview> {
        match self.import.lock().unwrap().as_ref().ok_or("Choose the file again.")? {
            Import::Sealed(_) => Ok(Preview { source: "Bitwarden".into(), sealed: true, total: 0, doubles: 0, unsure: 0, folders: 0, left: 0 }),
            Import::Read(ReadyBundle(b)) => {
                let (fresh, folders) = self.plan(id, b)?;
                Ok(Preview { source: b.source.into(), sealed: false, total: b.items.len(), doubles: b.items.len() - fresh.len(), unsure: (0..b.items.len()).filter(|n| !fresh.contains(n) && b.items[*n].0["reprompt"].as_u64().unwrap_or(0) != 0).count(), folders: folders.len(), left: b.left })
            }
        }
    }
    fn import(&self, id: &str, doubles: bool) -> Result<Imported> {
        let taken = self.import.lock().unwrap().take().ok_or("Choose the file again.")?;
        let Import::Read(ReadyBundle(b)) = &taken else { return Err("Enter the file's password first.".into()) };
        let which: Vec<usize> = if doubles { (0..b.items.len()).collect() } else { self.plan(id, b)?.0 };
        let mine = || self.peek(id, |v| Ok(v.items.iter().filter(|i| i.is_personal() && i.deleted.is_none()).count()));
        let folders: Vec<usize> = which.iter().filter_map(|n| b.items[*n].1).collect::<BTreeSet<_>>().into_iter().collect();
        let (before, list) = self.peek(id, |v| Ok((0, folders.iter().map(|f| json!({ "id": v.places.iter().find(|p| p.kind == "folder" && p.path == b.folders[*f]).map(|p| &p.id), "path": b.folders[*f] })).collect::<Vec<_>>())))?;
        let before = mine()? + before;
        let items: Vec<Value> = which.iter().map(|n| { let (i, f) = &b.items[*n]; json!({ "item": i, "folder": f.and_then(|f| folders.iter().position(|x| *x == f)) }) }).collect();
        let mut ops = json!([{ "op": "import", "folders": list, "items": items }]);
        let r = self.change(id, &ops);
        wipe(&mut ops);
        // keep it for another try
        let r = match r {
            Ok(c) if c.error.is_none() => c,
            Ok(Changed { error: Some(e), .. }) | Err(e) => { *self.import.lock().unwrap() = Some(taken); return Err(e) }
            Ok(_) => unreachable!(),
        };
        Ok(Imported { added: mine()?.saturating_sub(before), wanted: which.len(), changed: r })
    }
}
#[derive(Serialize)]
pub struct Imported {
    added: usize,
    wanted: usize,
    changed: Changed,
}
const FILES: Kinds = &[("Exports", &["json", "csv"])];

#[tauri::command]
pub async fn import_read(app: App<'_>, window: WebviewWindow, id: String) -> Result<Option<Preview>> {
    slow(&app, move |c| {
        let Some(p) = pick(&window, FILES) else { return Ok(None) };
        if fs::metadata(&p).map_err(|_| "That file could not be opened.")?.len() > MOST { return Err("That file is too large to be a password export.".into()) }
        let b = Zeroizing::new(fs::read(&p).map_err(|_| "That file could not be opened.")?);
        let text = std::str::from_utf8(&b).map_err(|_| "That file isn't a JSON or CSV export.")?;
        *c.import.lock().unwrap() = Some(read(text)?);
        c.preview(&id).map(Some)
    }).await
}
#[tauri::command]
pub async fn import_unlock(app: App<'_>, id: String, password: String) -> Result<Preview> {
    let password = Secret::new(password);
    slow(&app, move |c| {
        let mut now = c.import.lock().unwrap();
        let Some(Import::Sealed(v)) = now.as_ref() else { return Err("Choose the file again.".into()) };
        let k = Keys::for_file(v, &password)?;
        k.open(v["encKeyValidation_DO_NOT_EDIT"].as_str().unwrap_or_default()).ok_or("That isn't the password this file was exported with.")?;
        let text = k.open(v["data"].as_str().unwrap_or_default()).ok_or("This file is damaged.")?;
        *now = Some(read(&text)?);
        drop(now);
        c.preview(&id)
    }).await
}
/// Adds what was read. Items that are already there word for word stay out, unless `doubles` is on.
#[tauri::command]
pub async fn import_run(app: App<'_>, id: String, doubles: bool) -> Result<Imported> {
    slow(&app, move |c| c.import(&id, doubles)).await
}
#[tauri::command]
pub fn import_cancel(app: App<'_>) {
    *app.import.lock().unwrap() = None;
}

#[derive(Serialize)]
pub struct Exported {
    name: String,
    items: usize,
    /// Items the format has no room for.
    left: usize,
}
fn write(to: &Path, text: &str) -> Result<()> {
    let part = to.with_extension("part");
    fs::write(&part, text).and_then(|()| fs::rename(&part, to)).map_err(|e| { let _ = fs::remove_file(&part); format!("The file could not be saved: {e}") })
}
/// `how` is `protected`, `json` or `csv`. The master password is always asked for, as in Bitwarden's own apps.
#[tauri::command]
pub async fn export_vault(app: App<'_>, window: WebviewWindow, id: String, how: String, password: String, file_password: String) -> Result<Option<Exported>> {
    let (password, own) = (Secret::new(password), Secret::new(file_password));
    slow(&app, move |c| {
        if how == "protected" && own.is_empty() { return Err("Choose a password for the file.".into()) }
        let (ids, folders) = c.peek(&id, |v| Ok((v.items.iter().filter(|i| i.is_personal() && i.deleted.is_none()).map(|i| i.id.clone()).collect::<Vec<_>>(), v.places.iter().filter(|p| p.kind == "folder").map(|p| (p.id.clone(), p.path.clone())).collect::<Vec<_>>())))?;
        if ids.is_empty() { return Err("This vault has no items of its own to export.".into()) }
        let mut items = c.export_open(&id, &ids, &password, true)?;
        let made = match how.as_str() {
            "csv" => to_csv(&items, &folders),
            "json" => Ok((to_json(&items, &folders), items.len())),
            "protected" => Ok((Secret::new(protect(&to_json(&items, &folders), &own)), items.len())),
            _ => Err("There is no such format.".into()),
        };
        items.iter_mut().for_each(wipe);
        let (text, n) = made?;
        let days = crate::agents::days();
        let kind = if how == "csv" { "csv" } else { "json" };
        let Some(to) = place(&window, &format!("bitwarden_export_{days}.{kind}"), &[(if kind == "csv" { "CSV" } else { "JSON" }, &[kind])]) else { return Ok(None) };
        write(&to, &text)?;
        Ok(Some(Exported { name: to.file_name().unwrap_or_default().to_string_lossy().into(), items: n, left: ids.len() - n }))
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready(s: &str) -> Bundle {
        match read(s).unwrap() { Import::Read(b) => b.0, _ => panic!("sealed") }
    }
    #[test]
    fn a_protected_file_opens_only_with_its_password() {
        let v: Value = serde_json::from_str(&protect("{\"items\":[]}", "pass word")).unwrap();
        assert!(!v.to_string().contains("items"));
        let open = |p: &str| Keys::for_file(&v, p).unwrap().open(v["data"].as_str().unwrap());
        assert_eq!(open("pass word").unwrap().as_str(), "{\"items\":[]}");
        assert!(open("pass wore").is_none());
    }
    #[test]
    fn json_comes_back_the_same() {
        let items = [json!({ "id": "i", "type": 1, "name": "A", "folderId": "f", "organizationId": null, "reprompt": 1, "viewPassword": true, "login": { "username": "u", "password": "p", "uris": [{ "uri": "https://a.example", "match": 3 }], "fido2Credentials": [{ "keyValue": "K" }] }, "fields": [{ "type": 1, "name": "PIN", "value": "1" }] })];
        let t = to_json(&items, &[("f".into(), "Home/Net".into())]);
        assert!(!t.contains("viewPassword"));
        let b = ready(&t);
        assert_eq!((b.folders.clone(), b.items[0].1), (vec!["Home/Net".to_string()], Some(0)));
        for k in ["login", "fields", "reprompt", "name"] { assert_eq!(b.items[0].0[k], items[0][k]) }
    }
    #[test]
    fn csv_from_others() {
        let b = ready("url,username,password,totp,extra,name,grouping,fav\nhttps://a.example,u,\"p,\"\"1\",,n,A,Home\\Net,1\nhttp://sn,,,,hello,Memo,,0\n");
        assert_eq!((b.source, b.folders.clone()), ("LastPass", vec!["Home/Net".to_string()]));
        assert_eq!((&b.items[0].0["login"]["password"], &b.items[0].0["favorite"]), (&json!("p,\"1"), &json!(true)));
        assert_eq!((&b.items[1].0["type"], &b.items[1].0["notes"]), (&json!(2), &json!("hello")));
        let b = ready("\u{feff}\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\"\n\"Root/Bank\",\"B\",\"u\",\"p\",\"\",\"\",\"\",\"0\"\n");
        assert_eq!((b.source, b.folders[0].as_str(), b.items[0].0["fields"].as_array().unwrap().len()), ("KeePass", "Bank", 0));
        let b = ready("name,url,username,password,note,Recovery\nx,https://x.example/a,u,p,,R1\n");
        assert_eq!((b.source, &b.items[0].0["fields"][0]), ("Chrome or Edge", &json!({ "type": 1, "name": "recovery", "value": "R1" })));
        assert!(read("a,b\n1,2\n").is_err() && read("{\"encrypted\":true}").is_err() && read("{\"x\":1}").is_err());
    }
    #[test]
    fn our_csv_reads_back() {
        let items = [json!({ "type": 1, "name": "A", "folderId": "f", "favorite": true, "login": { "username": "u", "password": " p ", "uris": [{ "uri": "https://a" }, { "uri": "https://b" }] }, "fields": [{ "name": "k", "value": "v" }] }), json!({ "type": 3, "name": "card" })];
        let (t, n) = to_csv(&items, &[("f".into(), "F".into())]).unwrap();
        let b = ready(&t);
        assert_eq!((n, b.source, b.items.len()), (1, "Bitwarden", 1));
        assert_eq!((&b.items[0].0["login"]["password"], &b.items[0].0["login"]["uris"], &b.items[0].0["fields"][0]["value"]), (&json!(" p "), &json!([{ "uri": "https://a" }, { "uri": "https://b" }]), &json!("v")));
    }
}

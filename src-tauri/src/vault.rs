//! Decrypted vaults stay in this process. The window receives `View`, where every hidden value is replaced by `HELD`.
use crate::engine::{Raw, Secret};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const HELD: &str = "\u{1}held";
const HIDDEN: [&str; 8] = ["password", "totp", "number", "code", "private", "ssn", "passport", "license"];

/// The window's name for a kind of item, Bitwarden's number and part for it, and the values inside: ours, then theirs.
type Shape = (&'static str, u64, &'static str, &'static [(&'static str, &'static str)]);
const SHAPES: [Shape; 5] = [
    ("login", 1, "login", &[("username", "username"), ("password", "password"), ("totp", "totp")]),
    ("note", 2, "secureNote", &[]),
    ("card", 3, "card", &[("holder", "cardholderName"), ("brand", "brand"), ("number", "number"), ("expMonth", "expMonth"), ("expYear", "expYear"), ("code", "code")]),
    ("identity", 4, "identity", &[
        ("title", "title"), ("firstName", "firstName"), ("middleName", "middleName"), ("lastName", "lastName"), ("email", "email"), ("phone", "phone"),
        ("address1", "address1"), ("address2", "address2"), ("address3", "address3"), ("city", "city"), ("state", "state"), ("postalCode", "postalCode"), ("country", "country"),
        ("company", "company"), ("username", "username"), ("ssn", "ssn"), ("passport", "passportNumber"), ("license", "licenseNumber"),
    ]),
    ("ssh", 5, "sshKey", &[("public", "publicKey"), ("fingerprint", "keyFingerprint"), ("private", "privateKey")]),
];

#[derive(Clone, Serialize, Zeroize, ZeroizeOnDrop)]
pub struct Field {
    name: String,
    value: String,
    hidden: bool,
    /// Bitwarden's number: 0 text, 1 hidden, 2 yes or no, 3 linked to another value.
    kind: u64,
    /// Its position, which the window sends back when it edits the item.
    from: usize,
}
#[derive(Clone, Serialize, Zeroize, ZeroizeOnDrop)]
pub struct Old {
    value: String,
    until: String,
}
/// An attached file. Its contents are fetched only to save it somewhere.
#[derive(Clone, Serialize)]
pub struct Attached {
    pub id: String,
    pub name: String,
    size: u64,
    /// Stored in a format that only Bitwarden's own apps read.
    old: bool,
}
/// What the window shows of a passkey.
#[derive(Clone, Serialize)]
pub struct Shown {
    id: String,
    site: String,
    user: String,
    added: String,
}
/// What is known about a passkey without its key.
#[derive(Clone)]
pub struct Passkey {
    pub item: String,
    pub item_name: String,
    pub rev: String,
    /// Its place in the item.
    pub index: usize,
    pub id: Vec<u8>,
    pub rp: String,
    pub rp_name: String,
    /// The website's own id for the user, in base64.
    pub user: String,
    pub user_name: String,
    pub display: String,
    pub counter: u32,
    pub discoverable: bool,
}
/// Overwrites every text in a value that may hold secrets.
pub fn wipe(v: &mut Value) {
    match v {
        Value::String(s) => s.zeroize(),
        Value::Array(a) => a.iter_mut().for_each(wipe),
        Value::Object(o) => o.values_mut().for_each(wipe),
        _ => {}
    }
}
#[derive(Clone, Serialize)]
pub struct Item {
    pub id: String,
    #[serde(rename = "type")]
    kind: &'static str,
    pub name: String,
    data: BTreeMap<&'static str, String>,
    uris: Vec<String>,
    /// How each address is compared with a website: Bitwarden's number, or none for its default.
    #[serde(skip)]
    matches: Vec<Option<u64>>,
    notes: String,
    fields: Vec<Field>,
    pub folder: Option<String>,
    org: Option<String>,
    pub cols: Vec<String>,
    fav: bool,
    created: String,
    changed: String,
    pub deleted: Option<String>,
    archived: bool,
    history: Vec<Old>,
    /// False for shared items the user may only look at.
    pub edit: bool,
    /// Bitwarden wants the master password again before showing this item.
    reprompt: bool,
    /// It was given for this copy, which is the only one that holds the item's hidden values.
    opened: bool,
    /// The organization lets this person use the password but not see it.
    unseen: bool,
    /// Why the contents can't be edited or copied to another vault, if they can't.
    pub fixed: Option<&'static str>,
    pub files: u64,
    #[serde(rename = "fileList")]
    pub file_list: Vec<Attached>,
    passkeys: u64,
    #[serde(rename = "passkeyList")]
    shown_keys: Vec<Shown>,
    #[serde(skip)]
    keys: Vec<Passkey>,
    /// The exact revision, so a save can tell that something else changed the item.
    pub rev: String,
}
impl Drop for Item {
    fn drop(&mut self) {
        self.data.values_mut().for_each(|v| v.zeroize());
        self.notes.zeroize();
    }
}

#[derive(Clone, Serialize)]
pub struct Org {
    id: String,
    name: String,
    role: &'static str,
    /// Whether this person may add collections.
    #[serde(rename = "canAdd")]
    can_add: bool,
}
#[derive(Clone, Serialize)]
pub struct Place {
    pub id: String,
    pub kind: &'static str,
    pub owner: Option<String>,
    pub path: String,
    #[serde(rename = "readOnly")]
    pub read_only: bool,
    /// Whether this person may rename or delete the collection.
    manage: bool,
}
pub struct Login<'a> {
    pub name: &'a str,
    pub user: &'a str,
    pub password: &'a str,
    pub totp: &'a str,
    pub uris: Vec<(&'a str, Option<u64>)>,
    /// Its password can't be read without more from the person.
    pub closed: bool,
    pub archived: bool,
}
/// Something shared through a link. The window gets everything except the text and the link, which opens it.
pub struct Sent {
    pub id: String,
    pub text: Secret,
    pub url: Secret,
    shown: Value,
}
#[derive(Clone, Serialize)]
pub struct View {
    orgs: Vec<Org>,
    places: Vec<Place>,
    pub items: Vec<Item>,
    sends: Vec<Value>,
    premium: bool,
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}
fn opt(v: &Value) -> Option<String> {
    v.as_str().filter(|x| !x.is_empty()).map(str::to_string)
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
impl Item {
    fn read(v: &Value) -> Option<Item> {
        Self::read_as(v, false)
    }
    fn read_as(v: &Value, given: bool) -> Option<Item> {
        let mut fields: Vec<Field> = list(&v["fields"]).iter().enumerate().map(|(from, f)| Field { name: s(&f["name"]), value: s(&f["value"]), hidden: f["type"] == 1, kind: f["type"].as_u64().unwrap_or(0), from }).collect();
        let shape = SHAPES.iter().find(|x| v["type"] == x.1);
        let mut data: BTreeMap<&'static str, String> = shape.map(|x| x.3.iter().map(|(ours, theirs)| (*ours, s(&v[x.2][*theirs]))).collect()).unwrap_or_default();
        if shape.is_none() {
            // Newer types (bank account, licence, passport) appear as notes. Every value starts hidden.
            for o in ["bankAccount", "driversLicense", "passport"].iter().filter_map(|k| v[*k].as_object()) {
                fields.extend(o.iter().map(|(k, x)| Field { name: k.clone(), value: s(x), hidden: true, kind: 1, from: 0 }).filter(|f| !f.value.is_empty()));
            }
        }
        let reprompt = v["reprompt"].as_u64().unwrap_or(0) != 0;
        let unseen = v["viewPassword"] == false;
        let fixed = if !v["partialData"].is_null() || v["name"].is_null() { Some("Bitwarden only sent part of this item, so it can't be edited here.") }
            else if reprompt && !given { Some("This item asks for your master password again. Open it first to edit it.") }
            else if unseen { Some("The organization hides this item's password from you, so it can't be edited here.") }
            else if shape.is_none() { Some("This kind of item can only be edited in Bitwarden for now.") }
            else { None };
        let count = |n: &Value, l: &Value| n.as_u64().unwrap_or(list(l).len() as u64);
        data.retain(|_, x| !x.is_empty());
        Some(Item {
            id: opt(&v["id"])?,
            kind: shape.map_or("note", |x| x.0),
            name: s(&v["name"]),
            data,
            uris: list(&v["login"]["uris"]).iter().map(|u| s(&u["uri"])).collect(),
            matches: list(&v["login"]["uris"]).iter().map(|u| u["match"].as_u64()).collect(),
            notes: s(&v["notes"]),
            fields,
            folder: opt(&v["folderId"]),
            org: opt(&v["organizationId"]),
            cols: list(&v["collectionIds"]).iter().filter_map(opt).collect(),
            fav: v["favorite"] == true,
            created: s(&v["creationDate"]),
            changed: s(&v["revisionDate"]),
            deleted: opt(&v["deletedDate"]),
            archived: opt(&v["archivedDate"]).is_some(),
            history: list(&v["passwordHistory"]).iter().map(|h| Old { value: s(&h["password"]), until: s(&h["lastUsedDate"]) }).collect(),
            edit: v["edit"] != false,
            reprompt,
            opened: reprompt && given,
            unseen,
            fixed,
            files: count(&v["files"], &v["attachments"]),
            file_list: list(&v["fileList"]).iter().filter_map(|f| Some(Attached { id: opt(&f["id"])?, name: s(&f["name"]), size: s(&f["size"]).parse().unwrap_or(0), old: f["old"] == true })).collect(),
            shown_keys: list(&v["passkeyList"]).iter().map(|k| Shown { id: s(&k["credentialId"]), site: s(&k["rpId"]), user: s(&k["userName"]), added: s(&k["creationDate"]) }).collect(),
            // items that ask for the password again, or hide it, never sign in from here
            keys: list(&v["passkeyList"]).iter().enumerate().filter(|_| !reprompt && !unseen && opt(&v["deletedDate"]).is_none() && opt(&v["archivedDate"]).is_none()).filter_map(|(index, k)| Some(Passkey {
                item: opt(&v["id"])?, item_name: s(&v["name"]), rev: s(&v["revisionDate"]), index, id: crate::passkeys::cred_id(k["credentialId"].as_str()?)?, rp: opt(&k["rpId"])?, rp_name: s(&k["rpName"]),
                user: s(&k["userHandle"]).trim_end_matches('=').into(), user_name: s(&k["userName"]), display: s(&k["userDisplayName"]), counter: s(&k["counter"]).parse().unwrap_or(0), discoverable: s(&k["discoverable"]) == "true",
            })).collect(),
            passkeys: count(&v["passkeys"], &v["login"]["fido2Credentials"]),
            rev: s(&v["revisionDate"]),
        })
    }

    /// This item with everything in it, from what the client printed after the master password was given again.
    pub fn open(&self, v: &Value) -> Option<Item> {
        let mut i = Self::read_as(v, true)?;
        (i.files, i.file_list, i.shown_keys, i.passkeys, i.rev, i.changed) = (self.files, self.file_list.clone(), self.shown_keys.clone(), self.passkeys, self.rev.clone(), self.changed.clone());
        Some(i)
    }
    pub fn is_closed(&self) -> bool {
        self.guarded() || self.unseen
    }
    fn guarded(&self) -> bool {
        self.reprompt && !self.opened
    }

    /// A copy with every hidden value taken out.
    pub fn masked(&self) -> Item {
        let mut m = self.clone();
        let hide = |v: &mut String| if !v.is_empty() { v.zeroize(); v.push_str(HELD) };
        m.data.iter_mut().filter(|(k, _)| HIDDEN.contains(k)).for_each(|(_, v)| hide(v));
        m.fields.iter_mut().filter(|f| f.hidden || self.guarded()).for_each(|f| { f.hidden = true; hide(&mut f.value) });
        m.history.iter_mut().for_each(|h| hide(&mut h.value));
        if self.guarded() {
            m.notes.zeroize();
        }
        m
    }

    /// `key` is a data key, `field:N` or `history:N`.
    pub fn secret(&self, key: &str) -> Result<Secret, String> {
        if self.guarded() {
            return Err(format!("{} asks for your master password again. Open it first.", self.name));
        }
        if self.unseen {
            return Err(format!("The organization hides the password for {} from you.", self.name));
        }
        let nth = |p: &str| key.strip_prefix(p).and_then(|n| n.parse::<usize>().ok());
        let v = if let Some(n) = nth("field:") { self.fields.get(n).map(|f| &f.value) }
            else if let Some(n) = nth("history:") { self.history.get(n).map(|h| &h.value) }
            else { self.data.get(key) };
        v.filter(|v| !v.is_empty()).map(|v| Secret::new(v.clone())).ok_or_else(|| format!("{} no longer has that value.", self.name))
    }

    // ---- what agents are told, and what may be used for them
    /// Names only. Cards, identities and SSH keys are not for agents.
    /// The text, if this is a note only its owner can write.
    pub fn personal_note(&self) -> Option<&str> {
        (self.kind == "note" && self.org.is_none() && !self.reprompt).then_some(self.notes.as_str())
    }
    pub fn place(&self) -> (Option<String>, bool) {
        (self.folder.clone(), self.fav)
    }
    pub fn for_agents(&self) -> Option<Value> {
        if !["login", "note"].contains(&self.kind) {
            return None;
        }
        if self.reprompt || self.unseen {
            return Some(json!({ "name": self.name, "note": "This item can't be used by agents, because it asks for the master password or hides its password." }));
        }
        let mut fields: Vec<&str> = ["username", "password", "totp"].into_iter().filter(|k| self.data.contains_key(k)).collect();
        if !self.notes.is_empty() { fields.push("notes") }
        fields.extend(self.fields.iter().filter(|f| f.kind < 2 && !f.name.is_empty() && !f.value.is_empty()).map(|f| f.name.as_str()));
        Some(json!({ "name": self.name, "username": self.data.get("username"), "sites": self.uris, "fields": fields }))
    }
    /// A login whose password may be used here.
    pub fn login(&self) -> Option<Login<'_>> {
        let get = |k| self.data.get(k).map_or("", String::as_str);
        (self.kind == "login" && self.deleted.is_none()).then(|| Login { name: &self.name, user: get("username"), password: get("password"), totp: get("totp"), uris: self.uris.iter().map(String::as_str).zip(self.matches.iter().copied()).collect(), closed: self.reprompt || self.unseen, archived: self.archived })
    }
    /// Whether an imported item says exactly what this one does. Of an item that asks for the master password again
    /// only the open parts can be compared.
    pub fn repeats(&self, o: &Item) -> bool {
        if self.guarded() {
            let open = |i: &Item| i.data.iter().filter(|(k, _)| !HIDDEN.contains(k)).map(|(k, v)| (*k, v.clone())).collect::<Vec<_>>();
            return o.reprompt && self.kind == o.kind && self.name == o.name && self.uris == o.uris && open(self) == open(o);
        }
        self.kind == o.kind && self.name == o.name && self.data == o.data && self.uris == o.uris && self.notes == o.notes
            && self.fields.iter().map(|f| (&f.name, &f.value)).eq(o.fields.iter().map(|f| (&f.name, &f.value)))
    }
    pub fn from_file(v: &Value) -> Option<Item> {
        let mut v = v.clone();
        v["id"] = "new".into();
        let i = Self::read_as(&v, true);
        wipe(&mut v);
        i
    }
    pub fn is_archived(&self) -> bool {
        self.archived
    }
    pub fn is_personal(&self) -> bool {
        self.org.is_none()
    }
    pub fn addresses(&self) -> &[String] {
        &self.uris
    }
    /// The value meant when none is named.
    pub fn agent_field(&self) -> &'static str {
        if self.kind == "note" { "notes" } else { "password" }
    }
    pub fn agent_value(&self, field: &str) -> Result<Secret, String> {
        if !["login", "note"].contains(&self.kind) {
            return Err("Agents can only use logins and notes.".into());
        }
        match field {
            "username" | "password" | "totp" => self.secret(field),
            "notes" if !self.reprompt && !self.unseen && !self.notes.is_empty() => Ok(Secret::new(self.notes.clone())),
            _ => self.fields.iter().position(|f| f.name == field && f.kind < 2).ok_or(format!("{} has no field called {field}.", self.name)).and_then(|n| self.secret(&format!("field:{n}"))),
        }
    }

    /// The field that holds exactly this, of an item agents could use.
    pub fn holding(&self, value: &str) -> Option<&str> {
        if !["login", "note"].contains(&self.kind) || self.reprompt || self.unseen || self.archived || self.deleted.is_some() { return None }
        ["password", "notes"].into_iter().chain(self.fields.iter().filter(|f| f.kind < 2 && !f.name.is_empty()).map(|f| f.name.as_str())).find(|k| self.agent_value(k).is_ok_and(|x| x.as_str() == value))
    }
    /// Whether the notes have it somewhere among other text.
    pub fn mentions(&self, value: &str) -> bool {
        !self.reprompt && !self.unseen && !self.archived && self.deleted.is_none() && self.notes.contains(value)
    }

    /// Why this item can't be copied to another vault, or with `keep` off, moved there.
    pub fn stuck(&self, keep: bool) -> Option<String> {
        if self.fixed.is_some() {
            return Some(format!("{} can't be copied to another vault from here.", self.name));
        }
        (self.files > 0 && !keep).then(|| format!("{} has attached files, which can't be copied. Keep the original.", self.name))
    }

    // ---- the same login saved twice
    pub fn can_merge(&self) -> bool {
        self.kind == "login" && self.deleted.is_none() && !self.archived && self.edit && self.fixed.is_none()
    }
    pub fn same_owner(&self, o: &Item) -> bool {
        self.org == o.org
    }
    pub fn same_password(&self, o: &Item) -> bool {
        self.data.get("password") == o.data.get("password")
    }
    /// Which copy to keep: passkeys and files can't be moved, and after that the newest knows best.
    pub fn weight(&self) -> (bool, bool, bool, &str) {
        (self.passkeys > 0, self.files > 0, self.data.contains_key("password"), &self.changed)
    }
    /// The same person on the same website. Without websites the names have to match.
    pub fn twin(&self, o: &Item) -> bool {
        let user = |i: &Item| i.data.get("username").map(|u| u.trim().to_lowercase()).unwrap_or_default();
        let name = |i: &Item| i.name.trim().to_lowercase();
        if !self.same_owner(o) || user(self) != user(o) { return false }
        let hosts = |i: &Item| i.uris.iter().filter_map(|u| crate::health::host(u)).collect::<Vec<_>>();
        let (a, b) = (hosts(self), hosts(o));
        // two logins without a username may be two different things on one website
        if a.is_empty() || b.is_empty() || user(self).is_empty() { return name(self) == name(o) && (a.is_empty() || b.is_empty() || a.iter().any(|h| b.contains(h))) }
        a.iter().any(|h| b.contains(h))
    }
    /// The changes that put everything the others know into this one, or why that can't be done.
    pub fn merge(&self, others: &[&Item]) -> Result<Value, String> {
        let (mut uris, mut notes, mut totp, mut password) = (vec![], self.notes.clone(), self.data.get("totp").cloned(), self.data.get("password").cloned());
        let user = |i: &Item| i.data.get("username").map(|u| u.trim().to_string()).unwrap_or_default();
        let (mut username, mut names): (String, Vec<String>) = (user(self), vec![]);
        let (mut fields, mut history, mut older, mut folder, mut fav): (Vec<&Field>, Vec<&String>, Vec<&String>, _, _) = (vec![], vec![], vec![], self.folder.clone(), self.fav);
        for o in others {
            let places = |i: &Item| { let mut c = i.cols.clone(); c.sort(); c };
            if places(self) != places(o) { return Err("They are in different collections, so merging could show one to more people. Put them in the same collections first.".into()) }
            if o.fields.iter().any(|f| f.kind > 2 && !self.fields.iter().any(|x| x.kind == f.kind && x.name == f.name)) { return Err(format!("{} has a linked field, which can't be moved. Keep that one.", o.name)) }
            let rule = |i: &Item, u: &String| i.uris.iter().position(|x| x == u).and_then(|n| i.matches.get(n).copied().flatten());
            if o.uris.iter().any(|u| self.uris.contains(u) && rule(self, u) != rule(o, u)) { return Err("They match the same website by different rules. Make those the same first.".into()) }
            if o.passkeys > 0 && self.passkeys > 0 { return Err("Both have a passkey, and only one can stay. Open the one with the passkey you don't need and delete that passkey first.".into()) }
            if o.passkeys > 0 { return Err(format!("{} has a passkey, which can't be moved. Keep that one.", o.name)) }
            if o.files > 0 { return Err(format!("{} has attached files, which can't be moved. Keep that one.", o.name)) }
            // logins the person picked may have different usernames, and the kept one has room for one
            let u = user(o);
            if username.is_empty() { username = u } else if !u.is_empty() && u.to_lowercase() != username.to_lowercase() && !names.contains(&u) && !self.fields.iter().any(|f| f.value == u) { names.push(u) }
            if let Some(t) = o.data.get("totp") {
                if totp.as_ref().is_some_and(|x| x != t) { return Err("They have different one-time codes, so they may be two accounts.".into()) }
                totp = Some(t.clone());
            }
            for (n, u) in o.uris.iter().enumerate().filter(|(_, u)| !u.is_empty() && !self.uris.contains(u)) {
                if o.matches.get(n).copied().flatten().is_some() { return Err(format!("{} has a website with its own matching rule. Keep that one.", o.name)) }
                if !uris.contains(&u) { uris.push(u) }
            }
            if !o.notes.trim().is_empty() && !notes.contains(o.notes.trim()) { notes = [notes.trim_end(), o.notes.trim()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n\n") }
            let known = |f: &&Field| self.fields.iter().chain(fields.iter().copied()).any(|x| x.name == f.name && x.value == f.value);
            let new: Vec<_> = o.fields.iter().filter(|f| f.kind < 3 && !known(f)).collect();
            fields.extend(new);
            match o.data.get("password") {
                Some(p) if password.is_none() => password = Some(p.clone()),
                Some(p) if Some(p) != password.as_ref() && !history.contains(&p) && !self.history.iter().any(|h| h.value == *p) => history.push(p),
                _ => {}
            }
            older.extend(o.history.iter().map(|h| &h.value));
            folder = folder.or(o.folder.clone());
            fav |= o.fav;
        }
        for p in older { if Some(p) != password.as_ref() && !p.is_empty() && !history.contains(&p) && !self.history.iter().any(|h| h.value == *p) { history.push(p) } }
        if !history.is_empty() && history.len() + self.history.len() > 5 { return Err("Together they have more old passwords than Bitwarden keeps, so some would be lost.".into()) }
        let mut set = serde_json::Map::new();
        if notes != self.notes { set.insert("/notes".into(), notes.into()); }
        if username != user(self) { set.insert("/login/username".into(), username.into()); }
        for (k, v) in [("totp", totp), ("password", password)] {
            if let Some(v) = v.filter(|v| self.data.get(k) != Some(v)) { set.insert(format!("/login/{k}"), v.into()); }
        }
        let mut ops = vec![];
        if !set.is_empty() || !uris.is_empty() || !fields.is_empty() || !names.is_empty() || !history.is_empty() || folder != self.folder || fav != self.fav {
            ops.push(json!({
                "op": "edit", "id": self.id, "revision": self.rev, "set": set, "history": history, "folder": folder, "favorite": fav,
                "uris": (!uris.is_empty()).then(|| (0..self.uris.len()).map(|n| json!({ "from": n, "uri": null })).chain(uris.iter().map(|u| json!({ "from": null, "uri": u }))).collect::<Vec<_>>()),
                "fields": (!fields.is_empty() || !names.is_empty()).then(|| self.fields.iter().enumerate().map(|(n, f)| json!({ "from": n, "name": null, "value": null, "type": f.kind })).chain(fields.iter().map(|f| json!({ "from": null, "name": f.name, "value": f.value, "type": f.kind }))).chain(names.iter().map(|n| json!({ "from": null, "name": "Other username", "value": n, "type": 0 }))).collect::<Vec<_>>()),
            }));
        }
        Ok(ops.into())
    }
    /// The change that takes one passkey out.
    pub fn drop_passkey(&self, key: &str) -> Result<Value, String> {
        if let Some(why) = self.fixed { return Err(why.into()) }
        if !self.edit { return Err("You can view this login but not change it.".into()) }
        let index = self.shown_keys.iter().position(|k| !key.is_empty() && k.id == key).ok_or("That passkey is no longer there.")?;
        Ok(json!([{ "op": "removePasskey", "id": self.id, "revision": self.rev, "index": index }]))
    }
    /// The change that gives a login a new password. The old one stays in its history.
    pub fn new_password(&self, password: &str) -> Result<Value, String> {
        if let Some(why) = self.fixed { return Err(why.into()) }
        if self.kind != "login" || !self.edit { return Err("You can view this login but not change it.".into()) }
        let old: Vec<_> = self.data.get("password").into_iter().collect();
        Ok(json!([{ "op": "edit", "id": self.id, "revision": self.rev, "set": { "/login/password": password }, "history": old, "folder": self.folder, "favorite": self.fav, "uris": null, "fields": null }]))
    }

    /// Whether two synced copies hold the same thing now. Older passwords and favorite marks may differ.
    pub fn in_step(&self, o: &Item) -> bool {
        let same_fields = self.fields.len() == o.fields.len() && self.fields.iter().zip(&o.fields).all(|(a, b)| a.name == b.name && a.value == b.value && a.kind == b.kind);
        self.kind == o.kind && self.name == o.name && self.data == o.data && self.uris == o.uris && self.notes == o.notes && self.passkeys == o.passkeys
            && same_fields && self.keys.iter().map(|k| &k.id).eq(o.keys.iter().map(|k| &k.id))
    }
    /// Probably the same thing kept twice, though not identical.
    pub fn looks_like(&self, o: &Item) -> bool {
        self.kind == o.kind && self.name.trim().to_lowercase() == o.name.trim().to_lowercase() && self.data.get("username") == o.data.get("username")
    }
    /// Whether a copy in another vault holds everything this one does.
    pub fn same_contents(&self, o: &Item) -> bool {
        self.in_step(o) && self.history.iter().map(|h| &h.value).eq(o.history.iter().map(|h| &h.value))
    }

    /// The changes that turn this item into the draft. Values the window never saw come back as `HELD` and stay as they are.
    pub fn edit(&self, d: &Draft) -> Result<Value, String> {
        if let Some(why) = self.fixed {
            return Err(why.into());
        }
        let shape = SHAPES.iter().find(|x| x.0 == self.kind).ok_or("This kind of item can't be edited here.")?;
        let (mut set, mut history) = (serde_json::Map::new(), vec![]);
        let mut put = |at: String, old: &str, new: &str| if new != HELD && new != old { set.insert(at, new.into()); };
        put("/name".into(), &self.name, d.name.trim());
        put("/notes".into(), &self.notes, &d.notes);
        for (ours, theirs) in shape.3 {
            let old = self.data.get(ours).map_or("", String::as_str);
            let new = d.data.get(*ours).map_or("", String::as_str);
            if *ours == "password" && !old.is_empty() && new != HELD && new != old {
                history.push(old.to_string());
            }
            put(format!("/{}/{theirs}", shape.2), old, new);
        }

        // An address that is still there keeps its settings wherever it moved. One typed over an old one takes its place.
        let mut free: Vec<bool> = self.uris.iter().map(|_| true).collect();
        let mut uris: Vec<(Option<usize>, Option<&String>)> = d.uris.iter().map(|u| {
            let from = self.uris.iter().enumerate().position(|(n, x)| x == u && free[n]);
            if let Some(n) = from { free[n] = false; }
            (from, from.is_none().then_some(u))
        }).collect();
        for (n, u) in uris.iter_mut().enumerate().filter(|(_, u)| u.0.is_none()) {
            if free.get(n) == Some(&true) { free[n] = false; u.0 = Some(n); }
        }
        let uris_same = uris.len() == self.uris.len() && uris.iter().enumerate().all(|(n, u)| *u == (Some(n), None));

        let mut fields = vec![];
        for f in &d.fields {
            let old = f.from.map(|n| self.fields.get(n).ok_or("This item's fields changed in the meantime. Open it again.")).transpose()?;
            if old.is_none() && f.value == HELD {
                return Err("A hidden field is missing its value.".into());
            }
            let new = |old: Option<&String>, new: &String| (new != HELD && old != Some(new)).then(|| new.clone());
            let value = new(old.map(|o| &o.value), &f.value);
            if let Some(o) = old.filter(|o| o.hidden && !o.value.is_empty() && value.is_some()) {
                history.push(format!("{}: {}", o.name, o.value));
            }
            fields.push(json!({ "from": f.from, "name": new(old.map(|o| &o.name), &f.name), "value": value, "type": f.kind }));
        }
        let fields_same = d.fields.len() == self.fields.len() && fields.iter().enumerate().all(|(n, f)| f["from"] == n && f["name"].is_null() && f["value"].is_null() && f["type"] == self.fields[n].kind);

        let mut ops = vec![];
        if !(set.is_empty() && uris_same && fields_same) || d.folder != self.folder || d.fav != self.fav {
            ops.push(json!({
                "op": "edit", "id": self.id, "revision": d.rev, "set": set, "history": history, "folder": d.folder, "favorite": d.fav,
                "uris": (!uris_same).then(|| uris.iter().map(|u| json!({ "from": u.0, "uri": u.1 })).collect::<Vec<_>>()),
                "fields": (!fields_same).then_some(fields),
            }));
        }
        let missing = |a: &[String], b: &[String]| a.iter().filter(|c| !b.contains(c)).cloned().collect::<Vec<_>>();
        let (add, remove) = (missing(&d.cols, &self.cols), missing(&self.cols, &d.cols));
        if let Some(org) = self.org.as_ref().filter(|_| !add.is_empty() || !remove.is_empty()) {
            // last, because it also counts as a change to the item
            ops.push(json!({ "op": "collections", "org": org, "ids": [self.id], "add": add, "remove": remove }));
        }
        Ok(ops.into())
    }
}

/// What the item editor sends back.
#[derive(Deserialize)]
pub struct Draft {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    data: HashMap<String, String>,
    uris: Vec<String>,
    notes: String,
    fields: Vec<DraftField>,
    folder: Option<String>,
    fav: bool,
    org: Option<String>,
    cols: Vec<String>,
    #[serde(default)]
    rev: String,
}
#[derive(Deserialize)]
struct DraftField {
    from: Option<usize>,
    name: String,
    value: String,
    kind: u64,
}
impl Drop for Draft {
    fn drop(&mut self) {
        self.data.values_mut().for_each(|v| v.zeroize());
        self.fields.iter_mut().for_each(|f| f.value.zeroize());
        self.notes.zeroize();
    }
}
impl Draft {
    /// The change that adds this as a new item, which the answer calls `new`.
    pub fn create(&self) -> Result<Value, String> {
        let shape = SHAPES.iter().find(|x| x.0 == self.kind).ok_or("This kind of item can't be added here.")?;
        let mut part: serde_json::Map<String, Value> = shape.3.iter().filter_map(|(ours, theirs)| Some((theirs.to_string(), self.data.get(*ours)?.clone().into()))).collect();
        if shape.0 == "login" {
            part.insert("uris".into(), self.uris.iter().map(|u| json!({ "uri": u })).collect());
        }
        let fields: Vec<_> = self.fields.iter().map(|f| json!({ "type": f.kind, "name": f.name, "value": f.value })).collect();
        let item = json!({ "type": shape.1, "name": self.name.trim(), "notes": self.notes, "favorite": self.fav, "fields": fields, shape.2: part });
        Ok(json!([{ "op": "create", "ref": "new", "item": item, "folder": self.folder, "org": self.org, "cols": self.cols }]))
    }
}

pub struct Vault {
    pub items: Vec<Item>,
    pub places: Vec<Place>,
    pub sends: Vec<Sent>,
}
impl Vault {
    pub fn sent(&self, id: &str) -> Result<&Sent, String> {
        self.sends.iter().find(|s| s.id == id).ok_or("That Send is no longer there.".into())
    }
    /// What the quick search box may know: enough to find an item, and which values it has.
    pub fn brief(&self) -> Vec<Value> {
        let path = |id: &String| self.places.iter().find(|p| p.id == *id).map(|p| p.path.as_str());
        self.items.iter().filter(|i| i.deleted.is_none() && !i.archived).map(|i| {
            let has: Vec<_> = ["username", "password", "totp"].into_iter().filter(|k| i.kind == "login" && i.data.contains_key(k)).collect();
            json!({ "id": i.id, "type": i.kind, "name": i.name, "username": i.data.get("username"), "uris": i.uris, "fav": i.fav, "has": has, "closed": i.is_closed(), "place": i.folder.iter().chain(&i.cols).find_map(path) })
        }).collect()
    }
    pub fn passkeys(&self) -> Vec<Passkey> {
        self.items.iter().flat_map(|i| i.keys.clone()).collect()
    }
    pub fn item(&self, id: &str) -> Result<&Item, String> {
        self.items.iter().find(|i| i.id == id).ok_or("That item is no longer in this vault.".into())
    }
    pub fn read(raw: Raw) -> (Vault, View) {
        let mut items: Vec<Item> = raw.items.iter().filter_map(Item::read).collect();
        // The CLI can list the same item under more than one filter.
        let mut seen = std::collections::HashSet::new();
        items.retain(|i| seen.insert(i.id.clone()));
        let place = |kind, v: &Value| Some(Place { id: opt(&v["id"])?, kind, owner: opt(&v["organizationId"]), path: s(&v["name"]), read_only: v["readOnly"] == true, manage: v["manage"] == true && v["type"] != 1 });
        let mut places: Vec<Place> = raw.folders.iter().filter_map(|f| place("folder", f)).collect();
        places.extend(raw.collections.iter().filter_map(|c| place("col", c)));
        let admin = |o: &Value| o["type"].as_u64().is_some_and(|t| t < 2);
        let orgs = raw.orgs.iter().filter_map(|o| Some(Org { id: opt(&o["id"])?, name: s(&o["name"]), role: if admin(o) { "admin" } else { "member" }, can_add: admin(o) || o["limitCollectionCreation"] == false })).collect();
        let sends: Vec<Sent> = raw.sends.into_iter().filter_map(|mut x| {
            let mut take = |k: &str| match x[k].take() { Value::String(t) => Secret::new(t), _ => Secret::default() };
            let (text, url) = (take("text"), take("url"));
            Some(Sent { id: opt(&x["id"])?, text, url, shown: x })
        }).collect();
        let view = View { orgs, places: places.clone(), items: items.iter().map(Item::masked).collect(), sends: sends.iter().map(|x| x.shown.clone()).collect(), premium: raw.premium };
        (Vault { items, places, sends }, view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_never_receives_a_hidden_value() {
        let raw = Raw { items: vec![
            json!({"id":"1","type":1,"name":"Router","login":{"username":"admin","password":"SECRET-1","totp":"SECRET-2","uris":[{"uri":"https://r.example"}]},
                "fields":[{"name":"PIN","value":"SECRET-3","type":1},{"name":"Serial","value":"plain","type":0}],"passwordHistory":[{"password":"SECRET-4","lastUsedDate":"2026-01-01T00:00:00Z"}]}),
            json!({"id":"2","type":3,"name":"Card","card":{"number":"SECRET-5","code":"SECRET-6","expMonth":"4","expYear":"2030"}}),
            json!({"id":"3","type":4,"name":"Me","identity":{"firstName":"Sam","ssn":"SECRET-7","passportNumber":"SECRET-8","licenseNumber":"SECRET-9"}}),
            json!({"id":"4","type":5,"name":"Key","sshKey":{"privateKey":"SECRET-10","publicKey":"pub"}}),
            json!({"id":"5","type":6,"name":"Bank","bankAccount":{"accountNumber":"SECRET-11"}}),
            json!({"id":"6","type":2,"name":"Asks again","reprompt":1,"notes":"SECRET-12","fields":[{"name":"x","value":"SECRET-13","type":0}]}),
            json!({"id":"1","type":1,"name":"Router again"}),
        ], ..Default::default() };
        let (v, view) = Vault::read(raw);
        let out = serde_json::to_string(&view).unwrap();
        assert!(!out.contains("SECRET"), "{out}");
        assert!(out.contains("admin") && out.contains("plain") && out.contains("2030"));
        assert_eq!(view.items.len(), 6);
        let r = v.item("1").unwrap();
        assert_eq!(r.secret("password").unwrap().as_str(), "SECRET-1");
        assert_eq!(r.secret("field:0").unwrap().as_str(), "SECRET-3");
        assert_eq!(r.secret("history:0").unwrap().as_str(), "SECRET-4");
        assert!(r.secret("field:9").is_err());
        assert!(v.item("6").unwrap().secret("field:0").is_err());
    }

    fn draft(v: Value) -> Draft {
        serde_json::from_value(v).unwrap()
    }
    fn login() -> Item {
        Item::read(&json!({"id":"1","type":1,"name":"Router","revisionDate":"r1","folderId":"f","notes":"n","organizationId":"o","collectionIds":["c1"],
            "login":{"username":"admin","password":"old","totp":"T","uris":[{"uri":"https://a"},{"uri":"https://b"}]},
            "fields":[{"name":"PIN","value":"1","type":1},{"name":"Linked","value":null,"type":3}]})).unwrap()
    }

    #[test]
    fn an_edit_sends_only_what_changed_and_leaves_held_values_alone() {
        let i = login();
        let same = json!({"type":"login","name":"Router","rev":"r1","data":{"username":"admin","password":HELD,"totp":HELD},"uris":["https://a","https://b"],"notes":"n",
            "fields":[{"from":0,"name":"PIN","value":HELD,"kind":1},{"from":1,"name":"Linked","value":"","kind":3}],"folder":"f","fav":false,"org":"o","cols":["c1"]});
        assert_eq!(i.edit(&draft(same.clone())).unwrap(), json!([]));

        let mut d = same.clone();
        d["data"] = json!({"username":"admin","password":"new"});
        d["uris"] = json!(["https://b", "https://c", "https://d"]);
        d["fields"] = json!([{"from":1,"name":"Linked","value":"","kind":3},{"from":0,"name":"PIN","value":"2","kind":1}]);
        d["cols"] = json!(["c2"]);
        let ops = i.edit(&draft(d)).unwrap();
        assert_eq!(ops[0]["set"], json!({"/login/password":"new","/login/totp":""}));
        assert_eq!(ops[0]["history"], json!(["old", "PIN: 1"]));
        assert_eq!(ops[0]["uris"], json!([{"from":1,"uri":null},{"from":null,"uri":"https://c"},{"from":null,"uri":"https://d"}]));
        assert_eq!(ops[0]["fields"][1], json!({"from":0,"name":null,"value":"2","type":1}));
        assert_eq!(ops[1], json!({"op":"collections","org":"o","ids":["1"],"add":["c2"],"remove":["c1"]}));

        let mut d = same;
        d["uris"] = json!(["https://a", "https://b2"]);
        assert_eq!(i.edit(&draft(d)).unwrap()[0]["uris"], json!([{"from":0,"uri":null},{"from":1,"uri":"https://b2"}]), "typing over an address keeps its settings");
    }

    #[test]
    fn merging_keeps_everything_or_says_why_not() {
        let item = |id: &str, extra: Value| {
            let mut v = json!({"id":id,"type":1,"name":"Shop","revisionDate":id,"login":{"username":"me@x.example","password":"p1","uris":[{"uri":"https://shop.example/login"}]}});
            for (k, x) in extra.as_object().unwrap() { if k == "login" { v["login"].as_object_mut().unwrap().extend(x.as_object().unwrap().clone()) } else { v[k] = x.clone() } }
            Item::read(&v).unwrap()
        };
        let a = item("a", json!({"fields":[{"name":"PIN","value":"1","type":1}]}));
        let b = item("b", json!({"name":"shop.example","folderId":"f","favorite":true,"notes":"call Ann","fields":[{"name":"PIN","value":"1","type":1},{"name":"PIN","value":"2","type":1}],"login":{"username":"ME@x.example","password":"p2","totp":"T","uris":[{"uri":"https://www.shop.example"}]}}));
        assert!(a.twin(&b) && b.twin(&a) && !a.same_password(&b));
        let ops = a.merge(&[&b]).unwrap();
        assert_eq!(ops.as_array().unwrap().len(), 1);
        assert_eq!(ops[0]["set"], json!({"/notes":"call Ann","/login/totp":"T"}));
        assert_eq!(ops[0]["history"], json!(["p2"]));
        assert_eq!((&ops[0]["folder"], &ops[0]["favorite"]), (&json!("f"), &json!(true)));
        assert_eq!(ops[0]["uris"], json!([{"from":0,"uri":null},{"from":null,"uri":"https://www.shop.example"}]));
        assert_eq!(ops[0]["fields"], json!([{"from":0,"name":null,"value":null,"type":1},{"from":null,"name":"PIN","value":"2","type":1}]));
        assert_eq!(a.merge(&[&item("c", json!({}))]).unwrap(), json!([]), "an exact copy adds nothing");

        for bad in [json!({"files":1}), json!({"passkeys":1}), json!({"login":{"uris":[{"uri":"https://pay.shop.example","match":5}]}})] {
            assert!(a.merge(&[&item("d", bad.clone())]).is_err(), "{bad}");
        }
        // picked by hand: the other username is kept too
        let mail = item("v", json!({"login":{"username":"me@mail.example"}}));
        let handle = item("w", json!({"passkeys":1,"passkeyList":[{"credentialId":"c1","rpId":"shop.example"}],"login":{"username":"me"}}));
        assert_eq!(handle.merge(&[&mail]).unwrap()[0]["fields"], json!([{"from":null,"name":"Other username","value":"me@mail.example","type":0}]));
        assert!(mail.merge(&[&handle]).unwrap_err().contains("Keep that one") && handle.merge(&[&handle]).unwrap_err().contains("Both have a passkey"));
        assert_eq!(item("x", json!({"login":{"username":null}})).merge(&[&mail]).unwrap()[0]["set"]["/login/username"], "me@mail.example");
        assert_eq!(handle.drop_passkey("c1").unwrap()[0]["index"], 0);
        assert!(handle.drop_passkey("c2").is_err() && handle.drop_passkey("").is_err());
        // nothing gets lost or shown to more people without a word
        let (admins, everyone) = (item("p", json!({"organizationId":"o","collectionIds":["admins"]})), item("q", json!({"organizationId":"o","collectionIds":["everyone"]})));
        assert!(admins.merge(&[&everyone]).unwrap_err().contains("different collections"));
        let past = |n: usize, t: &str| json!({"passwordHistory": (0..n).map(|i| json!({"password": format!("{t}{i}"), "lastUsedDate": "x"})).collect::<Vec<_>>()});
        assert!(item("r", past(3, "a")).merge(&[&item("s", past(3, "b"))]).unwrap_err().contains("old passwords"));
        assert_eq!(item("r", past(2, "a")).merge(&[&item("s", past(3, "b"))]).unwrap()[0]["history"], json!(["b0", "b1", "b2"]));
        assert!(item("t", json!({"fields":[]})).merge(&[&item("u", json!({"fields":[{"type":3,"name":"Same as user","value":null}]}))]).is_err());
        assert!(item("e", json!({"login":{"totp":"X"}})).merge(&[&b]).is_err());
        assert!(!a.twin(&item("f", json!({"login":{"username":"other"}}))) && !a.twin(&item("g", json!({"organizationId":"o"}))) && !a.twin(&item("h", json!({"login":{"uris":[{"uri":"https://else.example"}]}}))));
        assert!(!item("i", json!({"name":"One","login":{"username":null}})).twin(&item("j", json!({"name":"Two","login":{"username":null}}))));
        assert!(!item("k", json!({"reprompt":1})).can_merge() && !item("l", json!({"deletedDate":"x"})).can_merge() && !item("m", json!({"edit":false})).can_merge());
        assert_eq!(a.new_password("p9").unwrap()[0]["history"], json!(["p1"]));
    }

    #[test]
    fn items_that_hide_something_cannot_be_edited_or_copied() {
        for extra in [json!({"reprompt":1}), json!({"viewPassword":false}), json!({"type":6}), json!({"partialData":"{}"})] {
            let mut v = json!({"id":"1","type":1,"name":"x","login":{"password":"SECRET"}});
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let i = Item::read(&v).unwrap();
            assert!(i.fixed.is_some() && i.stuck(true).is_some(), "{extra}");
        }
        let mut i = login();
        assert!(i.stuck(false).is_none());
        i.files = 1;
        assert!(i.stuck(false).is_some() && i.stuck(true).is_none());
    }
}

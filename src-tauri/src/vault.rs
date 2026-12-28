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
    /// The websites they are for.
    #[serde(rename = "passkeySites")]
    sites: Vec<String>,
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
            sites: list(&v["passkeyList"]).iter().map(|k| s(&k["rpId"])).filter(|r| !r.is_empty()).collect(),
            // items that ask for the password again, or hide it, never sign in from here
            keys: list(&v["passkeyList"]).iter().enumerate().filter(|_| !reprompt && !unseen && opt(&v["deletedDate"]).is_none()).filter_map(|(index, k)| Some(Passkey {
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
        (i.files, i.file_list, i.sites, i.passkeys, i.rev, i.changed) = (self.files, self.file_list.clone(), self.sites.clone(), self.passkeys, self.rev.clone(), self.changed.clone());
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

    /// Why this item can't be copied to another vault, or with `keep` off, moved there.
    pub fn stuck(&self, keep: bool) -> Option<String> {
        if self.fixed.is_some() {
            return Some(format!("{} can't be copied to another vault from here.", self.name));
        }
        (self.files > 0 && !keep).then(|| format!("{} has attached files, which can't be copied. Keep the original.", self.name))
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

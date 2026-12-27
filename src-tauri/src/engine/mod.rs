//! What the app needs from a Bitwarden client. Each account uses one of two adapters: `bw`, the official tool, which
//! only reads here, or `rbw`, which is faster and can also change folders and move items.
pub mod bw;
pub mod rbw;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zeroize::Zeroizing;

pub type Secret = Zeroizing<String>;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub email: String,
    pub server: String,
    pub line: String,
    #[serde(default = "official")]
    pub engine: String,
}
/// Accounts saved before there was a choice.
fn official() -> String {
    "bw".into()
}

/// The client locked the vault on its own, for example after the computer slept.
pub const SELF_LOCKED: &str = "That vault locked itself. Unlock it again.";

/// What happened to a batch of changes. `made` maps the caller's names for new folders to their real ids.
#[derive(Default)]
pub struct Change {
    pub made: std::collections::HashMap<String, String>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CodeKind {
    /// Authenticator, email or YubiKey code.
    Twostep,
    /// Bitwarden emails this when it sees a new device.
    Device,
}

pub enum Step {
    Open(Secret),
    NeedCode(CodeKind),
    NeedMethod,
}

/// Decrypted objects exactly as the client returned them.
#[derive(Default)]
pub struct Raw {
    pub items: Vec<Value>,
    pub folders: Vec<Value>,
    pub collections: Vec<Value>,
    pub orgs: Vec<Value>,
}

/// What an adapter supports, so the interface can hide the rest.
#[derive(Clone, Copy, Serialize)]
pub struct Caps {
    pub collections: bool,
    pub write: bool,
}

pub trait Backend: Send + Sync {
    fn name(&self) -> &'static str;
    fn caps(&self) -> Caps;
    /// Checks that the client can run, and returns its version.
    fn ready(&self) -> Result<String>;
    /// Unlocks, signing in first if this account has not been used here before.
    fn unlock(&self, a: &Account, password: &Secret, method: Option<u8>) -> Result<Step>;
    /// Answers the code that `unlock` asked for.
    fn answer(&self, a: &Account, code: &str) -> Result<Step>;
    fn cancel(&self, a: &Account);
    fn sync(&self, a: &Account, session: &Secret) -> Result<()>;
    fn load(&self, a: &Account, session: &Secret) -> Result<Raw>;
    /// Makes a list of changes, in order. The format is documented in rbw-windows/src/vault.rs.
    fn change(&self, _: &Account, _ops: &Value) -> Result<Change> {
        Err("This vault is read-only.".into())
    }
    /// Whole items, passkeys included, ready to be created in another vault.
    fn export(&self, _: &Account, _ids: &[String]) -> Result<Vec<Value>> {
        Err("This vault is read-only.".into())
    }
    /// Called every couple of minutes while a vault is open.
    fn keep(&self, _: &Account) {}
    fn lock(&self, a: &Account);
    fn sign_out(&self, a: &Account) -> Result<()>;
}

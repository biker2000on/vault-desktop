// Shared by build.rs, the helper and the app. Test builds have their own identity, so they never answer for the real app.
#[allow(dead_code)]
pub const PACKAGE: &str = if cfg!(debug_assertions) { "VaultDesktop.Passkeys.Dev" } else { "VaultDesktop.Passkeys" };
pub const NAME: &str = if cfg!(debug_assertions) { "Vault Desktop (test build)" } else { "Vault Desktop" };
pub const CLASS: &str = if cfg!(debug_assertions) { "4a346ac8-4adc-4a00-a421-19855442e707" } else { "85c87d87-c9ea-4e06-bc6f-7110525365f3" };
#[allow(dead_code)]
pub const PUBLISHER: &str = "CN=Vault Desktop Local";

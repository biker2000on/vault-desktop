//! Registers the passkey helper's package with Windows for this user, and removes it. The helper can't do this itself:
//! removing a package closes every program in it.
use crate::engine::Result;
use std::path::Path;
use windows::{
    core::HSTRING,
    Foundation::Uri,
    Management::Deployment::{PackageManager, RegisterPackageOptions, RemovalOptions},
};

#[allow(dead_code)]
#[path = "../../passkey-helper/ids.rs"]
mod ids;

const NO_DEVELOPER_MODE: u32 = 0x80073CFF;

fn say(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {} ({:#010X})", e.message(), e.code().0)
}
fn uri(p: &Path) -> Result<Uri> {
    Uri::CreateUri(&HSTRING::from(p.as_os_str())).map_err(say("Bad path"))
}
fn manager() -> Result<PackageManager> {
    PackageManager::new().map_err(say("Could not reach the Windows package manager"))
}
pub fn add(dir: &Path) -> Result<()> {
    // a package that points at another folder has to go first
    remove()?;
    let o = RegisterPackageOptions::new().map_err(say("Could not prepare the registration"))?;
    o.SetExternalLocationUri(&uri(dir)?).and_then(|()| o.SetDeveloperMode(true)).map_err(say("Could not prepare the registration"))?;
    let r = manager()?.RegisterPackageByUriAsync(&uri(&dir.join("AppxManifest.xml"))?, &o).and_then(|x| x.join()).map_err(say("Windows did not register the helper"))?;
    let code = r.ExtendedErrorCode().unwrap_or_default();
    if code.is_ok() {
        return Ok(());
    }
    if code.0 as u32 == NO_DEVELOPER_MODE {
        return Err("Windows needs developer mode for this. Turn it on in Windows Settings under System, Advanced, then try again.".into());
    }
    Err(format!("Windows did not register the helper: {} ({:#010X})", r.ErrorText().unwrap_or_default().to_string().trim(), code.0))
}
/// The folder Windows starts the helper from, if it is registered.
pub fn place() -> Option<std::path::PathBuf> {
    let all = manager().ok()?.FindPackagesByUserSecurityIdNamePublisher(&HSTRING::new(), &HSTRING::from(ids::PACKAGE), &HSTRING::from(ids::PUBLISHER)).ok()?;
    let p = all.into_iter().next()?;
    let path = p.EffectiveExternalPath().ok().filter(|p| !p.is_empty()).or_else(|| p.InstalledPath().ok())?;
    Some(path.to_string().into())
}
pub fn remove() -> Result<()> {
    let m = manager()?;
    // an empty user means the current one, which needs no admin rights
    let Ok(all) = m.FindPackagesByUserSecurityIdNamePublisher(&HSTRING::new(), &HSTRING::from(ids::PACKAGE), &HSTRING::from(ids::PUBLISHER)) else { return Ok(()) };
    for p in all {
        let name = p.Id().and_then(|i| i.FullName()).map_err(say("Could not read the registration"))?;
        m.RemovePackageWithOptionsAsync(&name, RemovalOptions::None).and_then(|x| x.join()).map_err(say("Windows did not remove the helper"))?;
    }
    Ok(())
}

//! Gives the helper its package identity, and writes the package's manifest beside the built program.
include!("ids.rs");
fn main() {
    println!("cargo:rerun-if-changed=ids.rs");
    println!("cargo:rerun-if-changed=package/AppxManifest.xml");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    // build scripts are compiled without debug assertions in release builds, the same as the helper
    let side = out.join("helper.manifest");
    std::fs::write(&side, format!(r#"<?xml version="1.0" encoding="utf-8"?>
<assembly manifestVersion="1.0" xmlns="urn:schemas-microsoft-com:asm.v1">
  <assemblyIdentity version="1.0.0.0" name="{PACKAGE}"/>
  <msix xmlns="urn:schemas-microsoft-com:msix.v1" publisher="{PUBLISHER}" packageName="{PACKAGE}" applicationId="App"/>
</assembly>
"#)).unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", side.display());
    let m = std::fs::read_to_string("package/AppxManifest.xml").unwrap().replace("{PACKAGE}", PACKAGE).replace("{NAME}", NAME).replace("{CLASS}", CLASS).replace("{PUBLISHER}", PUBLISHER);
    let beside = out.ancestors().find(|p| p.ends_with("build")).and_then(|p| p.parent()).expect("no build folder");
    std::fs::write(beside.join("AppxManifest.xml"), m).unwrap();
    std::fs::copy("package/logo.png", beside.join("logo.png")).unwrap();
}

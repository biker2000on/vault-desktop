//! Windows gives the accessibility right only to a signed program in Program Files, and refuses to start any other
//! that asks for it. So test builds don't ask.
fn main() {
    let ask = std::env::var("PROFILE").as_deref() == Ok("release");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker' uiAccess='{ask}'");
}

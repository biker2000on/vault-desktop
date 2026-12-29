//! Waits for a click and types there, saying what happened. Run it with fewer rights than the window that is clicked
//! (`icacls watch.exe /setintegritylevel low`) to see what the app sees of a VMware machine.
#[path = "../src/keys.rs"]
mod keys;
fn main() {
    let t = std::time::Instant::now();
    let r = keys::clicked().and_then(|s| s.map_or(Ok("no click"), |s| keys::write("ab", false, s).map(|()| "typed")));
    println!("{r:?} after {} ms", t.elapsed().as_millis());
}

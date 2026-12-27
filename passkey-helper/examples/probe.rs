//! Stands in for the app in test builds: writes down whether it was started outside the helper's package, and stays
//! open for a while so the test can see whether Windows closes it.
use windows::Win32::{Foundation::APPMODEL_ERROR_NO_PACKAGE, Storage::Packaging::Appx::GetCurrentPackageFullName};
fn main() {
    let mut n = 0;
    let outside = unsafe { GetCurrentPackageFullName(&mut n, None) } == APPMODEL_ERROR_NO_PACKAGE;
    let f = std::env::current_exe().unwrap().with_file_name("probe.txt");
    std::fs::write(&f, format!("{} {outside}", std::process::id())).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(25));
}

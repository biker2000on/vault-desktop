use std::{
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};
use zeroize::Zeroizing;

static LATEST: AtomicU64 = AtomicU64::new(0);

fn put(text: String) -> Result<(), arboard::Error> {
    let mut board = arboard::Clipboard::new()?;
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        // Keep secrets out of Win+V history and cloud sync.
        board.set().exclude_from_history().exclude_from_cloud().text(text)
    }
    #[cfg(not(windows))]
    board.set_text(text)
}

/// Copies text, then clears it after `clear_after` seconds, but only if it is still on the clipboard.
pub fn copy(text: Zeroizing<String>, clear_after: u64) -> Result<(), String> {
    // Another program can hold the clipboard for a moment, so try for up to a second before giving up.
    let mut tries = 0;
    while let Err(e) = put(text.to_string()) {
        tries += 1;
        if tries == 10 {
            return Err(format!("Copy failed because another program is using the clipboard ({e})."));
        }
        thread::sleep(Duration::from_millis(100));
    }
    let mine = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    if clear_after > 0 {
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(clear_after));
            if LATEST.load(Ordering::SeqCst) != mine {
                return;
            }
            // Another program may be holding the clipboard, so try a few times.
            for _ in 0..10 {
                if let Ok(mut board) = arboard::Clipboard::new() {
                    match board.get_text() {
                        Ok(now) if now == *text => {
                            if board.clear().is_ok() {
                                return;
                            }
                        }
                        Ok(_) | Err(arboard::Error::ContentNotAvailable) => return,
                        Err(_) => {}
                    }
                }
                thread::sleep(Duration::from_millis(200));
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Uses the real clipboard, so it is opt-in: cargo test -- --ignored
    #[test]
    #[ignore]
    fn clears_only_its_own_text() {
        let read = || arboard::Clipboard::new().unwrap().get_text().unwrap_or_default();
        copy("demo-a".to_string().into(), 1).unwrap();
        assert_eq!(read(), "demo-a");
        thread::sleep(Duration::from_millis(1600));
        assert_eq!(read(), "");
        copy("demo-b".to_string().into(), 1).unwrap();
        arboard::Clipboard::new().unwrap().set_text("something else").unwrap();
        thread::sleep(Duration::from_millis(1600));
        assert_eq!(read(), "something else");
        arboard::Clipboard::new().unwrap().clear().unwrap();
    }
}

//! Drives the whole core against tests/fake-bw.cjs, which answers like the real CLI. Needs `node`.
use super::*;

fn core(name: &str) -> (Arc<Core>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("vault-desktop-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fake-bw.cjs");
    let b = Bw::with_exe(dir.clone(), "node".into(), vec![fake.to_string_lossy().into()]);
    (Arc::new(Core::new(dir.clone(), vec![Box::new(b)])), dir)
}
fn pw(s: &str) -> Secret {
    Secret::new(s.into())
}
fn add(c: &Core, email: &str) -> String {
    c.add("Test".into(), email.into(), "bitwarden.com".into(), "red".into(), "bw".into()).unwrap().id
}
fn err<T>(r: Result<T>) -> String {
    r.err().expect("should fail")
}

#[test]
fn sign_in_with_a_device_code_then_read_lock_and_unlock() {
    let (c, dir) = core("device");
    let id = add(&c, "device@example.com");
    assert!(err(c.unlock(&id, pw("wrong"), None)).contains("Invalid master password"));
    assert!(matches!(c.unlock(&id, pw("demo-pass"), None).unwrap(), Reply::Code { kind: CodeKind::Device }));
    let Reply::Open { vault } = c.answer(&id, "123 456").unwrap() else { panic!("not open") };
    let out = serde_json::to_string(&vault).unwrap();
    assert!(out.contains("Home/Network") && out.contains("Main router") && !out.contains("fake-secret"));
    assert_eq!(c.secret(&id, "i1", "password").unwrap().as_str(), "fake-secret-1");
    assert_eq!(c.code(&id, "i1").unwrap().code.len(), 6);
    c.sync(&id).unwrap();

    c.lock(&id).unwrap().join().unwrap();
    assert_eq!(err(c.secret(&id, "i1", "password")), LOCKED);
    assert!(matches!(c.unlock(&id, pw("demo-pass"), None).unwrap(), Reply::Open { .. }), "second unlock needs no code");

    let home = dir.join("accounts").join(&id);
    let log = fs::read_to_string(home.join("log.txt")).unwrap();
    assert!(!log.contains("demo-pass") && !log.contains("session-"), "secrets must not be in arguments");
    for l in log.lines() {
        let verb = l.split(' ').nth(1).unwrap();
        assert!(["config", "login", "unlock", "sync", "lock"].contains(&verb), "unexpected command: {l}");
    }
    assert!(!fs::read_dir(&home).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("read-")), "copies are removed");
    c.remove(&id).unwrap();
    assert!(!home.exists() && c.accounts.lock().unwrap().is_empty());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn two_step_method_and_code() {
    let (c, dir) = core("twostep");
    let id = add(&c, "two@example.com");
    assert!(matches!(c.unlock(&id, pw("demo-pass"), None).unwrap(), Reply::Method));
    assert!(matches!(c.unlock(&id, pw("demo-pass"), Some(0)).unwrap(), Reply::Code { kind: CodeKind::Twostep }));
    assert!(err(c.answer(&id, "000000")).contains("invalid"));
    assert!(err(c.answer(&id, "123456")).contains("has ended"));
    c.unlock(&id, pw("demo-pass"), Some(0)).unwrap();
    assert!(matches!(c.answer(&id, "123456").unwrap(), Reply::Open { .. }));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn locking_wins_over_an_unlock_in_progress_and_accounts_stay_apart() {
    let (c, dir) = core("race");
    let (a, b) = (add(&c, "a@example.com"), add(&c, "b@example.com"));
    c.unlock(&b, pw("demo-pass"), None).unwrap();
    let (c2, a2) = (c.clone(), a.clone());
    let slow = thread::spawn(move || c2.unlock(&a2, pw("demo-pass"), None).map(|_| ()));
    while c.turn(&a) == 0 { thread::yield_now(); }
    let l = c.lock(&a).unwrap();
    assert_eq!(err(slow.join().unwrap()), LOCKED);
    l.join().unwrap();
    assert!(c.secret(&a, "i1", "password").is_err());
    assert!(c.secret(&b, "i1", "password").is_ok());
    assert!(c.add("x".into(), "B@example.com".into(), "bitwarden.com".into(), "red".into(), "bw".into()).is_err());
    fs::remove_dir_all(dir).unwrap();
}

/// Uses the real, pinned CLI but never signs in. Opt-in: cargo test -- --ignored
#[test]
#[ignore]
fn pinned_client_is_found_and_keeps_accounts_apart() {
    let dir = std::env::temp_dir().join(format!("vault-desktop-real-{}", std::process::id()));
    let c = Core::new(dir.clone(), vec![Box::new(Bw::new(dir.clone()))]);
    c.backends[0].ready().unwrap();
    let a = c.account(&add(&c, "a@example.com")).unwrap();
    assert!(c.backends[0].sync(&a, &pw("bm90LWEtc2Vzc2lvbg==")).is_err());
    assert!(dir.join("accounts").join(&a.id).join("data.json").exists(), "data must land in the account's own folder");
    fs::remove_dir_all(dir).unwrap();
}

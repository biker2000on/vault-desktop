//! The line between a virtual machine and the PC it runs on. Both the app and `vault-agent` use this file.
//!
//! VMware gives each machine a direct channel to its host (vSockets), which no network, VPN or firewall is part of. That
//! alone doesn't say who is at the other end, so everything goes through a Noise handshake with a key that only the two
//! paired sides hold: both prove they have it, and each connection gets fresh keys of its own.
use sha2::{Digest, Sha256};
use snow::{Builder, StatelessTransportState};
use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    os::windows::io::FromRawSocket,
    sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex, Once},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, GENERIC_READ},
        Networking::WinSock::*,
        Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        System::IO::DeviceIoControl,
    },
};
type Result<T> = std::result::Result<T, String>;

const NOISE: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
const PORT: u32 = 40321;
/// What the host is called on this channel, and anyone.
const HOST: u32 = 2;
const ANY: u32 = u32::MAX;
/// The id a machine gives while it isn't paired yet.
pub const NEW: &str = "pair";
const GREETING: Duration = Duration::from_secs(10);
const PIECE: usize = 60_000;

/// Test builds can use this PC's own network instead, because the channel doesn't lead from the host to itself.
fn local() -> Option<u16> {
    if !cfg!(debug_assertions) { return None }
    std::env::var("VAULT_DESKTOP_LINK").ok()?.parse().ok()
}
/// The number Windows gave VMware's kind of address. It differs between computers.
fn family() -> Result<u16> {
    unsafe {
        let h = CreateFileW(w!(r"\\.\VMCI"), GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).map_err(|_| "VMware's channel between this PC and its virtual machines was not found. In a virtual machine it comes with VMware Tools.")?;
        let (i, mut o) = (0u32, 0u32);
        let r = DeviceIoControl(h, 0x8103_2068, Some(&i as *const _ as _), 4, Some(&mut o as *mut _ as _), 4, None, None);
        let _ = CloseHandle(h);
        r.ok().and_then(|_| u16::try_from(o).ok()).filter(|f| *f > 0).ok_or("VMware's channel is there but doesn't answer. Restart the computer and try again.".into())
    }
}
fn address(to: u32) -> Result<(i32, [u8; 16])> {
    let mut b = [0u8; 16];
    let af = match local() {
        Some(p) => { b[2..4].copy_from_slice(&p.to_be_bytes()); b[4..8].copy_from_slice(&[127, 0, 0, 1]); 2 }
        None => { b[4..8].copy_from_slice(&PORT.to_le_bytes()); b[8..12].copy_from_slice(&to.to_le_bytes()); family()? }
    };
    b[..2].copy_from_slice(&af.to_le_bytes());
    Ok((af as i32, b))
}
fn socket_of(af: i32) -> Result<SOCKET> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe { let mut d = WSADATA::default(); WSAStartup(0x202, &mut d); });
    unsafe { socket(af, SOCK_STREAM, 0) }.map_err(|e| format!("Windows refused the connection: {}", e.message()))
}

pub struct Listener(SOCKET, AtomicBool);
unsafe impl Send for Listener {}
unsafe impl Sync for Listener {}
impl Listener {
    pub fn open() -> Result<Listener> {
        let (af, a) = address(ANY)?;
        let l = Listener(socket_of(af)?, AtomicBool::new(false));
        if unsafe { bind(l.0, a.as_ptr() as _, 16) != 0 || listen(l.0, 16) != 0 } { return Err("Another program on this PC already uses the channel to virtual machines.".into()) }
        Ok(l)
    }
    /// Nothing once it is closed.
    pub fn accept(&self) -> Option<TcpStream> {
        loop {
            let s = unsafe { accept(self.0, None, None) };
            if self.1.load(SeqCst) { return None }
            match s {
                Ok(s) => return Some(unsafe { TcpStream::from_raw_socket(s.0 as _) }),
                Err(_) => thread::sleep(Duration::from_millis(300)),
            }
        }
    }
    pub fn close(&self) {
        if !self.1.swap(true, SeqCst) { unsafe { closesocket(self.0); } }
    }
}
impl Drop for Listener {
    fn drop(&mut self) { self.close() }
}

/// What a pairing code stands for. Its 20 characters hold 100 bits, too many to guess.
pub fn secret_of(code: &str) -> [u8; 32] {
    let c: String = code.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect();
    Sha256::digest(format!("vault-desktop pairing {c}")).into()
}

fn frame(mut s: &TcpStream, b: &[u8]) -> io::Result<()> {
    let mut m = (b.len() as u16).to_be_bytes().to_vec();
    m.extend(b);
    s.write_all(&m)
}
/// Nothing when the other side closed the line.
fn unframe(mut s: &TcpStream) -> io::Result<Option<Vec<u8>>> {
    let mut n = [0u8; 2];
    if s.read(&mut n[..1])? == 0 { return Ok(None) }
    s.read_exact(&mut n[1..])?;
    let mut b = vec![0; u16::from_be_bytes(n) as usize];
    s.read_exact(&mut b)?;
    Ok(Some(b))
}

struct Down { nonce: u64, rest: Vec<u8>, at: usize }
pub struct Line { s: TcpStream, keys: StatelessTransportState, up: Mutex<u64>, down: Mutex<Down> }
impl Line {
    /// From a virtual machine to its host.
    pub fn dial(id: &str, key: &[u8; 32]) -> Result<Line> {
        let (af, a) = address(HOST)?;
        let s = socket_of(af)?;
        let r = unsafe { connect(s, a.as_ptr() as _, 16) };
        let s = unsafe { TcpStream::from_raw_socket(s.0 as _) };
        if r != 0 { return Err("Vault Desktop on the host PC doesn't answer. Check that it's running and that Agent access is turned on there.".into()) }
        Line::greet(s, Some(id), |_| Some(*key)).map(|l| l.0).map_err(|_| if id == NEW { "The host PC didn't accept this code. It works once, for 10 minutes. Get a new one in Vault Desktop.".into() } else { "The host PC doesn't accept this virtual machine. Pair it again in Vault Desktop, under Settings, Virtual machines.".into() })
    }
    /// On the host. Also tells which id the machine gave, which the handshake proves.
    pub fn answer(s: TcpStream, key: impl FnOnce(&str) -> Option<[u8; 32]>) -> Result<(Line, String)> {
        Line::greet(s, None, key)
    }
    fn greet(s: TcpStream, id: Option<&str>, key: impl FnOnce(&str) -> Option<[u8; 32]>) -> Result<(Line, String)> {
        let s = Arc::new(s);
        // someone who connects and then says nothing must not hold a thread
        let (done, watched) = (Arc::new(AtomicBool::new(false)), Arc::downgrade(&s));
        let d = done.clone();
        thread::spawn(move || {
            let end = Instant::now() + GREETING;
            while Instant::now() < end { if d.load(SeqCst) { return } thread::sleep(Duration::from_millis(50)) }
            if let Some(s) = watched.upgrade() { if !d.load(SeqCst) { let _ = s.shutdown(Shutdown::Both); } }
        });
        let go = || -> std::result::Result<(StatelessTransportState, String), Box<dyn std::error::Error>> {
            let name = match id { Some(i) => { frame(&s, i.as_bytes())?; i.to_string() } None => String::from_utf8(unframe(&s)?.ok_or("closed")?)? };
            let k = key(&name).ok_or("unknown")?;
            let about = format!("vault-desktop link 1 {name}");
            let b = Builder::new(NOISE.parse()?).prologue(about.as_bytes())?.psk(0, &k)?;
            let mut buf = [0u8; 1024];
            let mut h = if id.is_some() { b.build_initiator()? } else { b.build_responder()? };
            if id.is_some() { let n = h.write_message(&[], &mut buf)?; frame(&s, &buf[..n])?; }
            h.read_message(&unframe(&s)?.ok_or("closed")?, &mut [0u8; 1024])?;
            if id.is_none() { let n = h.write_message(&[], &mut buf)?; frame(&s, &buf[..n])?; }
            Ok((h.into_stateless_transport_mode()?, name))
        };
        let r = go();
        done.store(true, SeqCst);
        let (keys, name) = r.map_err(|_| "The other side was not recognised.")?;
        let mut s = s;
        let s = loop { match Arc::try_unwrap(s) { Ok(s) => break s, Err(a) => { s = a; thread::sleep(Duration::from_millis(1)) } } };
        Ok((Line { s, keys, up: Mutex::new(0), down: Mutex::new(Down { nonce: 0, rest: vec![], at: 0 }) }, name))
    }
    /// Nothing more follows from us.
    pub fn finish(&self) { let _ = self.s.shutdown(Shutdown::Write); }
    pub fn close(&self) { let _ = self.s.shutdown(Shutdown::Both); }
}
fn broken<E>(_: E) -> io::Error { io::ErrorKind::InvalidData.into() }
impl Write for &Line {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let b = &b[..b.len().min(PIECE)];
        if b.is_empty() { return Ok(0) }
        let mut n = self.up.lock().unwrap();
        let mut m = vec![0; b.len() + 16];
        let l = self.keys.write_message(*n, b, &mut m).map_err(broken)?;
        *n += 1;
        frame(&self.s, &m[..l])?;
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}
impl Read for &Line {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let mut d = self.down.lock().unwrap();
        while d.at == d.rest.len() {
            let Some(m) = unframe(&self.s)? else { return Ok(0) };
            let mut t = vec![0; m.len()];
            // the number is not sent along: a piece that is missing, repeated or out of order doesn't open
            let l = self.keys.read_message(d.nonce, &m, &mut t).map_err(broken)?;
            t.truncate(l);
            d.nonce += 1;
            zeroize::Zeroize::zeroize(&mut d.rest);
            (d.rest, d.at) = (t, 0);
        }
        let n = b.len().min(d.rest.len() - d.at);
        b[..n].copy_from_slice(&d.rest[d.at..d.at + n]);
        d.at += n;
        Ok(n)
    }
}
impl Drop for Down {
    fn drop(&mut self) { zeroize::Zeroize::zeroize(&mut self.rest) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn two(a: [u8; 32], b: [u8; 32]) -> (Result<(Line, String)>, Result<(Line, String)>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = l.local_addr().unwrap();
        let t = thread::spawn(move || Line::greet(TcpStream::connect(to).unwrap(), Some("m1"), |_| Some(a)));
        let h = Line::answer(l.accept().unwrap().0, |id| (id == "m1").then_some(b));
        (t.join().unwrap(), h)
    }
    #[test]
    fn both_sides_need_the_same_key() {
        let (g, h) = two([7; 32], [7; 32]);
        let ((g, _), (h, id)) = (g.unwrap(), h.unwrap());
        let big: Vec<u8> = (0..200_000u32).map(|n| n as u8).collect();
        let (want, t) = (big.clone(), thread::spawn(move || { (&g).write_all(&big).unwrap(); g.finish(); let mut s = String::new(); (&g).read_to_string(&mut s).unwrap(); s }));
        let mut got = vec![];
        (&h).read_to_end(&mut got).unwrap();
        (&h).write_all(b"ok").unwrap();
        h.finish();
        assert!(got == want && id == "m1" && t.join().unwrap() == "ok");
        let (g, h) = two([7; 32], [8; 32]);
        assert!(g.is_err() && h.is_err());
    }
    #[test]
    #[ignore = "needs VMware on this PC, and that Vault Desktop doesn't listen"]
    fn vmwares_channel_opens_and_closes() {
        for _ in 0..2 {
            let l = Arc::new(Listener::open().unwrap());
            assert!(Listener::open().is_err());
            let (a, (tx, rx)) = (l.clone(), std::sync::mpsc::channel());
            thread::spawn(move || tx.send(a.accept().is_none()));
            thread::sleep(Duration::from_millis(200));
            l.close();
            assert!(rx.recv_timeout(Duration::from_secs(3)).unwrap());
        }
    }
    #[test]
    fn a_code_can_be_typed_any_way() {
        assert_eq!(secret_of("ABCD-2345"), secret_of(" abcd 2345"));
        assert_ne!(secret_of("ABCD-2345"), secret_of("ABCD-2346"));
    }
}

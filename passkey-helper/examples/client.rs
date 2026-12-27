//! Plays the part of Windows for tests/live-passkeys.cjs. Only test builds of the helper accept its requests.
//! Usage: client get|make|status|cancel <class id> <transaction id> <request as hex>   Prints JSON.
#[allow(non_snake_case, dead_code)]
#[path = "../src/api.rs"]
mod api;
pub const UNSUPPORTED: windows::core::HRESULT = windows::core::HRESULT(0x80090029u32 as i32);

use api::*;
use windows::{core::GUID, Win32::System::Com::*};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let body: Vec<u8> = a.get(3).map(|h| (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect()).unwrap_or_default();
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let p: IPluginAuthenticator = match CoCreateInstance(&GUID::try_from(a[1].as_str()).unwrap(), None, CLSCTX_LOCAL_SERVER) {
            Ok(p) => p,
            Err(e) => return println!(r#"{{"code":"{:08x}","at":"start"}}"#, e.code().0),
        };
        let transaction = GUID::try_from(a[2].as_str()).unwrap();
        let word = if a.get(4).is_some() { &b"nope"[..] } else { b"test" };
        let q = Request { hwnd: std::ptr::null_mut(), transaction, signature_len: 4, signature: word.as_ptr(), kind: 1, body_len: body.len() as u32, body: body.as_ptr() };
        let mut r = Response { len: 0, body: std::ptr::null_mut() };
        let mut lock = -1;
        let h = match a[0].as_str() {
            "get" => p.GetAssertion(&q, &mut r),
            "make" => p.MakeCredential(&q, &mut r),
            "status" => p.GetLockStatus(&mut lock),
            _ => p.CancelOperation(&Cancel { transaction, signature_len: 4, signature: word.as_ptr() }),
        };
        let hex: String = slice(r.body, r.len).iter().map(|b| format!("{b:02x}")).collect();
        println!(r#"{{"code":"{:08x}","lock":{lock},"body":"{hex}"}}"#, h.0);
    }
}

//! GET por HTTPS com o WinINet do próprio Windows (sem cliente HTTP embutido no app).
//! Proxy do sistema, redirecionamentos e TLS ficam com o Windows.

/// Limite de bytes de uma resposta (imagens grandes do SteamGridDB passam de 5 MB).
const MAX_BYTES: usize = 16 * 1024 * 1024;
const AGENT: &str = "PrismHub/1.0 (desktop)";

#[cfg(windows)]
pub fn get(url: &str, bearer: Option<&str>) -> Option<Vec<u8>> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinInet::*;

    struct H(*mut c_void);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = InternetCloseHandle(self.0);
                }
            }
        }
    }
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    unsafe {
        let agent = wide(AGENT);
        let net = H(InternetOpenW(PCWSTR(agent.as_ptr()), 0, PCWSTR::null(), PCWSTR::null(), 0));
        if net.0.is_null() {
            return None;
        }
        let ms: u32 = 8_000;
        for opt in [INTERNET_OPTION_CONNECT_TIMEOUT, INTERNET_OPTION_RECEIVE_TIMEOUT] {
            let _ = InternetSetOptionW(Some(net.0), opt, Some(&ms as *const u32 as *const c_void), 4);
        }
        let u = wide(url);
        let headers: Option<Vec<u16>> = bearer.map(|k| format!("Authorization: Bearer {k}\r\n").encode_utf16().collect());
        let flags = INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE | INTERNET_FLAG_NO_UI | INTERNET_FLAG_SECURE;
        let req = H(InternetOpenUrlW(net.0, PCWSTR(u.as_ptr()), headers.as_deref(), flags, 0));
        if req.0.is_null() {
            return None;
        }
        let mut status: u32 = 0;
        let mut len: u32 = 4;
        if HttpQueryInfoW(req.0, HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER, Some(&mut status as *mut u32 as *mut c_void), &mut len, None).is_ok()
            && !(200..300).contains(&status)
        {
            return None;
        }
        let mut out = Vec::with_capacity(64 * 1024);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read: u32 = 0;
            InternetReadFile(req.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read).ok()?;
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > MAX_BYTES {
                return None;
            }
        }
        Some(out)
    }
}

#[cfg(not(windows))]
pub fn get(_url: &str, _bearer: Option<&str>) -> Option<Vec<u8>> {
    None
}

pub fn get_json(url: &str, bearer: Option<&str>) -> Option<serde_json::Value> {
    serde_json::from_slice(&get(url, bearer)?).ok()
}

/// Codificação de URL para um parâmetro (espaço vira %20).
pub fn enc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

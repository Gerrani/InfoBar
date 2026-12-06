//! Tiny HTTPS GET on top of WinHTTP (built into Windows: no extra libraries, no TLS code of our own).

use crate::util::wide;
use std::ffi::c_void;
use windows::Win32::Networking::WinHttp::*;
use windows::core::PCWSTR;

pub struct Response {
    pub status: u32,
    /// Seconds from a Retry-After header, if any.
    pub retry_after: Option<u64>,
    pub body: String,
}

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

struct Client {
    agent: String,
    session: H,
    conns: Vec<(String, H)>,
}

thread_local! {
    /// One session per thread, kept open so later checks reuse the TLS connection (much cheaper).
    static CLIENT: std::cell::RefCell<Option<Client>> = const { std::cell::RefCell::new(None) };
}

/// GET https://{host}{path}. `headers` are "Name: value" lines. 10-second timeouts.
pub fn get(host: &str, path: &str, agent: &str, headers: &[String]) -> Result<Response, String> {
    get_raw(host, path, agent, headers, 1 << 20).map(|(status, retry_after, body)| Response { status, retry_after, body: String::from_utf8_lossy(&body).into_owned() })
}

/// GET a file (redirects are followed), at most `max` bytes: (status, body).
pub fn get_bytes(host: &str, path: &str, agent: &str, max: usize) -> Result<(u32, Vec<u8>), String> {
    get_raw(host, path, agent, &[], max).map(|(s, _, b)| (s, b))
}

fn get_raw(host: &str, path: &str, agent: &str, headers: &[String], max: usize) -> Result<(u32, Option<u64>, Vec<u8>), String> {
    CLIENT.with(|cell| {
        let mut cl = cell.borrow_mut();
        if cl.as_ref().is_none_or(|c| c.agent != agent) {
            *cl = None;
            let a = wide(agent);
            let s = H(unsafe { WinHttpOpen(PCWSTR(a.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) });
            if s.0.is_null() {
                return Err("WinHttpOpen failed".into());
            }
            unsafe {
                let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 10_000, 10_000);
            }
            *cl = Some(Client { agent: agent.to_string(), session: s, conns: Vec::new() });
        }
        let c = cl.as_mut().unwrap();
        if !c.conns.iter().any(|(h, _)| h == host) {
            let hw = wide(host);
            let h = H(unsafe { WinHttpConnect(c.session.0, PCWSTR(hw.as_ptr()), INTERNET_DEFAULT_HTTPS_PORT, 0) });
            if h.0.is_null() {
                return Err("connect failed".into());
            }
            c.conns.push((host.to_string(), h));
        }
        let conn = c.conns.iter().find(|(h, _)| h == host).unwrap().1.0;
        let r = unsafe { request(conn, path, headers, max) };
        if r.is_err() {
            *cl = None; // start fresh next time
        }
        r
    })
}

unsafe fn request(conn: *mut c_void, path: &str, headers: &[String], max: usize) -> Result<(u32, Option<u64>, Vec<u8>), String> {
    unsafe {
        let verb = wide("GET");
        let path_w = wide(path);
        let r = H(WinHttpOpenRequest(conn, PCWSTR(verb.as_ptr()), PCWSTR(path_w.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if r.0.is_null() {
            return Err("open request failed".into());
        }
        if max > 1 << 20 {
            // a file download: allow a slow redirect and transfer
            let _ = WinHttpSetTimeouts(r.0, 30_000, 30_000, 60_000, 60_000);
        }
        let hdr: Vec<u16> = headers.join("\r\n").encode_utf16().collect();
        WinHttpSendRequest(r.0, (!hdr.is_empty()).then_some(&hdr[..]), None, 0, 0, 0).map_err(|e| format!("network: {} ({:#x})", e.message(), e.code().0))?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|e| format!("network: {} ({:#x})", e.message(), e.code().0))?;

        let num = |level: u32| -> Option<u32> {
            let mut v = 0u32;
            let mut len = 4u32;
            WinHttpQueryHeaders(r.0, level | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut v as *mut u32 as *mut c_void), &mut len, std::ptr::null_mut())
                .ok()
                .map(|_| v)
        };
        let status = num(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        let retry_after = num(WINHTTP_QUERY_RETRY_AFTER).map(|v| v as u64);

        let mut body = Vec::with_capacity(4096);
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(r.0, &mut avail).is_err() || avail == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + avail as usize, 0u8);
            let mut got = 0u32;
            if WinHttpReadData(r.0, body[start..].as_mut_ptr() as *mut c_void, avail, &mut got).is_err() {
                body.truncate(start);
                break;
            }
            body.truncate(start + got as usize);
            if body.len() > max {
                return Err("reply too large".into());
            }
        }
        Ok((status, retry_after, body))
    }
}

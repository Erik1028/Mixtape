//! Asks a server on the internet something: on Windows with what it has for that.
#![allow(unsafe_code)]

/// What `https://<host><path>` says: its number (200 is good) and its bytes, which are to be no more than `most`.
#[cfg(windows)]
pub fn get(host: &str, path: &str, most: usize) -> Result<(u32, Vec<u8>), String> {
    use std::ffi::c_void;
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR, w};

    struct Handle(*mut c_void);
    impl Handle {
        fn new(h: *mut c_void) -> Result<Handle, String> {
            if h.is_null() { Err(windows::core::Error::from_thread().to_string()) } else { Ok(Handle(h)) }
        }
    }
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: it was opened, and is closed once.
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    let said = |e: windows::core::Error| e.to_string();
    // SAFETY: all handles and strings live as long as the calls; what is read goes into a buffer whose length is told.
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("MusicPlayer/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 8000, 8000, 8000, 8000).map_err(said)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(said)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(said)?;
        let (mut number, mut long) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut number).cast()), &mut long, std::ptr::null_mut()).map_err(said)?;
        let (mut all, mut part) = (vec![], vec![0u8; 1 << 14]);
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read).map_err(said)?;
            if read == 0 {
                return Ok((number, all));
            }
            all.extend_from_slice(&part[..read as usize]);
            if all.len() > most {
                return Err("the answer is too long".into());
            }
        }
    }
}

#[cfg(not(windows))]
pub fn get(host: &str, path: &str, most: usize) -> Result<(u32, Vec<u8>), String> {
    use std::sync::LazyLock;
    use std::time::Duration;
    use ureq::Agent;

    static AGENT: LazyLock<Agent> = LazyLock::new(|| {
        // It isn't ready for computers of a kind that nobody has yet; what is asked for here are covers and words.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let wait = Some(Duration::from_secs(8));
        let set = Agent::config_builder().user_agent("MusicPlayer/1.0").https_only(true).http_status_as_error(false);
        set.timeout_resolve(wait).timeout_connect(wait).timeout_recv_response(wait).timeout_recv_body(Some(Duration::from_secs(30))).build().into()
    });
    let mut answer = AGENT.get(format!("https://{host}{path}")).call().map_err(|e| e.to_string())?;
    let number = answer.status().as_u16() as u32;
    let all = answer.body_mut().with_config().limit(most as u64).read_to_vec();
    all.map(|a| (number, a)).map_err(|e| if matches!(e, ureq::Error::BodyExceedsLimit(_)) { "the answer is too long".into() } else { e.to_string() })
}

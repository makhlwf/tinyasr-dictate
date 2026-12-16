//! Fetching a file over HTTPS.
//!
//! Windows uses WinHTTP, which keeps that build free of a TLS stack: certificate checking
//! comes from the system itself. Every other platform uses rustls through `ureq`, which
//! needs no C toolchain either.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Handle(*mut c_void);

    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    /// GET a URL and return its whole body. `expected_total` only drives progress.
    pub fn get_bytes(
        url: &str,
        expected_total: u64,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Vec<u8>, String> {
        let secure = url.starts_with("https://");
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .ok_or_else(|| "only http and https addresses are supported".to_string())?;
        let (host, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, "/"),
        };
        if host.is_empty() {
            return Err("that address has no host".to_string());
        }

        let agent = wide("tinyasr-dictate/0.1");
        let host_w = wide(host);
        let path_w = wide(path);
        let verb_w = wide("GET");

        unsafe {
            let session = WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            if session.is_null() {
                return Err("Windows could not start an HTTP session".to_string());
            }
            let _session = Handle(session);

            let connection = WinHttpConnect(
                session,
                PCWSTR(host_w.as_ptr()),
                if secure { 443 } else { 80 },
                0,
            );
            if connection.is_null() {
                return Err(format!("could not connect to {host}"));
            }
            let _connection = Handle(connection);

            let flags = if secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            };
            let request = WinHttpOpenRequest(
                connection,
                PCWSTR(verb_w.as_ptr()),
                PCWSTR(path_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            );
            if request.is_null() {
                return Err(format!("could not build a request for {host}"));
            }
            let _request = Handle(request);

            WinHttpSendRequest(request, None, None, 0, 0, 0)
                .map_err(|e| format!("could not send the request: {e}"))?;
            WinHttpReceiveResponse(request, std::ptr::null_mut())
                .map_err(|e| format!("no answer from {host}: {e}"))?;

            let mut body: Vec<u8> = Vec::new();
            let mut buffer = vec![0u8; 64 * 1024];
            loop {
                let mut read = 0u32;
                WinHttpReadData(
                    request,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as u32,
                    &mut read,
                )
                .map_err(|e| format!("the transfer broke off: {e}"))?;
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&buffer[..read as usize]);
                progress(body.len() as u64, expected_total);
            }
            if body.is_empty() {
                return Err(format!("{host} sent nothing back"));
            }
            Ok(body)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::io::Read;
    use std::time::Duration;

    /// Long enough for a slow model download on a phone, short enough that a dead connection
    /// fails instead of hanging the app.
    const TIMEOUT: Duration = Duration::from_secs(120);

    pub fn get_bytes(
        url: &str,
        expected_total: u64,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Vec<u8>, String> {
        // ureq 3 puts the settings on an agent and hands back an http::Response. The TLS
        // underneath is rustls with its own bundled roots, which is the reason this path
        // works on Android: there is no system certificate file to point rustls at there.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .build()
            .into();
        let mut response = agent
            .get(url)
            .call()
            .map_err(|e| format!("could not reach {url}: {e}"))?;
        let total = if expected_total > 0 {
            expected_total
        } else {
            response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok())
                .unwrap_or(0)
        };
        let mut reader = response.body_mut().as_reader();
        let mut out = Vec::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|e| format!("the download stopped: {e}"))?;
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buffer[..read]);
            progress(out.len() as u64, total);
        }
        if out.is_empty() {
            return Err(format!("{url} sent nothing back"));
        }
        Ok(out)
    }
}

pub use imp::get_bytes;

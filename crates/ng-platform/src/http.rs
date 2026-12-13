// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Eşzamanlı (bloklayan) HTTP GET, WinHTTP ile (ADR 0013). Arka plan iş parçacığında
//! çağrılır; UI iş parçacığında çağrılmaz.
//!
//! Ağ erişimi NF-08 izin listesiyle sınırlıdır; bu modül adres seçmez, çağıran verir.
//! Vekil sunucu sistemden otomatik bulunur (`WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`),
//! çerezler kapalıdır, HTTPS'ten HTTP'ye yönlendirme izlenmez.

use std::time::Duration;

use windows::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_COOKIES,
    WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DECOMPRESSION, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, WINHTTP_OPTION_SECURE_PROTOCOLS,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_CONTENT_TYPE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_RETRY_AFTER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts,
};
use windows::core::{HRESULT, PCWSTR};

use crate::wide::wide;

/// `WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE`.
const DECOMPRESSION_ALL: u32 = 0x3;

/// İstek hatası. Kişisel veri içermez; log'a `kind()` yazılır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpError {
    /// Adres çözümlenemedi (desteklenmeyen şema, boş ana makine).
    BadUrl,
    /// Zaman aşımı (çözümleme, bağlanma, gönderme ya da alma).
    Timeout,
    /// Gövde üst sınırı aştı.
    TooLarge,
    /// İndirilen veri diske yazılamadı.
    Write,
    /// Diğer ağ hataları (bağlantı yok, TLS, vekil).
    Network,
}

impl HttpError {
    pub fn kind(self) -> &'static str {
        match self {
            Self::BadUrl => "http_bad_url",
            Self::Timeout => "http_timeout",
            Self::TooLarge => "http_too_large",
            Self::Write => "http_write",
            Self::Network => "http_network",
        }
    }
}

/// Yanıt. Gövde ham baytlardır; durum kodu ne olursa olsun okunur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// `Content-Type` başlığı (yoksa boş).
    pub content_type: String,
    /// `Retry-After` saniye olarak verildiyse (HTTP tarih biçimi okunmaz).
    pub retry_after: Option<Duration>,
    pub body: Vec<u8>,
}

/// Çözümlenmiş adres: `http(s)://ana-makine[:port]/yol?sorgu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// Yol ve sorgu, `/` ile başlar. Çağıran yüzde kodlamasını yapmış olmalıdır.
    pub path: String,
}

impl Url {
    pub fn parse(s: &str) -> Result<Self, HttpError> {
        let (secure, rest) = if let Some(r) = s.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = s.strip_prefix("http://") {
            (false, r)
        } else {
            return Err(HttpError::BadUrl);
        };
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().map_err(|_| HttpError::BadUrl)?),
            None => (authority, if secure { 443 } else { 80 }),
        };
        if host.is_empty() || authority.contains('@') {
            return Err(HttpError::BadUrl);
        }
        Ok(Self {
            secure,
            host: host.to_owned(),
            port,
            path: path.to_owned(),
        })
    }
}

/// WinHTTP tutamacı; bırakılınca kapatılır.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(raw: *mut core::ffi::c_void) -> Result<Self, HttpError> {
        if raw.is_null() {
            Err(map_last_error())
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: Tutamaç WinHTTP'den geçerli olarak alındı (`new` null'ı reddeder) ve
        // yalnızca burada, bir kez kapatılır.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn map_error(e: &windows::core::Error) -> HttpError {
    if e.code() == HRESULT::from_win32(ERROR_WINHTTP_TIMEOUT) {
        HttpError::Timeout
    } else {
        HttpError::Network
    }
}

fn map_last_error() -> HttpError {
    map_error(&windows::core::Error::from_thread())
}

/// Bir HTTP oturumu. İş parçacığına bağlıdır: onu kullanacak iş parçacığında oluşturun.
pub struct HttpClient {
    session: Handle,
    max_body: usize,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl HttpClient {
    /// `user_agent` her istekte gönderilir (LRCLIB zorunlu tutuyor, SRS 8.1 #13).
    /// `timeout` çözümleme, bağlanma, gönderme ve alma için ayrı ayrı uygulanır.
    pub fn new(user_agent: &str, timeout: Duration, max_body: usize) -> Result<Self, HttpError> {
        let ua = wide(user_agent);
        // SAFETY: `ua` çağrı boyunca yaşayan, NUL ile biten bir UTF-16 tampon. Vekil
        // adları null (otomatik vekil). Dönen tutamaç `Handle` ile sahiplenilir.
        let raw = unsafe {
            WinHttpOpen(
                PCWSTR(ua.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
        let session = Handle::new(raw)?;
        let ms = i32::try_from(timeout.as_millis())
            .unwrap_or(i32::MAX)
            .max(1);
        // SAFETY: `session` geçerli bir oturum tutamacı.
        unsafe { WinHttpSetTimeouts(session.0, ms, ms, ms, ms) }.map_err(|e| map_error(&e))?;
        // Yanıt başlıklarını bekleme süresi `WinHttpSetTimeouts`'a dahil değil (varsayılan
        // 90 s); aynı süreye çekilir.
        // SAFETY: Geçerli oturum tutamacı; tampon 4 baytlık bir u32.
        unsafe {
            WinHttpSetOption(
                Some(session.0),
                WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT,
                Some(&ms.to_ne_bytes()),
            )
        }
        .map_err(|e| map_error(&e))?;
        let protocols = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        // SAFETY: Geçerli oturum tutamacı; tampon 4 baytlık bir u32. TLS 1.3'ü tanımayan
        // sistemde çağrı başarısız olabilir; o durumda yalnızca TLS 1.2 istenir.
        let set = unsafe {
            WinHttpSetOption(
                Some(session.0),
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                Some(&protocols.to_ne_bytes()),
            )
        };
        if set.is_err() {
            // SAFETY: Yukarıdakiyle aynı.
            let _ = unsafe {
                WinHttpSetOption(
                    Some(session.0),
                    WINHTTP_OPTION_SECURE_PROTOCOLS,
                    Some(&WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2.to_ne_bytes()),
                )
            };
        }
        // SAFETY: Geçerli oturum tutamacı; tampon bir u32. Sıkıştırma desteklenmezse
        // istek sıkıştırmasız gider; hata yok sayılır.
        let _ = unsafe {
            WinHttpSetOption(
                Some(session.0),
                WINHTTP_OPTION_DECOMPRESSION,
                Some(&DECOMPRESSION_ALL.to_ne_bytes()),
            )
        };
        Ok(Self {
            session,
            max_body,
            _not_send: std::marker::PhantomData,
        })
    }

    /// `GET` isteği gönderir ve yanıtın tamamını okur.
    pub fn get(&self, url: &Url) -> Result<Response, HttpError> {
        let (_connect, request) = self.send(url)?;
        let status = query_number(&request, WINHTTP_QUERY_STATUS_CODE).ok_or(HttpError::Network)?;
        let content_type = query_string(&request, WINHTTP_QUERY_CONTENT_TYPE).unwrap_or_default();
        let retry_after = query_string(&request, WINHTTP_QUERY_RETRY_AFTER)
            .and_then(|s| s.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        let mut body = Vec::new();
        read_body(&request, self.max_body, |chunk| {
            body.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(Response {
            status: u16::try_from(status).unwrap_or(0),
            content_type,
            retry_after,
            body,
        })
    }

    /// `GET` yanıtının gövdesini belleğe almadan `out`'a yazar (S-09 indirme). Yalnızca
    /// 200 yanıtının gövdesi yazılır; durum kodu döner. `progress` her parçadan sonra
    /// okunan ve (sunucu bildirdiyse) toplam baytla çağrılır. Üst sınır `max_body`.
    pub fn download(
        &self,
        url: &Url,
        out: &mut dyn std::io::Write,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<u16, HttpError> {
        let (_connect, request) = self.send(url)?;
        let status = query_number(&request, WINHTTP_QUERY_STATUS_CODE).ok_or(HttpError::Network)?;
        let status = u16::try_from(status).unwrap_or(0);
        if status != 200 {
            return Ok(status);
        }
        let total = query_number(&request, WINHTTP_QUERY_CONTENT_LENGTH).map(u64::from);
        let mut done = 0u64;
        read_body(&request, self.max_body, |chunk| {
            out.write_all(chunk).map_err(|_| HttpError::Write)?;
            done += chunk.len() as u64;
            progress(done, total);
            Ok(())
        })?;
        // Yarıda kesilen gövde başarı sayılmaz.
        if total.is_some_and(|t| t != done) {
            return Err(HttpError::Network);
        }
        Ok(status)
    }

    /// İsteği gönderir ve yanıt başlıklarını bekler. Dönen bağlantı istekten uzun yaşamalı.
    fn send(&self, url: &Url) -> Result<(Handle, Handle), HttpError> {
        let host = wide(&url.host);
        // SAFETY: Geçerli oturum tutamacı; `host` çağrı boyunca yaşayan NUL sonlu tampon.
        let connect = Handle::new(unsafe {
            WinHttpConnect(self.session.0, PCWSTR(host.as_ptr()), url.port, 0)
        })?;
        let verb = wide("GET");
        let path = wide(&url.path);
        let flags = if url.secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        // SAFETY: Geçerli bağlantı tutamacı; dizgeler çağrı boyunca yaşar. Sürüm ve
        // yönlendiren null (varsayılan), kabul türleri null (hepsi).
        let request = Handle::new(unsafe {
            WinHttpOpenRequest(
                connect.0,
                PCWSTR(verb.as_ptr()),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            )
        })?;
        // SAFETY: Geçerli istek tutamacı; tampon bir u32. Çerez kapatılamazsa istek yine
        // gider (sunucu çerez göndermez); hata yok sayılır.
        let _ = unsafe {
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&WINHTTP_DISABLE_COOKIES.to_ne_bytes()),
            )
        };
        // SAFETY: Geçerli istek tutamacı; ek başlık ve gövde yok.
        unsafe { WinHttpSendRequest(request.0, None, None, 0, 0, 0) }.map_err(|e| map_error(&e))?;
        // SAFETY: Geçerli istek tutamacı; ayrılmış parametre null.
        unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) }
            .map_err(|e| map_error(&e))?;
        Ok((connect, request))
    }
}

fn query_number(request: &Handle, info: u32) -> Option<u32> {
    let mut value: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: Geçerli istek tutamacı; tampon `value` (4 bayt) ve uzunluğu doğru. Ad ve
    // dizin kullanılmıyor (null).
    let r = unsafe {
        WinHttpQueryHeaders(
            request.0,
            info | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(std::ptr::from_mut(&mut value).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
    };
    r.ok().map(|()| value)
}

fn query_string(request: &Handle, info: u32) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = std::mem::size_of_val(&buf) as u32;
    // SAFETY: Geçerli istek tutamacı; tampon `buf` ve bayt cinsinden uzunluğu doğru.
    // Başlık daha uzunsa çağrı başarısız olur ve `None` döner.
    let r = unsafe {
        WinHttpQueryHeaders(
            request.0,
            info,
            PCWSTR::null(),
            Some(buf.as_mut_ptr().cast()),
            &mut len,
            std::ptr::null_mut(),
        )
    };
    r.ok()?;
    let chars = (len as usize / 2).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..chars]))
}

fn read_body(
    request: &Handle,
    max: usize,
    mut sink: impl FnMut(&[u8]) -> Result<(), HttpError>,
) -> Result<(), HttpError> {
    let mut chunk = Vec::new();
    let mut total = 0usize;
    loop {
        let mut avail: u32 = 0;
        // SAFETY: Geçerli istek tutamacı; `avail` yazılabilir bir u32.
        unsafe { WinHttpQueryDataAvailable(request.0, &mut avail) }.map_err(|e| map_error(&e))?;
        if avail == 0 {
            return Ok(());
        }
        if total + avail as usize > max {
            return Err(HttpError::TooLarge);
        }
        chunk.resize(avail as usize, 0);
        let mut read: u32 = 0;
        // SAFETY: Tampon en az `avail` bayt yazılabilir; `read` yazılabilir.
        unsafe { WinHttpReadData(request.0, chunk.as_mut_ptr().cast(), avail, &mut read) }
            .map_err(|e| map_error(&e))?;
        if read == 0 {
            return Ok(());
        }
        total += read as usize;
        sink(&chunk[..read as usize])?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn parses_urls() {
        let u = Url::parse("https://lrclib.net/api/get?a=1").unwrap();
        assert_eq!(
            u,
            Url {
                secure: true,
                host: "lrclib.net".into(),
                port: 443,
                path: "/api/get?a=1".into()
            }
        );
        let u = Url::parse("http://127.0.0.1:8080").unwrap();
        assert_eq!((u.secure, u.port, u.path.as_str()), (false, 8080, "/"));
        assert_eq!(Url::parse("ftp://x/"), Err(HttpError::BadUrl));
        assert_eq!(Url::parse("https:///x"), Err(HttpError::BadUrl));
        assert_eq!(Url::parse("https://u@h/x"), Err(HttpError::BadUrl));
        assert_eq!(Url::parse("http://h:99999/"), Err(HttpError::BadUrl));
    }

    /// Tek bağlantı kabul eden yerel sahte sunucu. İsteği okur, `reply`'i yazar ve
    /// istek satırını geri verir.
    fn serve_once(reply: Vec<u8>, delay: Duration) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = s.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
            }
            std::thread::sleep(delay);
            let _ = s.write_all(&reply);
            String::from_utf8_lossy(&req).into_owned()
        });
        (port, h)
    }

    fn reply(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        let mut r = format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        r.extend_from_slice(body);
        r
    }

    fn client(timeout_ms: u64) -> HttpClient {
        HttpClient::new(
            "NotchGlow/test (https://example.invalid)",
            Duration::from_millis(timeout_ms),
            1024,
        )
        .unwrap()
    }

    #[test]
    fn reads_status_headers_and_body_and_sends_user_agent() {
        let (port, srv) = serve_once(
            reply(
                "200 OK",
                "Content-Type: application/json\r\n",
                br#"{"ok":true}"#,
            ),
            Duration::ZERO,
        );
        let url = Url::parse(&format!("http://127.0.0.1:{port}/api/get?x=%C3%A7")).unwrap();
        let r = client(5000).get(&url).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.content_type, "application/json");
        assert_eq!(r.retry_after, None);
        assert_eq!(r.body, br#"{"ok":true}"#);
        let req = srv.join().unwrap();
        assert!(
            req.starts_with("GET /api/get?x=%C3%A7 HTTP/1.1\r\n"),
            "{req}"
        );
        assert!(
            req.contains("User-Agent: NotchGlow/test (https://example.invalid)\r\n"),
            "{req}"
        );
        assert!(!req.to_ascii_lowercase().contains("cookie:"));
    }

    #[test]
    fn reports_not_found_and_retry_after() {
        let (port, srv) = serve_once(reply("404 Not Found", "", b"{}"), Duration::ZERO);
        let url = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        assert_eq!(client(5000).get(&url).unwrap().status, 404);
        srv.join().unwrap();

        let (port, srv) = serve_once(
            reply("429 Too Many Requests", "Retry-After: 7\r\n", b""),
            Duration::ZERO,
        );
        let url = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        let r = client(5000).get(&url).unwrap();
        assert_eq!(r.status, 429);
        assert_eq!(r.retry_after, Some(Duration::from_secs(7)));
        srv.join().unwrap();
    }

    #[test]
    fn rejects_oversized_body() {
        let (port, srv) = serve_once(reply("200 OK", "", &[b'a'; 4096]), Duration::ZERO);
        let url = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        assert_eq!(client(5000).get(&url), Err(HttpError::TooLarge));
        srv.join().unwrap();
    }

    #[test]
    fn times_out_on_slow_server() {
        // WinHTTP kısa zaman aşımlarında bir alt sınır uyguluyor (bu makinede ~4 s
        // gözlendi); test yalnızca isteğin sunucudan önce kesildiğini denetler.
        let (port, srv) = serve_once(reply("200 OK", "", b"x"), Duration::from_secs(9));
        let url = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        let t = std::time::Instant::now();
        assert_eq!(client(1000).get(&url), Err(HttpError::Timeout));
        assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
        // Sunucu iş parçacığı uykuda; beklenmez (süreç bitince kapanır).
        drop(srv);
    }

    #[test]
    fn connection_refused_is_network_error() {
        // Bağlanıp hemen bırakılan bir dinleyicinin portu artık kapalıdır.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let url = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        assert_eq!(client(2000).get(&url), Err(HttpError::Network));
    }
}

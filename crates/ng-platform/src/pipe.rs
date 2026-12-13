// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Satır tabanlı, tek yönlü adlandırılmış kanal sunucusu (A-01, A-04; ADR 0031).
//!
//! Kanal yalnızca aynı Windows kullanıcısına açıktır, uzak istemci kabul etmez ve adı bir
//! başkası daha önce aldıysa kurulmaz. İstemciler sırayla karşılanır; susan istemci süre
//! dolunca bırakılır. İş parçacığı bağlantı beklerken uyur (polling yok, NF-04).

use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree,
    WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES,
    PIPE_ACCESS_DUPLEX, PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, SetEvent,
    WaitForMultipleObjects,
};
use windows::core::{PCWSTR, PWSTR};

use crate::wide::wide;

/// Bir bağlantının toplam süresi.
const CLIENT_TIME: Duration = Duration::from_secs(2);
/// Bir bağlantıdan okunan en çok bayt.
const MAX_CLIENT_BYTES: usize = 64 * 1024;

/// Geçerli kullanıcının SID metni (`S-1-5-21-…`). Kanal adı ve erişim listesi bunu kullanır.
pub fn user_sid() -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: Sözde süreç tanıtıcısı her zaman geçerlidir; `token` çıktı olarak yaşar.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    // TOKEN_USER ve ardındaki SID; u64 dizisi hizalamayı sağlar.
    let mut buf = [0u64; 32];
    let mut len = 0u32;
    // SAFETY: Tampon bildirilen boyda ve yazılabilirdir; `token` açıktır.
    let got = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            size_of_val(&buf) as u32,
            &mut len,
        )
    };
    // SAFETY: Tanıtıcı yukarıda açıldı ve bir daha kullanılmaz.
    let _ = unsafe { CloseHandle(token) };
    got.ok()?;
    let mut text = PWSTR::null();
    // SAFETY: Başarılı çağrı tamponun başına TOKEN_USER yazdı; SID tamponun içini gösterir.
    unsafe {
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let out = text.to_string().ok();
        LocalFree(Some(HLOCAL(text.0.cast())));
        out
    }
}

/// Yalnızca `sid`'e tam yetki veren, kalıtıma kapalı erişim listesiyle kanal açar.
fn create(name: &str, sid: &str) -> Option<HANDLE> {
    open_instance(name, sid, PIPE_ACCESS_INBOUND, 1, true)
}

/// Bir kanal örneği. `first`: adı başkası almışsa kurulmaz.
fn open_instance(
    name: &str,
    sid: &str,
    access: FILE_FLAGS_AND_ATTRIBUTES,
    instances: u32,
    first: bool,
) -> Option<HANDLE> {
    let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: Metin sıfırla biter; `sd` çıktı olarak yaşar ve aşağıda bırakılır.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
    }
    .ok()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    let name = wide(name);
    // SAFETY: Ad ve güvenlik tanımlayıcısı çağrı boyunca yaşar.
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            if first {
                access | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                access | FILE_FLAG_OVERLAPPED
            },
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            instances,
            16 * 1024,
            16 * 1024,
            0,
            Some(&attributes),
        )
    };
    // SAFETY: Tanımlayıcı dönüştürme çağrısında ayrıldı; kanal kendi kopyasını tutar.
    unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    (!pipe.is_invalid()).then_some(pipe)
}

/// Tanıtıcıyı iş parçacığına taşımak için değeri.
#[derive(Clone, Copy)]
struct Raw(isize);

impl Raw {
    fn of(h: HANDLE) -> Self {
        Raw(h.0 as isize)
    }

    fn handle(self) -> HANDLE {
        HANDLE(self.0 as *mut _)
    }

    fn close(self) {
        // SAFETY: Tanıtıcıyı yalnızca sahibi, kullanan kalmayınca kapatır.
        let _ = unsafe { CloseHandle(self.handle()) };
    }
}

/// Parça parça gelen baytlardan satır kurar; sınırı aşan satır sonraki `\n`'e kadar atılır.
struct Lines {
    buf: Vec<u8>,
    max: usize,
    skipping: bool,
}

impl Lines {
    fn new(max: usize) -> Self {
        Self {
            buf: Vec::new(),
            max,
            skipping: false,
        }
    }

    fn push(&mut self, data: &[u8], out: &dyn Fn(&[u8])) {
        for &b in data {
            if b == b'\n' {
                self.finish(out);
            } else if !self.skipping {
                if self.buf.len() >= self.max {
                    self.buf.clear();
                    self.skipping = true;
                } else {
                    self.buf.push(b);
                }
            }
        }
    }

    fn finish(&mut self, out: &dyn Fn(&[u8])) {
        if !self.skipping && !self.buf.is_empty() {
            out(&self.buf);
        }
        self.buf.clear();
        self.skipping = false;
    }
}

/// Bekleyen bir işlemin sonucu.
enum Io {
    Done(usize),
    /// Süre doldu ya da karşı taraf kapattı.
    Over,
    Stop,
}

struct Server {
    pipe: Raw,
    stop: Raw,
    io: Raw,
}

impl Server {
    /// Başlatılmış bir işlemi bekler; vazgeçilirse çekirdeğin tamponla işi bitene kadar durur.
    fn wait(&self, ov: &OVERLAPPED, limit: u32) -> Io {
        let handles = [self.stop.handle(), self.io.handle()];
        // SAFETY: İki tanıtıcı da iş parçacığı bitene kadar açıktır.
        let r = unsafe { WaitForMultipleObjects(&handles, false, limit) }.0;
        let ready = r == WAIT_OBJECT_0.0 + 1;
        if !ready {
            // SAFETY: `ov` bu kanalda bekleyen işlemin yapısıdır.
            let _ = unsafe { CancelIoEx(self.pipe.handle(), Some(ov)) };
        }
        let mut n = 0u32;
        // SAFETY: `ov` yaşıyor; iptalde de dönmeden önce işlemin bitmesi beklenir.
        let ok = unsafe { GetOverlappedResult(self.pipe.handle(), ov, &mut n, true) }.is_ok();
        if r == WAIT_OBJECT_0.0 {
            Io::Stop
        } else if ready && ok {
            Io::Done(n as usize)
        } else {
            Io::Over
        }
    }

    fn overlapped(&self) -> OVERLAPPED {
        OVERLAPPED {
            hEvent: self.io.handle(),
            ..Default::default()
        }
    }

    /// İstemci bekler. `false`: sunucu durmalı.
    fn accept(&self) -> bool {
        let mut ov = self.overlapped();
        // SAFETY: `ov` işlem bitene kadar (`wait` dönene kadar) yaşar.
        match unsafe { ConnectNamedPipe(self.pipe.handle(), Some(&mut ov)) } {
            Ok(()) => true,
            // İstemci önce davranmış; yazıp çıkmış olsa da tamponu okunur.
            Err(e)
                if e.code() == ERROR_PIPE_CONNECTED.to_hresult()
                    || e.code() == ERROR_NO_DATA.to_hresult() =>
            {
                true
            }
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                matches!(self.wait(&ov, INFINITE), Io::Done(_))
            }
            Err(_) => false,
        }
    }

    /// Bağlı istemciyi okur. `false`: sunucu durmalı.
    fn serve(&self, max_line: usize, on_line: &dyn Fn(&[u8])) -> bool {
        let deadline = Instant::now() + CLIENT_TIME;
        let mut lines = Lines::new(max_line);
        let mut chunk = [0u8; 4096];
        let mut total = 0;
        while total < MAX_CLIENT_BYTES {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let mut ov = self.overlapped();
            // SAFETY: `chunk` ve `ov` işlem bitene kadar yaşar (`wait` bunu bekler).
            let started =
                unsafe { ReadFile(self.pipe.handle(), Some(&mut chunk), None, Some(&mut ov)) };
            if started.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
                break;
            }
            match self.wait(&ov, u32::try_from(left.as_millis()).unwrap_or(0)) {
                Io::Done(n) => {
                    total += n;
                    lines.push(&chunk[..n], on_line);
                }
                Io::Over => break,
                Io::Stop => return false,
            }
        }
        // Sonda satır sonu olmayabilir.
        lines.finish(on_line);
        true
    }

    fn run(&self, max_line: usize, on_line: &dyn Fn(&[u8])) {
        while self.accept() {
            let go = self.serve(max_line, on_line);
            // SAFETY: Kanal açık; okunacak bir şey kalmadı.
            let _ = unsafe { DisconnectNamedPipe(self.pipe.handle()) };
            if !go {
                break;
            }
        }
    }
}

/// Kanal sunucusu. Bırakılınca iş parçacığı durur ve kanal kapanır.
pub struct PipeServer {
    pipe: Raw,
    stop: Raw,
    io: Raw,
    thread: Option<JoinHandle<()>>,
}

impl PipeServer {
    /// `name` tam addır (`\\.\pipe\…`). `on_line` sunucu iş parçacığında, satır sonu olmadan
    /// ve en çok `max_line` baytlık satırlarla çağrılır. Ad doluysa ya da kurulamazsa `None`.
    pub fn new(
        name: &str,
        max_line: usize,
        on_line: impl Fn(&[u8]) + Send + 'static,
    ) -> Option<Self> {
        let pipe = Raw::of(create(name, &user_sid()?)?);
        // SAFETY: Adsız, varsayılan güvenlikli, elle sıfırlanan olaylar.
        let event = || unsafe { CreateEventW(None, true, false, PCWSTR::null()) };
        let (Ok(stop), Ok(io)) = (event(), event()) else {
            pipe.close();
            return None;
        };
        let (stop, io) = (Raw::of(stop), Raw::of(io));
        let mut this = Self {
            pipe,
            stop,
            io,
            thread: None,
        };
        this.thread = Some(
            thread::Builder::new()
                .name("ng-pipe".into())
                .spawn(move || Server { pipe, stop, io }.run(max_line, &on_line))
                .ok()?,
        );
        Some(this)
    }
}

impl Drop for PipeServer {
    fn drop(&mut self) {
        // SAFETY: `stop` bu yapıya ait, açık bir olay tanıtıcısıdır.
        let signalled = unsafe { SetEvent(self.stop.handle()) }.is_ok();
        // İşaret verilemezse iş parçacığı tanıtıcıları kullanmayı sürdürür: hepsi bırakılır.
        if signalled {
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            self.pipe.close();
            self.stop.close();
            self.io.close();
        }
    }
}

/// Soru-yanıt kanalında aynı anda bekleyebilen istemci sayısı.
const ASKERS: u32 = 4;
/// Yanıt için en uzun bekleme; istemci kendi süresini daha kısa tutar.
const ANSWER_TIME: Duration = Duration::from_secs(120);

struct Reply {
    event: Raw,
    line: Mutex<Option<Vec<u8>>>,
}

impl Drop for Reply {
    fn drop(&mut self) {
        self.event.close();
    }
}

/// Bekleyen bir istemciye yanıt yazma hakkı. Yanıtsız bırakılırsa bağlantı kapanır.
pub struct Responder(Arc<Reply>);

impl Responder {
    pub fn reply(self, line: &[u8]) {
        if let Ok(mut slot) = self.0.line.lock() {
            *slot = Some(line.to_vec());
        }
    }
}

impl Drop for Responder {
    fn drop(&mut self) {
        // SAFETY: Olay `Reply` yaşadıkça açıktır.
        let _ = unsafe { SetEvent(self.0.event.handle()) };
    }
}

/// Yanıt beklenmeden istemci giderse (ya da süre dolarsa) çağrılır.
pub type Gone = Box<dyn FnOnce() + Send>;
type OnAsk = dyn Fn(&[u8], Responder) -> Gone + Send + Sync;

impl Server {
    /// İlk satırı okur. `None`: istemci sustu, koptu ya da sunucu duruyor.
    fn first_line(&self, max_line: usize) -> Option<Vec<u8>> {
        let deadline = Instant::now() + CLIENT_TIME;
        let mut line = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || line.len() > max_line {
                return None;
            }
            let mut ov = self.overlapped();
            // SAFETY: `chunk` ve `ov` işlem bitene kadar yaşar (`wait` bunu bekler).
            let started =
                unsafe { ReadFile(self.pipe.handle(), Some(&mut chunk), None, Some(&mut ov)) };
            if started.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
                return None;
            }
            match self.wait(&ov, u32::try_from(left.as_millis()).unwrap_or(0)) {
                Io::Done(n) => {
                    let data = &chunk[..n];
                    match data.iter().position(|&b| b == b'\n') {
                        Some(end) => {
                            line.extend_from_slice(&data[..end]);
                            return (line.len() <= max_line).then_some(line);
                        }
                        None => line.extend_from_slice(data),
                    }
                }
                Io::Over | Io::Stop => return None,
            }
        }
    }

    /// Sorusunu okur, yanıtı ya da istemcinin gidişini bekler. `false`: sunucu durmalı.
    fn answer(&self, max_line: usize, on_ask: &OnAsk) -> bool {
        let Some(line) = self.first_line(max_line) else {
            return true;
        };
        // SAFETY: Adsız, varsayılan güvenlikli, elle sıfırlanan olay.
        let Ok(event) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
            return true;
        };
        let reply = Arc::new(Reply {
            event: Raw::of(event),
            line: Mutex::new(None),
        });
        let gone = on_ask(&line, Responder(Arc::clone(&reply)));
        // Bekleyen okuma istemcinin kopuşunu haber verir.
        let mut byte = [0u8; 1];
        let mut ov = self.overlapped();
        // SAFETY: `byte` ve `ov` aşağıda işlem bitirilene kadar yaşar.
        let started = unsafe { ReadFile(self.pipe.handle(), Some(&mut byte), None, Some(&mut ov)) };
        if started.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
            gone();
            return true;
        }
        let handles = [self.stop.handle(), reply.event.handle(), self.io.handle()];
        let limit = u32::try_from(ANSWER_TIME.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: Üç tanıtıcı da bu çağrı boyunca açıktır.
        let r = unsafe { WaitForMultipleObjects(&handles, false, limit) }.0;
        // SAFETY: `ov` bu kanalda bekleyen okumanın yapısıdır.
        let _ = unsafe { CancelIoEx(self.pipe.handle(), Some(&ov)) };
        let mut n = 0u32;
        // SAFETY: Okumanın bitmesi beklenir; sonra tampon serbesttir.
        let _ = unsafe { GetOverlappedResult(self.pipe.handle(), &ov, &mut n, true) };
        if r != WAIT_OBJECT_0.0 + 1 {
            gone();
            return r != WAIT_OBJECT_0.0;
        }
        let answer = reply.line.lock().ok().and_then(|mut l| l.take());
        let Some(mut answer) = answer else {
            return true;
        };
        answer.push(b'\n');
        let mut ov = self.overlapped();
        // SAFETY: `answer` ve `ov` işlem bitene kadar yaşar (`wait` bunu bekler).
        let started = unsafe { WriteFile(self.pipe.handle(), Some(&answer), None, Some(&mut ov)) };
        if started.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
            return true;
        }
        let millis = u32::try_from(CLIENT_TIME.as_millis()).unwrap_or(0);
        if matches!(self.wait(&ov, millis), Io::Stop) {
            return false;
        }
        // İstemci yanıtı okuyup kapatsın: erken `Disconnect` tamponu atar.
        let mut ov = self.overlapped();
        // SAFETY: `byte` ve `ov` işlem bitene kadar yaşar.
        let started = unsafe { ReadFile(self.pipe.handle(), Some(&mut byte), None, Some(&mut ov)) };
        if started.is_err_and(|e| e.code() != ERROR_IO_PENDING.to_hresult()) {
            return true;
        }
        !matches!(self.wait(&ov, millis), Io::Stop)
    }

    fn run_ask(&self, max_line: usize, on_ask: &OnAsk) {
        while self.accept() {
            let go = self.answer(max_line, on_ask);
            // SAFETY: Kanal açık; bu istemciyle iş bitti.
            let _ = unsafe { DisconnectNamedPipe(self.pipe.handle()) };
            if !go {
                break;
            }
        }
    }
}

/// Soru-yanıt kanalı: her istemci bir satır yazar ve tek satırlık yanıtı bekler.
/// Erişim kuralları [`PipeServer`] ile aynıdır.
pub struct AskServer {
    stop: Raw,
    handles: Vec<Raw>,
    threads: Vec<JoinHandle<()>>,
}

impl AskServer {
    pub fn new(
        name: &str,
        max_line: usize,
        on_ask: impl Fn(&[u8], Responder) -> Gone + Send + Sync + 'static,
    ) -> Option<Self> {
        let sid = user_sid()?;
        // SAFETY: Adsız, varsayılan güvenlikli, elle sıfırlanan olaylar.
        let event = || unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok();
        let stop = Raw::of(event()?);
        let mut this = Self {
            stop,
            handles: Vec::new(),
            threads: Vec::new(),
        };
        let on_ask: Arc<OnAsk> = Arc::new(on_ask);
        for k in 0..ASKERS {
            let pipe = Raw::of(open_instance(
                name,
                &sid,
                PIPE_ACCESS_DUPLEX,
                ASKERS,
                k == 0,
            )?);
            this.handles.push(pipe);
            let io = Raw::of(event()?);
            this.handles.push(io);
            let on_ask = Arc::clone(&on_ask);
            this.threads.push(
                thread::Builder::new()
                    .name("ng-ask".into())
                    .spawn(move || Server { pipe, stop, io }.run_ask(max_line, on_ask.as_ref()))
                    .ok()?,
            );
        }
        Some(this)
    }
}

impl Drop for AskServer {
    fn drop(&mut self) {
        // SAFETY: `stop` bu yapıya ait, açık bir olay tanıtıcısıdır.
        if unsafe { SetEvent(self.stop.handle()) }.is_ok() {
            for t in self.threads.drain(..) {
                let _ = t.join();
            }
            self.handles.drain(..).for_each(Raw::close);
            self.stop.close();
        }
    }
}

/// İstemci tarafı: bağlanılan kanalı açan sürecin exe yolu. Yanıta güvenmeden önce
/// sunucunun gerçekten bu uygulama olduğunu doğrulamak için.
pub fn server_exe(pipe: &File) -> Option<PathBuf> {
    let mut pid = 0u32;
    // SAFETY: Tanıtıcı açık dosyaya aittir; `pid` çıktı olarak yaşar.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid) }.ok()?;
    // SAFETY: Yalnızca sorgu yetkisi istenir; tanıtıcı aşağıda kapatılır.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: Tampon `len` karakter yazılabilir; süreç tanıtıcısı açıktır.
    let got = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    // SAFETY: Tanıtıcı yukarıda açıldı ve bir daha kullanılmaz.
    let _ = unsafe { CloseHandle(process) };
    got.ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(
        &buf[..len as usize],
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::io::Write;
    use std::sync::mpsc;

    use windows::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT,
    };
    use windows::Win32::Security::DACL_SECURITY_INFORMATION;

    fn name(tag: &str) -> String {
        format!(r"\\.\pipe\NotchGlow.Test.{}.{tag}", std::process::id())
    }

    /// Kanal meşgulse (önceki istemci bırakılıyor) kısa aralıklarla yeniden dener.
    fn connect(name: &str) -> File {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match OpenOptions::new().write(true).open(name) {
                Ok(f) => return f,
                Err(e) => assert!(Instant::now() < end, "bağlanılamadı: {e}"),
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn server(name: &str, max: usize) -> (PipeServer, mpsc::Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let s = PipeServer::new(name, max, move |l| {
            let _ = tx.send(String::from_utf8_lossy(l).into_owned());
        })
        .unwrap();
        (s, rx)
    }

    fn next(rx: &mpsc::Receiver<String>) -> String {
        rx.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    #[test]
    fn delivers_lines_skips_long_ones_and_stops() {
        let n = name("lines");
        let (s, rx) = server(&n, 8);
        connect(&n).write_all(b"bir\n0123456789\niki\nson").unwrap();
        assert_eq!(
            [next(&rx), next(&rx), next(&rx)],
            ["bir", "iki", "son"].map(String::from)
        );
        connect(&n).write_all(b"yeni\n").unwrap();
        assert_eq!(next(&rx), "yeni");
        drop(s);
        assert!(rx.recv().is_err(), "iş parçacığı bitmeli");
    }

    #[test]
    fn silent_client_is_dropped_and_name_is_exclusive() {
        let n = name("silent");
        let (_s, rx) = server(&n, 64);
        assert!(PipeServer::new(&n, 64, |_| {}).is_none());
        let silent = connect(&n);
        connect(&n).write_all(b"ikinci\n").unwrap();
        assert_eq!(next(&rx), "ikinci");
        drop(silent);
    }

    /// Tanımlayıcının erişim listesi, Windows'un yazdığı biçimde (bilinen hesaplar `LA` gibi
    /// kısaltılır; bu yüzden beklenen değer de aynı yoldan geçirilir).
    fn dacl(sd: PSECURITY_DESCRIPTOR) -> String {
        let mut text = PWSTR::null();
        // SAFETY: `sd` geçerli bir tanımlayıcıdır; dönen metin kopyalanıp bırakılır.
        unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                None,
            )
            .unwrap();
            let out = text.to_string().unwrap();
            LocalFree(Some(HLOCAL(text.0.cast())));
            out
        }
    }

    #[test]
    fn only_the_current_user_is_allowed() {
        let want = wide(&format!("D:P(A;;FA;;;{})", user_sid().unwrap()));
        let (s, _rx) = server(&name("acl"), 64);
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let mut expected = PSECURITY_DESCRIPTOR::default();
        // SAFETY: Kanal açık ve metin sıfırla biter; iki tanımlayıcı da sonda bırakılır.
        unsafe {
            GetSecurityInfo(
                s.pipe.handle(),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                Some(&mut sd),
            )
            .ok()
            .unwrap();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(want.as_ptr()),
                SDDL_REVISION_1,
                &mut expected,
                None,
            )
            .unwrap();
        }
        let (got, want) = (dacl(sd), dacl(expected));
        // SAFETY: İki tanımlayıcı da yukarıdaki çağrılarda ayrıldı.
        unsafe {
            LocalFree(Some(HLOCAL(sd.0)));
            LocalFree(Some(HLOCAL(expected.0)));
        }
        assert_eq!(got, want);
        assert_eq!(got.matches('(').count(), 1, "{got}");
    }

    #[test]
    fn asker_gets_the_reply_and_a_leaver_is_reported() {
        use std::io::{BufRead, BufReader};
        let n = name("ask");
        let (tx, rx) = mpsc::channel::<(String, Responder)>();
        let (gone_tx, gone_rx) = mpsc::channel();
        let server = AskServer::new(&n, 64, move |l, r| {
            let _ = tx.send((String::from_utf8_lossy(l).into_owned(), r));
            let gone_tx = gone_tx.clone();
            Box::new(move || {
                let _ = gone_tx.send(());
            })
        })
        .unwrap();
        let open = || OpenOptions::new().read(true).write(true).open(&n).unwrap();
        let mut first = open();
        assert_eq!(server_exe(&first), std::env::current_exe().ok());
        first.write_all(b"soru\n").unwrap();
        let (line, responder) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(line, "soru");
        // Biri beklerken ikinci istemci de sorabilir.
        let mut second = open();
        second.write_all(b"ikinci\n").unwrap();
        let (_, other) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        responder.reply(b"yanit");
        let mut got = String::new();
        BufReader::new(first).read_line(&mut got).unwrap();
        assert_eq!(got, "yanit\n");
        drop(second);
        gone_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        drop(other);
        drop(server);
    }
}

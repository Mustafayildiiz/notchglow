// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Tipli olay yolu (NF-04, NF-11).
//!
//! Arka plan iş parçacıkları [`EventSender::send`] ile olay gönderir; UI iş parçacığı
//! [`EventBus::drain`] ile hepsini tek seferde işler. Uyandırmalar birleştirilir:
//! bekleyen bir uyandırma varken yeni bir uyandırma gönderilmez, böylece yoğun olay
//! akışında Windows mesaj kuyruğu şişmez.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use crate::config::{CaptureKind, CaptureMode, ShapeChoice, ThemeChoice, ToneChoice};
use crate::module::ModuleId;
use crate::present::{
    CalendarSetup, CalendarSourceStatus, Command, ImageHandle, LyricsState, NotifyAccess,
    NotifyApp, PriorityClass, PrivacyState, ShelfDropAction, SystemControl, SystemSignal, TrackKey,
    UpdateStatus, ViewState, Volume,
};
use crate::setting::SettingChange;
use crate::timer::TimerId;

/// Modüller arası tek iletişim yolu. Modüller birbirini doğrudan çağırmaz.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Bir modül hata verdi ve devre dışı bırakıldı (NF-06).
    ModuleFailed {
        module: ModuleId,
        /// Kişisel veri içermeyen, sabit bir hata türü.
        kind: &'static str,
    },
    /// Kayıtlı bir zamanlayıcı tetiklendi.
    TimerFired(TimerId),
    /// Modülün duvar saati alarmı çaldı (`ng_platform::alarm`). Yalnızca `module`
    /// kimlikli modül işler.
    Alarm { module: ModuleId },
    /// Bir modülün görünürlüğü değişti; zamanlayıcılar yeniden değerlendirilir.
    VisibilityChanged { module: ModuleId, visible: bool },
    /// Ayar klasöründe bir değişiklik oldu: uygulama ayar dosyasını yeniden okur (V-04).
    ConfigChanged,
    /// Modül notch'ta içerik sunuyor veya sunumunu güncelliyor (ADR 0008). Görünüm
    /// kutulanır: küçük olaylar kanalda büyük bir enum taşımasın.
    Present {
        module: ModuleId,
        class: PriorityClass,
        view: Box<ViewState>,
    },
    /// Modül sunumunu geri çekti.
    Withdraw { module: ModuleId },
    /// Kısa genişleme isteği (N-04 "olay gelince açılma"): notch kısa süre genişleyip
    /// görünümü gösterir, sonra önceki duruma döner.
    Pulse {
        module: ModuleId,
        view: Box<ViewState>,
    },
    /// Notch'tan modüle komut (ADR 0008: ters yön de olaydır; ör. oynat/duraklat, sarma).
    /// Yalnızca `module` kimlikli modül uygular.
    Command { module: ModuleId, command: Command },
    /// Söz modülünün sonucu (M-06, ADR 0008 eki 2). `Present` değildir: sözler öncelik
    /// seçicide ayrı bir öğe olmaz, medya görünümüne eklenir. `track` çalan şarkıyla
    /// eşleşmezse notch sonucu düşürür.
    Lyrics {
        track: TrackKey,
        state: Box<LyricsState>,
    },
    /// Gösterilen oynatıcının ses düzeyi (`MediaCommand::ReadVolume` yanıtı ve ayardan
    /// sonra). `None`: oynatıcının ses oturumu bulunamadı.
    Volume {
        module: ModuleId,
        volume: Option<Volume>,
    },
    /// Kullanıcı notch'tan temayı, tonu ya da şekli değiştirdi; uygulama yapılandırmaya yazar.
    LookChanged {
        theme: ThemeChoice,
        tone: ToneChoice,
        shape: ShapeChoice,
    },
    /// Ayarlar penceresinde bir ayar değişti; uygulama yazar ve uygular (S-01, V-04).
    Setting(SettingChange),
    /// Ayarlar penceresi istendi (tepsi menüsü).
    OpenSettings,
    /// Windows'un vurgu rengi değişti (S-02); uygulama rengi yeniden okur.
    AccentChanged,
    /// Windows Yüksek Kontrast ya da animasyon ayarı değişti (V-08).
    AccessibilityChanged,
    /// Ayarlar penceresi kısayol yakalıyor (`true`) ya da bıraktı: global kısayollar
    /// yakalama boyunca bırakılır, yoksa basılan tuşu onlar yutar (S-08).
    HotkeyCapture(bool),
    /// Güncelleme durumu değişti (S-09). Bu olayı hiç almayan arayüz güncelleme
    /// özelliğini göstermez (anahtarsız derleme).
    Update(UpdateStatus),
    /// Kullanıcı hazır güncellemeyi uygulamak istedi: uygulama kapanır, exe'yi değiştirir
    /// ve yeniden başlar.
    RestartForUpdate,
    /// Takvim ayarı değişti ya da açılışta kuruldu (C-01, C-03, C-05).
    CalendarSetup(Box<CalendarSetup>),
    /// Takvim bağlantılarının durumu (ayarlar sayfası gösterir).
    CalendarStatus(Vec<CalendarSourceStatus>),
    /// Arka plan sistem olayı izleyicilerinden gelen sinyal (ses, Wi-Fi, radyo; E-03..E-08).
    System(SystemSignal),
    /// Notch HUD kaydırıcısından gelen ses / parlaklık komutu (E-03, E-09, X-04).
    SystemControl(SystemControl),
    /// Kamera / mikrofon kullanım durumu değişti (N-12).
    Privacy(PrivacyState),
    /// Sistem panosu güncellendi; raf/pano modülü okuyup geçmişe ekler (`R-02`).
    ClipboardUpdate,
    /// Raf penceresine/notch'a sürüklenen dosya yolları (`R-01`).
    ShelfDrop(Vec<PathBuf>),
    /// Hızlı sürükle-bırak tepsisi eylemi (`X-02`).
    ShelfQuickAction {
        action: ShelfDropAction,
        paths: Vec<PathBuf>,
        move_title: String,
    },
    /// Arka planda taşınan bir dosya/klasörün eski ve yeni yolu (`X-02`).
    ShelfMoved { from: PathBuf, to: PathBuf },
    /// Ekran görüntüsü kısayoluyla tetiklendi (`Win+Alt+S`; `X-10`).
    ScreenshotTrigger,
    /// Ekran görüntüsü gecikme geri sayımı güncellendi (`None`: bitti/iptal; `X-10`).
    ScreenshotCountdown(Option<u8>),
    /// Ekran görüntüsü arka planda diske ve panoya yazıldı (`X-10`).
    ScreenshotCaptured {
        path: PathBuf,
        png: Vec<u8>,
        width: u32,
        height: u32,
        thumb: Option<ImageHandle>,
    },
    /// Ekran kaydı saniye sayacı güncellendi (`None`: bitti/iptal; `X-10`).
    RecordingTick(Option<u32>),
    /// MP4 ekran kaydı diske yazıldı (`X-10`).
    RecordingFinished {
        path: PathBuf,
        width: u32,
        height: u32,
        thumb: Option<ImageHandle>,
    },
    /// Ekran görüntüsü ayarları güncellendi (`X-10`).
    ScreenshotSetup {
        kind: CaptureKind,
        screenshot_mode: CaptureMode,
        record_mode: CaptureMode,
        delay_secs: u8,
        include_cursor: bool,
    },
    /// Raf ve pano çalışma ayarları güncellendi (`R-02`, `R-03`).
    ShelfSetup {
        limit: u16,
        skip_passwords: bool,
        save_images: bool,
    },
    /// Arka plan bildirim dinleyicisi yeni olaylar bıraktı (`U-01`).
    NotifyWake,
    /// Bildirim erişim durumu ve keşfedilen uygulamalar (`U-02`, `U-03`).
    NotifyStatus {
        access: NotifyAccess,
        apps: Vec<NotifyApp>,
        identity_msix_ready: bool,
    },
    /// Kapalı uygulama listesi güncellendi (`U-03`).
    NotifySetup { disabled_apps: Vec<String> },
    /// Uygulama kapanıyor.
    Shutdown,
}

/// UI iş parçacığını uyandıran platform kancası (ör. `PostMessageW(WM_APP_EVENT)`).
pub trait Waker: Send + Sync {
    fn wake(&self);
}

struct Shared {
    wake_pending: AtomicBool,
    waker: Box<dyn Waker>,
}

/// UI iş parçacığına ait alıcı uç.
pub struct EventBus {
    rx: Receiver<Event>,
    tx: Sender<Event>,
    shared: Arc<Shared>,
}

/// Herhangi bir iş parçacığından olay göndermek için klonlanabilir uç.
#[derive(Clone)]
pub struct EventSender {
    tx: Sender<Event>,
    shared: Arc<Shared>,
}

/// Alıcı uç kapanmış; olay teslim edilemedi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disconnected;

impl EventBus {
    pub fn new(waker: Box<dyn Waker>) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            wake_pending: AtomicBool::new(false),
            waker,
        });
        Self { rx, tx, shared }
    }

    pub fn sender(&self) -> EventSender {
        EventSender {
            tx: self.tx.clone(),
            shared: Arc::clone(&self.shared),
        }
    }

    /// Bekleyen bütün olayları sırayla işler. UI iş parçacığında çağrılır.
    ///
    /// Bayrak boşaltmadan *önce* sıfırlanır: boşaltma sırasında gelen bir olay yeni bir
    /// uyandırma üretir, böylece hiçbir olay kaybolmaz.
    pub fn drain(&self, mut f: impl FnMut(Event)) -> usize {
        self.shared.wake_pending.store(false, Ordering::Release);
        let mut n = 0;
        while let Ok(ev) = self.rx.try_recv() {
            f(ev);
            n += 1;
        }
        n
    }
}

impl EventSender {
    pub fn send(&self, ev: Event) -> Result<(), Disconnected> {
        self.tx.send(ev).map_err(|_| Disconnected)?;
        if !self.shared.wake_pending.swap(true, Ordering::AcqRel) {
            self.shared.waker.wake();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::thread;

    struct CountingWaker(Arc<AtomicUsize>);
    impl Waker for CountingWaker {
        fn wake(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn bus() -> (EventBus, Arc<AtomicUsize>) {
        let wakes = Arc::new(AtomicUsize::new(0));
        (
            EventBus::new(Box::new(CountingWaker(Arc::clone(&wakes)))),
            wakes,
        )
    }

    #[test]
    fn coalesces_wakes_under_burst() {
        let (bus, wakes) = bus();
        let tx = bus.sender();
        for _ in 0..10_000 {
            tx.send(Event::ConfigChanged).unwrap();
        }
        assert_eq!(wakes.load(Ordering::SeqCst), 1, "tek uyandırma beklenir");
        assert_eq!(bus.drain(|_| {}), 10_000);
    }

    #[test]
    fn wakes_again_after_drain() {
        let (bus, wakes) = bus();
        let tx = bus.sender();
        tx.send(Event::Shutdown).unwrap();
        bus.drain(|_| {});
        tx.send(Event::Shutdown).unwrap();
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn no_event_lost_across_threads() {
        let (bus, wakes) = bus();
        let mut handles = Vec::new();
        for _ in 0..4 {
            let tx = bus.sender();
            handles.push(thread::spawn(move || {
                for i in 0..2_500u32 {
                    tx.send(Event::TimerFired(TimerId(i))).unwrap();
                }
            }));
        }
        let mut received = 0;
        let mut drains = 0;
        while handles.iter().any(|h| !h.is_finished()) || received < 10_000 {
            received += bus.drain(|_| {});
            drains += 1;
            if received >= 10_000 {
                break;
            }
            thread::yield_now();
        }
        for h in handles {
            h.join().unwrap();
        }
        received += bus.drain(|_| {});
        drains += 1;
        assert_eq!(received, 10_000);
        // İki bayrak sıfırlaması arasında en fazla bir uyandırma olabilir.
        assert!(wakes.load(Ordering::SeqCst) <= drains + 1);
    }

    #[test]
    fn send_after_bus_dropped_fails() {
        let (bus, _) = bus();
        let tx = bus.sender();
        drop(bus);
        assert_eq!(tx.send(Event::Shutdown), Err(Disconnected));
    }
}

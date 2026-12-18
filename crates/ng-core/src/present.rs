// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Modüllerin notch'a verdiği içerik (NF-11, N-09; ADR 0008).
//!
//! Modüller notch'u doğrudan çağırmaz. İçeriklerini [`crate::Event::Present`] ile
//! sunar, [`crate::Event::Withdraw`] ile geri çeker; kısa genişleme isteği
//! [`crate::Event::Pulse`] ile gider. `ng-notch` sunumları toplar, öncelik seçicisiyle
//! (N-09) birini seçer ve çizer.
//!
//! Bu türler kişisel veri (şarkı adı gibi) taşıyabilir. Log'a yazılamazlar: log API'si
//! yalnızca `&'static str` alır.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::config::{CaptureKind, CaptureMode};

/// Modülün bildirdiği öncelik sınıfı (8.1 #11). En üstteki "kullanıcının o an etkileşimde
/// olduğu öğe" bir sınıf değildir: onu yalnızca notch bilir ve seçici sınıf sırasının
/// üstüne uygular ([`PriorityItem::Interaction`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PriorityClass {
    /// Zamana bağlı kritik olay: toplantıya 5 dakikadan az, Pomodoro bitişi.
    CriticalTime,
    /// Agent onay bekliyor.
    AgentApproval,
    /// Süren Pomodoro.
    Pomodoro,
    Media,
    Info,
}

/// Ayarlardaki öncelik sırasının bir öğesi (N-09): etkileşim kuralı veya bir sınıf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PriorityItem {
    /// Kullanıcının o an etkileşimde olduğu öğe (son tıklanan veya üzerine gelinen).
    Interaction,
    CriticalTime,
    AgentApproval,
    Pomodoro,
    Media,
    Info,
}

impl PriorityItem {
    /// 8.1 #11 varsayılan sırası.
    pub const DEFAULT_ORDER: [PriorityItem; 6] = [
        PriorityItem::Interaction,
        PriorityItem::CriticalTime,
        PriorityItem::AgentApproval,
        PriorityItem::Pomodoro,
        PriorityItem::Media,
        PriorityItem::Info,
    ];

    pub const fn of(class: PriorityClass) -> Self {
        match class {
            PriorityClass::CriticalTime => PriorityItem::CriticalTime,
            PriorityClass::AgentApproval => PriorityItem::AgentApproval,
            PriorityClass::Pomodoro => PriorityItem::Pomodoro,
            PriorityClass::Media => PriorityItem::Media,
            PriorityClass::Info => PriorityItem::Info,
        }
    }
}

/// Çözülmüş görsel (ör. albüm kapağı): önceden çarpılmış BGRA (PBGRA), satır satır.
///
/// Modül görseli kendi arka plan iş parçacığında çözer (spike 07: ~16 ms); UI iş
/// parçacığı yalnızca GPU'ya yükler. Eşitlik piksel tamponunun kimliğiyle ölçülür:
/// aynı kapak yeniden gönderilirse yeniden yüklenmez.
#[derive(Debug, Clone)]
pub struct ImageHandle {
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<[u8]>,
}

impl PartialEq for ImageHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pixels, &other.pixels)
    }
}

/// İlerleme bir orandan değil bir başlangıç noktasından hesaplanır: konum `at` anında
/// `position`'dı ve `rate` hızıyla ilerliyor (0 = duraklatıldı). Notch bundan tek bir
/// compositor animasyonu kurar; modül yalnızca çal/duraklat/sarma olduğunda yeniden
/// gönderir (spike 07: ilerleme yerelde hesaplanır; M-04).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub position: Duration,
    pub at: Instant,
    pub duration: Duration,
    pub rate: f32,
}

impl Progress {
    /// `now` anındaki konum, `[0, duration]` aralığına kısılmış.
    pub fn position_at(&self, now: Instant) -> Duration {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        let pos = self.position.as_secs_f64() + elapsed * f64::from(self.rate.max(0.0));
        Duration::from_secs_f64(pos.clamp(0.0, self.duration.as_secs_f64()))
    }

    /// `now` anında `[0, 1]` oranı; süre 0 ise 0.
    pub fn ratio_at(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 0.0;
        }
        (self.position_at(now).as_secs_f64() / self.duration.as_secs_f64()) as f32
    }
}

/// Bir modülün notch'taki görünümü (kompakt hap ve açık panel aynı veriden çizilir).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ViewState {
    /// Sabit ikon kimliği (ör. `"media"`); çizim tarafı simgeyi buna göre seçer.
    pub icon: &'static str,
    /// Ana metin (ör. şarkı adı). Arayüz etiketleri i18n'den gelir; bu alan veridir.
    pub primary: String,
    /// İkincil metin (ör. sanatçı).
    pub secondary: String,
    pub progress: Option<Progress>,
    /// Vurgu rengi (sRGB RGBA 0–1, `ng_theme::Color` ile aynı uzay), ör. X-01 albüm rengi.
    pub accent: Option<[f32; 4]>,
    pub image: Option<ImageHandle>,
    /// Öğe canlı mı (ör. medya çalıyor): süs animasyonları yalnızca o zaman oynar (M-03).
    pub live: bool,
    /// Modüle özgü ayrıntı (açık panel için). Kutulanır: kapalı hap için gerekmez.
    pub detail: Option<Box<Detail>>,
}

impl ViewState {
    /// Medya ayrıntısı varsa.
    pub fn media(&self) -> Option<&MediaDetail> {
        match self.detail.as_deref() {
            Some(Detail::Media(m)) => Some(m),
            _ => None,
        }
    }

    /// Pomodoro ayrıntısı varsa.
    pub fn pomodoro(&self) -> Option<PomodoroDetail> {
        match self.detail.as_deref() {
            Some(Detail::Pomodoro(p)) => Some(*p),
            _ => None,
        }
    }

    /// Takvim ayrıntısı varsa.
    pub fn calendar(&self) -> Option<&CalendarDetail> {
        match self.detail.as_deref() {
            Some(Detail::Calendar(c)) => Some(c),
            _ => None,
        }
    }

    /// Yalnızca kendi sekmesinde gösterilen içerik (süre ayarı, yaklaşmayan etkinlikler):
    /// kapalı notch'ta yer tutmaz, öncelik seçici onu atlar.
    pub fn idle(&self) -> bool {
        matches!(self.pomodoro(), Some(PomodoroDetail::Setup { .. }))
            || self.calendar().is_some_and(|c| !c.pill)
            || self.agent().is_some_and(|a| !a.lit)
            || self.shelf().is_some()
            || self.tools().is_some_and(|t| t.recording_secs.is_none())
            || self.notify().is_some()
    }

    /// Agent ayrıntısı varsa.
    pub fn agent(&self) -> Option<&AgentDetail> {
        match self.detail.as_deref() {
            Some(Detail::Agent(a)) => Some(a),
            _ => None,
        }
    }

    /// Sistem olayı bildirimi varsa (E-01).
    pub fn system(&self) -> Option<&SystemNotice> {
        match self.detail.as_deref() {
            Some(Detail::System(n)) => Some(n),
            _ => None,
        }
    }

    /// Raf ve pano ayrıntısı varsa (R-01, R-02).
    pub fn shelf(&self) -> Option<&ShelfDetail> {
        match self.detail.as_deref() {
            Some(Detail::Shelf(s)) => Some(s),
            _ => None,
        }
    }

    /// Ekran görüntüsü / araçlar sekmesi ayrıntısı varsa (`X-10`).
    pub fn tools(&self) -> Option<&ScreenshotDetail> {
        match self.detail.as_deref() {
            Some(Detail::Tools(t)) => Some(t),
            _ => None,
        }
    }

    /// Ekran görüntüsü alındı kısa genişleme bildirimi varsa (`X-10`).
    pub fn capture_toast(&self) -> Option<&CaptureToast> {
        match self.detail.as_deref() {
            Some(Detail::CaptureToast(t)) => Some(t),
            _ => None,
        }
    }

    /// Uygulama bildirimleri sekmesi ayrıntısı varsa (`U-01..U-04`).
    pub fn notify(&self) -> Option<&NotifyDetail> {
        match self.detail.as_deref() {
            Some(Detail::Notify(n)) => Some(n),
            _ => None,
        }
    }

    /// Kısa genişleme uygulama bildirimi varsa (`U-01`).
    pub fn app_notice(&self) -> Option<&AppNotice> {
        match self.detail.as_deref() {
            Some(Detail::AppNotice(n)) => Some(n),
            _ => None,
        }
    }
}

/// Sistem olayı bildiriminin tonu (renk): `color/*` token'larına eşlenir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeTone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

/// Sistem olayı grubu (E-12): aynı gruptan art arda gelen olaylar (ör. Caps Lock aç/kapa
/// veya ses seviyesi adımları) kuyruğa girmez, yerinde güncellenir; farklı gruplar sıraya girer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemGroup {
    Power,
    CapsLock,
    NumLock,
    PowerMode,
    Display,
    Volume,
    Mic,
    Brightness,
    Bluetooth,
    BluetoothDevice,
    Wifi,
    Radio,
    AudioOutput,
    Camera,
    Welcome,
}

/// Sistem olayı ikonu (E-02..E-13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemIcon {
    Charge,
    Battery,
    Warning,
    CapsLock,
    NumLock,
    PowerSaver,
    PowerBalanced,
    PowerPerformance,
    Display,
    Volume,
    VolumeMute,
    Mic,
    MicMute,
    Brightness,
    Bluetooth,
    Headphones,
    HeadphonesOff,
    Wifi,
    WifiOff,
    Radio,
    Camera,
    Power,
}

/// Arka plan olay kaynaklarının UI döngüsüne ilettiği tipli sistem sinyali.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemSignal {
    Volume {
        percent: u8,
        muted: bool,
    },
    Mic {
        muted: bool,
    },
    OutputDevice {
        name: String,
    },
    Wifi {
        connected: bool,
        ssid: String,
    },
    BluetoothRadio(bool),
    BluetoothDevice {
        name: String,
        audio: bool,
        connected: bool,
        battery: Option<u8>,
    },
    RadiosOff(bool),
}

/// Kapalı notch sağ ucundaki kamera / mikrofon gizlilik göstergesi (N-12;
/// `CapabilityAccessManager\ConsentStore`). Uygulama adları kişisel veri olabilir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrivacyState {
    pub camera: Vec<String>,
    pub microphone: Vec<String>,
}

impl PrivacyState {
    pub fn is_active(&self) -> bool {
        !self.camera.is_empty() || !self.microphone.is_empty()
    }
}

/// Notch HUD etkileşiminden sistem denetimine giden komut (E-03, E-09, X-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemControl {
    SetVolume(u8),
    ToggleMute,
    ToggleMicMute,
    SetBrightness(u8),
}

/// Kısa genişlemede gösterilen sistem olayı (Figma `248:20573`, ADR 0041). Kişisel veri
/// taşımaz; arayüz metinleri modülde i18n'den doldurulur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemNotice {
    pub group: SystemGroup,
    pub icon: SystemIcon,
    pub icon_tone: NoticeTone,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub badge_tone: NoticeTone,
    /// Varsa sağda 24×12 `Bileşen/Pil`: (yüzde, şarjda mı).
    pub battery: Option<(u8, bool)>,
    /// Varsa ortada HUD kaydırıcısı (0..=100; Ses / Parlaklık, X-04).
    pub slider: Option<u8>,
    /// Varsa sağda 8 px durum noktası (Figma `248:21388` kamera bildirimi).
    pub dot: Option<NoticeTone>,
}

/// Açık panelin modüle özgü verisi (ADR 0008 eki). Genel alanlar (`primary`, kapak,
/// ilerleme) [`ViewState`]'te kalır; burada yalnızca tek modülün panelinin istedikleri var.
#[derive(Debug, Clone, PartialEq)]
pub enum Detail {
    Media(MediaDetail),
    Pomodoro(PomodoroDetail),
    Calendar(CalendarDetail),
    Agent(AgentDetail),
    System(SystemNotice),
    Shelf(ShelfDetail),
    Tools(ScreenshotDetail),
    CaptureToast(CaptureToast),
    Notify(NotifyDetail),
    AppNotice(AppNotice),
}

/// Agent ışığının durumu (A-02, A-05); bir oturumun ya da öne çıkan durumun görünümü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentLight {
    Running,
    Waiting,
    Done,
    Error,
}

/// Agent panelindeki bir oturum satırı (ADR 0032). Ad ve ayrıntı veridir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentRow {
    /// Oturumun kimliği (süreç boyunca sabit).
    pub key: u64,
    /// Proje klasörü; bilinmiyorsa agent'ın adı.
    pub project: String,
    /// "Claude Code", "Codex"…; proje yerine yazıldıysa boş.
    pub agent: String,
    /// Kaynağın bildirdiği ayrıntı; boşsa panel durum adını yazar.
    pub detail: String,
    pub light: AgentLight,
    /// Durumun başladığı an ("4 dk" için).
    pub since: SystemTime,
    /// Şu an süren iş.
    pub now: Option<AgentStep>,
    /// Önceki işler, en yenisi önce.
    pub past: Vec<AgentStep>,
    /// Agent'ın penceresi açık.
    pub can_go: bool,
    /// Bitti ve notch'tan yanıt bekliyor (ADR 0037).
    pub reply: Option<AgentReply>,
    /// Notch'tan yollanan yanıt; agent yeni bir işe başlayana kadar gösterilir.
    pub sent: Option<String>,
}

/// Biten oturumun yanıt teklifi. Metinler veridir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentReply {
    pub id: u64,
    /// Agent'ın son sözü (sonu).
    pub said: String,
    /// Yazılıyorsa metin ve imlecin bayt konumu.
    pub draft: Option<(String, usize)>,
    /// Teklifin (yazılıyorsa yazma süresinin) bittiği an.
    pub deadline: SystemTime,
}

/// Yanıt teklifine notch'tan gelen işlem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKey {
    /// Yazmaya başla: süre durur.
    Write,
    /// "Gerek yok" ya da "Vazgeç": agent biter.
    Dismiss,
    Send,
    Insert(char),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Paste,
}

/// Agent'ın yaptığı işin türü; metnini notch dile göre kurar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentVerb {
    Command,
    Edit,
    Read,
    Search,
    Web,
    Task,
    #[serde(other)]
    Other,
}

/// Bir iş: türü ve hedefi (komut, dosya adı…). Metin veridir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentStep {
    pub verb: AgentVerb,
    pub target: String,
    pub at: SystemTime,
}

/// Agent panelinin verisi: oturumlar öne çıkma sırasıyla (onay bekleyen önce).
#[derive(Debug, Clone, PartialEq)]
pub struct AgentDetail {
    pub rows: Vec<AgentRow>,
    /// Kapalı notch'ta ışık yansın mı: çalışıyor, onay bekliyor ya da hata; biten yalnızca
    /// kısa süre (3 sn) yanar. Sönükken yalnızca agent sekmesinde görünür.
    pub lit: bool,
    /// Notch'tan yanıtlanabilen bekleyen izin isteği (ADR 0034).
    pub ask: Option<AgentAsk>,
}

/// Bekleyen izin isteği. Metin veridir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentAsk {
    pub id: u64,
    /// Soran oturum ([`AgentRow::key`]).
    pub key: u64,
    pub project: String,
    pub agent: String,
    pub tool: String,
    /// İsteğin gösterilen biçimi (komut, adres ya da yol).
    pub text: String,
    /// İsteğin tamamı görünüyor: notch'tan izin verilebilir.
    pub can_allow: bool,
    /// Sorunun geldiği an: düğmeler belirir belirmez tıklama sayılmaz.
    pub asked: SystemTime,
    /// Bu andan sonra yalnızca terminalde yanıtlanır.
    pub deadline: SystemTime,
    /// Doluysa izin isteği değil, Claude'un çoktan seçmeli sorusu (ADR 0035).
    pub question: Option<AgentQuestion>,
}

/// Sorulardan ekrandaki.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentQuestion {
    /// 0'dan başlayan sıra ve toplam soru sayısı.
    pub step: u8,
    pub total: u8,
    pub text: String,
    pub options: Vec<AgentOption>,
    pub multi: bool,
    /// Çoklu seçimde işaretli seçenekler (bit maskesi).
    pub selected: u8,
    /// Kümedeki tüm soruların metni ve seçenekleri: panel küme boyunca aynı yükseklikte
    /// kalır, yoksa kısalan panel farenin altından kayıp kapanır.
    pub set: Vec<(String, Vec<AgentOption>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentOption {
    pub label: String,
    pub description: String,
}

/// Metnin izin panelinde kapladığı yer: geniş ve ASCII dışı karakterler iki sayılır.
pub fn agent_text_weight(text: &str) -> usize {
    text.chars()
        .map(|c| {
            if !c.is_ascii() || matches!(c, 'W' | 'M' | 'm' | '@' | '%') {
                2
            } else {
                1
            }
        })
        .sum()
}

/// Notch'tan agent modülüne yanıt; `id` [`AgentAsk::id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentCommand {
    Allow(u64),
    Deny(u64),
    /// Notch karışmaz: soru terminalde yanıtlanır.
    Terminal(u64),
    /// Sorunun `step` sırasında seçenek: tek seçimde yanıttır, çokluda işareti değiştirir.
    Pick {
        id: u64,
        step: u8,
        option: u8,
    },
    /// Oturumun (anahtarıyla) penceresini öne getirir.
    Go(u64),
    /// Biten ya da hata veren oturumu listeden kaldırır.
    Remove(u64),
    /// Agent sayfası açıldı: pencerelerin hâlâ açık olup olmadığı yeniden bakılır.
    Refresh,
    /// Çoklu seçimde işaretlenenleri gönderir.
    Send {
        id: u64,
        step: u8,
    },
    /// Yanıt teklifi ([`AgentReply::id`]) üzerinde işlem.
    Reply(u64, ReplyKey),
    /// "Bitince yanıtla" ayarı.
    SetReply(bool),
}

impl AgentDetail {
    /// Işığın göstereceği durum: ilk (en önemli) satır.
    pub fn light(&self) -> Option<AgentLight> {
        self.rows.first().map(|r| r.light)
    }
}

/// Takvim panelinin verisi (C-02, ADR 0029). Saatler yerel saattir; metinleri notch dile göre
/// kurar. Başlıklar ve yerler veridir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarDetail {
    /// Bugün: haftanın günü (0 = pazartesi), ay günü, ay (1..=12).
    pub today: (u8, u8, u8),
    /// Verinin son güncellenme saati (saat, dakika); önbellekten geldiyse eski bir saat.
    pub updated: Option<(u8, u8)>,
    /// Sıradaki etkinlik (kahraman kart). Süren etkinlik de buradadır.
    pub next: Option<CalendarEvent>,
    /// Sıradakinden sonraki etkinlikler (en çok 3).
    pub items: Vec<CalendarEvent>,
    pub status: CalendarStatus,
    /// Kapalı notch'ta hap olarak gösterilsin mi (etkinliğe 60 dakikadan az kala).
    pub pill: bool,
}

/// Takvimdeki bir etkinliğin gösterim verisi.
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarEvent {
    pub title: String,
    pub place: String,
    /// İlk kategori (ör. DERS); yoksa boş.
    pub tag: String,
    pub start: SystemTime,
    pub end: SystemTime,
    /// Bugünden kaç gün sonra başlıyor (0 = bugün).
    pub day_offset: u8,
    pub start_hm: (u8, u8),
    pub end_hm: (u8, u8),
    pub all_day: bool,
}

/// Takvim verisinin durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarStatus {
    /// Gösterilecek etkinlik var.
    Ready,
    /// Kaynak okundu, yakında etkinlik yok.
    Empty,
    /// Hiç veri alınamadı (ağ yok ve önbellek yok).
    Offline,
    /// Takvim adresi tanımlı değil.
    NoSource,
    /// Veri var ama son yenileme başarısız (eski veri gösteriliyor).
    Stale,
}

/// Pomodoro evresi (P-01..P-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PomodoroPhase {
    Focus,
    Break,
}

/// Pomodoro panelinin verisi. Süre [`ViewState::progress`]'tedir: konum evrede geçen
/// süre, `rate` çalışırken 1, dururken 0. Metinleri notch dile göre kurar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PomodoroDetail {
    /// Seans yok: süre ayarı (P-01). Kapalı notch'ta yer tutmaz (bkz. [`ViewState::idle`]).
    Setup {
        focus_min: Option<u16>,
        break_min: Option<u16>,
        sessions: u8,
    },
    /// Süren ya da duraklatılmış seans (P-02). `session` 1'den başlar; mola, aynı
    /// numaralı odaktan sonraki moladır.
    Session {
        phase: PomodoroPhase,
        session: u8,
        total: u8,
        focus_min: u16,
        break_min: u16,
        paused: bool,
    },
    /// Önceki çalışmadan kalan seans; kullanıcı karar verene kadar süre durur (P-04).
    /// `expired`: kapanış anı bilinmiyor ve evrenin süresi dolmuş.
    Resume {
        phase: PomodoroPhase,
        session: u8,
        total: u8,
        expired: bool,
    },
    /// Evre kendiliğinden bitti: kısa genişleme (P-03). `done`, `done_min`: tamamlanan
    /// odak sayısı ve toplam dakikası.
    Ended {
        phase: PomodoroPhase,
        session: u8,
        total: u8,
        focus_min: u16,
        break_min: u16,
        done: u8,
        done_min: u32,
    },
}

/// Süre ayarındaki alan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PomodoroField {
    Focus,
    Break,
    Sessions,
}

/// Notch'tan Pomodoro modülüne komutlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PomodoroCommand {
    /// Alanı bir adım azaltır ya da artırır.
    Adjust(PomodoroField, i8),
    /// Odak süresini hazır değere getirir (dakika).
    Preset(u16),
    Start,
    Pause,
    Resume,
    /// Bütün seansı bitirir.
    Reset,
    /// Evreyi atlayıp sıradakine geçer.
    Skip,
    /// Önceki seansa devam (süresi dolmuşsa sıradaki evreye geçer).
    ContinueSaved,
    DiscardSaved,
    /// Bitiş sesi (`[pomodoro] sound`).
    SetSound(bool),
}

/// Oynatma durumu (SMTC `PlaybackStatus`'un notch'un ilgilendiği kısmı).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayStatus {
    Playing,
    Paused,
    #[default]
    Stopped,
}

/// Medya paneli (Figma 04 "Medya — varsayılan" ve "oynatıcı seçici"; M-02, M-04, M-05).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaDetail {
    /// Oynatıcının görünen adı (ör. "Spotify"). Veridir, log'a yazılmaz.
    pub player: String,
    /// Sanatçı (ikincil metin "sanatçı · oynatıcı" olarak birleştirilir).
    pub artist: String,
    /// Albüm adı; boş olabilir (söz eşleşmesi için, ADR 0013).
    pub album: String,
    pub status: PlayStatus,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_toggle: bool,
    pub can_seek: bool,
    /// Bütün oturumlar (M-05 seçici); gösterilen oturum `active`.
    pub sessions: Vec<SessionItem>,
}

/// Oynatıcı seçicideki bir satır. `key` modülün oturuma verdiği kimliktir; uygulama
/// kimliğinden türetilmez (aynı tarayıcının sekmeleri aynı kimliği paylaşır).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionItem {
    pub key: u64,
    pub app: String,
    pub title: String,
    pub playing: bool,
    pub active: bool,
    /// Satır ikonu: uygulamanın ikonu; tarayıcı oturumlarında oturumun kendi kapağı (site
    /// ikonu için siteye istek gerekirdi, NF-08). Yoksa harf kutusu çizilir.
    pub icon: Option<ImageHandle>,
}

/// Güncelleme komutları (S-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateCommand {
    /// Günde bir kendiliğinden denetimi açar ya da kapatır (`[update] check`, V-04).
    SetAuto(bool),
    /// Beta kanalını açar ya da kapatır (`[update] beta`).
    SetBeta(bool),
    /// Şimdi denetle.
    Check,
    /// Bulunan sürümü indir.
    Download,
}

/// Güncellemenin durumu (S-09, ADR 0018). Güncelleme modülü bildirir; menü ve bildirim gösterir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    /// Bu oturumda henüz denetlenmedi.
    Idle,
    Checking,
    Current,
    Available {
        version: String,
    },
    Downloading {
        percent: u8,
    },
    /// İndirildi ve doğrulandı; yeniden başlatınca uygulanır. `announce`: bu sürüm için
    /// notch bildirimi henüz gösterilmedi.
    Ready {
        version: String,
        announce: bool,
    },
    Failed,
}

/// Notch'tan modüle giden komut (ADR 0008: komutlar da olaydır, notch modülü çağırmaz).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Media(MediaCommand),
    Lyrics(LyricsCommand),
    /// Güncelleme modülüne (S-09).
    Update(UpdateCommand),
    /// Pomodoro modülüne (P-01..P-04).
    Pomodoro(PomodoroCommand),
    Agent(AgentCommand),
    /// Takvim modülüne (C-03).
    Calendar(CalendarCommand),
    /// Raf ve pano modülüne (R-01, R-02).
    Shelf(ShelfCommand),
    /// Ekran görüntüsü / mini araçlar modülüne (`X-10`).
    Tools(ToolsCommand),
    /// Uygulama bildirimleri modülüne (`U-01..U-04`).
    Notify(NotifyCommand),
}

/// Bildirim erişim ve kimlik durumu (`U-02`, ADR 0007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotifyAccess {
    /// Süreçte isteğe bağlı kimlik paketi yok (`GetCurrentPackageFullName` = 15700).
    #[default]
    NoIdentity,
    /// Kullanıcı henüz Windows bildirim iznini belirlemedi.
    Unspecified,
    /// Kullanıcı bildirim erişimini reddetti.
    Denied,
    /// Bildirim dinleyici aktif ve olay alıyor.
    Allowed,
}

/// Bildirim gönderen keşfedilmiş uygulama satırı (`U-03`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotifyApp {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// Oturum içi tek uygulama bildirimi (`U-01`, `U-04`: yalnızca RAM'de tutulur).
#[derive(Debug, Clone, PartialEq)]
pub struct NotifyItem {
    pub id: u32,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub at_secs: u64,
    pub icon: Option<ImageHandle>,
}

/// Bildirim geçmişi sekmesi verisi (`U-01`, `U-02`, `U-04`, Figma `246:5374`, `246:5567`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotifyDetail {
    pub access: NotifyAccess,
    pub items: Vec<NotifyItem>,
    pub identity_msix_ready: bool,
}

/// Kısa genişleme uygulama bildirimi (`U-01`, Figma `248:21238`).
#[derive(Debug, Clone, PartialEq)]
pub struct AppNotice {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub icon: Option<ImageHandle>,
}

/// Notch ve Ayarlar'dan bildirim modülüne komutlar (`U-01..U-04`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyCommand {
    Clear,
    Dismiss(u32),
    RequestAccess,
    OpenWindowsSettings,
    RegisterIdentity,
    UnregisterIdentity,
}

/// Son alınan ekran görüntüsü veya video kaydı önizlemesi (`X-10`).
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenshotItem {
    pub path: String,
    pub thumb: Option<ImageHandle>,
    pub width: u32,
    pub height: u32,
    pub is_video: bool,
}

/// Açık Araçlar / Ekran görüntüsü paneli verisi (`X-10`, Figma `246:5954`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScreenshotDetail {
    pub kind: CaptureKind,
    pub mode: CaptureMode,
    pub delay_secs: u8,
    pub include_cursor: bool,
    pub countdown: Option<u8>,
    pub recording_secs: Option<u32>,
    pub save_label: String,
    pub recent: Vec<ScreenshotItem>,
}

/// Ekran görüntüsü / kayıt alındı bildirim durumu (`X-10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureToastStatus {
    #[default]
    Copied,
    Saved,
    AddedToShelf,
    Shared,
}

/// Kısa genişleme ekran görüntüsü / kayıt bildirimi (`X-10`, Figma `248:21412`).
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureToast {
    pub path: String,
    pub thumb: Option<ImageHandle>,
    pub is_video: bool,
    pub status: CaptureToastStatus,
}

/// Notch'tan ekran görüntüsü aracına komutlar (`X-10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolsCommand {
    SetKind(CaptureKind),
    SetMode(CaptureMode),
    CaptureWith(CaptureMode),
    SetDelay(u8),
    ToggleCursor,
    Capture,
    StopRecording,
    CancelCountdown,
    OpenRecent(usize),
    OpenFolder,
    ToastAddToShelf,
    ToastCopy,
    ToastShare,
}

/// Raftaki tek dosya veya klasör girdisi (`R-01`: yalnızca yol saklanır, kopya yok).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfFile {
    pub id: u64,
    pub path: String,
    pub name: String,
    /// Büyük harfli uzantı (`PDF`, `PNG`, `DIR`…); yoksa boş.
    pub ext: String,
    /// Kaynak dosya/klasör mevcut değilse `true` (`R-04`).
    pub missing: bool,
}

/// Pano öğesinin türü (`Metin` / `Bağlantı` / `Görsel`; `R-02`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Link,
    Image,
}

/// Pano geçmişindeki tek öğe (`R-02`). Veridir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipItem {
    pub id: u64,
    pub kind: ClipKind,
    pub preview: String,
    pub size_bytes: u64,
    pub thumb: Option<ImageHandle>,
    pub at: SystemTime,
}

/// Raf ve pano sekmesinin verisi (`R-01..R-04`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShelfDetail {
    pub files: Vec<ShelfFile>,
    pub clips: Vec<ClipItem>,
    pub clip_limit: u16,
}

/// Sürüklenen dosyalar bırakılınca sunulabilecek hızlı eylem (`X-02`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShelfDropAction {
    #[default]
    Shelf,
    Open,
    Move,
    Share,
}

/// Notch'tan raf ve pano modülüne komutlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShelfCommand {
    /// Dosya/klasörü varsayılan uygulamasıyla aç (`R-01`).
    OpenFile(u64),
    /// Dosyayı raftan çıkar (`R-01`).
    RemoveFile(u64),
    /// Kayıp dosyaları raftan temizle (`R-04`).
    ClearMissing,
    /// Pano öğesini panoya geri kopyala (`R-02`).
    CopyClip(u64),
    /// Tek pano öğesini geçmişten sil.
    RemoveClip(u64),
    /// Tüm pano geçmişini temizle (`R-02`).
    ClearClips,
    /// Raf sekmesi açıldığında eksik dosyaları yeniden denetle (`R-04`).
    RefreshMissing,
    /// Son bırakılan dosyaları varsayılan uygulamasıyla aç (`X-02`).
    OpenRecent,
    /// Son bırakılan dosyalar için hedef klasör seçtirip taşı (`X-02`).
    MoveRecent,
    /// Son bırakılan dosyaları `CF_HDROP` olarak panoya kopyala (`X-02`).
    ShareRecent,
}

/// Takvim modülünün çalışma ayarı (ayarlar değişince yeniden gönderilir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarSetup {
    /// Bağlantı adresleri (gizli; log'a yazılmaz).
    pub urls: Vec<String>,
    pub refresh: Duration,
    /// Etkinliğe 10 ve 1 dakika kala notch kısa süre genişlesin (C-05).
    pub auto_open: bool,
}

/// Bir takvim bağlantısının durumu (ayarlar sayfası, C-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarSourceStatus {
    /// Son yenileme başarılı.
    pub ok: bool,
    /// Son başarılı yenilemenin (ya da önbelleğin) saati (saat, dakika).
    pub updated: Option<(u8, u8)>,
}

/// Notch'tan takvim modülüne komutlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarCommand {
    /// Şimdi yenile.
    Refresh,
}

/// Söz komutları (M-06, ADR 0013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsCommand {
    /// Sözler ekranda mı (notch söz görünümü ya da süzülen pencere). İstek yalnızca
    /// sözler ekrandayken gider; dinleme geçmişi servise gitmez.
    Want(bool),
    /// Kullanıcı "Tekrar dene"ye bastı.
    Retry,
}

/// Çalan şarkının kimliği (ADR 0008 eki 2): oturum + başlık + sanatçı + albüm. Söz
/// modülü ve notch aynı görünümden aynı anahtarı üretir; önceki şarkıya ait geç gelen
/// söz sonucu böylece düşer. Süre dahil değildir: SMTC süreyi başlıktan sonra
/// bildirebiliyor, şarkı başına tek istek kuralı bozulmasın.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TrackKey(pub u64);

impl TrackKey {
    /// Medya görünümünden (başlık `primary`, etkin oturum, sanatçı, albüm). Başlık boşsa
    /// ya da görünüm medya değilse `None`.
    pub fn of_view(view: &ViewState) -> Option<Self> {
        let m = view.media()?;
        if view.primary.is_empty() {
            return None;
        }
        let session = m.sessions.iter().find(|s| s.active).map_or(0, |s| s.key);
        Some(Self::of(session, &view.primary, &m.artist, &m.album))
    }

    /// Kararlı özet (FNV-1a 64); süreçler ve sürümler arasında aynı kalır.
    pub fn of(session: u64, title: &str, artist: &str, album: &str) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut feed = |bytes: &[u8]| {
            for b in bytes {
                h ^= u64::from(*b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
            // Alan ayırıcı: ("ab", "c") ile ("a", "bc") aynı özeti vermesin.
            h ^= 0xff;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        feed(&session.to_le_bytes());
        feed(title.as_bytes());
        feed(artist.as_bytes());
        feed(album.as_bytes());
        Self(h)
    }
}

/// Senkron söz satırı: `at` anından itibaren etkin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub at: Duration,
    pub text: String,
}

impl LyricLine {
    /// `pos` anında etkin satırın sırası; ilk satırdan önceyse `None`. `lines` zamana
    /// göre sıralı olmalı.
    pub fn active(lines: &[LyricLine], pos: Duration) -> Option<usize> {
        lines.partition_point(|l| l.at <= pos).checked_sub(1)
    }

    /// `pos`'tan sonraki ilk satır değişiminin zamanı (satır zamanlayıcısı, NF-04).
    pub fn next_change(lines: &[LyricLine], pos: Duration) -> Option<Duration> {
        lines
            .get(lines.partition_point(|l| l.at <= pos))
            .map(|l| l.at)
    }
}

/// Bir şarkının söz durumu (M-06; Figma 04 "Medya + şarkı sözleri", "söz bulunamadı",
/// 08 "Söz servisi yanıt vermedi"). Metinler veridir, log'a yazılmaz.
#[derive(Debug, Clone, PartialEq)]
pub enum LyricsState {
    /// İstek sürüyor.
    Loading,
    /// Zaman damgalı satırlar, zamana göre sıralı.
    Synced(Arc<[LyricLine]>),
    /// Yalnızca düz metin var (senkron değil).
    Plain(Arc<[String]>),
    Instrumental,
    NotFound,
    /// Servis yanıt vermedi. `retry_in`: kendiliğinden yeniden deneme ne kadar sonra
    /// (yoksa yalnızca "Tekrar dene").
    Failed {
        retry_in: Option<Duration>,
    },
}

/// Medya komutları (M-02 kontroller, M-04 sarma, M-05 oturum seçimi).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlay,
    Next,
    Previous,
    /// Mutlak konuma sar.
    Seek(Duration),
    /// Seçicide [`SessionItem::key`] ile seçilen oturumu göster.
    Select(u64),
    /// Gösterilen oynatıcının ses düzeyini oku; yanıt `Event::Volume` (ses çubuğu açılınca).
    ReadVolume,
    /// Ses düzeyi, yüzde (0–100). Sessizse sessizlik kalkar.
    SetVolume(u8),
    SetMuted(bool),
}

/// Oynatıcının Windows ses karıştırıcısındaki düzeyi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume {
    /// Yüzde, 0–100.
    pub percent: u8,
    pub muted: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_extrapolates_and_clamps() {
        let t0 = Instant::now();
        let p = Progress {
            position: Duration::from_secs(10),
            at: t0,
            duration: Duration::from_secs(60),
            rate: 1.0,
        };
        assert_eq!(
            p.position_at(t0 + Duration::from_secs(5)),
            Duration::from_secs(15)
        );
        assert_eq!(
            p.position_at(t0 + Duration::from_secs(500)),
            Duration::from_secs(60)
        );
        // Duraklatılmış: konum sabit.
        let paused = Progress { rate: 0.0, ..p };
        assert_eq!(
            paused.position_at(t0 + Duration::from_secs(5)),
            Duration::from_secs(10)
        );
        assert!((p.ratio_at(t0) - 10.0 / 60.0).abs() < 1e-6);
        let empty = Progress {
            duration: Duration::ZERO,
            ..p
        };
        assert_eq!(empty.ratio_at(t0), 0.0);
    }

    #[test]
    fn image_equality_is_identity() {
        let px: Arc<[u8]> = Arc::from(vec![0u8; 4]);
        let a = ImageHandle {
            width: 1,
            height: 1,
            pixels: Arc::clone(&px),
        };
        let b = ImageHandle {
            width: 1,
            height: 1,
            pixels: Arc::from(vec![0u8; 4]),
        };
        assert_eq!(a, a.clone());
        assert_ne!(
            a, b,
            "aynı içerik ama farklı tampon: yeniden yükleme gerekir"
        );
    }

    #[test]
    fn media_detail_compares_by_value_and_cover_by_identity() {
        let px: Arc<[u8]> = Arc::from(vec![0u8; 4]);
        let cover = |p: &Arc<[u8]>| ImageHandle {
            width: 1,
            height: 1,
            pixels: Arc::clone(p),
        };
        let detail = MediaDetail {
            player: "Oynatıcı".into(),
            status: PlayStatus::Playing,
            sessions: vec![SessionItem {
                key: 1,
                app: "Oynatıcı".into(),
                title: "Şarkı".into(),
                playing: true,
                active: true,
                icon: None,
            }],
            ..MediaDetail::default()
        };
        let v = ViewState {
            image: Some(cover(&px)),
            detail: Some(Box::new(Detail::Media(detail.clone()))),
            ..ViewState::default()
        };
        assert_eq!(v, v.clone());
        assert_eq!(v.media(), Some(&detail));
        let other = ViewState {
            image: Some(cover(&Arc::from(vec![0u8; 4]))),
            ..v.clone()
        };
        assert_ne!(v, other, "kapak tamponu değişti");
        assert_eq!(ViewState::default().media(), None);
    }

    #[test]
    fn track_key_is_stable_and_separates_fields() {
        let a = TrackKey::of(1, "Gece Treni", "Ada Kıyı", "");
        assert_eq!(a, TrackKey::of(1, "Gece Treni", "Ada Kıyı", ""));
        assert_ne!(a, TrackKey::of(2, "Gece Treni", "Ada Kıyı", ""));
        assert_ne!(
            TrackKey::of(1, "ab", "c", ""),
            TrackKey::of(1, "a", "bc", "")
        );
        // Sabit değer: sürümler arasında değişmemeli (önbellek ve olay eşleşmesi).
        assert_eq!(TrackKey::of(0, "", "", "").0, 0x7f68_2652_c26b_1bf1);

        let detail = MediaDetail {
            artist: "Ada Kıyı".into(),
            sessions: vec![SessionItem {
                key: 1,
                app: String::new(),
                title: String::new(),
                playing: true,
                active: true,
                icon: None,
            }],
            ..MediaDetail::default()
        };
        let v = ViewState {
            primary: "Gece Treni".into(),
            detail: Some(Box::new(Detail::Media(detail))),
            ..ViewState::default()
        };
        assert_eq!(TrackKey::of_view(&v), Some(a));
        let untitled = ViewState {
            primary: String::new(),
            ..v.clone()
        };
        assert_eq!(TrackKey::of_view(&untitled), None);
        assert_eq!(TrackKey::of_view(&ViewState::default()), None);
    }

    #[test]
    fn lyric_line_lookup() {
        let s = Duration::from_secs;
        let lines: Vec<LyricLine> = [2, 5, 5, 9]
            .iter()
            .map(|&t| LyricLine {
                at: s(t),
                text: String::new(),
            })
            .collect();
        assert_eq!(LyricLine::active(&lines, s(1)), None);
        assert_eq!(LyricLine::next_change(&lines, s(1)), Some(s(2)));
        assert_eq!(LyricLine::active(&lines, s(2)), Some(0));
        assert_eq!(
            LyricLine::active(&lines, s(5)),
            Some(2),
            "aynı anda iki satır: sonuncusu"
        );
        assert_eq!(LyricLine::next_change(&lines, s(5)), Some(s(9)));
        assert_eq!(LyricLine::active(&lines, s(60)), Some(3));
        assert_eq!(LyricLine::next_change(&lines, s(60)), None);
        assert_eq!(LyricLine::active(&[], s(1)), None);
    }

    #[test]
    fn every_class_maps_to_an_item() {
        use PriorityClass::*;
        for c in [CriticalTime, AgentApproval, Pomodoro, Media, Info] {
            assert!(PriorityItem::DEFAULT_ORDER.contains(&PriorityItem::of(c)));
        }
        assert_eq!(PriorityItem::DEFAULT_ORDER[0], PriorityItem::Interaction);
    }
}

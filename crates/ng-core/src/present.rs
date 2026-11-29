// SPDX-License-Identifier: MIT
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
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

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
            None => None,
        }
    }
}

/// Açık panelin modüle özgü verisi (ADR 0008 eki). Genel alanlar (`primary`, kapak,
/// ilerleme) [`ViewState`]'te kalır; burada yalnızca tek modülün panelinin istedikleri var.
#[derive(Debug, Clone, PartialEq)]
pub enum Detail {
    Media(MediaDetail),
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionItem {
    pub key: u64,
    pub app: String,
    pub title: String,
    pub playing: bool,
    pub active: bool,
}

/// Notch'tan modüle giden komut (ADR 0008: komutlar da olaydır, notch modülü çağırmaz).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Media(MediaCommand),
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
    fn every_class_maps_to_an_item() {
        use PriorityClass::*;
        for c in [CriticalTime, AgentApproval, Pomodoro, Media, Info] {
            assert!(PriorityItem::DEFAULT_ORDER.contains(&PriorityItem::of(c)));
        }
        assert_eq!(PriorityItem::DEFAULT_ORDER[0], PriorityItem::Interaction);
    }
}

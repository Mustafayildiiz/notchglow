// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Yapılandırma dosyası: `%APPDATA%\NotchGlow\config.toml` (S-01, NF-09).
//!
//! - Sürümlüdür (`schema_version`); eksik alanlar varsayılanla doldurulur.
//! - Bozuk dosya `config.toml.bak` olarak saklanır ve güvenli varsayılanlar kullanılır.
//! - Yazma atomiktir: önce `config.toml.tmp`, sonra yeniden adlandırma.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::Language;
use crate::present::PriorityItem;

pub const SCHEMA_VERSION: u32 = 1;
pub const APP_DIR: &str = "NotchGlow";
pub const FILE_NAME: &str = "config.toml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    pub general: General,
    pub notch: Notch,
    pub media: Media,
    pub lyrics: Lyrics,
    pub update: Update,
    pub pomodoro: Pomodoro,
    pub agent: Agent,
    pub calendar: Calendar,
    pub focus: Focus,
    pub shelf: Shelf,
    pub screenshot: Screenshot,
    /// Uygulama bildirimleri (`U-03`, yalnızca kapalı uygulamalar; içerik saklanmaz `U-04`).
    pub notifications: Notifications,
    /// Alt görev çubuğu (`T-01..T-24`, `V-06`). Varsayılan kapalı (`enabled = false`).
    pub taskbar: Taskbar,
    pub custom: Custom,
    /// Sistem olayları (E-01, E-10; ADR 0041).
    pub system_events: SystemEvents,
    /// Temalarım (V-07).
    #[serde(deserialize_with = "crate::saved_theme::lenient_list")]
    pub themes: Vec<crate::saved_theme::SavedTheme>,
}

/// Özelleştirme (V-06, S-02): temanın değerlerinin üzerine binen kullanıcı değerleri. Boş alan
/// "temanın kendi değeri" demektir. Bozuk ya da aralık dışı değer yok sayılır (NF-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Custom {
    /// Vurgu rengi `#RRGGBB`.
    #[serde(serialize_with = "ser_accent", skip_serializing_if = "Option::is_none")]
    pub accent: Option<[u8; 3]>,
    /// Vurgu için Windows'un vurgu rengi izlenir (S-02); açıkken `accent` kullanılmaz.
    pub follow_windows: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blur: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rim: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grain: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<u8>,
    pub reduce_motion: bool,
}

#[allow(clippy::ref_option)]
fn ser_accent<S: serde::Serializer>(v: &Option<[u8; 3]>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some([r, g, b]) => s.serialize_str(&format!("#{r:02X}{g:02X}{b:02X}")),
        None => s.serialize_none(),
    }
}

/// `#RRGGBB` (büyük küçük harf fark etmez).
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([c(0)?, c(2)?, c(4)?])
}

impl<'de> Deserialize<'de> for Custom {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use ranges as r;
        let v = toml::Value::deserialize(d)?;
        let int = |k: &str, (lo, hi): (u8, u8)| {
            v.get(k)
                .and_then(toml::Value::as_integer)
                .filter(|n| (i64::from(lo)..=i64::from(hi)).contains(n))
                .map(|n| n as u8)
        };
        let flag = |k: &str| v.get(k).and_then(toml::Value::as_bool);
        Ok(Self {
            accent: v
                .get("accent")
                .and_then(toml::Value::as_str)
                .and_then(parse_hex),
            follow_windows: flag("follow_windows").unwrap_or(false),
            surface: int("surface", (0, 100)),
            blur: flag("blur"),
            shadow: flag("shadow"),
            rim: flag("rim"),
            grain: int("grain", (0, 100)),
            tint: int("tint", (0, 100)),
            size: int("size", r::SIZE),
            corner: int("corner", r::CORNER),
            font: int("font", r::FONT),
            speed: int("speed", r::SPEED),
            reduce_motion: flag("reduce_motion").unwrap_or(false),
        })
    }
}

/// Aralıklar `ng-theme::range` ile aynıdır (ng-core tema crate'ine bağlı değildir; test eşitliği
/// denetler).
pub mod ranges {
    pub const SIZE: (u8, u8) = (80, 130);
    pub const CORNER: (u8, u8) = (0, 150);
    pub const FONT: (u8, u8) = (90, 125);
    pub const SPEED: (u8, u8) = (50, 200);
}

/// Sistem olayı ayarları (E-01, E-02, E-04, E-06, E-09, E-10; ADR 0041). Bozuk ya da aralık
/// dışı değer yalnızca kendi alanını varsayılana düşürür.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SystemEvents {
    /// Kısa genişleme gösterim süresi, ms (E-01; 1000..=5000).
    pub duration_ms: u16,
    /// E-02: şarj ve pil olayları.
    pub power: bool,
    /// E-09: ekran takıldı/çıkarıldı.
    pub display: bool,
    /// E-04, E-11: Caps Lock ve Num Lock.
    pub locks: bool,
    /// E-06: güç modu değişimi.
    pub power_mode: bool,
    /// E-03, X-04: ses düzeyi HUD, sessize alma ve mikrofon.
    pub audio: bool,
    /// E-05: Bluetooth radyo açıldı/kapandı.
    pub bluetooth: bool,
    /// E-07: Wi-Fi ağa bağlandı / bağlantı koptu.
    pub wifi: bool,
    /// E-08: kablosuz radyolar topluca kapandı/açıldı.
    pub radios: bool,
    /// E-13: kamera kullanılmaya başlandı kısa bildirimi.
    pub camera: bool,
    /// E-13: uyku / kilit dönüşü karşılama bildirimi.
    pub welcome: bool,
}

impl SystemEvents {
    pub const DURATION_MS: (u16, u16) = (1000, 5000);

    pub fn clamp_duration(ms: u16) -> u16 {
        ms.clamp(Self::DURATION_MS.0, Self::DURATION_MS.1)
    }
}

impl Default for SystemEvents {
    fn default() -> Self {
        Self {
            duration_ms: 2000,
            power: true,
            display: true,
            locks: true,
            power_mode: true,
            audio: true,
            bluetooth: true,
            wifi: true,
            radios: true,
            camera: true,
            welcome: true,
        }
    }
}

impl<'de> Deserialize<'de> for SystemEvents {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        let flag = |k: &str, d: bool| v.get(k).and_then(toml::Value::as_bool).unwrap_or(d);
        Ok(Self {
            duration_ms: v
                .get("duration_ms")
                .and_then(toml::Value::as_integer)
                .map_or(def.duration_ms, |n| {
                    Self::clamp_duration(n.clamp(0, i64::from(u16::MAX)) as u16)
                }),
            power: flag("power", def.power),
            display: flag("display", def.display),
            locks: flag("locks", def.locks),
            power_mode: flag("power_mode", def.power_mode),
            audio: flag("audio", def.audio),
            bluetooth: flag("bluetooth", def.bluetooth),
            wifi: flag("wifi", def.wifi),
            radios: flag("radios", def.radios),
            camera: flag("camera", def.camera),
            welcome: flag("welcome", def.welcome),
        })
    }
}

/// Odak modunun karartacağı monitörler (F-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FocusScope {
    /// Yalnızca aktif pencerenin monitörü (varsayılan).
    #[default]
    Active,
    /// Bütün monitörler.
    All,
}

/// Odak modu ayarları (F-01..F-06). Ayarlar penceresi gelene kadar bu dosyadan okunur.
/// Odak modunun açık olup olmadığı ayar değildir: uygulama kapalı başlatır.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Focus {
    pub scope: FocusScope,
    /// Pomodoro odak evresi başlayınca açılsın, mola başlayınca kapansın (F-05).
    pub auto: bool,
    /// Karartılmayacak uygulamaların exe adları, ör. `"spotify.exe"` (F-03).
    pub allow: Vec<String>,
    /// Global kısayol (F-06); boşsa kapalı.
    pub hotkey: String,
}

pub const DEFAULT_FOCUS_HOTKEY: &str = "Win+Alt+O";

impl Default for Focus {
    fn default() -> Self {
        Self {
            scope: FocusScope::default(),
            auto: true,
            allow: Vec::new(),
            hotkey: DEFAULT_FOCUS_HOTKEY.to_owned(),
        }
    }
}

impl<'de> Deserialize<'de> for Focus {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        let allow = v
            .get("allow")
            .and_then(toml::Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(toml::Value::as_str)
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            scope: v
                .get("scope")
                .and_then(|s| FocusScope::deserialize(s.clone()).ok())
                .unwrap_or(def.scope),
            auto: v
                .get("auto")
                .and_then(toml::Value::as_bool)
                .unwrap_or(def.auto),
            allow,
            hotkey: v
                .get("hotkey")
                .and_then(toml::Value::as_str)
                .map_or(def.hotkey, |s| s.trim().to_owned()),
        })
    }
}

/// Sözlerin varsayılan açılma yeri (M-08). Ayarlar penceresi Faz 2'de.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LyricsPlace {
    /// Açık notch'un söz görünümü (varsayılan).
    #[default]
    Notch,
    /// Süzülen söz penceresi (M-07).
    Window,
    /// Son kullanılan yer.
    Last,
}

/// Süzülen pencerede söz satırlarının yatay yeri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LyricsAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Söz ayarları (M-06..M-08).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    #[serde(deserialize_with = "lenient")]
    pub open_in: LyricsPlace,
    #[serde(deserialize_with = "lenient")]
    pub align: LyricsAlign,
    /// Süzülen pencerede medya kontrolleri küçültülmüş (alt çubukla açılır).
    pub float_compact: bool,
}

impl Default for Lyrics {
    fn default() -> Self {
        Self {
            open_in: LyricsPlace::default(),
            align: LyricsAlign::default(),
            float_compact: true,
        }
    }
}

/// Güncelleme ayarları (S-09, NF-08). Ayarlar penceresi Faz 2'de.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Update {
    /// Günde bir kendiliğinden denetle ve yeni sürümü indir. Kapalıyken ağ isteği yalnızca
    /// kullanıcı menüden istediğinde gider.
    pub check: bool,
    /// Beta kanalı: kararlı sürümdeyken ön sürümler de alınır. Ön sürüm çalıştırılıyorsa
    /// ön sürümler her durumda alınır (ADR 0018).
    pub beta: bool,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            check: true,
            beta: false,
        }
    }
}

impl<'de> Deserialize<'de> for Update {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        Ok(Self {
            // Yazım hatası denetimi açmaz: alan varsa ve bool değilse kapalı sayılır.
            check: v
                .get("check")
                .map_or(Self::default().check, |x| x.as_bool().unwrap_or(false)),
            beta: v
                .get("beta")
                .and_then(toml::Value::as_bool)
                .unwrap_or(false),
        })
    }
}

/// Pomodoro ayarları (P-03). Süreler ayar değildir: her seans için girilir (P-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pomodoro {
    /// Seans ya da mola bitince ses çalınsın.
    pub sound: bool,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self { sound: true }
    }
}

impl<'de> Deserialize<'de> for Pomodoro {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        Ok(Self {
            sound: v
                .get("sound")
                .and_then(toml::Value::as_bool)
                .unwrap_or(Self::default().sound),
        })
    }
}

/// Agent ayarları (ADR 0037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Agent {
    /// Agent işini bitirince notch kısa süre yanıt yazmayı sunsun.
    pub reply_on_done: bool,
}

impl Default for Agent {
    fn default() -> Self {
        Self {
            reply_on_done: true,
        }
    }
}

impl<'de> Deserialize<'de> for Agent {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        Ok(Self {
            reply_on_done: v
                .get("reply_on_done")
                .and_then(toml::Value::as_bool)
                .unwrap_or(Self::default().reply_on_done),
        })
    }
}

/// Takvim ayarları (C-01, C-03, C-05; ADR 0029). Adresler gizlidir (çoğu zaman gizli bir anahtar
/// içerir): log'a yazılmaz. Bozuk giriş atılır, en çok [`Calendar::MAX_SOURCES`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Calendar {
    pub sources: Vec<CalendarSource>,
    /// Yenileme aralığı, dakika ([`Calendar::REFRESH_CHOICES`]'tan biri).
    pub refresh_minutes: u16,
    /// Etkinliğe 10 ve 1 dakika kala notch kısa süre genişlesin (C-05).
    pub auto_open: bool,
}

/// Bir ICS bağlantısı: görünen ad ve adres.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarSource {
    pub name: String,
    pub url: String,
}

impl CalendarSource {
    /// Adı verilmemiş bağlantıya adresin ana makinesi ad olur.
    pub fn named(name: &str, url: &str) -> Self {
        let url = url.trim().to_owned();
        let name = name.trim();
        let name = if name.is_empty() {
            let rest = url.split_once("://").map_or(url.as_str(), |(_, r)| r);
            let host = rest.split(['/', '?', ':']).next().unwrap_or_default();
            host.strip_prefix("www.").unwrap_or(host).to_owned()
        } else {
            name.to_owned()
        };
        Self { name, url }
    }
}

impl Calendar {
    pub const MAX_SOURCES: usize = 5;
    pub const REFRESH_CHOICES: [u16; 4] = [15, 30, 60, 120];
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            refresh_minutes: 30,
            auto_open: true,
        }
    }
}

impl<'de> Deserialize<'de> for Calendar {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        // Giriş ya düz adres ya da { name, url } tablosu olabilir; bozuklar atılır.
        let sources = v
            .get("sources")
            .and_then(toml::Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|e| match e {
                        toml::Value::String(u) => Some(CalendarSource::named("", u)),
                        toml::Value::Table(t) => {
                            let url = t.get("url")?.as_str()?;
                            let name = t.get("name").and_then(toml::Value::as_str).unwrap_or("");
                            Some(CalendarSource::named(name, url))
                        }
                        _ => None,
                    })
                    .filter(|s| !s.url.is_empty())
                    .take(Self::MAX_SOURCES)
                    .collect()
            })
            .unwrap_or_default();
        let refresh = v
            .get("refresh_minutes")
            .and_then(toml::Value::as_integer)
            .and_then(|m| u16::try_from(m).ok())
            .filter(|m| Self::REFRESH_CHOICES.contains(m))
            .unwrap_or(def.refresh_minutes);
        Ok(Self {
            sources,
            refresh_minutes: refresh,
            auto_open: v
                .get("auto_open")
                .and_then(toml::Value::as_bool)
                .unwrap_or(def.auto_open),
        })
    }
}

/// Raf ve pano ayarları (R-01..R-03, 8.1 #15).
///
/// Varsayılanı `true` olan alanlar hoşgörülü okuma için elle ayrıştırılır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Shelf {
    /// Pano geçmişinde tutulacak en fazla öğe sayısı (10..=200; varsayılan 50).
    pub limit: u16,
    /// Parola yöneticilerinin işaretlediği içerikler geçmişe alınmaz (R-03).
    pub skip_passwords: bool,
    /// Pano görselleri diskte saklanır; kapalıyken yalnız metin tutulur (8.1 #15).
    pub save_images: bool,
}

impl Shelf {
    pub const MIN_LIMIT: u16 = 10;
    pub const MAX_LIMIT: u16 = 200;
    pub const DEFAULT_LIMIT: u16 = 50;

    pub fn clamp_limit(limit: u16) -> u16 {
        limit.clamp(Self::MIN_LIMIT, Self::MAX_LIMIT)
    }
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            limit: Self::DEFAULT_LIMIT,
            skip_passwords: true,
            save_images: true,
        }
    }
}

impl<'de> Deserialize<'de> for Shelf {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        let limit = v
            .get("limit")
            .and_then(toml::Value::as_integer)
            .and_then(|n| u16::try_from(n).ok())
            .map_or(def.limit, Self::clamp_limit);
        Ok(Self {
            limit,
            skip_passwords: v
                .get("skip_passwords")
                .and_then(toml::Value::as_bool)
                .unwrap_or(def.skip_passwords),
            save_images: v
                .get("save_images")
                .and_then(toml::Value::as_bool)
                .unwrap_or(def.save_images),
        })
    }
}

pub const DEFAULT_SCREENSHOT_HOTKEY: &str = "Win+Alt+S";

/// Araçlar sekmesi işlem türü: ekran görüntüsü mü yoksa ekran kaydı mı (`X-10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureKind {
    #[default]
    Screenshot,
    Record,
}

/// Yakalanacak veya kaydedilecek ekran alanı (`X-10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    #[default]
    Region,
    Window,
    FullScreen,
}

/// Ekran görüntüsü / ekran kaydı aracı ayarları (`X-10`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Screenshot {
    pub hotkey: String,
    pub kind: CaptureKind,
    pub screenshot_mode: CaptureMode,
    pub record_mode: CaptureMode,
    pub delay_secs: u8,
    pub include_cursor: bool,
}

impl Screenshot {
    pub fn clamp_delay(secs: u8) -> u8 {
        match secs {
            0..=1 => 0,
            2..=6 => 3,
            _ => 10,
        }
    }

    /// Etkin işlem türü için son kullanılan yakalama/kayıt alanını döner.
    pub fn active_mode(&self) -> CaptureMode {
        match self.kind {
            CaptureKind::Screenshot => self.screenshot_mode,
            CaptureKind::Record => self.record_mode,
        }
    }

    /// Etkin işlem türü için son kullanılan yakalama/kayıt alanını günceller.
    pub fn set_active_mode(&mut self, mode: CaptureMode) {
        match self.kind {
            CaptureKind::Screenshot => self.screenshot_mode = mode,
            CaptureKind::Record => self.record_mode = mode,
        }
    }
}

impl Default for Screenshot {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_SCREENSHOT_HOTKEY.to_owned(),
            kind: CaptureKind::Screenshot,
            screenshot_mode: CaptureMode::Region,
            record_mode: CaptureMode::FullScreen,
            delay_secs: 0,
            include_cursor: false,
        }
    }
}

impl<'de> Deserialize<'de> for Screenshot {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        let hotkey = v
            .get("hotkey")
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .map_or(def.hotkey, str::to_owned);
        let legacy_mode = v.get("mode").and_then(toml::Value::as_str);
        let kind = v
            .get("kind")
            .cloned()
            .and_then(|k| CaptureKind::deserialize(k).ok())
            .unwrap_or_else(|| {
                if legacy_mode == Some("record") {
                    CaptureKind::Record
                } else {
                    def.kind
                }
            });
        let screenshot_mode = v
            .get("screenshot_mode")
            .cloned()
            .and_then(|m| CaptureMode::deserialize(m).ok())
            .or_else(|| {
                v.get("mode")
                    .cloned()
                    .and_then(|m| CaptureMode::deserialize(m).ok())
            })
            .unwrap_or(def.screenshot_mode);
        let record_mode = v
            .get("record_mode")
            .cloned()
            .and_then(|m| CaptureMode::deserialize(m).ok())
            .unwrap_or(def.record_mode);
        let delay_secs = v
            .get("delay_secs")
            .and_then(toml::Value::as_integer)
            .and_then(|n| u8::try_from(n).ok())
            .map_or(def.delay_secs, Self::clamp_delay);
        let include_cursor = v
            .get("include_cursor")
            .and_then(toml::Value::as_bool)
            .unwrap_or(def.include_cursor);
        Ok(Self {
            hotkey,
            kind,
            screenshot_mode,
            record_mode,
            delay_secs,
            include_cursor,
        })
    }
}

/// Medya ayarları (M-01..M-05, X-01). Ayarlar penceresi Faz 2'de.
///
/// Varsayılanı `true` olan alan [`lenient`] ile okunamaz (bkz. [`Triggers`]); elle okunur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Media {
    /// Albüm kapağının baskın rengiyle parıltı (X-01, "ayarlardan kapatılabilir").
    pub glow: bool,
    /// Müzik çalarken kapalı notch'ta ses dalgası yerine Işıl dans eder (X-03). `[notch] mascot`tan
    /// bağımsız: boşta Işıl kapalıyken de müzikte dans edebilir. Varsayılan kapalı.
    pub dancer: bool,
    /// İlerleme çubuğunun biçimi (kullanıcı isteği 2026-11-29; ileride başka biçimler).
    pub progress_style: ProgressStyle,
}

/// İlerleme çubuğu biçimi (M-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgressStyle {
    /// Çalınan kısım akan sinüs çizgisi.
    Wave,
    /// Düz çizgi (varsayılan; tasarım v2, 2026-11-30).
    #[default]
    Line,
}

impl Default for Media {
    fn default() -> Self {
        Self {
            glow: true,
            dancer: false,
            progress_style: ProgressStyle::default(),
        }
    }
}

impl<'de> Deserialize<'de> for Media {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        Ok(Self {
            glow: v
                .get("glow")
                .and_then(toml::Value::as_bool)
                .unwrap_or(def.glow),
            dancer: v
                .get("dancer")
                .and_then(toml::Value::as_bool)
                .unwrap_or(def.dancer),
            progress_style: v
                .get("progress_style")
                .cloned()
                .and_then(|x| ProgressStyle::deserialize(x).ok())
                .unwrap_or(def.progress_style),
        })
    }
}

/// Bir alanı hoşgörüyle okur: değer TOML olarak geçerli ama türe uymuyorsa (ör.
/// `visibility = "smrt"`) yalnızca bu alan varsayılana düşer. Böylece tek bir yazım hatası
/// bütün dosyayı karantinaya göndermez (NF-09).
///
/// Yalnızca türün `Default`'u alanın istenen varsayılanıyla aynıysa kullanılır (buradaki
/// enum'lar). Aksi durumda (ör. varsayılanı `true` olan `bool`) alan elle okunur.
fn lenient<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let v = toml::Value::deserialize(d)?;
    Ok(T::deserialize(v).unwrap_or_default())
}

/// Öncelik sırası (N-09): bilinmeyen ve yinelenen öğeler atılır, eksik öğeler 8.1 #11
/// sırasıyla sona eklenir. Sonuç her zaman bütün öğeleri bir kez içerir.
fn priority_order<'de, D>(d: D) -> Result<Vec<PriorityItem>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = toml::Value::deserialize(d)?;
    let mut out = Vec::new();
    if let toml::Value::Array(items) = v {
        for item in items {
            if let Ok(p) = PriorityItem::deserialize(item)
                && !out.contains(&p)
            {
                out.push(p);
            }
        }
    }
    for p in PriorityItem::DEFAULT_ORDER {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    Ok(out)
}

/// Tema (V-01). Değerler Figma mod adlarının ASCII biçimidir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    #[default]
    LiquidGlass,
    MaterialYou,
    BuzluCam,
    Duz,
    YuksekKontrast,
}

/// Ton (V-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToneChoice {
    #[default]
    Koyu,
    Acik,
}

/// Şekil (V-02); varsayılan yüzen ada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShapeChoice {
    Notch,
    #[default]
    YuzenAda,
}

/// Görünürlük modu (N-10): Sabit, Göz atma, Akıllı (varsayılan).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Visibility {
    Fixed,
    Peek,
    #[default]
    Smart,
}

/// Monitör modu (N-05). Varsayılan Aktif monitör: notch odaktaki pencerenin ekranına
/// geçer (kullanıcı kararı 2026-11-28, Figma 07). Sabit: kullanıcının seçtiği ekran
/// (`monitor_device`; boşsa ana monitör). Her ekranda: her monitörde ayrı notch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MonitorMode {
    /// SRS N-05'teki "yalnızca ana monitör" bunun varsayılanıdır (eski ad `primary`).
    #[serde(alias = "primary")]
    Fixed,
    #[default]
    Active,
    Each,
}

/// Notch açılınca gelecek ekran (N-11). `Fixed` için modül `open_screen_module`'dedir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OpenScreen {
    #[default]
    Smart,
    Last,
    Fixed,
}

/// Boşta kapalı notch içeriği (B-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IdleContent {
    #[default]
    Clock,
    Date,
    Battery,
    Empty,
}

/// Tetikleyiciler (N-04); her biri ayrı açılıp kapanır.
///
/// Varsayılanlar `true` olduğu için `bool`'un kendi varsayılanına düşen [`lenient`]
/// kullanılamaz: alanlar tablodan tek tek, bu yapının varsayılanlarıyla okunur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Triggers {
    pub hover: bool,
    pub click: bool,
    pub hotkey: bool,
    /// Olay gelince otomatik açılma (kısa genişleme).
    pub auto_open: bool,
}

impl<'de> Deserialize<'de> for Triggers {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        let get =
            |k: &str, fallback: bool| v.get(k).and_then(toml::Value::as_bool).unwrap_or(fallback);
        Ok(Self {
            hover: get("hover", def.hover),
            click: get("click", def.click),
            hotkey: get("hotkey", def.hotkey),
            auto_open: get("auto_open", def.auto_open),
        })
    }
}

impl Default for Triggers {
    fn default() -> Self {
        Self {
            hover: true,
            click: true,
            hotkey: true,
            auto_open: true,
        }
    }
}

/// Notch ayarları. Ayarlar penceresi Faz 2'de; o zamana kadar bu dosyadan okunur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notch {
    #[serde(deserialize_with = "lenient")]
    pub theme: ThemeChoice,
    #[serde(deserialize_with = "lenient")]
    pub tone: ToneChoice,
    #[serde(deserialize_with = "lenient")]
    pub shape: ShapeChoice,
    #[serde(deserialize_with = "lenient")]
    pub visibility: Visibility,
    #[serde(deserialize_with = "lenient")]
    pub monitor: MonitorMode,
    /// `monitor = "fixed"` iken notch'un ekranı (GDI aygıt adı, ör. `\\.\DISPLAY2`);
    /// boşsa veya bağlı değilse ana monitör.
    #[serde(deserialize_with = "lenient_string")]
    pub monitor_device: String,
    pub triggers: Triggers,
    /// Global kısayol (N-04). Varsayılan Figma 07: Win + Alt + N.
    #[serde(deserialize_with = "lenient_hotkey")]
    pub hotkey: String,
    #[serde(deserialize_with = "priority_order")]
    pub priority: Vec<PriorityItem>,
    #[serde(deserialize_with = "lenient")]
    pub open_screen: OpenScreen,
    /// `open_screen = "fixed"` iken açılacak modülün kimliği (ör. `"media"`).
    #[serde(deserialize_with = "lenient_module")]
    pub open_screen_module: String,
    /// Kapalı notch'ta piksel maskot Işıl (X-03; "ayarlardan açılıp kapatılabilir"). Varsayılan kapalı.
    #[serde(deserialize_with = "lenient_false")]
    pub mascot: bool,
    /// Boşta kapalı notch içeriği (B-01).
    #[serde(deserialize_with = "lenient")]
    pub idle_content: IdleContent,
}

pub const DEFAULT_HOTKEY: &str = "Win+Alt+N";
pub const DEFAULT_OPEN_MODULE: &str = "media";

/// Varsayılanı `false` olan mantıksal alan; bozuk değer varsayılana (kapalı) düşer.
fn lenient_false<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}

fn lenient_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_str().unwrap_or_default().to_owned())
}

fn lenient_hotkey<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_str()
        .map_or_else(|| DEFAULT_HOTKEY.to_owned(), str::to_owned))
}

fn lenient_module<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = toml::Value::deserialize(d)?;
    Ok(v.as_str()
        .map_or_else(|| DEFAULT_OPEN_MODULE.to_owned(), str::to_owned))
}

impl Default for Notch {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            tone: ToneChoice::default(),
            shape: ShapeChoice::default(),
            visibility: Visibility::default(),
            monitor: MonitorMode::default(),
            monitor_device: String::new(),
            triggers: Triggers::default(),
            hotkey: DEFAULT_HOTKEY.to_owned(),
            priority: PriorityItem::DEFAULT_ORDER.to_vec(),
            open_screen: OpenScreen::default(),
            open_screen_module: DEFAULT_OPEN_MODULE.to_owned(),
            mascot: false,
            idle_content: IdleContent::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Arayüz dili (S-03).
    pub language: Language,
    /// Ekran görüntüsü ve kayıtta gizle (S-06, 8.1 #16). Varsayılan: kapalı.
    pub hide_from_capture: bool,
    /// İlk açılış karşılaması bitti ya da atlandı (S-07). Dosyada yoksa (eski kurulum)
    /// tamamlanmış sayılır; yeni kurulumda varsayılan `false`.
    #[serde(default = "already_done")]
    pub first_run_done: bool,
}

fn already_done() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            general: General::default(),
            notch: Notch::default(),
            media: Media::default(),
            lyrics: Lyrics::default(),
            update: Update::default(),
            pomodoro: Pomodoro::default(),
            agent: Agent::default(),
            calendar: Calendar::default(),
            focus: Focus::default(),
            shelf: Shelf::default(),
            screenshot: Screenshot::default(),
            notifications: Notifications::default(),
            taskbar: Taskbar::default(),
            system_events: SystemEvents::default(),
            custom: Custom::default(),
            themes: Vec::new(),
        }
    }
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Language::Tr,
            hide_from_capture: false,
            first_run_done: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    Loaded,
    /// Dosya yok; varsayılanlar kullanıldı.
    Missing,
    /// Dosya okunamadı veya çözümlenemedi; `.bak` olarak saklandı.
    Corrupt {
        backup: Option<PathBuf>,
    },
    /// Dosya daha yeni bir sürümden; anlaşılan alanlar okundu, dosyaya yazılmamalı.
    NewerSchema {
        found: u32,
    },
}

/// `%APPDATA%\NotchGlow`. APPDATA tanımsızsa `None`.
pub fn app_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(APP_DIR))
}

/// `%LOCALAPPDATA%\NotchGlow`: makineye özgü, dolaşmayan veriler (ör. söz önbelleği,
/// ADR 0013). LOCALAPPDATA tanımsızsa `None`.
pub fn local_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join(APP_DIR))
}

pub fn load(path: &Path) -> (Config, LoadOutcome) {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return (Config::default(), LoadOutcome::Missing);
        }
        Err(_) => return (Config::default(), quarantine(path)),
    };
    match toml::from_str::<Config>(&text) {
        Ok(cfg) if cfg.schema_version > SCHEMA_VERSION => {
            let found = cfg.schema_version;
            (cfg, LoadOutcome::NewerSchema { found })
        }
        Ok(mut cfg) => {
            cfg.schema_version = SCHEMA_VERSION;
            (cfg, LoadOutcome::Loaded)
        }
        Err(_) => (Config::default(), quarantine(path)),
    }
}

fn quarantine(path: &Path) -> LoadOutcome {
    let backup = path.with_extension("toml.bak");
    let backup = fs::rename(path, &backup).ok().map(|()| backup);
    LoadOutcome::Corrupt { backup }
}

/// Atomik yazar; yazılan metni döndürür.
pub fn save(path: &Path, cfg: &Config) -> io::Result<String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(cfg).map_err(io::Error::other)?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, &text)?;
    // Windows'ta std::fs::rename hedefin üzerine yazar (MOVEFILE_REPLACE_EXISTING).
    fs::rename(&tmp, path)?;
    Ok(text)
}

/// Çalışan uygulamanın ayar dosyası (S-01, V-04): bütün yazmalar tek yoldan geçer ve
/// dosyanın son görülen metni tutulur; böylece uygulamanın kendi yazımı ve klasördeki
/// başka dosyalar yeniden yükleme sayılmaz.
#[derive(Debug)]
pub struct ConfigFile {
    path: PathBuf,
    seen: Option<String>,
}

/// [`ConfigFile::reread`] sonucu.
#[derive(Debug, PartialEq, Eq)]
pub enum Reread {
    /// Metin son görülenle aynı, dosya yok ya da boş: yapılacak bir şey yok.
    Unchanged,
    /// Dosya değişti ve okunabildi.
    Changed(Box<Config>),
    /// Dosya değişti ama çözümlenemedi (ör. yarım kayıt). Dosyaya dokunulmaz.
    Invalid,
}

impl ConfigFile {
    /// Dosyayı açılışta okur ([`load`] kurallarıyla: bozuk dosya `.bak` olur).
    pub fn open(path: PathBuf) -> (Self, Config, LoadOutcome) {
        let (cfg, outcome) = load(&path);
        let seen = fs::read_to_string(&path).ok();
        (Self { path, seen }, cfg, outcome)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Dosyayı çalışırken yeniden okur. [`load`]'dan farkı: hiçbir dosyayı taşımaz.
    pub fn reread(&mut self) -> Reread {
        let Ok(text) = fs::read_to_string(&self.path) else {
            return Reread::Unchanged;
        };
        // Boş metin, düzenleyicinin yazmadan önce dosyayı boşaltmasıdır.
        if text.trim().is_empty() || self.seen.as_deref() == Some(text.as_str()) {
            return Reread::Unchanged;
        }
        let parsed = toml::from_str::<Config>(&text);
        self.seen = Some(text);
        match parsed {
            Ok(cfg) => Reread::Changed(Box::new(cfg)),
            Err(_) => Reread::Invalid,
        }
    }

    /// Ayarı değiştirip yazar. Dosya yazımdan hemen önce yeniden okunur: açılıştan sonra
    /// elle değiştirilen alanlar korunur. Okunamazsa `current` temel alınır (bozuk dosya
    /// `.bak` olur). Daha yeni sürümün dosyasına dokunulmaz ve `None` döner. Dönen değer
    /// dosyaya yazılan ayardır.
    pub fn update(
        &mut self,
        current: &Config,
        change: impl FnOnce(&mut Config),
    ) -> io::Result<Option<Config>> {
        let mut cfg = match load(&self.path) {
            (_, LoadOutcome::NewerSchema { .. }) => return Ok(None),
            (fresh, LoadOutcome::Loaded) => fresh,
            _ => current.clone(),
        };
        change(&mut cfg);
        let text = save(&self.path, &cfg)?;
        self.seen = Some(text);
        Ok(Some(cfg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ng-core-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn updating_keeps_the_rest() {
        let d = temp_dir("update");
        let p = d.join(FILE_NAME);
        let (mut file, current, _) = ConfigFile::open(p.clone());
        let look = |c: &mut Config| {
            c.notch.theme = ThemeChoice::Duz;
            c.notch.shape = ShapeChoice::Notch;
        };
        // Dosya yok: bellekteki ayarlar yazılır.
        assert!(file.update(&current, look).unwrap().is_some());
        assert_eq!(load(&p).0.notch.theme, ThemeChoice::Duz);
        // Açılıştan sonra elle değiştirilen ayar korunur ve yazılan ayar döner.
        fs::write(
            &p,
            "[general]\nhide_from_capture = true\n[notch]\nvisibility = \"fixed\"\n[update]\ncheck = false\n",
        )
        .unwrap();
        let written = file.update(&current, look).unwrap().unwrap();
        assert_eq!(written, load(&p).0);
        assert!(written.general.hide_from_capture);
        assert!(!written.update.check);
        assert_eq!(written.notch.theme, ThemeChoice::Duz);
        assert_eq!(written.notch.shape, ShapeChoice::Notch);
        assert_eq!(written.notch.visibility, Visibility::Fixed);
        // Daha yeni sürümün dosyası değişmez.
        let newer = "schema_version = 99\n";
        fs::write(&p, newer).unwrap();
        assert!(file.update(&current, look).unwrap().is_none());
        assert_eq!(fs::read_to_string(&p).unwrap(), newer);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn reread_reports_only_outside_changes() {
        let d = temp_dir("reread");
        let p = d.join(FILE_NAME);
        let (mut file, current, _) = ConfigFile::open(p.clone());
        assert_eq!(file.reread(), Reread::Unchanged, "dosya yok");
        file.update(&current, |c| c.notch.theme = ThemeChoice::Duz)
            .unwrap();
        assert_eq!(file.reread(), Reread::Unchanged, "kendi yazımımız");
        fs::write(&p, "[general]\nlanguage = \"en\"\n").unwrap();
        let Reread::Changed(cfg) = file.reread() else {
            panic!("elle değişiklik görülmeli");
        };
        assert_eq!(cfg.general.language, Language::En);
        assert_eq!(file.reread(), Reread::Unchanged, "aynı metin");
        fs::write(&p, "").unwrap();
        assert_eq!(file.reread(), Reread::Unchanged, "boşaltılmış dosya");
        fs::write(&p, "[general\n").unwrap();
        assert_eq!(file.reread(), Reread::Invalid);
        assert!(p.exists(), "çalışırken bozuk dosya taşınmaz");
        assert!(!p.with_extension("toml.bak").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn update_check_defaults_on_and_a_typo_turns_it_off() {
        let read = |t: &str| toml::from_str::<Config>(t).unwrap().update.check;
        assert!(read(""));
        assert!(read("[update]\n"));
        assert!(!read("[update]\ncheck = false\n"));
        assert!(!read("[update]\ncheck = \"hayır\"\n"));
    }

    #[test]
    fn beta_channel_defaults_off() {
        let read = |t: &str| toml::from_str::<Config>(t).unwrap().update.beta;
        assert!(!read(""));
        assert!(read("[update]\nbeta = true\n"));
        assert!(!read("[update]\nbeta = \"evet\"\n"));
    }

    #[test]
    fn pomodoro_sound_defaults_on() {
        let read = |t: &str| toml::from_str::<Config>(t).unwrap().pomodoro.sound;
        assert!(read(""));
        assert!(read("[pomodoro]\n"));
        assert!(!read("[pomodoro]\nsound = false\n"));
        assert!(read("[pomodoro]\nsound = \"hayır\"\n"));
    }

    #[test]
    fn focus_defaults_and_lenient_fields() {
        let read = |t: &str| toml::from_str::<Config>(t).unwrap().focus;
        assert_eq!(read(""), Focus::default());
        let d = read("[focus]\nscope = 3\nauto = \"evet\"\nallow = \"spotify\"\n");
        assert_eq!(d, Focus::default(), "bozuk alan varsayılana döner");
        let f = read(
            "[focus]\nscope = \"all\"\nauto = false\nallow = [\" Spotify.EXE \", 3, \"\"]\nhotkey = \"\"\n",
        );
        assert_eq!(f.scope, FocusScope::All);
        assert!(!f.auto);
        assert_eq!(f.allow, ["spotify.exe"]);
        assert!(f.hotkey.is_empty());
    }

    #[test]
    fn system_events_defaults_and_lenient_fields() {
        let read = |t: &str| toml::from_str::<Config>(t).unwrap().system_events;
        assert_eq!(read(""), SystemEvents::default());
        let s = read("[system_events]\nduration_ms = 99999\nlocks = \"evet\"\npower = false\n");
        assert_eq!(s.duration_ms, 5000, "üst sınıra kısılır");
        assert!(s.locks, "bozuk bool varsayılana döner");
        assert!(!s.power);
        let s = read("[system_events]\nduration_ms = 10\n");
        assert_eq!(s.duration_ms, 1000, "alt sınıra kısılır");
        let s = read(
            "[system_events]\nduration_ms = \"hızlı\"\naudio = false\nbluetooth = 1\ncamera = \"acik\"\nwelcome = false\n",
        );
        assert_eq!(s.duration_ms, 2000);
        assert!(!s.audio);
        assert!(s.bluetooth, "bozuk bool varsayılana döner");
        assert!(s.wifi && s.radios && s.camera);
        assert!(!s.welcome);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let d = temp_dir("missing");
        let (cfg, out) = load(&d.join(FILE_NAME));
        assert_eq!(cfg, Config::default());
        assert_eq!(out, LoadOutcome::Missing);
        assert!(!cfg.general.hide_from_capture, "S-06 varsayılanı kapalı");
    }

    #[test]
    fn roundtrip() {
        let d = temp_dir("roundtrip");
        let p = d.join(FILE_NAME);
        let mut cfg = Config::default();
        cfg.general.language = Language::En;
        cfg.general.hide_from_capture = true;
        save(&p, &cfg).unwrap();
        assert!(!p.with_extension("toml.tmp").exists());
        // İkinci kayıt var olan dosyanın üzerine yazmalı.
        save(&p, &cfg).unwrap();
        assert_eq!(load(&p), (cfg, LoadOutcome::Loaded));
    }

    #[test]
    fn corrupt_file_is_quarantined() {
        let d = temp_dir("corrupt");
        let p = d.join(FILE_NAME);
        fs::write(&p, "schema_version = [[[ bozuk").unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(cfg, Config::default());
        let bak = p.with_extension("toml.bak");
        assert_eq!(
            out,
            LoadOutcome::Corrupt {
                backup: Some(bak.clone())
            }
        );
        assert!(bak.exists() && !p.exists());
    }

    #[test]
    fn partial_file_fills_defaults_and_ignores_unknown() {
        let d = temp_dir("partial");
        let p = d.join(FILE_NAME);
        fs::write(&p, "[general]\nlanguage = \"en\"\nbilinmeyen = 1\n").unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(out, LoadOutcome::Loaded);
        assert_eq!(cfg.general.language, Language::En);
        assert!(!cfg.general.hide_from_capture);
        assert_eq!(cfg.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn notch_defaults_follow_decisions() {
        let n = Notch::default();
        assert_eq!(n.shape, ShapeChoice::YuzenAda, "V-02");
        assert_eq!(n.visibility, Visibility::Smart, "N-10");
        assert_eq!(n.monitor, MonitorMode::Active, "N-05, 2026-11-28");
        assert_eq!(n.open_screen, OpenScreen::Smart, "N-11");
        assert_eq!(n.hotkey, "Win+Alt+N", "Figma 07");
        assert_eq!(n.triggers, Triggers::default());
        assert!(n.triggers.hover && n.triggers.click && n.triggers.hotkey && n.triggers.auto_open);
        assert_eq!(n.priority, PriorityItem::DEFAULT_ORDER.to_vec(), "8.1 #11");
    }

    #[test]
    fn notch_roundtrip() {
        let d = temp_dir("notch-roundtrip");
        let p = d.join(FILE_NAME);
        let mut cfg = Config::default();
        cfg.notch.theme = ThemeChoice::BuzluCam;
        cfg.notch.tone = ToneChoice::Acik;
        cfg.notch.shape = ShapeChoice::Notch;
        cfg.notch.visibility = Visibility::Peek;
        cfg.notch.monitor = MonitorMode::Fixed;
        cfg.notch.monitor_device = r"\\.\DISPLAY2".to_owned();
        cfg.notch.triggers.hover = false;
        cfg.notch.open_screen = OpenScreen::Fixed;
        cfg.notch.priority.reverse();
        save(&p, &cfg).unwrap();
        assert_eq!(load(&p), (cfg, LoadOutcome::Loaded));
    }

    #[test]
    fn bad_notch_value_only_resets_that_field() {
        let d = temp_dir("notch-bad");
        let p = d.join(FILE_NAME);
        fs::write(
            &p,
            "[general]\nlanguage = \"en\"\n\n[notch]\nvisibility = \"smrt\"\nmonitor = 3\n\
             tone = \"acik\"\nhotkey = 7\n\n[notch.triggers]\nhover = \"evet\"\nclick = false\n",
        )
        .unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(out, LoadOutcome::Loaded, "dosya karantinaya gitmemeli");
        assert!(p.exists());
        assert_eq!(cfg.general.language, Language::En);
        assert_eq!(cfg.notch.visibility, Visibility::Smart);
        assert_eq!(cfg.notch.monitor, MonitorMode::Active);
        assert_eq!(cfg.notch.tone, ToneChoice::Acik);
        assert_eq!(cfg.notch.hotkey, DEFAULT_HOTKEY);
        assert!(cfg.notch.triggers.hover, "bozuk değer varsayılana düşer");
        assert!(!cfg.notch.triggers.click);
    }

    #[test]
    fn old_primary_value_reads_as_fixed() {
        let d = temp_dir("notch-primary");
        let p = d.join(FILE_NAME);
        fs::write(&p, "[notch]\nmonitor = \"primary\"\n").unwrap();
        let (cfg, _) = load(&p);
        assert_eq!(cfg.notch.monitor, MonitorMode::Fixed);
        assert!(cfg.notch.monitor_device.is_empty(), "boş: ana monitör");
    }

    #[test]
    fn priority_is_repaired() {
        let d = temp_dir("notch-priority");
        let p = d.join(FILE_NAME);
        fs::write(
            &p,
            "[notch]\npriority = [\"media\", \"bilinmeyen\", \"media\", \"info\"]\n",
        )
        .unwrap();
        let (cfg, _) = load(&p);
        use PriorityItem::*;
        assert_eq!(
            cfg.notch.priority,
            vec![
                Media,
                Info,
                Interaction,
                CriticalTime,
                AgentApproval,
                Pomodoro
            ]
        );
    }

    #[test]
    fn calendar_sources_are_read_leniently() {
        let read = |t: &str| toml::from_str::<Config>(t).unwrap().calendar;
        assert!(read("").sources.is_empty());
        let c = read(
            "[calendar]
sources = [\" webcal://www.a.org/x.ics \", 5, \"\", { name = \"Ders\", url = \"https://b/y\" }, { name = \"x\" }]
",
        );
        let v: Vec<_> = c
            .sources
            .iter()
            .map(|s| (s.name.as_str(), s.url.as_str()))
            .collect();
        assert_eq!(
            v,
            [
                ("a.org", "webcal://www.a.org/x.ics"),
                ("Ders", "https://b/y")
            ]
        );
        assert!(
            read(
                "[calendar]
sources = \"yanlış\"
"
            )
            .sources
            .is_empty()
        );
        let many = (0..9)
            .map(|i| format!("\"https://h/{i}\""))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            read(&format!(
                "[calendar]
sources = [{many}]
"
            ))
            .sources
            .len(),
            Calendar::MAX_SOURCES
        );
        let d = read("");
        assert_eq!((d.refresh_minutes, d.auto_open), (30, true));
        assert_eq!(
            read(
                "[calendar]
refresh_minutes = 60
auto_open = false
"
            )
            .refresh_minutes,
            60
        );
        assert_eq!(
            read(
                "[calendar]
refresh_minutes = 7
"
            )
            .refresh_minutes,
            30
        );
        assert!(
            !read(
                "[calendar]
auto_open = false
"
            )
            .auto_open
        );
    }

    #[test]
    fn dancer_defaults_off_and_survives_bad_value() {
        assert!(!Media::default().dancer);
        let d = temp_dir("dancer");
        let p = d.join(FILE_NAME);
        fs::write(
            &p,
            "[media]
dancer = 3
",
        )
        .unwrap();
        assert!(!load(&p).0.media.dancer, "bozuk değer varsayılana düşer");
        fs::write(
            &p,
            "[media]
dancer = true
",
        )
        .unwrap();
        assert!(load(&p).0.media.dancer);
    }

    #[test]
    fn mascot_defaults_off_and_survives_bad_value() {
        assert!(!Notch::default().mascot, "X-03 varsayılan kapalı");
        let d = temp_dir("mascot");
        let p = d.join(FILE_NAME);
        fs::write(
            &p,
            "[notch]
mascot = \"belki\"
",
        )
        .unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(out, LoadOutcome::Loaded);
        assert!(!cfg.notch.mascot, "bozuk değer varsayılana düşer");
        fs::write(
            &p,
            "[notch]
mascot = true
",
        )
        .unwrap();
        assert!(load(&p).0.notch.mascot);
    }

    #[test]
    fn media_glow_defaults_on_and_survives_bad_value() {
        assert!(Media::default().glow, "X-01 varsayılan açık");
        let d = temp_dir("media");
        let p = d.join(FILE_NAME);
        fs::write(&p, "[media]\nglow = \"evet\"\n").unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(out, LoadOutcome::Loaded);
        assert!(cfg.media.glow, "bozuk değer varsayılana düşer");
        let mut cfg = Config::default();
        cfg.media.glow = false;
        save(&p, &cfg).unwrap();
        assert_eq!(load(&p), (cfg, LoadOutcome::Loaded));
    }

    #[test]
    fn progress_style_defaults_to_line_and_survives_bad_value() {
        assert_eq!(Media::default().progress_style, ProgressStyle::Line);
        let d = temp_dir("progress");
        let p = d.join(FILE_NAME);
        fs::write(&p, "[media]\nprogress_style = \"zigzag\"\n").unwrap();
        assert_eq!(load(&p).0.media.progress_style, ProgressStyle::Line);
        fs::write(&p, "[media]\nprogress_style = \"wave\"\n").unwrap();
        assert_eq!(load(&p).0.media.progress_style, ProgressStyle::Wave);
    }

    #[test]
    fn lyrics_place_defaults_to_notch_and_survives_bad_value() {
        assert_eq!(
            Lyrics::default().open_in,
            LyricsPlace::Notch,
            "M-08 varsayılan"
        );
        let d = temp_dir("lyrics");
        let p = d.join(FILE_NAME);
        fs::write(&p, "[lyrics]\nopen_in = \"pencere\"\n").unwrap();
        let (cfg, out) = load(&p);
        assert_eq!(out, LoadOutcome::Loaded);
        assert_eq!(cfg.lyrics.open_in, LyricsPlace::Notch);
        for place in [LyricsPlace::Window, LyricsPlace::Last] {
            let mut cfg = Config::default();
            cfg.lyrics.open_in = place;
            save(&p, &cfg).unwrap();
            assert_eq!(load(&p), (cfg, LoadOutcome::Loaded));
        }
    }

    #[test]
    fn newer_schema_is_flagged() {
        let d = temp_dir("newer");
        let p = d.join(FILE_NAME);
        fs::write(&p, "schema_version = 99\n").unwrap();
        assert_eq!(load(&p).1, LoadOutcome::NewerSchema { found: 99 });
    }

    #[test]
    fn custom_round_trips_and_ignores_bad_values() {
        let mut cfg = Config::default();
        cfg.custom.accent = Some([0x7A, 0xB4, 0xFF]);
        cfg.custom.surface = Some(45);
        cfg.custom.shadow = Some(false);
        cfg.custom.reduce_motion = true;
        let text = toml::to_string(&cfg).unwrap();
        assert!(text.contains("accent = \"#7AB4FF\""), "{text}");
        assert!(!text.contains("grain"), "boş alan yazılmaz");
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.custom, cfg.custom);
        let bad: Config = toml::from_str(
            "[custom]
accent = \"mavi\"
surface = 999
size = \"x\"
speed = 10
blur = 3
font = 110
",
        )
        .unwrap();
        assert_eq!(
            bad.custom,
            Custom {
                font: Some(110),
                ..Custom::default()
            }
        );
    }

    #[test]
    fn idle_content_defaults_to_clock_and_survives_bad_value() {
        let mut cfg = Config::default();
        assert_eq!(cfg.notch.idle_content, IdleContent::Clock);
        for v in [IdleContent::Date, IdleContent::Battery, IdleContent::Empty] {
            cfg.notch.idle_content = v;
            let text = toml::to_string(&cfg).unwrap();
            let back: Config = toml::from_str(&text).unwrap();
            assert_eq!(back.notch.idle_content, v);
        }
        let bad: Config = toml::from_str("[notch]\nidle_content = \"sicaklik\"\n").unwrap();
        assert_eq!(bad.notch.idle_content, IdleContent::Clock);
    }

    #[test]
    fn shelf_defaults_clamp_and_survive_bad_fields() {
        let cfg = Config::default();
        assert_eq!(cfg.shelf.limit, 50);
        assert!(cfg.shelf.skip_passwords);
        assert!(cfg.shelf.save_images);

        let parsed: Config = toml::from_str(
            "[shelf]\nlimit = 999\nskip_passwords = false\nsave_images = \"hayir\"\n",
        )
        .unwrap();
        assert_eq!(parsed.shelf.limit, Shelf::MAX_LIMIT);
        assert!(!parsed.shelf.skip_passwords);
        assert!(parsed.shelf.save_images);

        let low: Config = toml::from_str("[shelf]\nlimit = 1\n").unwrap();
        assert_eq!(low.shelf.limit, Shelf::MIN_LIMIT);
    }

    #[test]
    fn screenshot_defaults_and_clamps_delay() {
        let cfg = Config::default();
        assert_eq!(cfg.screenshot.hotkey, "Win+Alt+S");
        assert_eq!(cfg.screenshot.kind, CaptureKind::Screenshot);
        assert_eq!(cfg.screenshot.screenshot_mode, CaptureMode::Region);
        assert_eq!(cfg.screenshot.record_mode, CaptureMode::FullScreen);
        assert_eq!(cfg.screenshot.active_mode(), CaptureMode::Region);
        assert_eq!(cfg.screenshot.delay_secs, 0);
        assert!(!cfg.screenshot.include_cursor);

        let parsed: Config = toml::from_str(
            "[screenshot]\nhotkey = \"Ctrl+Alt+S\"\nmode = \"window\"\ndelay_secs = 4\ninclude_cursor = true\n",
        )
        .unwrap();
        assert_eq!(parsed.screenshot.hotkey, "Ctrl+Alt+S");
        assert_eq!(parsed.screenshot.kind, CaptureKind::Screenshot);
        assert_eq!(parsed.screenshot.screenshot_mode, CaptureMode::Window);
        assert_eq!(parsed.screenshot.record_mode, CaptureMode::FullScreen);
        assert_eq!(parsed.screenshot.delay_secs, 3);
        assert!(parsed.screenshot.include_cursor);

        let legacy_rec: Config = toml::from_str("[screenshot]\nmode = \"record\"\n").unwrap();
        assert_eq!(legacy_rec.screenshot.kind, CaptureKind::Record);
        assert_eq!(legacy_rec.screenshot.active_mode(), CaptureMode::FullScreen);

        let full: Config = toml::from_str(
            "[screenshot]\nkind = \"record\"\nscreenshot_mode = \"window\"\nrecord_mode = \"region\"\n",
        )
        .unwrap();
        assert_eq!(full.screenshot.kind, CaptureKind::Record);
        assert_eq!(full.screenshot.screenshot_mode, CaptureMode::Window);
        assert_eq!(full.screenshot.record_mode, CaptureMode::Region);
        assert_eq!(full.screenshot.active_mode(), CaptureMode::Region);
    }

    #[test]
    fn notifications_defaults_and_toggles_apps() {
        let mut cfg = Config::default();
        assert!(cfg.notifications.disabled_apps.is_empty());
        assert!(cfg.notifications.is_enabled("App.WhatsApp"));

        cfg.notifications.set_enabled("App.WhatsApp", false);
        assert!(!cfg.notifications.is_enabled("app.whatsapp"));
        assert!(cfg.notifications.is_enabled("App.Mail"));

        // Yineleme ve boşluklar temizlenir.
        cfg.notifications.set_enabled("  App.WhatsApp ", false);
        assert_eq!(cfg.notifications.disabled_apps.len(), 1);

        cfg.notifications.set_enabled("App.WhatsApp", true);
        assert!(cfg.notifications.is_enabled("App.WhatsApp"));
        assert!(cfg.notifications.disabled_apps.is_empty());

        let parsed: Config =
            toml::from_str("[notifications]\ndisabled_apps = [\"A\", \"a\", \"\", 42, \"B\"]\n")
                .unwrap();
        assert_eq!(parsed.notifications.disabled_apps, vec!["A", "B"]);
    }

    #[test]
    fn taskbar_defaults_clamp_and_roundtrip() {
        let cfg = Config::default();
        assert!(!cfg.taskbar.enabled);
        assert_eq!(cfg.taskbar.style, TaskbarStyle::Island);
        assert_eq!(cfg.taskbar.visibility, Visibility::Smart);
        assert_eq!(cfg.taskbar.monitors, TaskbarMonitors::PerMonitor);
        assert_eq!(cfg.taskbar.height, 52);
        assert_eq!(cfg.taskbar.icon_size, 36);
        assert_eq!(cfg.taskbar.bottom_gap, 10);
        assert!(cfg.taskbar.pinned.is_empty());

        let parsed: Config = toml::from_str(
            r#"
[taskbar]
enabled = true
style = "full-width"
visibility = "fixed"
monitors = "all-on-every"
height = 120
icon_size = 12
bottom_gap = 99
pinned = [{ path = "notepad.exe", label = "Not Defteri" }, { path = "  ", label = "x" }, { path = "notepad.exe", label = "y" }]
"#,
        )
        .unwrap();
        assert!(parsed.taskbar.enabled);
        assert_eq!(parsed.taskbar.style, TaskbarStyle::FullWidth);
        assert_eq!(parsed.taskbar.visibility, Visibility::Fixed);
        assert_eq!(parsed.taskbar.monitors, TaskbarMonitors::AllOnEvery);
        assert_eq!(parsed.taskbar.height, Taskbar::MAX_HEIGHT);
        assert_eq!(parsed.taskbar.icon_size, Taskbar::MIN_ICON_SIZE);
        assert_eq!(parsed.taskbar.bottom_gap, Taskbar::MAX_BOTTOM_GAP);
        assert_eq!(parsed.taskbar.pinned.len(), 1);
        assert_eq!(parsed.taskbar.pinned[0].path, "notepad.exe");
    }
}

/// Görev çubuğu biçimi (`T-08`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskbarStyle {
    /// Ortalanmış ada (alttan `bottom_gap` px boşluklu).
    #[default]
    Island,
    /// Monitör alt kenarı boyunca tam genişlik.
    FullWidth,
}

/// Çoklu monitör görev çubuğu modu (`T-09`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskbarMonitors {
    /// Her monitörde yalnızca kendi açık pencereleri gösterilir.
    #[default]
    PerMonitor,
    /// Tüm monitörlerde bütün pencereler gösterilir.
    AllOnEvery,
}

/// Pencere yerleşimi (`T-18`) için varsayılan global kısayol.
pub const DEFAULT_SNAP_HOTKEY: &str = "Win+Alt+Z";

/// Taskbar'a sabitlenmiş uygulama (`T-04`, `T-16`, `T-23`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedApp {
    pub path: String,
    pub label: String,
}

/// Denetim merkezindeki hızlı düğmeler (`T-11`, `T-22`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuickTile {
    Hotspot,
    NightLight,
    DoNotDisturb,
    BatterySaver,
    Project,
    AudioDevices,
}

impl QuickTile {
    pub const ALL: [QuickTile; 6] = [
        QuickTile::Hotspot,
        QuickTile::NightLight,
        QuickTile::DoNotDisturb,
        QuickTile::BatterySaver,
        QuickTile::Project,
        QuickTile::AudioDevices,
    ];

    pub const DEFAULT: [QuickTile; 5] = [
        QuickTile::Hotspot,
        QuickTile::NightLight,
        QuickTile::DoNotDisturb,
        QuickTile::BatterySaver,
        QuickTile::Project,
    ];
}

/// Alt görev çubuğu ayarları (`T-01..T-24`, `V-06`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Taskbar {
    pub enabled: bool,
    pub style: TaskbarStyle,
    pub visibility: Visibility,
    pub monitors: TaskbarMonitors,
    pub height: u16,
    pub icon_size: u16,
    pub bottom_gap: u16,
    pub snap_hotkey: String,
    pub pinned: Vec<PinnedApp>,
    pub quick_tiles: Vec<QuickTile>,
}

impl Taskbar {
    pub const MIN_HEIGHT: u16 = 40;
    pub const MAX_HEIGHT: u16 = 72;
    pub const MIN_ICON_SIZE: u16 = 28;
    pub const MAX_ICON_SIZE: u16 = 48;
    pub const MIN_BOTTOM_GAP: u16 = 0;
    pub const MAX_BOTTOM_GAP: u16 = 24;
    pub const MAX_PINNED: usize = 40;

    pub fn clamp_height(v: u16) -> u16 {
        v.clamp(Self::MIN_HEIGHT, Self::MAX_HEIGHT)
    }

    pub fn clamp_icon_size(v: u16) -> u16 {
        v.clamp(Self::MIN_ICON_SIZE, Self::MAX_ICON_SIZE)
    }

    pub fn clamp_bottom_gap(v: u16) -> u16 {
        v.clamp(Self::MIN_BOTTOM_GAP, Self::MAX_BOTTOM_GAP)
    }

    /// Sabit uygulama listesini temizler, tekilleştirir ve `MAX_PINNED` ile sınırlar (`T-04`, `T-23`).
    pub fn sanitize_pinned(apps: impl IntoIterator<Item = PinnedApp>) -> Vec<PinnedApp> {
        let mut pinned: Vec<PinnedApp> = Vec::new();
        for mut app in apps {
            app.path = app.path.trim().to_owned();
            app.label = app.label.trim().to_owned();
            if app.path.is_empty()
                || pinned
                    .iter()
                    .any(|p| p.path.eq_ignore_ascii_case(&app.path))
            {
                continue;
            }
            pinned.push(app);
            if pinned.len() >= Self::MAX_PINNED {
                break;
            }
        }
        pinned
    }

    /// Denetim merkezi hızlı düğmelerini tekilleştirir (`T-22`).
    pub fn sanitize_quick_tiles(tiles: impl IntoIterator<Item = QuickTile>) -> Vec<QuickTile> {
        let mut out: Vec<QuickTile> = Vec::new();
        for t in tiles {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }
}

impl Default for Taskbar {
    fn default() -> Self {
        Self {
            enabled: false,
            style: TaskbarStyle::default(),
            visibility: Visibility::Smart,
            monitors: TaskbarMonitors::default(),
            height: 52,
            icon_size: 36,
            bottom_gap: 10,
            snap_hotkey: DEFAULT_SNAP_HOTKEY.to_owned(),
            pinned: Vec::new(),
            quick_tiles: QuickTile::DEFAULT.to_vec(),
        }
    }
}

impl<'de> Deserialize<'de> for Taskbar {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = toml::Value::deserialize(d)?;
        let def = Self::default();
        let pinned = v
            .get("pinned")
            .and_then(toml::Value::as_array)
            .map(|arr| {
                Self::sanitize_pinned(
                    arr.iter()
                        .filter_map(|item| PinnedApp::deserialize(item.clone()).ok()),
                )
            })
            .unwrap_or_default();
        let quick_tiles = v
            .get("quick_tiles")
            .and_then(toml::Value::as_array)
            .map(|arr| {
                Self::sanitize_quick_tiles(
                    arr.iter()
                        .filter_map(|item| QuickTile::deserialize(item.clone()).ok()),
                )
            })
            .unwrap_or_else(|| def.quick_tiles.clone());
        Ok(Self {
            enabled: v
                .get("enabled")
                .and_then(toml::Value::as_bool)
                .unwrap_or(def.enabled),
            style: v
                .get("style")
                .cloned()
                .and_then(|x| TaskbarStyle::deserialize(x).ok())
                .unwrap_or(def.style),
            visibility: v
                .get("visibility")
                .cloned()
                .and_then(|x| Visibility::deserialize(x).ok())
                .unwrap_or(def.visibility),
            monitors: v
                .get("monitors")
                .cloned()
                .and_then(|x| TaskbarMonitors::deserialize(x).ok())
                .unwrap_or(def.monitors),
            height: v
                .get("height")
                .and_then(toml::Value::as_integer)
                .and_then(|n| u16::try_from(n).ok())
                .map_or(def.height, Self::clamp_height),
            icon_size: v
                .get("icon_size")
                .and_then(toml::Value::as_integer)
                .and_then(|n| u16::try_from(n).ok())
                .map_or(def.icon_size, Self::clamp_icon_size),
            bottom_gap: v
                .get("bottom_gap")
                .and_then(toml::Value::as_integer)
                .and_then(|n| u16::try_from(n).ok())
                .map_or(def.bottom_gap, Self::clamp_bottom_gap),
            snap_hotkey: v
                .get("snap_hotkey")
                .and_then(toml::Value::as_str)
                .map(|s| s.trim().to_owned())
                .unwrap_or(def.snap_hotkey),
            pinned,
            quick_tiles,
        })
    }
}

/// Uygulama bildirimleri ayarları (`U-03`, `U-04`: yalnızca kapalı uygulama kimlikleri;
/// bildirim metinleri hiçbir zaman diske yazılmaz).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    #[serde(deserialize_with = "lenient_app_ids")]
    pub disabled_apps: Vec<String>,
}

impl Notifications {
    pub const MAX_DISABLED_APPS: usize = 200;

    pub fn is_enabled(&self, app_id: &str) -> bool {
        let trimmed = app_id.trim();
        if trimmed.is_empty() {
            return true;
        }
        !self
            .disabled_apps
            .iter()
            .any(|id| id.eq_ignore_ascii_case(trimmed))
    }

    pub fn set_enabled(&mut self, app_id: &str, enabled: bool) {
        let trimmed = app_id.trim();
        if trimmed.is_empty() {
            return;
        }
        self.disabled_apps
            .retain(|id| !id.eq_ignore_ascii_case(trimmed));
        if !enabled && self.disabled_apps.len() < Self::MAX_DISABLED_APPS {
            self.disabled_apps.push(trimmed.to_owned());
        }
    }
}

fn lenient_app_ids<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = toml::Value::deserialize(d)?;
    let Some(arr) = v.as_array() else {
        return Ok(Vec::new());
    };
    let mut out: Vec<String> = Vec::new();
    for item in arr {
        let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        if !out.iter().any(|x| x.eq_ignore_ascii_case(s)) {
            out.push(s.to_owned());
        }
        if out.len() >= Notifications::MAX_DISABLED_APPS {
            break;
        }
    }
    Ok(out)
}

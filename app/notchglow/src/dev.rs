// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Geliştirici seçenekleri (`--features dev`; üründe derlenmez):
//! - `--config <yol>`: yapılandırmayı bu dosyadan oku (görsel karşılaştırma ve ölçüm
//!   betikleri geçici bir yapılandırma yazar)
//! - `--debug-toggles N`: 1,2 s arayla N kez aç/kapa
//! - `--simulate-device-lost`: ilk aç/kapada GPU cihaz kaybını taklit et
//! - `--debug-rebuilds N`: aktif monitörü değiştirip görünümleri N kez yeniden kur
//! - `--no-glass`: cam temasını ton + gren yedeğiyle başlat
//! - `--state closed|hover|short|open`: açılışta bu duruma geç; görünürlük kararı
//!   uygulanmaz (görsel karşılaştırma; ekranda tam ekran bir pencere olsa da notch görünür)
//! - `--fake-media`: SMTC yerine Figma'daki örnek medyayı göster (görsel karşılaştırmada
//!   kullanıcının çaldığı şey ekran görüntüsüne girmesin; ADR 0005)
//! - `--fake-lyrics [synced|plain|loading|notfound|instrumental|error]`: LRCLIB yerine
//!   Figma'daki örnek söz satırları ya da durumu (ağa çıkılmaz; `--fake-media` ile)
//! - `--lyrics`: açık panel söz görünümüyle başlasın
//! - `--float`: süzülen söz penceresi açık başlasın (görsel karşılaştırma; konum
//!   `state.toml`'a yazılmaz)
//! - `--no-media`: medya modülünü kaydetme (görsel karşılaştırmada çalan şey görünmesin)
//! - `--pomodoro setup|filled|run|short|paused`: Pomodoro'yu açılışta bu duruma getir
//!   (gerçek modül; `short` 1 dk odak, 1 dk mola, 2 seans). Kayıt `--config` klasöründedir
//! - `--focus`: odak modu açık başlasın (görsel karşılaştırma, ölçüm)
//! - `--focus-toast`: odak modunun kısayol bildirimi ekranda kalsın
//! - `--tray-menu X Y`: tepsi menüsü bu ekran noktasının üstünde açık başlasın
//! - `--settings [genel|gorunum|ozellestirme|notch|medya|odak|gizlilik|hakkinda]`: ayarlar penceresi açık
//!   başlasın (görsel karşılaştırma, ölçüm)
//! - `--volume`: ses çubuğu açık başlasın (`--fake-media` ile ses düzeyi de sahtedir)
//! - `--update-key <hex> --update-feed <taban adres> --update-dir <yol>`: güncellemeyi sınama
//!   anahtarı, yerel sunucu ve ayrı kayıt klasörüyle dene. Üçü birden verilmezse `dev`
//!   derlemesinde güncelleme kapalıdır: geliştirme exe'si kendini yayınla değiştirmesin

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ng_core::{
    Detail, ImageHandle, LyricLine, LyricsState, MediaDetail, PlayStatus, PomodoroCommand,
    PomodoroField, Progress, SessionItem, ViewState,
};
use ng_notch::DevOptions;
use ng_notch::state::Phase;

/// Geliştirici seçenekleri.
#[derive(Debug, Default)]
pub struct Dev {
    pub config: Option<PathBuf>,
    pub notch: DevOptions,
    pub fake_media: bool,
    pub no_media: bool,
    pub fake_lyrics: Option<LyricsState>,
    pub update: DevUpdate,
    /// Açılışta Pomodoro modülüne gönderilecek komutlar (`--pomodoro`).
    pub pomodoro: Vec<PomodoroCommand>,
    /// Ayarlar penceresi açılışta açık (`--settings`); iç değer istenen sayfa.
    pub settings: Option<Option<ng_settings::Tab>>,
}

/// Güncelleme sınaması (`--update-*`).
#[derive(Debug, Default)]
pub struct DevUpdate {
    pub key: Option<String>,
    pub feed: Option<String>,
    pub dir: Option<PathBuf>,
}

/// `--pomodoro` değerinin komutları.
fn pomodoro_commands(kind: &str) -> Vec<PomodoroCommand> {
    use PomodoroCommand as C;
    let more = |field, n| std::iter::repeat_n(C::Adjust(field, 1), n);
    let mut out = Vec::new();
    match kind {
        "filled" | "run" | "paused" => {
            out.push(C::Preset(25));
            out.extend(more(PomodoroField::Break, 5));
        }
        "short" => {
            out.push(C::Preset(1));
            out.extend(more(PomodoroField::Break, 1));
            out.push(C::Adjust(PomodoroField::Sessions, -1));
            out.push(C::Adjust(PomodoroField::Sessions, -1));
        }
        _ => {}
    }
    if matches!(kind, "run" | "paused" | "short") {
        out.push(C::Start);
    }
    if kind == "paused" {
        out.push(C::Pause);
    }
    out
}

pub fn parse(args: impl Iterator<Item = String>) -> Dev {
    let mut cfg = None;
    let mut fake_media = false;
    let mut no_media = false;
    let mut fake_lyrics = None;
    let mut o = DevOptions::default();
    let mut update = DevUpdate::default();
    let mut pomodoro = Vec::new();
    let mut settings = None;
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--config" => cfg = args.next().map(PathBuf::from),
            "--debug-toggles" => {
                o.toggles = args.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            "--simulate-device-lost" => o.simulate_lost = true,
            "--debug-rebuilds" => {
                o.rebuilds = args.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            "--no-glass" => o.no_glass = true,
            "--fake-media" => fake_media = true,
            "--no-media" => no_media = true,
            "--update-key" => update.key = args.next(),
            "--update-feed" => update.feed = args.next(),
            "--update-dir" => update.dir = args.next().map(PathBuf::from),
            "--pomodoro" => {
                pomodoro = pomodoro_commands(args.next().as_deref().unwrap_or_default());
            }
            "--lyrics" => o.lyrics = true,
            "--float" => o.float = true,
            "--settings" => {
                use ng_settings::Tab;
                let tab = args.next_if(|v| !v.starts_with("--")).and_then(|v| {
                    Some(match v.as_str() {
                        "genel" => Tab::General,
                        "gorunum" => Tab::Look,
                        "ozellestirme" => Tab::Custom,
                        "notch" => Tab::Notch,
                        "medya" => Tab::Media,
                        "odak" => Tab::Focus,
                        "sistem" | "system" => Tab::SystemEvents,
                        "takvim" => Tab::Calendar,
                        "raf" | "shelf" => Tab::Shelf,
                        "gizlilik" => Tab::Privacy,
                        "kisayollar" => Tab::Shortcuts,
                        "hakkinda" => Tab::About,
                        _ => return None,
                    })
                });
                settings = Some(tab);
            }
            "--volume" => o.volume = true,
            "--focus" => o.focus = true,
            "--focus-toast" => o.focus_toast = true,
            "--mood" => {
                use ng_notch::Mood;
                o.mood = match args.next().as_deref() {
                    Some("odak") => Some(Mood::Focus),
                    Some("calisiyor") => Some(Mood::Working),
                    Some("soru") => Some(Mood::Asking),
                    Some("hata") => Some(Mood::Failed),
                    _ => None,
                };
            }
            "--tray-menu" => {
                let mut n = || args.next().and_then(|v| v.parse().ok());
                o.tray_menu = n().zip(n());
                o.tray_theme_page = args.next_if(|v| v == "tema").is_some();
            }
            "--fake-lyrics" => {
                let kind = args.next_if(|v| !v.starts_with("--"));
                fake_lyrics = Some(fake_lyrics_state(kind.as_deref().unwrap_or("synced")));
            }
            "--state" => {
                o.state = match args.next().as_deref() {
                    Some("closed") => Some(Phase::Closed),
                    Some("hover") => Some(Phase::Hover),
                    Some("short") => Some(Phase::Short),
                    Some("open") => Some(Phase::Open),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    Dev {
        config: cfg,
        notch: o,
        fake_media,
        no_media,
        fake_lyrics,
        update,
        pomodoro,
        settings,
    }
}

/// Figma 04 "Medya + şarkı sözleri" örnek satırları (özgün metin; gerçek şarkı sözü yok).
/// Sahte ilerleme 1:12'de başlar: etkin satır "Son vagonda bir şarkı kaldı" 18 s kalır
/// (görsel karşılaştırma sırasında satır değişmesin), sonra satırlar akar.
pub fn fake_lyrics_state(kind: &str) -> LyricsState {
    const LINES: [(u64, &str); 9] = [
        (54, "Sokak lambaları tek tek söner"),
        (63, "Rayların sesi yavaşça gelir"),
        (72, "Son vagonda bir şarkı kaldı"),
        (90, "Pencereden sabah düşer"),
        (99, "Biz yine de uyanık kalırız"),
        (106, ""),
        (110, "Kıyıda bir ışık yanar"),
        (116, "Tren durur, şarkı sürer"),
        (122, "Gece biter, biz kalırız"),
    ];
    let synced = || -> Vec<LyricLine> {
        LINES
            .iter()
            .map(|(s, t)| LyricLine {
                at: Duration::from_secs(*s),
                text: (*t).to_owned(),
            })
            .collect()
    };
    match kind {
        "plain" => LyricsState::Plain(Arc::from(
            LINES
                .iter()
                .map(|(_, t)| (*t).to_owned())
                .collect::<Vec<_>>(),
        )),
        "loading" => LyricsState::Loading,
        "notfound" => LyricsState::NotFound,
        "instrumental" => LyricsState::Instrumental,
        "error" => LyricsState::Failed {
            retry_in: Some(Duration::from_secs(30)),
        },
        _ => LyricsState::Synced(Arc::from(synced())),
    }
}

/// `--fake-media` ile ses çubuğu: komutları uygular, gerçek ses düzeyine dokunmaz.
pub struct FakeVolume(ng_core::Volume);

impl Default for FakeVolume {
    fn default() -> Self {
        Self(ng_core::Volume {
            percent: 72,
            muted: false,
        })
    }
}

impl ng_core::Module for FakeVolume {
    fn id(&self) -> ng_core::ModuleId {
        ng_mod_media::ID
    }

    fn start(&mut self, _ctx: &mut ng_core::Ctx<'_>) -> Result<(), ng_core::ModuleError> {
        Ok(())
    }

    fn on_event(&mut self, ev: &ng_core::Event, ctx: &mut ng_core::Ctx<'_>) {
        use ng_core::{Command, Event, MediaCommand as M};
        let Event::Command {
            command: Command::Media(c),
            ..
        } = ev
        else {
            return;
        };
        match *c {
            M::ReadVolume => {}
            M::SetVolume(percent) => {
                self.0 = ng_core::Volume {
                    percent,
                    muted: false,
                };
            }
            M::SetMuted(m) => self.0.muted = m,
            _ => return,
        }
        let _ = ctx.events.send(Event::Volume {
            module: ng_mod_media::ID,
            volume: Some(self.0),
        });
    }

    fn shutdown(&mut self) {}
}

/// Figma 04 "Medya — varsayılan" örneği: "Gece Treni / Ada Kıyı", 1:12 / 3:45, çalıyor;
/// üç oturum (seçici, 44:1138). Kapak Figma'daki gibi pembe → mor gradyan.
pub fn fake_media() -> ViewState {
    const SIDE: u32 = 128;
    let (a, b) = ([0.96f32, 0.36, 0.56], [0.45f32, 0.33, 0.95]);
    let mut px = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let t = (x + y) as f32 / (2 * (SIDE - 1)) as f32;
            let c = |i: usize| ((a[i] + (b[i] - a[i]) * t) * 255.0).round() as u8;
            px.extend_from_slice(&[c(2), c(1), c(0), 255]);
        }
    }
    let accent = ng_mod_media::color::dominant(&px, SIDE, SIDE);
    let session = |key: u64, app: &str, title: &str, playing: bool| SessionItem {
        key,
        app: app.into(),
        title: title.into(),
        playing,
        active: key == 1,
        icon: None,
    };
    ViewState {
        icon: ng_mod_media::model::ICON,
        primary: "Gece Treni".into(),
        secondary: "Ada Kıyı".into(),
        progress: Some(Progress {
            position: Duration::from_secs(72),
            at: Instant::now(),
            duration: Duration::from_secs(225),
            rate: 1.0,
        }),
        accent,
        image: Some(ImageHandle {
            width: SIDE,
            height: SIDE,
            pixels: Arc::from(px),
        }),
        live: true,
        detail: Some(Box::new(Detail::Media(MediaDetail {
            player: "Müzik çalar".into(),
            artist: "Ada Kıyı".into(),
            album: String::new(),
            status: PlayStatus::Playing,
            can_prev: true,
            can_next: true,
            can_toggle: true,
            can_seek: true,
            sessions: vec![
                session(1, "Müzik çalar", "Gece Treni", true),
                session(2, "Tarayıcı", "Ders kaydı — Hafta 9", false),
                session(3, "Video oynatıcı", "Belgesel", false),
            ],
        }))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flags() {
        let args = [
            "--config",
            "c.toml",
            "--state",
            "short",
            "--debug-toggles",
            "3",
            "--no-glass",
        ];
        let d = parse(args.iter().map(|s| (*s).to_owned()));
        assert_eq!(d.config, Some(PathBuf::from("c.toml")));
        let o = d.notch;
        assert_eq!(o.state, Some(Phase::Short));
        assert_eq!(o.toggles, 3);
        assert!(o.no_glass && !o.simulate_lost && !d.fake_media);
        assert!(parse(["--fake-media".to_owned()].into_iter()).fake_media);
        let d = parse(
            ["--fake-lyrics", "error", "--lyrics"]
                .iter()
                .map(|s| (*s).to_owned()),
        );
        assert!(d.notch.lyrics);
        assert!(matches!(d.fake_lyrics, Some(LyricsState::Failed { .. })));
        let d = parse(
            ["--fake-lyrics", "--lyrics"]
                .iter()
                .map(|s| (*s).to_owned()),
        );
        assert!(matches!(d.fake_lyrics, Some(LyricsState::Synced(_))));
        assert!(
            d.notch.lyrics,
            "değersiz --fake-lyrics sonraki bayrağı yutmaz"
        );
    }

    #[test]
    fn fake_lyrics_active_line_holds_for_screenshots() {
        let LyricsState::Synced(lines) = fake_lyrics_state("synced") else {
            panic!()
        };
        let at = |s| LyricLine::active(&lines, Duration::from_secs(s));
        assert_eq!(at(72), Some(2));
        assert_eq!(at(89), Some(2), "18 s aynı satır");
        assert_eq!(lines[2].text, "Son vagonda bir şarkı kaldı");
    }

    #[test]
    fn fake_media_is_complete() {
        let v = fake_media();
        let m = v.media().expect("medya ayrıntısı");
        assert_eq!(m.sessions.len(), 3);
        assert!(v.accent.is_some(), "gradyan kapaktan renk çıkmalı");
        let img = v.image.expect("kapak");
        assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize);
    }
}

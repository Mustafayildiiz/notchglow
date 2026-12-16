// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Notch içeriğinin çizimi (Figma 02/04/08; M-01..M-05, X-01). Yerleşim `panel`'dedir;
//! burada yalnızca hangi öğenin hangi renk ve yazıyla çizileceği var.
//!
//! İçerik yüzeyi yalnızca durum ya da veri değişince yeniden çizilir. Ses dalgası ve akan
//! ilerleme dolgusu compositor süsleridir ([`decor`]); fare ilerlemenin üstündeyken ya da
//! sürüklerken ilerleme durağan çizilir.

use std::time::Instant;

use ng_core::config::IdleContent;
use ng_core::i18n::I18n;
use ng_core::{LyricLine, LyricsState, MediaDetail, PlayStatus, ViewState};
use ng_platform::power::Battery;
use ng_render::{
    Align, Icon, Image, Painter, ProgressSpec, Radii, RectDip, ShapeDip, TextStyle, WaveSpec,
};
use ng_theme::{Color, Look, tokens};

use crate::panel::{self, Hit};
use crate::scroll::{LayerKey, Scroll};
use crate::state::Phase;
use crate::{agent, calendar, firefly, focus, notify, pomodoro, shelf, system, tools, update};

/// Boşta kapalı notch metinleri (B-01).
#[derive(Debug, Clone, Default)]
pub struct IdleTexts {
    pub days: [String; 7],
    pub months: [String; 12],
    pub date_fmt: String,
    pub battery_fmt: String,
}

impl IdleTexts {
    pub fn from_i18n(i: &I18n) -> Self {
        let mut args = ng_core::i18n::FluentArgs::new();
        args.set("day", "{day}".to_owned());
        args.set("n", "{n}".to_owned());
        args.set("month", "{month}".to_owned());
        Self {
            days: [0, 1, 2, 3, 4, 5, 6].map(|d| i.t(&format!("idle-day-{d}"))),
            months: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
                .map(|m| i.t(&format!("idle-month-{m}"))),
            date_fmt: i.t_args("idle-date", Some(&args)),
            battery_fmt: i.t_args("idle-battery", Some(&args)),
        }
    }

    pub(crate) fn date(&self, t: ng_platform::clock::LocalTime) -> String {
        let day = &self.days[usize::from(t.weekday).min(6)];
        let month = &self.months[usize::from(t.month.saturating_sub(1)).min(11)];
        self.date_fmt
            .replace("{day}", day)
            .replace("{n}", &t.day.to_string())
            .replace("{month}", month)
    }

    pub(crate) fn battery(&self, pct: u8) -> String {
        self.battery_fmt.replace("{n}", &pct.to_string())
    }
}

/// Güncelleme satırı ve bildirimi (S-09).
#[derive(Debug, Clone, Default)]
pub struct UpdateTexts {
    pub check: String,
    pub checking: String,
    pub current: String,
    pub available: String,
    pub downloading: String,
    pub restart: String,
    pub failed: String,
    pub retry: String,
    /// "NotchGlow … hazır" metninin sürümden önceki ve sonraki parçaları.
    pub ready: (String, String),
    pub notice_button: String,
}

/// Arayüz metinleri (yalnızca `i18n/*.ftl`'den; NF-10).
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub empty_title: String,
    pub empty_body: String,
    pub active: String,
    pub playing: String,
    pub paused: String,
    pub unknown_title: String,
    pub unknown_player: String,
    /// Ses yüzdesi: sayıdan önceki ve sonraki parça ("%72", "72%").
    pub volume_percent: (String, String),
    pub volume_none: String,
    pub lyrics_source: String,
    pub lyrics_loading: String,
    pub lyrics_not_found: String,
    pub lyrics_not_found_source: String,
    pub lyrics_instrumental: String,
    pub lyrics_error_title: String,
    /// "… { $secs } sn sonra …" metninin sayıdan önceki ve sonraki parçaları.
    pub lyrics_error_auto: (String, String),
    pub lyrics_error_manual: String,
    pub lyrics_retry: String,
    pub lyrics_sync: String,
    /// Süzülen pencerede çalan yokken (M-07).
    pub float_idle_title: String,
    pub float_idle_body: String,
    /// Tepsi menüsü (T-24).
    pub app_name: String,
    pub tray_status: String,
    pub tray_hide: String,
    pub tray_show: String,
    pub tray_exit: String,
    pub tray_appearance: String,
    pub tray_settings: String,
    pub tray_taskbar_on: String,
    pub tray_taskbar_off: String,
    /// Güncelleme metinleri (S-09).
    pub update: UpdateTexts,
    /// Pomodoro metinleri (P-01..P-04).
    pub pomodoro: pomodoro::Texts,
    /// Takvim metinleri (C-02).
    pub calendar: calendar::Texts,
    /// Agent metinleri (A-02).
    pub agent: agent::Texts,
    /// Raf ve pano metinleri (R-01..R-04).
    pub shelf: shelf::Texts,
    /// Ekran görüntüsü / araçlar metinleri (`X-10`).
    pub tools: tools::Texts,
    /// Uygulama bildirimleri metinleri (`U-01`).
    pub notify: notify::Texts,
    /// Odak modu metinleri (F-06).
    pub focus: focus::Texts,
    /// Boşta kapalı notch metinleri (B-01).
    pub idle: IdleTexts,
    /// Kısa genişlemede sıradaki sistem olayı ipucu; `{next}` doldurulur (E-12).
    pub system_next: String,
    /// Sistem olayı HUD ses etiketi ("Ses" / "Volume").
    pub system_volume: String,
    /// Sistem olayı HUD sessiz etiketi ("Sessiz" / "Muted").
    pub system_volume_muted: String,
    /// Gizlilik noktası ipucu başlıkları (N-12).
    pub privacy_camera: String,
    pub privacy_mic: String,
    pub privacy_unknown_app: String,
    /// Tema adları, `ThemeChoice` bildirim sırasıyla.
    pub themes: [String; 5],
    /// Ton adları, `ToneChoice` bildirim sırasıyla.
    pub tones: [String; 2],
    /// Şekil adları, `ShapeChoice` bildirim sırasıyla.
    pub shapes: [String; 2],
}

impl Texts {
    pub fn from_i18n(i: &I18n) -> Self {
        // Saniye çizimde bilinir; metin bir kez biçimlenir ve sayının yerinden bölünür.
        const MARK: i64 = 987_654_321;
        let mut args = ng_core::i18n::FluentArgs::new();
        args.set("secs", MARK);
        args.set("value", MARK);
        args.set("release", MARK);
        args.set("version", env!("CARGO_PKG_VERSION"));
        let split = |key: &str| {
            let t = i.t_args(key, Some(&args));
            match t.split_once(&MARK.to_string()) {
                Some((a, b)) => (a.to_owned(), b.to_owned()),
                None => (t.clone(), String::new()),
            }
        };
        Self {
            lyrics_source: i.t("lyrics-source"),
            lyrics_loading: i.t("lyrics-loading"),
            lyrics_not_found: i.t("lyrics-not-found"),
            lyrics_not_found_source: i.t("lyrics-not-found-source"),
            lyrics_instrumental: i.t("lyrics-instrumental"),
            lyrics_error_title: i.t("lyrics-error-title"),
            lyrics_error_auto: split("lyrics-error-body"),
            volume_percent: split("media-volume"),
            volume_none: i.t("media-volume-none"),
            lyrics_error_manual: i.t("lyrics-error-body-manual"),
            lyrics_retry: i.t("lyrics-retry"),
            lyrics_sync: i.t("lyrics-sync"),
            float_idle_title: i.t("lyrics-window-idle-title"),
            float_idle_body: i.t("lyrics-window-idle-body"),
            app_name: i.t("app-name"),
            tray_status: i.t_args("tray-status", Some(&args)),
            tray_hide: i.t("tray-hide"),
            tray_show: i.t("tray-show"),
            tray_exit: i.t("tray-exit"),
            tray_appearance: i.t("tray-appearance"),
            tray_settings: i.t("tray-settings"),
            tray_taskbar_on: i.t("tray-taskbar-on"),
            tray_taskbar_off: i.t("tray-taskbar-off"),
            update: UpdateTexts {
                check: i.t("update-check"),
                checking: i.t("update-checking"),
                current: i.t("update-current"),
                available: i.t("update-available"),
                downloading: i.t("update-downloading"),
                restart: i.t("update-restart"),
                failed: i.t("update-failed"),
                retry: i.t("update-retry"),
                ready: split("update-ready"),
                notice_button: i.t("update-notice-button"),
            },
            pomodoro: pomodoro::Texts::from_i18n(i),
            calendar: calendar::Texts::from_i18n(i),
            agent: agent::Texts::from_i18n(i),
            shelf: shelf::Texts::from_i18n(i),
            tools: tools::Texts::from_i18n(i),
            notify: notify::Texts::from_i18n(i),
            focus: focus::Texts::from_i18n(i),
            idle: IdleTexts::from_i18n(i),
            system_next: {
                let mut a = ng_core::i18n::FluentArgs::new();
                a.set("next", "{next}".to_owned());
                i.t_args("system-queue-next", Some(&a))
            },
            system_volume: i.t("system-volume"),
            system_volume_muted: i.t("system-volume-muted"),
            privacy_camera: i.t("privacy-camera"),
            privacy_mic: i.t("privacy-mic"),
            privacy_unknown_app: i.t("privacy-unknown-app"),
            themes: [
                "theme-liquid-glass",
                "theme-material-you",
                "theme-frosted-glass",
                "theme-flat",
                "theme-high-contrast",
            ]
            .map(|k| i.t(k)),
            tones: ["tone-dark", "tone-light"].map(|k| i.t(k)),
            shapes: ["shape-notch", "shape-island"].map(|k| i.t(k)),
            empty_title: i.t("media-empty-title"),
            empty_body: i.t("media-empty-body"),
            active: i.t("media-session-active"),
            playing: i.t("media-playing"),
            paused: i.t("media-paused"),
            unknown_title: i.t("media-unknown-title"),
            unknown_player: i.t("media-unknown-player"),
        }
    }
}

/// Açık paneldeki etkileşim durumu.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Ui {
    /// Farenin üstünde olduğu öğe.
    pub hover: Hit,
    /// Oynatıcı seçici açık.
    pub selector: bool,
    /// İlerleme sürükleniyor (oran).
    pub drag: Option<f32>,
    /// Ses çubuğu açık (ses düğmesi vurgulu).
    pub volume: bool,
    /// Klavyeyle odaklanan öğe (V-08): halkası çizilir. Fareyle tıklayınca ya da klavye
    /// gezinmesi bitince `None`.
    pub kbd: Option<Hit>,
    /// Agent panelinde açık sayfa ve hover büyümesi.
    pub agent: crate::agent::Nav,
    /// Raf ve pano alt sekmesi/seçimi.
    pub shelf: crate::shelf::Nav,
    /// Bildirim sekmesindeki kaydırma konumu (`U-01`).
    pub notify_scroll: usize,
    /// Araçlar › Yakala düğmesi üstünde açık bölge seçici menüsü (`X-10`).
    pub tools_menu: bool,
    /// Agent yanıtı için klavye bu pencerede (ADR 0037).
    pub typing: bool,
    /// Kısa genişleme HUD kaydırıcısı sürükleniyor (Ses / Parlaklık; E-03, E-09, X-04).
    pub hud_drag: Option<ng_core::SystemGroup>,
}

/// Açık paneldeki söz görünümü (M-06): yerleşim, son söz durumu (`None`: henüz sonuç yok,
/// yükleniyor gibi çizilir) ve düz metinde kaydırma.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LyricsPane<'a> {
    pub layout: panel::LyricsLayout,
    pub state: Option<&'a LyricsState>,
    pub scroll: Scroll,
}

impl LyricsPane<'_> {
    /// "Senkronize et" görünür mü (senkron sözlerde görünüm etkin satırdan ayrı).
    pub fn unsynced(&self, progress: Option<ng_core::Progress>, now: Instant) -> bool {
        let Some(LyricsState::Synced(lines)) = self.state else {
            return false;
        };
        self.scroll
            .unsynced(self.state, active_line(progress, now, lines))
    }

    /// Söz durumundan yerleşim.
    /// Yükleniyor da satır yerleşimindedir: sözler gelince panel ikinci kez büyümesin
    /// (kullanıcı şartı 2026-11-30, kesintisiz açılış). Bulunamazsa bir kez küçülür.
    pub fn layout_of(state: Option<&LyricsState>) -> panel::LyricsLayout {
        match state {
            None | Some(LyricsState::Loading) => panel::LyricsLayout::Lines,
            Some(LyricsState::Synced(_) | LyricsState::Plain(_)) => panel::LyricsLayout::Lines,
            Some(LyricsState::Failed { .. }) => panel::LyricsLayout::Error,
            _ => panel::LyricsLayout::Status,
        }
    }
}

/// Figma "Bileşen/Uygulama İkonu" harf kutusunun sabit rengi (tema değişkeni değil).
const APP_TILE: Color = Color::rgba(0.95, 0.45, 0.30, 1.0);
/// Düğmenin hover katmanı (Figma "Durum katmanı" `color/text-primary`; görünür opaklık).
const HOVER_ALPHA: f32 = 0.08;
/// "Senkronize et" düğmesinin dolgu opaklığı ve köşesi (Figma `295:31911`).
const SYNC_ALPHA: f32 = 0.7;
const SYNC_RADIUS: f32 = 10.0;
/// Figma 04: etkin olmayan sekme ikonunun çizgi opaklığı.
const TAB_IDLE_ALPHA: f32 = 0.74;
/// Seçicide en fazla satır.
const ROWS: usize = panel::MAX_ROWS;
/// Tarayıcı oturumlarının satır ikonu küre olur (Figma 44:1138).
const BROWSERS: [&str; 6] = ["edge", "chrome", "firefox", "opera", "brave", "vivaldi"];

pub(crate) struct Ctx<'a> {
    pub look: Look,
    pub phase: Phase,
    pub shape: ShapeDip,
    pub content: Option<&'a ViewState>,
    pub cover: Option<&'a Image>,
    /// Seçici ikonları (bkz. `SessionItem::icon`).
    pub icons: &'a [(ng_core::ImageHandle, Image)],
    pub ui: Ui,
    pub texts: &'a Texts,
    pub now: Instant,
    /// Ses dalgası şu an oynayabilir mi (kısa oynama süresi ya da açık panel; kullanıcı
    /// kararı 2026-11-29). Medya çalmıyorsa yine durgundur.
    pub wave_live: bool,
    /// Açık panel söz görünümünde (M-06).
    pub lyrics: Option<LyricsPane<'a>>,
    /// İlerleme çubuğu dalgalı biçimde (kullanıcı isteği 2026-11-29).
    pub wave_progress: bool,
    /// Oynatıcının bilinen ses düzeyi (ses düğmesi).
    pub volume: Option<ng_core::Volume>,
    /// Seçicide ikincil bir öğe de var (N-09 nokta göstergesi).
    pub others: bool,
    /// Odak modu açık (Pomodoro panelindeki düğme).
    pub focus_on: bool,
    /// Boşta kapalı notch'taki Işıl; `None` ise çizilmez ve saat ortada kalır.
    pub mascot: Option<crate::firefly::Pose>,
    /// Medya çalarken kapalı/hover notch'ta ses dalgasının yerindeki Işıl.
    pub dancer: Option<crate::firefly::Pose>,
    /// Boşta kapalı notch içeriği (B-01).
    pub idle_content: IdleContent,
    /// Sistem pil durumu (B-01).
    pub battery: Battery,
    /// Kapalı/hover notch gizlilik göstergesi: `(kamera, mikrofon)` (N-12).
    pub privacy: (bool, bool),
    /// Bu bağlam geçiş katmanını çiziyor: Işıl yerini ayırır ama çizilmez; yerleşince belirir
    /// (şekil küçülürken Işıl'ın hedef yerinde asılı kalması bozuk görünüyordu).
    pub in_flight: bool,
    /// Kısa genişlemede sırada bekleyen olay sayısı ve sıradakinin başlığı (E-12).
    pub pulse_queued: usize,
    pub pulse_next: Option<&'a str>,
}

impl Ctx<'_> {
    pub(crate) fn at(&self, b: RectDip) -> RectDip {
        RectDip::new(self.shape.rect.x + b.x, self.shape.rect.y + b.y, b.w, b.h)
    }
    fn media(&self) -> Option<(&ViewState, &MediaDetail)> {
        self.content.and_then(|v| v.media().map(|m| (v, m)))
    }
    pub(crate) fn c(&self, t: ng_theme::ByThemeTone<Color>) -> Color {
        t.at(self.look)
    }
    /// Oturum ikonunun GPU görseli (yüklenmişse).
    fn icon(&self, s: &ng_core::SessionItem) -> Option<&Image> {
        let h = s.icon.as_ref()?;
        self.icons.iter().find(|(k, _)| k == h).map(|(_, i)| i)
    }

    /// Pano görsel önizlemesinin GPU görseli (yüklenmişse).
    pub(crate) fn clip_thumb(&self, c: &ng_core::ClipItem) -> Option<&Image> {
        self.image_of(c.thumb.as_ref())
    }

    /// Yüklenmiş GPU görseli (`ImageHandle` kimliğine göre).
    pub(crate) fn image_of(&self, h: Option<&ng_core::ImageHandle>) -> Option<&Image> {
        let h = h?;
        self.icons.iter().find(|(k, _)| k == h).map(|(_, i)| i)
    }
}

/// Seçicide gösterilecek satır sayısı (açıksa).
pub(crate) fn selector_rows(v: Option<&ViewState>, ui: Ui) -> Option<usize> {
    let m = v.and_then(ViewState::media)?;
    (ui.selector && !m.sessions.is_empty()).then(|| m.sessions.len().min(ROWS))
}

pub(crate) fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle {
        size,
        weight,
        color,
        align,
    }
}

pub(crate) fn rounded(r: RectDip, radius: f32) -> ShapeDip {
    ShapeDip {
        rect: r,
        radii: Radii::new(radius, radius),
    }
}

/// Kapalı hapın saati ("SS:DD", yerel). Dakika başında yeniden çizilir (runtime).
pub(crate) fn clock_text() -> String {
    ng_platform::clock::now().hm()
}

/// Kapağın köşe oranı (v2: 22'lik kapakta 5, 56'lıkta 12).
const COVER_RADIUS: f32 = 0.22;

/// Kapak; yoksa Figma yer tutucusu (yükseltilmiş yüzey + müzik notası).
fn cover(p: &mut Painter<'_>, c: &Ctx<'_>, b: RectDip) {
    let s = rounded(b, b.w * COVER_RADIUS);
    match c.cover {
        Some(img) => p.image(img, s),
        None => {
            p.fill_shape(s, c.c(tokens::color::SURFACE_RAISED));
            let k = b.w * 0.4;
            p.icon(
                Icon::Muzik,
                RectDip::new(b.x + (b.w - k) / 2.0, b.y + (b.h - k) / 2.0, k, k),
                c.c(tokens::color::TEXT_SECONDARY),
            );
        }
    }
}

/// İçeriği çizer (gövde dolgusundan sonra).
pub(crate) fn content(p: &mut Painter<'_>, c: &Ctx<'_>) {
    if let Some((v, d)) = c.content.and_then(|v| v.agent().map(|d| (v, d))) {
        if c.phase == Phase::Open {
            tabs(p, c);
        }
        agent::content(p, c, v, d);
        paint_privacy_dots(p, c);
        focus_ring(p, c);
        return;
    }
    if let Some((_v, d)) = c.content.and_then(|v| v.shelf().map(|d| (v, d))) {
        if c.phase == Phase::Open {
            tabs(p, c);
        }
        shelf::content(p, c, d);
        paint_privacy_dots(p, c);
        focus_ring(p, c);
        return;
    }
    if let Some(d) = c.content.and_then(|v| v.tools()) {
        if c.phase == Phase::Open {
            tabs(p, c);
            tools::content(p, c, d);
        } else if matches!(c.phase, Phase::Closed | Phase::Hover) {
            tools::paint_pill(p, c, d);
        }
        paint_privacy_dots(p, c);
        focus_ring(p, c);
        return;
    }
    if let Some(d) = c.content.and_then(|v| v.notify()) {
        if c.phase == Phase::Open {
            tabs(p, c);
        }
        notify::paint(p, c, d);
        paint_privacy_dots(p, c);
        focus_ring(p, c);
        return;
    }
    if let Some((v, d)) = c.content.and_then(|v| v.calendar().map(|d| (v, d))) {
        if c.phase == Phase::Open {
            tabs(p, c);
        }
        calendar::content(p, c, v, d);
        paint_privacy_dots(p, c);
        focus_ring(p, c);
        return;
    }
    if let Some((v, d)) = c.content.and_then(|v| v.pomodoro().map(|d| (v, d))) {
        if c.phase == Phase::Open {
            tabs(p, c);
        }
        pomodoro::paint::content(p, c, v, d);
        paint_privacy_dots(p, c);
        focus_ring(p, c);
        return;
    }
    open_content(p, c);
    paint_privacy_dots(p, c);
    focus_ring(p, c);
}

/// Kapalı / hover notch'ta gizlenemeyen kamera ve mikrofon noktaları (N-12, Figma `108:4718`).
fn paint_privacy_dots(p: &mut Painter<'_>, c: &Ctx<'_>) {
    if !matches!(c.phase, Phase::Closed | Phase::Hover) {
        return;
    }
    let Some(area) = panel::privacy_dots_rect(
        c.shape.rect.w,
        c.shape.rect.h,
        c.content.is_some(),
        c.privacy,
    ) else {
        return;
    };
    let mut x = area.x;
    let dots = [
        (c.privacy.0, c.c(tokens::color::SUCCESS)),
        (c.privacy.1, c.c(tokens::color::WARNING)),
    ];
    for (on, color) in dots {
        if !on {
            continue;
        }
        let dot = c.at(RectDip::new(
            x,
            area.y,
            panel::PRIVACY_DOT,
            panel::PRIVACY_DOT,
        ));
        if c.content.is_some() {
            // Modül içeriğinin üstünde ayırt edici ince gövde halkası.
            p.fill_shape(
                rounded(dot.inflate(1.5), panel::PRIVACY_DOT / 2.0 + 1.5),
                c.look.surface(),
            );
        }
        p.fill_shape(rounded(dot, panel::PRIVACY_DOT / 2.0), color);
        x += panel::PRIVACY_DOT + panel::PRIVACY_GAP;
    }
}

/// V-08 klavye odak halkası (Figma `128:1898`): `color/focus-ring`, 2 px çizgi, öğeden 2 px
/// dışta. Yalnızca açık panelde; fareyle gösterilmez (`ui.kbd` yalnızca tuşla dolar).
fn focus_ring(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let Some(hit) = c.ui.kbd.filter(|_| c.phase == Phase::Open) else {
        return;
    };
    let dy = c.lyrics.and_then(|l| l.layout.controls_dy()).unwrap_or(0.0);
    let (rect, radius) = match hit {
        Hit::Tab(i) => (panel::tab(i), 8.0),
        Hit::Progress(_) => (panel::down(panel::progress_hit(), dy), 10.0),
        Hit::Prev => (panel::down(panel::prev(), dy), 16.0),
        Hit::Toggle => (panel::down(panel::toggle(), dy), 22.0),
        Hit::Next => (panel::down(panel::next(), dy), 16.0),
        Hit::Lyrics => (panel::down(panel::lyrics(), dy), 16.0),
        Hit::Chip => (panel::down(panel::chip(), dy), 10.0),
        Hit::Volume => (panel::volume_handle(c.shape.rect.h), 7.0),
        Hit::PopOut => (panel::popout(), 12.0),
        Hit::Row(k) => (panel::row(k), 10.0),
        Hit::Agent(b) => {
            let Some(d) = c.content.and_then(ViewState::agent) else {
                return;
            };
            let Some(got) = agent::focus_rect(b, d, c.ui.agent, c.look, std::time::Instant::now())
            else {
                return;
            };
            got
        }
        Hit::Shelf(b) => {
            let Some(d) = c.content.and_then(ViewState::shelf) else {
                return;
            };
            let Some(got) = shelf::focus_rect(b, d, c.ui.shelf) else {
                return;
            };
            got
        }
        Hit::Tools(b) => {
            let Some(d) = c.content.and_then(ViewState::tools) else {
                return;
            };
            let Some(got) = tools::focus_rect(b, d, c.ui.tools_menu) else {
                return;
            };
            got
        }
        Hit::Notify(b) => {
            let Some(d) = c.content.and_then(ViewState::notify) else {
                return;
            };
            let Some(got) = notify::focus_rect(b, d, c.ui.notify_scroll) else {
                return;
            };
            got
        }
        Hit::Pomodoro(b) => {
            let Some(d) = c.content.and_then(ViewState::pomodoro) else {
                return;
            };
            let Some(pl) = pomodoro::paint::placed(p, c, d)
                .into_iter()
                .find(|x| x.button == b)
            else {
                return;
            };
            (pl.rect, pl.rect.h / 2.0)
        }
        _ => return,
    };
    let r = c.at(rect).inflate(3.0);
    p.stroke_shape(
        rounded(r, radius + 3.0),
        c.c(tokens::color::FOCUS_RING),
        2.0,
    );
}

fn open_content(p: &mut Painter<'_>, c: &Ctx<'_>) {
    match (c.phase, c.media()) {
        (Phase::Closed | Phase::Hover, Some((v, _))) => {
            // Tasarım v2 (`231:2`): solda dalga, ortada yazı (Semi Bold 13), sağda kapak.
            let (w, h) = (c.shape.rect.w, c.shape.rect.h);
            let (b, t) = if c.phase == Phase::Closed {
                (panel::closed_cover(w, h), panel::closed_title(w, h))
            } else {
                (panel::hover_cover(w, h), panel::hover_title(w, h))
            };
            cover(p, c, c.at(b));
            if let Some(pose) = c.dancer.filter(|_| !c.in_flight) {
                let wave = if c.phase == Phase::Closed {
                    panel::closed_wave(w, h)
                } else {
                    panel::hover_wave(w, h)
                };
                crate::firefly::paint_mascot(p, c.look, c.at(dancer_rect(wave, h)), pose);
            }
            // Kapalıda ortada saat, hover'da şarkı adı (Figma v2 `231:2`).
            let clock;
            let title = if c.phase == Phase::Closed {
                clock = clock_text();
                &clock
            } else if v.primary.is_empty() {
                &c.texts.unknown_title
            } else {
                &v.primary
            };
            p.text(
                title,
                c.at(t),
                style(
                    tokens::r#type::TYPE_13,
                    600,
                    c.c(tokens::color::TEXT_PRIMARY),
                    Align::Center,
                ),
            );
        }
        (Phase::Open, Some((v, m))) => {
            tabs(p, c);
            match c.lyrics {
                Some(l) => open_lyrics(p, c, v, m, l),
                None => open_media(p, c, v, m),
            }
        }
        (Phase::Open, None) if c.content.is_none() => {
            tabs(p, c);
            empty(p, c);
        }
        // Boşta: saat, tarih, pil yüzdesi veya boş hap (B-01, Figma 248:19868..248:19924).
        (Phase::Closed | Phase::Hover, None) if c.content.is_none() => {
            paint_idle_pill(p, c);
        }
        (Phase::Closed | Phase::Hover, None) => {}
        (_, _) => generic(p, c),
    }
}

/// Boşta kapalı/hover hapı: saat, tarih, pil yüzdesi veya boş hap (B-01; Figma `248:19868`..`248:19924`).
fn paint_idle_pill(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let r = c.shape.rect;
    if let Some(pose) = c.mascot
        && !c.in_flight
    {
        let at = c.at(panel::mascot(r.w, r.h));
        crate::firefly::paint_mascot(p, c.look, at, pose);
    }
    let dots_pad =
        panel::privacy_dots_rect(r.w, r.h, false, c.privacy).map_or(0.0, |d| r.w - d.x + 8.0);
    let align = if c.mascot.is_some() {
        Align::End
    } else if dots_pad > 0.0 {
        Align::Start
    } else {
        Align::Center
    };
    let text_rect = match (c.mascot, dots_pad > 0.0) {
        (Some(_), true) => RectDip::new(r.x + 44.0, r.y, (r.w - 44.0 - dots_pad).max(0.0), r.h),
        (Some(_), false) => RectDip::new(r.x, r.y, r.w - panel::MASCOT_PAD, r.h),
        (None, true) => RectDip::new(
            r.x + panel::MASCOT_PAD,
            r.y,
            (r.w - panel::MASCOT_PAD - dots_pad).max(0.0),
            r.h,
        ),
        (None, false) => r,
    };
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    match c.idle_content {
        IdleContent::Clock => {
            p.text(
                &clock_text(),
                text_rect,
                style(tokens::r#type::TYPE_13, 600, primary, align),
            );
        }
        IdleContent::Date => {
            let text = c.texts.idle.date(ng_platform::clock::now());
            p.text(
                &text,
                text_rect,
                style(tokens::r#type::TYPE_13, 600, primary, align),
            );
        }
        IdleContent::Battery => paint_battery_pill(p, c, dots_pad),
        IdleContent::Empty => {}
    }
}

/// Figma `Bileşen/Pil` (`I248:19903;24:117`): yüzde metni + 24×12 pil gövdesi.
fn paint_battery_pill(p: &mut Painter<'_>, c: &Ctx<'_>, dots_pad: f32) {
    let r = c.shape.rect;
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let size = tokens::r#type::TYPE_12;
    let Some(pct) = c.battery.percent else {
        let (rect, align) = match (c.mascot, dots_pad > 0.0) {
            (Some(_), true) => (
                RectDip::new(r.x + 44.0, r.y, (r.w - 44.0 - dots_pad).max(0.0), r.h),
                Align::End,
            ),
            (Some(_), false) => (
                RectDip::new(r.x, r.y, r.w - panel::MASCOT_PAD, r.h),
                Align::End,
            ),
            (None, true) => (
                RectDip::new(
                    r.x + panel::MASCOT_PAD,
                    r.y,
                    (r.w - panel::MASCOT_PAD - dots_pad).max(0.0),
                    r.h,
                ),
                Align::Start,
            ),
            (None, false) => (r, Align::Center),
        };
        p.text("\u{2014}", rect, style(size, 400, secondary, align));
        return;
    };
    let label = c.texts.idle.battery(pct);
    let text_w = p.text_width(&label, size, 400).ceil();
    let gap = 6.0;
    let icon_w = 24.0;
    let icon_h = 12.0;
    let total_w = text_w + gap + icon_w;
    let start_x = match (c.mascot, dots_pad > 0.0) {
        (Some(_), true) => r.right() - dots_pad - total_w,
        (Some(_), false) => r.right() - panel::MASCOT_PAD - total_w,
        (None, true) => r.x + panel::MASCOT_PAD,
        (None, false) => r.x + (r.w - total_w) / 2.0,
    };
    let text_y = r.y + (r.h - 16.0) / 2.0;
    p.text(
        &label,
        RectDip::new(start_x, text_y, text_w + 1.0, 16.0),
        style(size, 400, secondary, Align::Start),
    );
    let ix = start_x + text_w + gap;
    let iy = r.y + (r.h - icon_h) / 2.0;
    let level_color = if c.battery.charging {
        c.c(tokens::color::SUCCESS)
    } else if pct <= 15 {
        c.c(tokens::color::DANGER)
    } else {
        c.c(tokens::color::TEXT_PRIMARY)
    };
    battery_gauge(p, ix, iy, pct, level_color, secondary);
}

/// Figma `Bileşen/Pil` gövdesi (24×12): çerçeve, uç ve yüzdeye göre dolgu.
pub(crate) fn battery_gauge(
    p: &mut Painter<'_>,
    ix: f32,
    iy: f32,
    pct: u8,
    level_color: Color,
    outline: Color,
) {
    p.stroke_shape(rounded(RectDip::new(ix, iy, 21.0, 12.0), 3.5), outline, 1.0);
    p.fill_shape(
        rounded(RectDip::new(ix + 22.0, iy + 4.0, 2.0, 4.0), 1.0),
        outline,
    );
    let level_w = (17.0 * f32::from(pct.min(100)) / 100.0)
        .round()
        .clamp(0.0, 17.0);
    if level_w > 0.0 {
        p.fill_shape(
            rounded(RectDip::new(ix + 2.0, iy + 2.0, level_w, 8.0), 2.0),
            level_color,
        );
    }
}

/// Kısa genişlemedeki sağ pil rozeti (Figma `Bileşen/Pil`, `248:20573`): yüzde metni, 24×12
/// gövde ve şarjdaysa şimşek. Sağ kenar `right`, dikey orta `cy` (ikisi de mutlak); sol kenarı döner.
pub(crate) fn draw_battery_badge(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    right: f32,
    cy: f32,
    pct: u8,
    charging: bool,
) -> f32 {
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let (text_color, level_color) = if charging {
        let s = c.c(tokens::color::SUCCESS);
        (s, s)
    } else if pct <= 10 {
        let d = c.c(tokens::color::DANGER);
        (d, d)
    } else if pct <= 20 {
        let w = c.c(tokens::color::WARNING);
        (w, w)
    } else {
        (secondary, c.c(tokens::color::TEXT_PRIMARY))
    };
    let size = tokens::r#type::TYPE_12;
    let label = c.texts.idle.battery(pct);
    let text_w = p.text_width(&label, size, 400).ceil();
    let gap = 6.0;
    let bolt = if charging { 14.0 + gap } else { 0.0 };
    let left = right - bolt - 24.0 - gap - text_w;
    p.text(
        &label,
        RectDip::new(left, cy - 8.0, text_w + 1.0, 16.0),
        style(size, 400, text_color, Align::Start),
    );
    battery_gauge(
        p,
        left + text_w + gap,
        cy - 6.0,
        pct,
        level_color,
        secondary,
    );
    if charging {
        p.icon(
            Icon::Sarj,
            RectDip::new(right - 14.0, cy - 7.0, 14.0, 14.0),
            c.c(tokens::color::SUCCESS),
        );
    }
    left
}

/// Medya dışı modüllerin (adım 3 deseni) metni: kısa genişlemede ana metin, açıkta iki satır.
fn generic(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let Some(v) = c.content else { return };
    let pad = tokens::shape::PAD_X.at(c.look);
    let r = c.shape.rect;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    match c.phase {
        Phase::Short if v.capture_toast().is_some() => {
            if let Some(t) = v.capture_toast() {
                tools::paint_toast(p, c, t);
            }
        }
        Phase::Short if v.app_notice().is_some() => {
            if let Some(n) = v.app_notice() {
                notify::paint_toast(p, c, n);
            }
        }
        Phase::Short if v.icon == system::ID => {
            if let Some(n) = v.system() {
                system::paint(p, c, n);
            }
        }
        Phase::Short if v.icon == update::NOTICE => notice(p, c, v),
        Phase::Short if v.icon == focus::ID => {
            p.icon(
                Icon::Odak,
                c.at(RectDip::new(16.0, (r.h - 20.0) / 2.0, 20.0, 20.0)),
                primary,
            );
            p.text(
                &v.primary,
                c.at(RectDip::new(
                    46.0,
                    (r.h - 18.0) / 2.0,
                    r.w - 46.0 - pad,
                    18.0,
                )),
                style(tokens::r#type::TYPE_13, 600, primary, Align::Start),
            );
        }
        Phase::Short => p.text(
            &v.primary,
            RectDip::new(r.x + pad, r.y, r.w - 2.0 * pad, r.h),
            style(tokens::r#type::TYPE_13, 600, primary, Align::Center),
        ),
        Phase::Open => {
            p.text(
                &v.primary,
                RectDip::new(r.x + pad, r.y + pad, r.w - 2.0 * pad, 22.0),
                style(tokens::r#type::TYPE_15, 600, primary, Align::Start),
            );
            p.text(
                &v.secondary,
                RectDip::new(r.x + pad, r.y + pad + 22.0, r.w - 2.0 * pad, 20.0),
                style(
                    tokens::r#type::TYPE_13,
                    400,
                    c.c(tokens::color::TEXT_SECONDARY),
                    Align::Start,
                ),
            );
        }
        Phase::Closed | Phase::Hover => {}
    }
}

/// Modül sekmeleri: dokuzu da çizilir; gösterilen modülün sekmesi birincil renkte,
/// diğerleri (henüz olmayanlar dahil) soluk (kullanıcı kararı 2026-11-29).
fn tabs(p: &mut Painter<'_>, c: &Ctx<'_>) {
    const ICONS: [Icon; panel::TAB_COUNT] = [
        Icon::Muzik,
        Icon::Zamanlayici,
        Icon::Takvim,
        Icon::Raf,
        Icon::Grafik,
        Icon::Hava,
        Icon::Araclar,
        Icon::Agent,
        Icon::Zil,
    ];
    let shown = panel::tab_of(c.content);
    // Tasarım v2: seçili sekmenin arkasında hap yok; seçili ikon birincil renkte.
    for (i, icon) in ICONS.iter().enumerate() {
        let color = if i == shown {
            c.c(tokens::color::TEXT_PRIMARY)
        } else {
            // Figma 04: etkin olmayan sekme `color/text-secondary` %74.
            let s = c.c(tokens::color::TEXT_SECONDARY);
            Color {
                a: s.a * TAB_IDLE_ALPHA,
                ..s
            }
        };
        p.icon(*icon, c.at(panel::tab_icon(i)), color);
    }
}

fn empty(p: &mut Painter<'_>, c: &Ctx<'_>) {
    p.icon(
        Icon::Muzik,
        c.at(panel::empty_icon()),
        c.c(tokens::color::TEXT_SECONDARY),
    );
    p.text(
        &c.texts.empty_title,
        c.at(panel::empty_title()),
        style(
            tokens::r#type::TYPE_15,
            600,
            c.c(tokens::color::TEXT_PRIMARY),
            Align::Center,
        ),
    );
    p.text(
        &c.texts.empty_body,
        c.at(panel::empty_body()),
        style(
            tokens::r#type::TYPE_12,
            400,
            c.c(tokens::color::TEXT_SECONDARY),
            Align::Center,
        ),
    );
}

fn player_name<'a>(c: &'a Ctx<'_>, m: &'a MediaDetail) -> &'a str {
    if m.player.is_empty() {
        &c.texts.unknown_player
    } else {
        &m.player
    }
}

fn open_media(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState, m: &MediaDetail) {
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let raised = c.c(tokens::color::SURFACE_RAISED);
    cover(p, c, c.at(panel::cover()));
    let title = if v.primary.is_empty() {
        &c.texts.unknown_title
    } else {
        &v.primary
    };
    p.text(
        title,
        c.at(panel::title()),
        style(tokens::r#type::TYPE_15, 600, primary, Align::Start),
    );
    let player = player_name(c, m);
    let sub = if m.artist.is_empty() {
        player.to_owned()
    } else {
        format!("{} · {player}", m.artist)
    };
    p.text(
        &sub,
        c.at(panel::subtitle()),
        style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
    );

    volume_handle(p, c);
    progress_row(p, c, v, m, 0.0);
    controls_row(p, c, m, 0.0);

    // Oynatıcı seçici (M-05; Figma 44:1138).
    if let Some(n) = selector_rows(c.content, c.ui) {
        p.fill_shape(rounded(c.at(panel::list(n)), 14.0), raised);
        for (i, s) in m.sessions.iter().take(n).enumerate() {
            let row = c.at(panel::row(i));
            if s.active {
                p.fill_shape(rounded(row, 10.0), c.c(tokens::color::SURFACE_PRESSED));
            } else if c.ui.hover == Hit::Row(i) {
                p.fill_shape(
                    rounded(row, 10.0),
                    Color {
                        a: HOVER_ALPHA,
                        ..primary
                    },
                );
            }
            match c.icon(s) {
                Some(img) => p.image(img, rounded(c.at(panel::row_icon(i)), 5.0)),
                None => {
                    let lower = s.app.to_lowercase();
                    let icon = if BROWSERS.iter().any(|b| lower.contains(b)) {
                        Icon::Dunya
                    } else {
                        Icon::Muzik
                    };
                    p.icon(icon, c.at(panel::row_icon(i)), primary);
                }
            }
            let app = if s.app.is_empty() {
                &c.texts.unknown_player
            } else {
                &s.app
            };
            p.text(
                app,
                c.at(panel::row_title(i)),
                style(tokens::r#type::TYPE_13, 400, primary, Align::Start),
            );
            let state = if s.playing {
                &c.texts.playing
            } else {
                &c.texts.paused
            };
            let title = if s.title.is_empty() {
                &c.texts.unknown_title
            } else {
                &s.title
            };
            p.text(
                &format!("{title} · {state}"),
                c.at(panel::row_sub(i)),
                style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
            );
            if s.active {
                p.text(
                    &c.texts.active,
                    c.at(panel::row_right(i)),
                    style(tokens::r#type::TYPE_12, 400, secondary, Align::End),
                );
            }
        }
    }
}

/// Ses düğmesi (Figma `268:32503`).
fn volume_handle(p: &mut Painter<'_>, c: &Ctx<'_>) {
    crate::volume::paint_handle(
        p,
        c.look,
        c.at(panel::volume_handle(c.shape.rect.h)),
        c.volume,
        c.ui.volume || c.ui.hover == Hit::Volume,
    );
}

/// İlerleme satırı ve süreler (M-04); `dy` söz görünümündeki kayma.
fn progress_row(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState, m: &MediaDetail, dy: f32) {
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let at = |b: RectDip| c.at(panel::down(b, dy));
    let time = style(tokens::r#type::TYPE_11, 500, secondary, Align::Start);
    if let Some(pr) = v.progress {
        let ratio = c.ui.drag.unwrap_or_else(|| pr.ratio_at(c.now));
        let pos = pr.duration.mul_f32(ratio.clamp(0.0, 1.0));
        p.text(&panel::clock(pos), at(panel::time_left()), time);
        p.text(
            &panel::clock(pr.duration),
            at(panel::time_right()),
            TextStyle {
                align: Align::End,
                ..time
            },
        );
        let active = c.ui.drag.is_some() || matches!(c.ui.hover, Hit::Progress(_));
        if active && m.can_seek {
            let t = at(panel::track_active());
            let fill_w = t.w * ratio;
            if c.wave_progress {
                // Durgun dalga: çalınan kısım sinüs, kalan kısım düz iz.
                p.fill_shape(
                    rounded(
                        RectDip::new(t.x + fill_w, t.y, (t.w - fill_w).max(0.0), t.h),
                        t.h / 2.0,
                    ),
                    c.c(tokens::color::TRACK),
                );
                let w = ng_render::ProgressWave::DEFAULT;
                p.sine(
                    t.x,
                    t.x + fill_w,
                    t.y + t.h / 2.0,
                    w.amplitude,
                    w.wavelength,
                    0.0,
                    primary,
                    w.stroke,
                );
            } else {
                p.fill_shape(rounded(t, t.h / 2.0), c.c(tokens::color::TRACK));
                if fill_w > 0.0 {
                    p.fill_shape(
                        rounded(RectDip::new(t.x, t.y, fill_w, t.h), t.h / 2.0),
                        primary,
                    );
                }
            }
            let (kw, kh) = panel::KNOB;
            let cx = t.x + fill_w;
            let cy = t.y + t.h / 2.0;
            p.fill_shape(
                rounded(RectDip::new(cx - kw / 2.0, cy - kh / 2.0, kw, kh), kh / 2.0),
                primary,
            );
            if c.ui.drag.is_some() {
                let (bw, bh) = panel::BUBBLE;
                let b = RectDip::new(cx - bw / 2.0, t.y - 27.0, bw, bh);
                // Baloncuk ses dalgasıyla aynı renkte (albüm rengi; kullanıcı isteği
                // 2026-11-29), yazı arka plana göre siyah ya da beyaz.
                let bg = wave_color(c.look, v);
                p.fill_shape(rounded(b, 10.0), bg);
                p.text(
                    &panel::clock(pos),
                    b,
                    style(tokens::r#type::TYPE_11, 500, on_color(bg), Align::Center),
                );
            }
            return;
        }
    }
    // Dinlenmede düz biçimde iz çizilir, dolgu compositor süsüdür (`decor`). Dalgalı
    // biçimde iz de süstür: sol kenarı dolgunun ucunu izler. İlerleme yoksa iz burada.
    if !c.wave_progress || v.progress.is_none() {
        let t = at(panel::track());
        p.fill_shape(rounded(t, t.h / 2.0), c.c(tokens::color::TRACK));
    }
}

/// Oynatıcı çipi (M-05) ve kontroller (M-02); `dy` söz görünümündeki kayma.
fn controls_row(p: &mut Painter<'_>, c: &Ctx<'_>, m: &MediaDetail, dy: f32) {
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let disabled = c.c(tokens::color::TEXT_DISABLED);
    let at = |b: RectDip| c.at(panel::down(b, dy));
    let player = player_name(c, m);
    let raised = c.c(tokens::color::SURFACE_RAISED);
    let chip = at(panel::chip());
    p.fill_shape(rounded(chip, 10.0), raised);
    if c.ui.hover == Hit::Chip || c.ui.selector {
        p.fill_shape(rounded(chip, 10.0), hover_layer(primary));
    }
    let tile = at(panel::chip_tile());
    // Uygulama ikonu (kullanıcı isteği 2026-11-29); yoksa Figma'daki harf kutusu.
    match m.sessions.iter().find(|s| s.active).and_then(|s| c.icon(s)) {
        Some(img) => p.image(img, rounded(tile, 5.0)),
        None => {
            p.fill_shape(rounded(tile, 5.0), APP_TILE);
            let letter: String = player
                .chars()
                .next()
                .map(|ch| ch.to_uppercase().collect())
                .unwrap_or_default();
            p.text(
                &letter,
                tile,
                style(
                    tokens::r#type::TYPE_11,
                    500,
                    Color::rgba(1.0, 1.0, 1.0, 1.0),
                    Align::Center,
                ),
            );
        }
    }
    p.icon(Icon::Asagi, at(panel::chip_arrow()), primary);

    let playing = m.status == PlayStatus::Playing;
    for (b, icon, enabled, hit) in [
        (panel::prev(), Icon::Onceki, m.can_prev, Hit::Prev),
        (
            panel::toggle(),
            if playing { Icon::Duraklat } else { Icon::Oynat },
            m.can_toggle,
            Hit::Toggle,
        ),
        (panel::next(), Icon::Sonraki, m.can_next, Hit::Next),
        (panel::lyrics(), Icon::Soz, true, Hit::Lyrics),
    ] {
        let b = at(b);
        let circle = rounded(b, b.w / 2.0);
        // Tasarım v2: oynat/duraklat düğmesinin arkasında daire yok (yalnızca hover katmanı).
        if enabled && c.ui.hover == hit {
            p.fill_shape(circle, hover_layer(primary));
        }
        p.icon(
            icon,
            panel::icon_in(b),
            if enabled { primary } else { disabled },
        );
    }
}

/// Figma "Durum katmanı": `color/text-primary`, görünür opaklık %8.
pub(crate) fn hover_layer(primary: Color) -> Color {
    Color {
        a: HOVER_ALPHA,
        ..primary
    }
}

/// Söz görünümü (Figma `44:1286`, `44:1409`, 08 `70:811`). Satırlar kayan katmandadır
/// ([`lyric_lines`]); burada başlık, durum metinleri, kaynak yazısı ve kontroller var.
fn open_lyrics(
    p: &mut Painter<'_>,
    c: &Ctx<'_>,
    v: &ViewState,
    m: &MediaDetail,
    l: LyricsPane<'_>,
) {
    use panel::LyricsLayout as L;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let disabled = c.c(tokens::color::TEXT_DISABLED);
    let popout = l.layout == L::Lines;
    volume_handle(p, c);
    cover(p, c, c.at(panel::lyr_cover()));
    let title = if v.primary.is_empty() {
        &c.texts.unknown_title
    } else {
        &v.primary
    };
    p.text(
        title,
        c.at(panel::lyr_title(popout)),
        style(tokens::r#type::TYPE_15, 600, primary, Align::Start),
    );
    let player = player_name(c, m);
    let sub = if m.artist.is_empty() {
        player.to_owned()
    } else {
        format!("{} · {player}", m.artist)
    };
    p.text(
        &sub,
        c.at(panel::lyr_subtitle(popout)),
        style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
    );
    match l.layout {
        L::Lines => {
            // "Pencereye al" (M-07): dolgulu düğme.
            let b = c.at(panel::popout());
            let circle = rounded(b, b.w / 2.0);
            p.fill_shape(circle, c.c(tokens::color::SURFACE_RAISED));
            if c.ui.hover == Hit::PopOut {
                p.fill_shape(circle, hover_layer(primary));
            }
            p.icon(Icon::PencereyeAl, panel::icon_in(b), primary);
            p.text(
                &c.texts.lyrics_source,
                c.at(panel::source()),
                style(tokens::r#type::TYPE_11, 400, disabled, Align::Center),
            );
            if l.unsynced(progress_of(c), c.now) {
                sync_button(
                    p,
                    c.look,
                    c.at(panel::sync_button()),
                    &c.texts.lyrics_sync,
                    c.ui.hover == Hit::Sync,
                );
            }
            progress_row(p, c, v, m, 112.0);
            controls_row(p, c, m, 112.0);
        }
        L::Status => {
            let (icon, text) = match l.state {
                Some(LyricsState::Instrumental) => (Icon::Muzik, &c.texts.lyrics_instrumental),
                Some(LyricsState::NotFound) => (Icon::Soz, &c.texts.lyrics_not_found),
                _ => (Icon::Soz, &c.texts.lyrics_loading),
            };
            p.icon(icon, c.at(panel::status_icon()), secondary);
            p.text(
                text,
                c.at(panel::status_title()),
                style(tokens::r#type::TYPE_13, 600, secondary, Align::Center),
            );
            p.text(
                &c.texts.lyrics_not_found_source,
                c.at(panel::status_body()),
                style(tokens::r#type::TYPE_12, 400, disabled, Align::Center),
            );
            controls_row(p, c, m, 42.0);
        }
        L::Error => {
            p.icon(
                Icon::WifiKapali,
                c.at(panel::error_icon()),
                c.c(tokens::color::WARNING),
            );
            p.text(
                &c.texts.lyrics_error_title,
                c.at(panel::error_title()),
                style(tokens::r#type::TYPE_15, 600, primary, Align::Center),
            );
            let body = match l.state {
                Some(LyricsState::Failed {
                    retry_in: Some(d), ..
                }) => {
                    let secs = d.as_secs_f32().ceil().max(1.0) as u64;
                    let (a, b) = &c.texts.lyrics_error_auto;
                    format!("{a}{secs}{b}")
                }
                _ => c.texts.lyrics_error_manual.clone(),
            };
            p.text_wrapped(
                &body,
                c.at(panel::error_body()),
                style(tokens::r#type::TYPE_12, 400, secondary, Align::Center),
            );
            // "Tekrar dene": Figma "Bileşen/Düğme" İkincil.
            let b = rounded(c.at(panel::retry()), 10.0);
            p.fill_shape(b, c.c(tokens::color::SURFACE_RAISED));
            p.stroke_shape(b, c.c(tokens::color::STROKE), 1.0);
            if c.ui.hover == Hit::Retry {
                p.fill_shape(b, hover_layer(primary));
            }
            p.icon(Icon::Yenile, c.at(panel::retry_icon()), primary);
            p.text(
                &c.texts.lyrics_retry,
                c.at(panel::retry_text()),
                style(tokens::r#type::TYPE_13, 600, primary, Align::Start),
            );
        }
    }
}

/// "Senkronize et" dolgusunun opaklığı. Yüksek Kontrast ve Material You'da tamdır: yarı
/// saydam dolguda Material You yazı karşıtlığı 4,5:1'in altında kalıyordu (kullanıcı
/// kararı 2026-12-05).
fn sync_alpha(theme: ng_theme::Theme) -> f32 {
    match theme {
        ng_theme::Theme::YuksekKontrast | ng_theme::Theme::MaterialYou => 1.0,
        _ => SYNC_ALPHA,
    }
}

/// "Senkronize et" düğmesi (M-06; Figma `295:31911`): yarı saydam vurgu dolgusu
/// ([`sync_alpha`]). Notch ve süzülen pencere ortak.
pub(crate) fn sync_button(p: &mut Painter<'_>, look: Look, b: RectDip, text: &str, hover: bool) {
    let on = look.on_accent();
    let accent = look.accent();
    let alpha = sync_alpha(look.theme);
    let b = rounded(b, SYNC_RADIUS);
    p.fill_shape(
        b,
        Color {
            a: accent.a * alpha,
            ..accent
        },
    );
    if hover {
        p.fill_shape(b, hover_layer(on));
    }
    p.text(
        text,
        b.rect,
        style(tokens::r#type::TYPE_11, 600, on, Align::Center),
    );
}

/// Güncelleme bildirimi (S-09; Figma `250:137810`): logo, ileti, "Yeniden başlat".
fn notice(p: &mut Painter<'_>, c: &Ctx<'_>, v: &ViewState) {
    let width = |s: &str| p.text_width(s, tokens::r#type::TYPE_13, 600);
    let n = update::notice(width(&v.primary), width(&v.secondary));
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    firefly::paint_logo(p, c.look, c.at(n.logo));
    p.text(
        &v.primary,
        c.at(n.text),
        style(tokens::r#type::TYPE_13, 600, primary, Align::Start),
    );
    // Birincil düğme: vurgu dolgusu.
    let b = rounded(c.at(n.button), update::BUTTON_RADIUS);
    let on = c.look.on_accent();
    p.fill_shape(b, c.look.accent());
    if c.ui.hover == Hit::Notice {
        p.fill_shape(b, hover_layer(on));
    }
    p.text(
        &v.secondary,
        c.at(n.button),
        style(tokens::r#type::TYPE_13, 600, on, Align::Center),
    );
}

/// Söz satırlarının katmanı: görünen alan (gövdeye göre DIP) ve kimliği. Yalnızca açık
/// panelin söz görünümünde, satır varken.
pub(crate) fn layer(c: &Ctx<'_>) -> Option<(RectDip, LayerKey)> {
    if c.phase != Phase::Open {
        return None;
    }
    let l = c.lyrics?;
    if l.layout != panel::LyricsLayout::Lines {
        return None;
    }
    let rect = c.at(panel::lines_area());
    Some((
        rect,
        layer_key(l.state, l.scroll, progress_of(c), c.now, rect),
    ))
}

/// Söz durumundan katman kimliği (notch ve süzülen pencere ortak).
pub(crate) fn layer_key(
    state: Option<&LyricsState>,
    scroll: Scroll,
    progress: Option<ng_core::Progress>,
    now: Instant,
    rect: RectDip,
) -> LayerKey {
    let (lines, active) = match state {
        Some(LyricsState::Synced(l)) => (
            std::sync::Arc::as_ptr(l).cast::<u8>() as usize,
            active_line(progress, now, l),
        ),
        Some(LyricsState::Plain(l)) => (std::sync::Arc::as_ptr(l).cast::<u8>() as usize, -1),
        _ => (0, -1),
    };
    LayerKey {
        lines,
        active,
        unsynced: scroll.unsynced(state, active),
        pos: scroll.position(state, active),
        rect,
    }
}

fn progress_of(c: &Ctx<'_>) -> Option<ng_core::Progress> {
    c.content.and_then(|v| v.progress)
}

/// Şu anki etkin satır (`-1`: ilk satırdan önce ya da ilerleme yok).
pub(crate) fn active_line(
    progress: Option<ng_core::Progress>,
    now: Instant,
    lines: &[LyricLine],
) -> i64 {
    progress
        .and_then(|pr| LyricLine::active(lines, pr.position_at(now)))
        .map_or(-1, |i| i as i64)
}

/// Katmanın içi (katman koordinatları: görünen alan `(0, 0)`'dan). `slide`: içeriğin
/// başlayacağı kayma; o kadar taşan satırlar da çizilir.
/// Etkin satır Tip/15 `text-primary`, komşular `text-secondary`, uzaklar `text-disabled`
/// (Figma `44:1286` açıklaması). Boş satır (ara) küçük bir nota olarak çizilir.
pub(crate) fn lyric_lines(p: &mut Painter<'_>, c: &Ctx<'_>, slide: f32) {
    let Some(l) = c.lyrics else { return };
    let RectDip { w, h: area_h, .. } = panel::lines_area();
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let disabled = c.c(tokens::color::TEXT_DISABLED);
    let center = |k: i64| panel::LINE_ACTIVE_Y + k as f32 * panel::LINE_STEP;
    let row = |p: &mut Painter<'_>, text: &str, k: i64, active: bool, color: Color| {
        let (size, weight, h) = if active {
            (tokens::r#type::TYPE_15, 600, 20.0)
        } else {
            (tokens::r#type::TYPE_13, 400, 18.0)
        };
        let cy = center(k);
        if text.is_empty() {
            let s = 14.0;
            p.icon(
                Icon::Muzik,
                RectDip::new((w - s) / 2.0, cy - s / 2.0, s, s),
                color,
            );
        } else {
            p.text(
                text,
                RectDip::new(0.0, cy - h / 2.0, w, h),
                style(size, weight, color, Align::Center),
            );
        }
    };
    // Görünen alana ve taşmaya değen satırlar (ortadaki satıra göre).
    let (top, bottom) = (-slide.max(0.0) - 10.0, area_h - slide.min(0.0) + 10.0);
    let visible = ((top - panel::LINE_ACTIVE_Y) / panel::LINE_STEP).ceil() as i64
        ..=((bottom - panel::LINE_ACTIVE_Y) / panel::LINE_STEP).floor() as i64;
    match l.state {
        Some(LyricsState::Synced(lines)) => {
            let a = active_line(progress_of(c), c.now, lines);
            let pos = l.scroll.position(l.state, a);
            if a < 0 {
                row(p, "", a - pos, true, disabled);
            }
            let unsynced = l.scroll.unsynced(l.state, a);
            for k in visible.clone() {
                if unsynced && k >= i64::from(panel::SYNC_ROW) {
                    break;
                }
                let idx = pos + k;
                let Some(line) = usize::try_from(idx).ok().and_then(|i| lines.get(i)) else {
                    continue;
                };
                // Gezerken etkin satır nerede görünüyorsa orada vurgulu kalır.
                let color = match k.abs() {
                    _ if idx == a => primary,
                    0 | 1 => secondary,
                    _ => disabled,
                };
                row(p, &line.text, k, idx == a, color);
            }
        }
        Some(LyricsState::Plain(lines)) => {
            let top = l.scroll.position(l.state, -1);
            for k in visible.clone() {
                let idx = top + k + (panel::LINE_ROWS / 2) as i64;
                if let Some(line) = usize::try_from(idx).ok().and_then(|i| lines.get(i)) {
                    row(p, line, k, false, secondary);
                }
            }
        }
        // Yükleniyor: satır alanının ortasında soluk yazı.
        None | Some(LyricsState::Loading) => {
            row(p, &c.texts.lyrics_loading, 0, false, disabled);
        }
        _ => {}
    }
}

/// Ortak öğe geçişinde bir sahnenin öğesi (ADR 0010 eki 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Elem {
    /// Medya dışı içerik ya da kısa genişleme: bütün gövde.
    Body,
    /// Pomodoro panelinin sekmeler altı.
    Panel,
    Cover,
    Title,
    Subtitle,
    Wave,
    Tabs,
    Progress,
    Chip,
    Prev,
    Toggle,
    Next,
    LyricsBtn,
    PopOut,
    Lines,
    Source,
    Status,
    Empty,
    Selector,
    Handle,
}

impl Elem {
    /// Biçimi sahneden sahneye değişen (metin) öğeler kayarken birbirine geçer; diğerleri
    /// olduğu gibi kayar ve ölçeklenir.
    fn morphs(self) -> bool {
        matches!(
            self,
            Elem::Body
                | Elem::Panel
                | Elem::Title
                | Elem::Subtitle
                | Elem::Lines
                | Elem::Source
                | Elem::Status
                | Elem::Empty
                | Elem::Selector
        )
    }
}

/// Dans eden Işıl'ın kutusu: dalganın solunda başlar, dikeyde ortalanır (24×22).
fn dancer_rect(wave: RectDip, h: f32) -> RectDip {
    RectDip::new(wave.x, (h - 22.0) / 2.0, 24.0, 22.0)
}

/// Bir görünümün sahnesi: öğeler ve pencereye göre dikdörtgenleri (`panel.rs` ölçüleri).
pub(crate) fn scene(c: &Ctx<'_>) -> Vec<(Elem, RectDip)> {
    use panel::LyricsLayout as L;
    let r = RectDip::new;
    if c.content.is_some_and(|v| v.pomodoro().is_some()) {
        return match c.phase {
            Phase::Open => vec![
                (Elem::Tabs, c.at(tabs_rect())),
                (Elem::Panel, c.at(pomodoro::body(c.shape.rect.h))),
            ],
            _ => vec![(Elem::Body, c.shape.rect)],
        };
    }
    let Some((_, m)) = c.media() else {
        return match (c.phase, c.content) {
            (Phase::Open, None) => vec![
                (Elem::Tabs, c.at(tabs_rect())),
                (Elem::Empty, c.at(r(20.0, 56.0, 360.0, 96.0))),
            ],
            (Phase::Closed | Phase::Hover, None) if c.content.is_none() => {
                let r = c.shape.rect;
                if c.idle_content == IdleContent::Empty {
                    Vec::new()
                } else {
                    match c.mascot {
                        // İçerik Işıl'ın sağında; Işıl öğe değil, yerleşince çizilir.
                        Some(_) => {
                            let left = panel::MASCOT_PAD + 24.0;
                            vec![(Elem::Title, c.at(RectDip::new(left, 0.0, r.w - left, r.h)))]
                        }
                        None => vec![(Elem::Title, r)],
                    }
                }
            }
            (Phase::Closed | Phase::Hover, None) => Vec::new(),
            _ => vec![(Elem::Body, c.shape.rect)],
        };
    };
    match c.phase {
        Phase::Closed => vec![
            (
                Elem::Cover,
                c.at(panel::closed_cover(c.shape.rect.w, c.shape.rect.h)),
            ),
            (
                Elem::Title,
                c.at(panel::closed_title(c.shape.rect.w, c.shape.rect.h)),
            ),
            (
                Elem::Wave,
                c.at(panel::closed_wave(c.shape.rect.w, c.shape.rect.h)),
            ),
        ],
        Phase::Hover => vec![
            (
                Elem::Cover,
                c.at(panel::hover_cover(c.shape.rect.w, c.shape.rect.h)),
            ),
            (
                Elem::Title,
                c.at(panel::hover_title(c.shape.rect.w, c.shape.rect.h)),
            ),
            (
                Elem::Wave,
                c.at(panel::hover_wave(c.shape.rect.w, c.shape.rect.h)),
            ),
        ],
        Phase::Short => vec![(Elem::Body, c.shape.rect)],
        Phase::Open => {
            let mut v = vec![
                (Elem::Tabs, c.at(tabs_rect())),
                (Elem::Handle, c.at(panel::volume_handle(c.shape.rect.h))),
            ];
            let controls = |v: &mut Vec<(Elem, RectDip)>, dy: f32| {
                let at = |b: RectDip| c.at(panel::down(b, dy));
                v.push((Elem::Chip, at(panel::chip())));
                v.push((Elem::Prev, at(panel::prev())));
                v.push((Elem::Toggle, at(panel::toggle())));
                v.push((Elem::Next, at(panel::next())));
                v.push((Elem::LyricsBtn, at(panel::lyrics())));
            };
            let progress = |dy: f32| c.at(r(20.0, 128.0 + dy, 360.0, 28.0));
            match c.lyrics.map(|l| l.layout) {
                None => {
                    v.push((Elem::Cover, c.at(panel::cover())));
                    v.push((Elem::Title, c.at(panel::title())));
                    v.push((Elem::Subtitle, c.at(panel::subtitle())));
                    v.push((Elem::Wave, c.at(panel::wave())));
                    v.push((Elem::Progress, progress(0.0)));
                    controls(&mut v, 0.0);
                    if let Some(n) = selector_rows(c.content, c.ui) {
                        v.push((Elem::Selector, c.at(panel::list(n))));
                    }
                }
                Some(layout) => {
                    let popout = layout == L::Lines;
                    v.push((Elem::Cover, c.at(panel::lyr_cover())));
                    v.push((Elem::Title, c.at(panel::lyr_title(popout))));
                    v.push((Elem::Subtitle, c.at(panel::lyr_subtitle(popout))));
                    match layout {
                        L::Lines => {
                            v.push((Elem::Wave, c.at(panel::lyr_wave(true))));
                            v.push((Elem::PopOut, c.at(panel::popout())));
                            v.push((Elem::Lines, c.at(panel::lines_area())));
                            v.push((Elem::Source, c.at(panel::source())));
                            v.push((Elem::Progress, progress(112.0)));
                            controls(&mut v, 112.0);
                        }
                        L::Status => {
                            v.push((Elem::Wave, c.at(panel::lyr_wave(false))));
                            v.push((Elem::Status, c.at(r(20.0, 108.0, 360.0, 86.0))));
                            controls(&mut v, 42.0);
                        }
                        L::Error => {
                            v.push((Elem::Status, c.at(r(20.0, 108.0, 360.0, 142.0))));
                        }
                    }
                }
            }
            let _ = m;
            v
        }
    }
}

/// Sekme çubuğunun dikdörtgeni (dokuz sekme).
fn tabs_rect() -> RectDip {
    let (a, b) = (panel::tab(0), panel::tab(panel::TAB_COUNT - 1));
    RectDip::new(a.x, a.y, b.right() - a.x, a.h)
}

/// Ortak öğenin kayarak geçebileceği en büyük yatay mesafe (DIP, merkezler arası).
const MAX_SLIDE_X: f32 = 80.0;

/// Yatayda çok yer değiştiren öğe uçmaz (v2: kapak kapalıda sağda, açıkta solda; dalga
/// tersi): eski yerinde söner, yeni yerinde belirir. Uçarken başlığın üstünden geçip
/// birbirine giriyordu (kare kaydı 2026-11-30).
fn jumps(from: RectDip, to: RectDip) -> bool {
    let (a, b) = (from.x + from.w / 2.0, to.x + to.w / 2.0);
    (a - b).abs() > MAX_SLIDE_X
}

/// İki sahneden geçiş öğeleri: ortak öğeler kayar (metinler birbirine geçerek), yeniler
/// belirir, eskiler söner.
///
/// `old`: eski sahne yüzeyindeki yerler; `at`: öğelerin ekranda durduğu yerler (yerleşmiş
/// görünümde `old` ile aynı, yarıda kesilen geçişte [`in_flight`]).
pub(crate) fn transition(
    old: &[(Elem, RectDip)],
    at: &[(Elem, RectDip)],
    new: &[(Elem, RectDip)],
) -> Vec<ng_render::transition::Element> {
    use ng_render::transition::{Element, Role};
    let mut out = Vec::with_capacity(old.len() + new.len());
    let shared = |e: Elem| -> Option<(RectDip, RectDip)> {
        let (from, start) = (rect_of(old, e)?, rect_of(at, e)?);
        new.iter()
            .any(|&(n, to)| n == e && !jumps(start, to))
            .then_some((from, start))
    };
    for &(e, to) in new {
        match shared(e) {
            Some((from, start)) => out.push(Element {
                from,
                start,
                to,
                role: if e.morphs() { Role::Morph } else { Role::Move },
            }),
            None => out.push(Element {
                from: to,
                start: to,
                to,
                role: Role::Enter,
            }),
        }
    }
    for &(e, from) in old {
        if shared(e).is_none() {
            let start = rect_of(at, e).unwrap_or(from);
            out.push(Element {
                from,
                start,
                to: start,
                role: Role::Exit,
            });
        }
    }
    out
}

fn rect_of(scene: &[(Elem, RectDip)], e: Elem) -> Option<RectDip> {
    scene.iter().find(|(o, _)| *o == e).map(|&(_, r)| r)
}

/// Yarıda kesilen geçişte `target` sahnesinin öğelerinin ekranda durduğu yerler: geçişin
/// başladığı yerlerden (`start`) hedefe yayın `k` ilerlemesi kadar. Başta olmayan (beliren)
/// öğe hedef yerindedir.
pub(crate) fn in_flight(
    start: &[(Elem, RectDip)],
    target: &[(Elem, RectDip)],
    k: f32,
) -> Vec<(Elem, RectDip)> {
    let mix = |a: f32, b: f32| a + (b - a) * k;
    target
        .iter()
        .map(|&(e, to)| {
            let from = rect_of(start, e)
                .filter(|&from| !jumps(from, to))
                .unwrap_or(to);
            let at = RectDip::new(
                mix(from.x, to.x),
                mix(from.y, to.y),
                mix(from.w, to.w),
                mix(from.h, to.h),
            );
            (e, at)
        })
        .collect()
}

/// Süsleri (dalga, ilerleme, söz satırları) durgun olarak çizer: geçiş yüzeyinde öğeler
/// yerleşmiş görünümle aynı görünsün.
pub(crate) fn decor_static(p: &mut Painter<'_>, c: &Ctx<'_>) {
    use ng_render::decor::{WAVE_BARS, wave_metrics};
    let (wave, progress) = decor(c);
    if let Some(w) = wave {
        let (bar_w, step) = wave_metrics(w.rect.w);
        for (i, &k) in WAVE_BARS.iter().enumerate() {
            let h = w.rect.h * k;
            let b = RectDip::new(
                w.rect.x + step * i as f32,
                w.rect.y + (w.rect.h - h) / 2.0,
                bar_w,
                h,
            );
            p.fill_shape(rounded(b, bar_w / 2.0), w.color);
        }
    }
    if let Some((s, _)) = progress {
        let t = s.track;
        let fill = t.w * s.ratio.clamp(0.0, 1.0);
        match s.wave {
            Some(wv) => {
                if let Some(rest) = s.rest {
                    p.fill_shape(
                        rounded(
                            RectDip::new(t.x + fill, t.y, (t.w - fill).max(0.0), t.h),
                            t.h / 2.0,
                        ),
                        rest,
                    );
                }
                p.sine(
                    t.x,
                    t.x + fill,
                    t.y + t.h / 2.0,
                    wv.amplitude,
                    wv.wavelength,
                    0.0,
                    s.color,
                    wv.stroke,
                );
            }
            None if fill > 0.0 => {
                p.fill_shape(
                    rounded(RectDip::new(t.x, t.y, fill, t.h), t.h / 2.0),
                    s.color,
                );
            }
            None => {}
        }
    }
    if let Some((rect, _)) = layer(c) {
        p.clipped(rect, |p| lyric_lines(p, c, 0.0));
    }
}

/// Compositor süsleri: ses dalgası (M-03) ve akan ilerleme dolgusu (M-04).
/// İlerleme süsünün kimliği: başlangıç noktası ve iz. Aynıysa compositor animasyonu
/// sürer, yeniden kurulmaz (oran her çizimde `now`'dan hesaplandığı için anahtar değildir).
pub(crate) type ProgressKey = (ng_core::Progress, RectDip);

pub(crate) fn decor(c: &Ctx<'_>) -> (Option<WaveSpec>, Option<(ProgressSpec, ProgressKey)>) {
    let Some((v, m)) = c.media() else {
        return (None, None);
    };
    // Tasarım v2: dalga birincil yazı renginde (albüm rengi zemindedir).
    let accent = c.c(tokens::color::TEXT_PRIMARY);
    let wave = |b: RectDip| WaveSpec {
        rect: c.at(b),
        color: accent,
        live: v.live && c.wave_live,
    };
    let (w, h) = (c.shape.rect.w, c.shape.rect.h);
    match c.phase {
        // Işıl dalganın yerini aldıysa (müzikte dans) dalga çizilmez.
        Phase::Closed => (
            c.dancer.is_none().then(|| wave(panel::closed_wave(w, h))),
            None,
        ),
        Phase::Hover => (
            c.dancer.is_none().then(|| wave(panel::hover_wave(w, h))),
            None,
        ),
        Phase::Open => {
            use panel::LyricsLayout as L;
            let (wave_rect, dy) = match c.lyrics.map(|l| l.layout) {
                None => (Some(panel::wave()), Some(0.0)),
                Some(L::Lines) => (Some(panel::lyr_wave(true)), Some(112.0)),
                Some(L::Status) => (Some(panel::lyr_wave(false)), None),
                Some(L::Error) => (None, None),
            };
            let active =
                c.ui.drag.is_some() || (matches!(c.ui.hover, Hit::Progress(_)) && m.can_seek);
            let progress = v.progress.filter(|_| !active).zip(dy).map(|(pr, dy)| {
                let secs = pr.duration.as_secs_f32();
                let track = c.at(panel::down(panel::track(), dy));
                let spec = ProgressSpec {
                    track,
                    color: c.c(tokens::color::TEXT_PRIMARY),
                    ratio: pr.ratio_at(c.now),
                    per_sec: if secs > 0.0 {
                        pr.rate.max(0.0) / secs
                    } else {
                        0.0
                    },
                    knob: None,
                    wave: c.wave_progress.then_some(ng_render::ProgressWave::DEFAULT),
                    rest: c.wave_progress.then(|| c.c(tokens::color::TRACK)),
                };
                (spec, (pr, track))
            });
            (wave_rect.map(wave), progress)
        }
        Phase::Short => (None, None),
    }
}

/// Ses dalgasının rengi: kapağın baskın rengi, sakinleştirilmiş (doygunluk en fazla
/// [`WAVE_MAX_SATURATION`], açıklık [`WAVE_MIN_LIGHTNESS`]–[`WAVE_MAX_LIGHTNESS`];
/// kullanıcı isteği 2026-11-29: "müziğe göre renk, cırtlak olmasın, varsayılan gri").
/// Renk yoksa `color/text-secondary`; Yüksek Kontrast'ta `color/accent`.
pub(crate) fn wave_color(look: Look, v: &ViewState) -> Color {
    if look.theme == ng_theme::Theme::YuksekKontrast {
        return look.accent();
    }
    match v.accent {
        // Sakin ton (kullanıcı 2026-11-29: "çok cırtlak olmasın"): doygunluk sınırlı,
        // açıklık dar bir aralıkta.
        Some([r, g, b, _]) => {
            let (h, s, l) = hsl(r, g, b);
            let (r, g, b) = rgb(
                h,
                s.min(WAVE_MAX_SATURATION),
                l.clamp(WAVE_MIN_LIGHTNESS, WAVE_MAX_LIGHTNESS),
            );
            Color::rgba(r, g, b, 1.0)
        }
        // Renk yoksa gri (mavi değil).
        None => tokens::color::TEXT_SECONDARY.at(look),
    }
}

/// Dalga renginin en yüksek doygunluğu ve açıklığı (HSL).
pub(crate) const WAVE_MAX_SATURATION: f32 = 0.55;
pub(crate) const WAVE_MAX_LIGHTNESS: f32 = 0.75;

/// Düz renkli bir yüzeyin üstündeki yazı rengi: göreli parlaklığa göre siyah ya da beyaz.
pub(crate) fn on_color(bg: Color) -> Color {
    let lin = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * lin(bg.r) + 0.7152 * lin(bg.g) + 0.0722 * lin(bg.b);
    if l > 0.4 {
        Color::rgba(0.0, 0.0, 0.0, 0.87)
    } else {
        Color::rgba(1.0, 1.0, 1.0, 1.0)
    }
}

/// Dalga renginin en düşük açıklığı (HSL L): koyu kapaklarda da çubuklar seçilsin.
pub(crate) const WAVE_MIN_LIGHTNESS: f32 = 0.6;

fn hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d <= f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s.clamp(0.0, 1.0), l)
}

fn rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

/// Tasarım v2 (X-01): medya varken gövde albüm renginin tonudur. Koyu tonda açıklık 0,13,
/// açık tonda 0,93 (doygunluk ≤ 0,6); saydamlık temanın `color/album-tint` değerinden.
/// Renk yoksa, ayar kapalıysa ya da Yüksek Kontrast'ta yok.
pub(crate) fn album_tint(look: Look, v: Option<&ViewState>, enabled: bool) -> Option<Color> {
    let v = v?;
    v.media()?;
    let [r, g, b, _] = v.accent?;
    if !enabled || look.theme == ng_theme::Theme::YuksekKontrast {
        return None;
    }
    let (h, s, _) = hsl(r, g, b);
    let l = if look.tone == ng_theme::Tone::Acik {
        TINT_LIGHTNESS_LIGHT
    } else {
        TINT_LIGHTNESS
    };
    let (r, g, b) = rgb(h, s.min(TINT_MAX_SATURATION), l);
    // Albüm tonu temanın yüzey rengine karışır (`fx/album-tint-strength`): temalar müzik
    // çalarken de birbirinden ayrışır (kullanıcı kararı 2026-11-30).
    let k = (look.tint() / 100.0).clamp(0.0, 1.0);
    let base = tokens::color::SURFACE.at(look);
    let mix = |surface: f32, album: f32| surface * (1.0 - k) + album * k;
    Some(Color::rgba(
        mix(base.r, r),
        mix(base.g, g),
        mix(base.b, b),
        tokens::color::ALBUM_TINT.at(look).a,
    ))
}

const TINT_MAX_SATURATION: f32 = 0.6;
const TINT_LIGHTNESS: f32 = 0.13;
const TINT_LIGHTNESS_LIGHT: f32 = 0.93;

/// Kenar ışığının rengi: kapaktan baskın renk, yalnızca çalarken; Özelleştirme'deki
/// "Kenar ışığı" açar kapar. "Albüm tonu" ayarından bağımsızdır.
pub(crate) fn glow(look: Look, v: Option<&ViewState>) -> Option<Color> {
    let v = v?;
    let [r, g, b, _] = v.accent?;
    let strength = look.rim_strength();
    (v.live && v.media().is_some() && strength > 0.0).then_some(Color::rgba(r, g, b, strength))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::{Detail, SessionItem};

    /// WCAG karşıtlığı (opak renkler).
    fn contrast(a: Color, b: Color) -> f32 {
        let lum = |c: Color| {
            let f = |v: f32| {
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn sync_button_text_is_readable_on_material_you() {
        let theme = ng_theme::Theme::MaterialYou;
        assert_eq!(sync_alpha(theme), 1.0);
        for tone in [ng_theme::Tone::Koyu, ng_theme::Tone::Acik] {
            let look = Look {
                theme,
                tone,
                ..Look::default()
            };
            let ratio = contrast(look.accent(), look.on_accent());
            assert!(ratio >= 4.5, "{tone:?}: {ratio}");
        }
    }

    fn media(live: bool, sessions: usize) -> ViewState {
        ViewState {
            live,
            accent: Some([1.0, 0.0, 0.0, 1.0]),
            detail: Some(Box::new(Detail::Media(MediaDetail {
                sessions: (0..sessions)
                    .map(|i| SessionItem {
                        key: i as u64,
                        app: String::new(),
                        title: String::new(),
                        playing: false,
                        active: i == 0,
                        icon: None,
                    })
                    .collect(),
                ..MediaDetail::default()
            }))),
            ..ViewState::default()
        }
    }

    #[test]
    fn error_text_splits_around_seconds() {
        for lang in [ng_core::i18n::Language::Tr, ng_core::i18n::Language::En] {
            let t = Texts::from_i18n(&I18n::new(lang));
            let (a, b) = &t.lyrics_error_auto;
            assert!(!a.is_empty() && !b.is_empty(), "{a:?} {b:?}");
            assert!(!a.contains("987") && !b.contains("987"));
        }
    }

    #[test]
    fn wave_follows_cover_color_and_stays_light() {
        let look = Look::default();
        let mut v = media(true, 1);
        // Koyu, doygun kırmızı kapak: ton korunur, açıklık en az %60, doygunluk sınırlı.
        v.accent = Some([0.4, 0.0, 0.0, 1.0]);
        let c = wave_color(look, &v);
        let (h, s, l) = hsl(c.r, c.g, c.b);
        assert!(h.abs() < 1.0, "{c:?}");
        assert!((l - WAVE_MIN_LIGHTNESS).abs() < 1e-3, "{c:?}");
        assert!(s <= WAVE_MAX_SATURATION + 1e-3, "{c:?}");
        // Çok açık renk kısılır.
        v.accent = Some([0.95, 0.97, 1.0, 1.0]);
        let (_, _, l) = {
            let c = wave_color(look, &v);
            hsl(c.r, c.g, c.b)
        };
        assert!(l <= WAVE_MAX_LIGHTNESS + 1e-3);
        // Renk yok: gri; Yüksek Kontrast: tema rengi.
        v.accent = None;
        assert_eq!(wave_color(look, &v), tokens::color::TEXT_SECONDARY.at(look));
        v.accent = Some([0.4, 0.0, 0.0, 1.0]);
        let hc = Look {
            theme: ng_theme::Theme::YuksekKontrast,
            ..look
        };
        assert_eq!(wave_color(hc, &v), hc.accent());
        // Gidiş-dönüş.
        for (r, g, b) in [(0.2, 0.6, 0.9), (0.9, 0.3, 0.1), (0.5, 0.5, 0.5)] {
            let (h, s, l) = hsl(r, g, b);
            let (r2, g2, b2) = rgb(h, s, l);
            assert!((r - r2).abs() < 1e-3 && (g - g2).abs() < 1e-3 && (b - b2).abs() < 1e-3);
        }
    }

    #[test]
    fn text_on_color_is_readable() {
        assert_eq!(
            on_color(Color::rgba(1.0, 1.0, 0.6, 1.0)).r,
            0.0,
            "açık zeminde siyah"
        );
        assert_eq!(
            on_color(Color::rgba(0.3, 0.1, 0.6, 1.0)).r,
            1.0,
            "koyu zeminde beyaz"
        );
    }

    #[test]
    fn transition_moves_shared_and_fades_the_rest() {
        use ng_render::transition::Role;
        let r = |x: f32, y: f32| RectDip::new(x, y, 10.0, 10.0);
        let old = vec![
            (Elem::Cover, r(0.0, 0.0)),
            (Elem::Title, r(20.0, 0.0)),
            (Elem::Wave, r(50.0, 0.0)),
        ];
        let new = vec![
            (Elem::Tabs, r(0.0, 0.0)),
            (Elem::Cover, r(5.0, 40.0)),
            (Elem::Title, r(30.0, 40.0)),
        ];
        let t = transition(&old, &old, &new);
        let role = |x: f32, y: f32| t.iter().find(|e| e.to == r(x, y)).map(|e| e.role);
        assert_eq!(role(0.0, 0.0), Some(Role::Enter), "sekmeler belirir");
        assert_eq!(role(5.0, 40.0), Some(Role::Move), "kapak kayar");
        assert_eq!(
            role(30.0, 40.0),
            Some(Role::Morph),
            "başlık birbirine geçer"
        );
        let cover = t.iter().find(|e| e.role == Role::Move).unwrap();
        assert_eq!(
            (cover.from, cover.to),
            (r(0.0, 0.0), r(5.0, 40.0)),
            "eski yerden yeniye"
        );
        assert!(
            t.iter()
                .any(|e| e.role == Role::Exit && e.from == r(50.0, 0.0)),
            "dalga söner"
        );
        assert_eq!(t.len(), 4);
    }

    #[test]
    fn interrupted_transition_starts_where_elements_are() {
        let r = |x: f32, y: f32| RectDip::new(x, y, 10.0, 10.0);
        let closed = vec![(Elem::Cover, r(0.0, 0.0))];
        let open = vec![(Elem::Cover, r(40.0, 80.0))];
        // Açılışın yarısında kapatma: öğe iki yerin ortasından döner.
        let at = in_flight(&closed, &open, 0.5);
        assert_eq!(at, vec![(Elem::Cover, r(20.0, 40.0))]);
        let t = transition(&open, &at, &closed);
        assert_eq!(
            (t[0].from, t[0].start, t[0].to),
            (r(40.0, 80.0), r(20.0, 40.0), r(0.0, 0.0))
        );
    }

    #[test]
    fn selector_rows_need_open_selector_and_sessions() {
        let ui = Ui {
            selector: true,
            ..Ui::default()
        };
        assert_eq!(selector_rows(Some(&media(true, 2)), ui), Some(2));
        assert_eq!(selector_rows(Some(&media(true, 7)), ui), Some(3));
        assert_eq!(selector_rows(Some(&media(true, 2)), Ui::default()), None);
        assert_eq!(selector_rows(Some(&media(true, 0)), ui), None);
        assert_eq!(selector_rows(None, ui), None);
    }

    #[test]
    fn glow_only_while_playing_and_enabled() {
        // Liquid Glass'ta parıltı varsayılan kapalı; Material You'da açık.
        let look = Look {
            theme: ng_theme::Theme::MaterialYou,
            ..Look::default()
        };
        let playing = media(true, 1);
        assert!(glow(Look::default(), Some(&playing)).is_none());
        assert!(glow(look, Some(&playing)).is_some());
        assert!(
            glow(look, Some(&media(false, 1))).is_none(),
            "duraklatılmış"
        );
        let plain = ViewState {
            accent: Some([1.0; 4]),
            live: true,
            ..ViewState::default()
        };
        assert!(glow(look, Some(&plain)).is_none(), "medya değil");
        // "Kenar ışığı" anahtarı: kapatınca söner, parıltısız temada açınca yanar.
        let with = |theme, rim| Look {
            theme,
            custom: ng_theme::Custom {
                rim: Some(rim),
                ..look.custom
            },
            ..look
        };
        assert!(glow(with(ng_theme::Theme::MaterialYou, false), Some(&playing)).is_none());
        for theme in [
            ng_theme::Theme::LiquidGlass,
            ng_theme::Theme::YuksekKontrast,
        ] {
            assert!(glow(with(theme, true), Some(&playing)).is_some());
        }
    }

    #[test]
    fn album_tint_is_dark_and_optional() {
        let look = Look::default();
        let t = album_tint(look, Some(&media(false, 1)), true).expect("renk");
        let (_, _, l) = hsl(t.r, t.g, t.b);
        assert!(l <= TINT_LIGHTNESS + 1e-3, "koyu tonda koyu: {t:?}");
        // Temalar müzik çalarken de ayrışır.
        let my = Look {
            theme: ng_theme::Theme::MaterialYou,
            ..look
        };
        let duz = Look {
            theme: ng_theme::Theme::Duz,
            ..look
        };
        let a = album_tint(my, Some(&media(false, 1)), true).expect("renk");
        let b = album_tint(duz, Some(&media(false, 1)), true).expect("renk");
        assert!((a.r - t.r).abs() + (a.g - t.g).abs() + (a.b - t.b).abs() > 0.02);
        assert!((b.r - t.r).abs() + (b.g - t.g).abs() + (b.b - t.b).abs() > 0.02);
        assert!(
            album_tint(look, Some(&media(true, 1)), false).is_none(),
            "ayar kapalı"
        );
        let hc = Look {
            theme: ng_theme::Theme::YuksekKontrast,
            ..look
        };
        assert!(album_tint(hc, Some(&media(true, 1)), true).is_none());
        assert!(album_tint(look, None, true).is_none());
        // Açık tonda pastel.
        let light = Look {
            tone: ng_theme::Tone::Acik,
            ..look
        };
        let t = album_tint(light, Some(&media(false, 1)), true).expect("renk");
        assert!(hsl(t.r, t.g, t.b).2 > 0.8, "açık tonda pastel: {t:?}");
    }

    #[test]
    fn idle_texts_format_date_and_battery() {
        let i = I18n::new(ng_core::i18n::Language::Tr);
        let t = IdleTexts::from_i18n(&i);
        let d = ng_platform::clock::LocalTime {
            day: 27,
            month: 11,
            weekday: 5,
            hour: 20,
            minute: 14,
            second: 0,
            millis: 0,
        };
        assert_eq!(t.date(d), "Cum, 27 Kas");
        assert_eq!(t.battery(82), "%82");
        let en = IdleTexts::from_i18n(&I18n::new(ng_core::i18n::Language::En));
        assert_eq!(en.date(d), "Fri, 27 Nov");
        assert_eq!(en.battery(82), "82%");
    }
}

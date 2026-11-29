// SPDX-License-Identifier: MIT
//! Notch içeriğinin çizimi (Figma 02/04/08; M-01..M-05, X-01). Yerleşim `panel`'dedir;
//! burada yalnızca hangi öğenin hangi renk ve yazıyla çizileceği var.
//!
//! İçerik yüzeyi yalnızca durum ya da veri değişince yeniden çizilir. Ses dalgası ve akan
//! ilerleme dolgusu compositor süsleridir ([`decor`]); fare ilerlemenin üstündeyken ya da
//! sürüklerken ilerleme durağan çizilir.

use std::time::Instant;

use ng_core::i18n::I18n;
use ng_core::{MediaDetail, PlayStatus, ViewState};
use ng_render::{
    Align, Icon, Image, Painter, ProgressSpec, Radii, RectDip, ShapeDip, TextStyle, WaveSpec,
};
use ng_theme::{Color, Look, tokens};

use crate::panel::{self, Hit};
use crate::state::Phase;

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
}

impl Texts {
    pub fn from_i18n(i: &I18n) -> Self {
        Self {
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
}

/// Figma "Bileşen/Uygulama İkonu" harf kutusunun sabit rengi (tema değişkeni değil).
const APP_TILE: Color = Color::rgba(0.95, 0.45, 0.30, 1.0);
/// Düğmenin hover katmanı (Figma "Durum katmanı" `color/text-primary`; görünür opaklık).
const HOVER_ALPHA: f32 = 0.08;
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
    pub ui: Ui,
    pub texts: &'a Texts,
    pub now: Instant,
    /// Ses dalgası şu an oynayabilir mi (kısa oynama süresi ya da açık panel; kullanıcı
    /// kararı 2026-11-29). Medya çalmıyorsa yine durgundur.
    pub wave_live: bool,
}

impl Ctx<'_> {
    fn at(&self, b: RectDip) -> RectDip {
        RectDip::new(self.shape.rect.x + b.x, self.shape.rect.y + b.y, b.w, b.h)
    }
    fn media(&self) -> Option<(&ViewState, &MediaDetail)> {
        self.content.and_then(|v| v.media().map(|m| (v, m)))
    }
    fn c(&self, t: ng_theme::ByThemeTone<Color>) -> Color {
        t.at(self.look)
    }
}

/// Seçicide gösterilecek satır sayısı (açıksa).
pub(crate) fn selector_rows(v: Option<&ViewState>, ui: Ui) -> Option<usize> {
    let m = v.and_then(ViewState::media)?;
    (ui.selector && !m.sessions.is_empty()).then(|| m.sessions.len().min(ROWS))
}

fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle {
        size,
        weight,
        color,
        align,
    }
}

fn rounded(r: RectDip, radius: f32) -> ShapeDip {
    ShapeDip {
        rect: r,
        radii: Radii::new(radius, radius),
    }
}

/// Kapak; yoksa Figma yer tutucusu (yükseltilmiş yüzey + müzik notası).
fn cover(p: &mut Painter<'_>, c: &Ctx<'_>, b: RectDip) {
    let s = rounded(b, 10.0 * b.w / 64.0);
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
    match (c.phase, c.media()) {
        (Phase::Closed, Some(_)) => cover(p, c, c.at(panel::closed_cover())),
        (Phase::Hover, Some((v, _))) => {
            cover(p, c, c.at(panel::hover_cover()));
            let title = if v.primary.is_empty() {
                &c.texts.unknown_title
            } else {
                &v.primary
            };
            p.text(
                title,
                c.at(panel::hover_title()),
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
            open_media(p, c, v, m);
        }
        (Phase::Open, None) if c.content.is_none() => {
            tabs(p, c);
            empty(p, c);
        }
        (Phase::Closed | Phase::Hover, None) => {}
        (_, _) => generic(p, c),
    }
}

/// Medya dışı modüllerin (adım 3 deseni) metni: kısa genişlemede ana metin, açıkta iki satır.
fn generic(p: &mut Painter<'_>, c: &Ctx<'_>) {
    let Some(v) = c.content else { return };
    let pad = tokens::shape::PAD_X.at(c.look);
    let r = c.shape.rect;
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    match c.phase {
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

/// Modül sekmeleri: dokuzu da çizilir; Faz 1'de yalnızca medya var, diğerleri soluk
/// (kullanıcı kararı 2026-11-29).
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
    let radius = tokens::radius::CONTROL.at(c.look);
    for (i, icon) in ICONS.iter().enumerate() {
        let color = if i == 0 {
            p.fill_shape(
                rounded(c.at(panel::tab(i)), radius),
                c.c(tokens::color::SURFACE_PRESSED),
            );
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
    let disabled = c.c(tokens::color::TEXT_DISABLED);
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

    // İlerleme ve süreler (M-04).
    let time = style(tokens::r#type::TYPE_11, 500, secondary, Align::Start);
    if let Some(pr) = v.progress {
        let ratio = c.ui.drag.unwrap_or_else(|| pr.ratio_at(c.now));
        let pos = pr.duration.mul_f32(ratio.clamp(0.0, 1.0));
        p.text(&panel::clock(pos), c.at(panel::time_left()), time);
        p.text(
            &panel::clock(pr.duration),
            c.at(panel::time_right()),
            TextStyle {
                align: Align::End,
                ..time
            },
        );
        let active = c.ui.drag.is_some() || matches!(c.ui.hover, Hit::Progress(_));
        if active && m.can_seek {
            let t = c.at(panel::track_active());
            p.fill_shape(rounded(t, t.h / 2.0), c.c(tokens::color::TRACK));
            let fill_w = t.w * ratio;
            if fill_w > 0.0 {
                p.fill_shape(
                    rounded(RectDip::new(t.x, t.y, fill_w, t.h), t.h / 2.0),
                    primary,
                );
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
                p.fill_shape(rounded(b, 10.0), c.c(tokens::color::ACCENT));
                p.text(
                    &panel::clock(pos),
                    b,
                    style(
                        tokens::r#type::TYPE_11,
                        500,
                        c.c(tokens::color::ON_ACCENT),
                        Align::Center,
                    ),
                );
            }
        } else {
            // Dinlenmede iz çizilir; dolgu compositor süsüdür (`decor`).
            let t = c.at(panel::track());
            p.fill_shape(rounded(t, t.h / 2.0), c.c(tokens::color::TRACK));
        }
    } else {
        let t = c.at(panel::track());
        p.fill_shape(rounded(t, t.h / 2.0), c.c(tokens::color::TRACK));
    }

    // Oynatıcı çipi (M-05).
    let raised = c.c(tokens::color::SURFACE_RAISED);
    let chip = c.at(panel::chip());
    p.fill_shape(rounded(chip, 10.0), raised);
    if c.ui.hover == Hit::Chip || c.ui.selector {
        p.fill_shape(
            rounded(chip, 10.0),
            Color {
                a: HOVER_ALPHA,
                ..primary
            },
        );
    }
    let tile = c.at(panel::chip_tile());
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
    p.text(
        player,
        c.at(panel::chip_text()),
        style(tokens::r#type::TYPE_12, 400, primary, Align::Start),
    );
    p.icon(Icon::Asagi, c.at(panel::chip_arrow()), primary);

    // Kontroller (M-02).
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
        // Sözler adım 5'te (M-06); şimdilik tıklama bir şey yapmaz, görünüm Figma'daki gibi.
        (panel::lyrics(), Icon::Soz, true, Hit::Lyrics),
    ] {
        let b = c.at(b);
        let circle = rounded(b, b.w / 2.0);
        if hit == Hit::Toggle {
            p.fill_shape(circle, raised);
        }
        if enabled && c.ui.hover == hit {
            p.fill_shape(
                circle,
                Color {
                    a: HOVER_ALPHA,
                    ..primary
                },
            );
        }
        p.icon(
            icon,
            panel::icon_in(b),
            if enabled { primary } else { disabled },
        );
    }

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
            let lower = s.app.to_lowercase();
            let icon = if BROWSERS.iter().any(|b| lower.contains(b)) {
                Icon::Dunya
            } else {
                Icon::Muzik
            };
            p.icon(icon, c.at(panel::row_icon(i)), primary);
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

/// Compositor süsleri: ses dalgası (M-03) ve akan ilerleme dolgusu (M-04).
/// İlerleme süsünün kimliği: başlangıç noktası ve iz. Aynıysa compositor animasyonu
/// sürer, yeniden kurulmaz (oran her çizimde `now`'dan hesaplandığı için anahtar değildir).
pub(crate) type ProgressKey = (ng_core::Progress, RectDip);

pub(crate) fn decor(c: &Ctx<'_>) -> (Option<WaveSpec>, Option<(ProgressSpec, ProgressKey)>) {
    let Some((v, m)) = c.media() else {
        return (None, None);
    };
    let accent = c.c(tokens::color::ACCENT);
    let wave = |b: RectDip| WaveSpec {
        rect: c.at(b),
        color: accent,
        live: v.live && c.wave_live,
    };
    match c.phase {
        Phase::Closed => (Some(wave(panel::closed_wave())), None),
        Phase::Hover => (Some(wave(panel::hover_wave())), None),
        Phase::Open => {
            let active =
                c.ui.drag.is_some() || (matches!(c.ui.hover, Hit::Progress(_)) && m.can_seek);
            let progress = v.progress.filter(|_| !active).map(|pr| {
                let secs = pr.duration.as_secs_f32();
                let track = c.at(panel::track());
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
                };
                (spec, (pr, track))
            });
            (Some(wave(panel::wave())), progress)
        }
        Phase::Short => (None, None),
    }
}

/// X-01 parıltısının rengi: kapaktan baskın renk, yalnızca çalarken; opaklık
/// `fx/glow-strength`.
pub(crate) fn glow(look: Look, v: Option<&ViewState>, enabled: bool) -> Option<Color> {
    let v = v?;
    let [r, g, b, _] = v.accent?;
    let strength = tokens::fx::GLOW_STRENGTH.at(look) / 100.0;
    (enabled && v.live && v.media().is_some() && strength > 0.0)
        .then_some(Color::rgba(r, g, b, strength))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::{Detail, SessionItem};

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
                    })
                    .collect(),
                ..MediaDetail::default()
            }))),
            ..ViewState::default()
        }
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
        let look = Look::default();
        assert!(glow(look, Some(&media(true, 1)), true).is_some());
        assert!(
            glow(look, Some(&media(false, 1)), true).is_none(),
            "duraklatılmış"
        );
        assert!(
            glow(look, Some(&media(true, 1)), false).is_none(),
            "ayar kapalı"
        );
        let plain = ViewState {
            accent: Some([1.0; 4]),
            live: true,
            ..ViewState::default()
        };
        assert!(glow(look, Some(&plain), true).is_none(), "medya değil");
        // Yüksek Kontrast'ta parıltı gücü 0.
        let hc = Look {
            theme: ng_theme::Theme::YuksekKontrast,
            ..look
        };
        assert!(glow(hc, Some(&media(true, 1)), true).is_none());
    }
}

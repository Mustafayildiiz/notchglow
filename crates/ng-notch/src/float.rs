// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Süzülen söz penceresi (M-07; tasarım v2, Figma `89:29795`, docs/tasarim/arayuz.md).
//!
//! Yerleşim pencerenin boyutuna göre hesaplanır: başlık üstte sabit, kontroller, ilerleme
//! ve kaynak yazısı altta sabit, söz satırları aradaki alanı doldurur. Çizim ve isabet aynı
//! dikdörtgenleri kullanır. Saf kod: test edilir.

use std::time::Instant;

use ng_core::{LyricsState, PlayStatus, ViewState};
use ng_platform::window::NcHit;
use ng_render::{Align, Icon, Image, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

use crate::paint::{self, Texts};
use crate::panel;
use crate::scroll::{self, LayerKey, Scroll};
use crate::view::Body;

/// Varsayılan ve en küçük boyut (DIP).
pub const DEFAULT_SIZE: (f32, f32) = (380.0, 296.0);
pub const MIN_SIZE: (f32, f32) = (300.0, 200.0);
/// Köşe yarıçapı (DIP).
pub const RADIUS: f32 = 14.0;
/// Kenar boşluğu ve başlık yüksekliği (Figma: başlık x17 y13, 32 yüksek).
const PAD: f32 = 17.0;
const HEAD_Y: f32 = 13.0;
const HEAD_H: f32 = 32.0;
/// Sağ alt boyut tutamağının isabet karesi (DIP).
const GRIP: f32 = 16.0;

/// Satır adımları (DIP).
const SYNCED_STEP: f32 = 26.0;
const PLAIN_STEP: f32 = 22.0;

/// Pencerede fare neyin üstünde.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum FHit {
    #[default]
    None,
    Back,
    Close,
    Prev,
    Toggle,
    Next,
    /// İlerleme çubuğu; oran 0–1.
    Progress(f32),
    Retry,
    /// Ses çubuğunun tutamacı.
    Volume,
    /// Senkron söz satırı: ortadaki satıra göre sıra.
    Line(i8),
    /// "Senkronize et".
    Sync,
    /// Küçültülmüş kontrolleri açıp kapatan alt çubuk.
    Drawer,
}

/// Medya kontrollerinin durumu. `Closed` ve `Open` küçültme ayarı açıkken kullanılır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Controls {
    /// Her zaman görünür (ayar kapalı).
    #[default]
    Full,
    /// Gizli; altta yalnızca çubuk.
    Closed,
    /// Çubukla açıldı: pencere [`DRAWER_H`] kadar uzar.
    Open,
}

/// Kontroller açılınca pencerenin uzadığı yükseklik (DIP): söz alanı aynı kalır.
pub const DRAWER_H: f32 = 93.0;
/// Açık durumda çubuğa yer açmak için kontrollerin yukarı kayması.
const DRAWER_LIFT: f32 = 16.0;

fn r(x: f32, y: f32, w: f32, h: f32) -> RectDip {
    RectDip::new(x, y, w, h)
}

fn inside(b: RectDip, x: f32, y: f32) -> bool {
    x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h
}

/// Pencere boyutuna göre dikdörtgenler (DIP).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatLayout {
    pub w: f32,
    pub h: f32,
    pub controls: Controls,
}

impl FloatLayout {
    pub fn new(w: f32, h: f32) -> Self {
        Self {
            w: w.max(MIN_SIZE.0),
            h: h.max(MIN_SIZE.1),
            controls: Controls::Full,
        }
    }
    pub fn with(self, controls: Controls) -> Self {
        Self { controls, ..self }
    }
    fn lift(&self) -> f32 {
        if self.controls == Controls::Open {
            DRAWER_LIFT
        } else {
            0.0
        }
    }
    /// Alt çubuk (küçültme açıkken).
    pub fn drawer(&self) -> RectDip {
        r((self.w - 98.0) / 2.0, self.h - 14.0, 98.0, 12.0)
    }
    pub fn handle(&self) -> RectDip {
        r(PAD, HEAD_Y + 8.0, 16.0, 16.0)
    }
    pub fn cover(&self) -> RectDip {
        r(PAD + 26.0, HEAD_Y + 5.0, 22.0, 22.0)
    }
    pub fn close(&self) -> RectDip {
        r(self.w - PAD - 32.0, HEAD_Y, 32.0, 32.0)
    }
    pub fn back(&self) -> RectDip {
        r(self.w - PAD - 32.0 - 10.0 - 32.0, HEAD_Y, 32.0, 32.0)
    }
    pub fn title(&self) -> RectDip {
        let x = PAD + 58.0;
        r(x, HEAD_Y, (self.back().x - 10.0 - x).max(0.0), 18.0)
    }
    pub fn artist(&self) -> RectDip {
        let t = self.title();
        r(t.x, HEAD_Y + 18.0, t.w, 14.0)
    }
    /// Kontroller (alttan 21; altında ses düğmesi): önceki 32, oynat/duraklat 44, sonraki 32; ortalı.
    pub fn controls_y(&self) -> f32 {
        self.h - 21.0 - 44.0 - self.lift()
    }
    pub fn toggle(&self) -> RectDip {
        r((self.w - 44.0) / 2.0, self.controls_y(), 44.0, 44.0)
    }
    pub fn prev(&self) -> RectDip {
        let t = self.toggle();
        r(t.x - 6.0 - 32.0, t.y + 6.0, 32.0, 32.0)
    }
    pub fn next(&self) -> RectDip {
        let t = self.toggle();
        r(t.x + t.w + 6.0, t.y + 6.0, 32.0, 32.0)
    }
    /// İlerleme satırı (20 yüksek): süre, iz, süre.
    pub fn progress_row(&self) -> RectDip {
        r(
            PAD,
            self.controls_y() - 4.0 - 20.0,
            self.w - 2.0 * PAD,
            20.0,
        )
    }
    pub fn time_left(&self) -> RectDip {
        let p = self.progress_row();
        r(p.x, p.y + 3.0, 26.0, 14.0)
    }
    pub fn time_right(&self) -> RectDip {
        let p = self.progress_row();
        r(p.x + p.w - 30.0, p.y + 3.0, 30.0, 14.0)
    }
    pub fn track(&self) -> RectDip {
        let p = self.progress_row();
        r(p.x + 34.0, p.y + 8.0, (p.w - 34.0 - 38.0).max(0.0), 4.0)
    }
    fn progress_hit(&self) -> RectDip {
        let t = self.track();
        r(t.x - 6.0, t.y - 10.0, t.w + 12.0, 24.0)
    }
    /// "Sözler: LRCLIB" (ilerlemenin üstünde ortalı).
    pub fn source(&self) -> RectDip {
        let bottom = if self.controls == Controls::Closed {
            self.drawer().y - 4.0
        } else {
            self.progress_row().y - 6.0
        };
        r(PAD, bottom - 14.0, self.w - 2.0 * PAD, 14.0)
    }
    /// Söz satırlarının alanı: başlığın altından kaynak yazısının üstüne.
    pub fn lines(&self) -> RectDip {
        let top = HEAD_Y + HEAD_H + 12.0;
        r(
            PAD,
            top,
            self.w - 2.0 * PAD,
            (self.source().y - 8.0 - top).max(0.0),
        )
    }
    /// Senkron satırların görünen alanı: ortadaki satırın çevresinde tam satırlar (kayarken
    /// kenarda yarım satır kalmasın).
    /// Etkin satırın altında (ve üstünde) görünen satır sayısı.
    fn synced_side(&self) -> i64 {
        ((self.lines().h / 2.0 - 9.0) / SYNCED_STEP)
            .floor()
            .max(0.0) as i64
    }
    /// "Senkronize et" (M-06): alttaki satırın yerinde; pencere yalnızca etkin satıra yer
    /// bırakacak kadar küçükse kaynak yazısının yerinde (Figma `295:31911`).
    pub fn sync_button(&self) -> RectDip {
        let cy = match self.synced_side() {
            0 => self.source().y + self.source().h / 2.0,
            side => {
                let a = self.synced_area();
                a.y + a.h / 2.0 + side as f32 * SYNCED_STEP
            }
        };
        r((self.w - 96.0) / 2.0, cy - 12.0, 96.0, 24.0)
    }
    /// "Senkronize et" görünürken çizilmeyen ilk satır (ortadakine göre).
    fn sync_row(&self) -> i64 {
        self.synced_side().max(1)
    }
    pub fn synced_area(&self) -> RectDip {
        let a = self.lines();
        let side = self.synced_side() as f32;
        let h = (2.0 * side * SYNCED_STEP + 18.0).max(SYNCED_STEP);
        r(a.x, a.y + (a.h - h) / 2.0, a.w, h)
    }
    /// Düz metnin görünen alanı ve satır sayısı.
    pub fn plain_area(&self) -> RectDip {
        let a = self.lines();
        r(a.x, a.y, a.w, self.plain_rows() as f32 * PLAIN_STEP)
    }
    pub fn plain_rows(&self) -> usize {
        (self.lines().h / PLAIN_STEP).floor().max(1.0) as usize
    }
    pub fn retry(&self) -> RectDip {
        let l = self.lines();
        r((self.w - 122.0) / 2.0, l.y + l.h / 2.0 + 30.0, 122.0, 28.0)
    }
    /// Ses düğmesi: kontrollerin altında ortalı.
    pub fn volume_handle(&self) -> RectDip {
        r(
            (self.w - 93.0) / 2.0,
            self.h - 18.0 - self.lift(),
            93.0,
            14.0,
        )
    }
    fn volume_hit(&self) -> RectDip {
        r(
            self.w / 2.0 - 60.0,
            self.h - 20.0 - self.lift(),
            120.0,
            20.0,
        )
    }
    /// Klavye halkasının sarması gereken dikdörtgen ve köşe yarıçapı.
    pub fn ring(&self, hit: FHit) -> Option<(RectDip, f32)> {
        Some(match hit {
            FHit::Back => (self.back(), 16.0),
            FHit::Close => (self.close(), 16.0),
            FHit::Prev => (self.prev(), 16.0),
            FHit::Toggle => (self.toggle(), 22.0),
            FHit::Next => (self.next(), 16.0),
            FHit::Progress(_) => (self.progress_hit(), 10.0),
            FHit::Retry => (self.retry(), 14.0),
            FHit::Volume => (self.volume_handle(), 7.0),
            FHit::Sync => (self.sync_button(), 12.0),
            FHit::Line(_) => (self.lines(), 10.0),
            FHit::Drawer => (self.drawer(), 6.0),
            FHit::None => return None,
        })
    }
    pub fn grip(&self) -> RectDip {
        r(self.w - 20.0, self.h - 20.0, 12.0, 12.0)
    }

    /// Fare isabeti (DIP). `media`: kontroller etkin; `retry`: hata ekranı.
    /// `unsynced`: "Senkronize et" görünüyor.
    pub fn hit(&self, x: f32, y: f32, media: bool, retry: bool, unsynced: bool) -> FHit {
        if inside(self.back(), x, y) {
            return FHit::Back;
        }
        if inside(self.close(), x, y) {
            return FHit::Close;
        }
        if retry && inside(self.retry(), x, y) {
            return FHit::Retry;
        }
        if !media {
            return FHit::None;
        }
        if self.controls != Controls::Full && inside(self.drawer().inflate(2.0), x, y) {
            return FHit::Drawer;
        }
        if self.controls != Controls::Closed {
            if inside(self.prev(), x, y) {
                return FHit::Prev;
            }
            if inside(self.toggle(), x, y) {
                return FHit::Toggle;
            }
            if inside(self.next(), x, y) {
                return FHit::Next;
            }
            if inside(self.progress_hit(), x, y) {
                let t = self.track();
                return FHit::Progress(((x - t.x) / t.w.max(1.0)).clamp(0.0, 1.0));
            }
            if inside(self.volume_hit(), x, y) {
                return FHit::Volume;
            }
        }
        if unsynced && inside(self.sync_button(), x, y) {
            return FHit::Sync;
        }
        let a = self.synced_area();
        if inside(a, x, y)
            && let Some(k) = scroll::row_at(y - a.y, a.h, a.h / 2.0, SYNCED_STEP)
            && !(unsynced && i64::from(k) >= self.sync_row())
        {
            return FHit::Line(k);
        }
        FHit::None
    }

    /// Pencere çerçevesi isabeti (DIP): başlık şeridi taşır (düğmeler hariç), sağ alt köşe
    /// boyutlar.
    pub fn nchit(&self, x: f32, y: f32) -> NcHit {
        if x >= self.w - GRIP && y >= self.h - GRIP {
            return NcHit::ResizeBottomRight;
        }
        let head = y < HEAD_Y + HEAD_H + 4.0;
        if head && !inside(self.back(), x, y) && !inside(self.close(), x, y) {
            return NcHit::Caption;
        }
        NcHit::Client
    }
}

/// Çizimde kullanılan durum.
pub(crate) struct FloatCtx<'a> {
    pub look: Look,
    pub layout: FloatLayout,
    pub content: Option<&'a ViewState>,
    pub lyrics: Option<&'a LyricsState>,
    pub cover: Option<&'a Image>,
    pub texts: &'a Texts,
    pub hover: FHit,
    /// Klavyeyle odaklanan öğe (V-08): halkası çizilir.
    pub kbd: Option<FHit>,
    /// Ses çubuğu bu pencerenin altında açık.
    pub volume_open: bool,
    pub volume: Option<ng_core::Volume>,
    pub scroll: Scroll,
    /// Kontroller kapanıyor: yay sürerken çizilmezler (gözde takılmasınlar).
    pub closing: bool,
    /// Söz satırlarının yatay hizası.
    pub align: Align,
    pub body: Body,
    pub now: Instant,
}

impl FloatCtx<'_> {
    fn c(&self, t: ng_theme::ByThemeTone<Color>) -> Color {
        t.at(self.look)
    }
}

fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle {
        size,
        weight,
        color,
        align,
    }
}

fn rounded(b: RectDip, radius: f32) -> ShapeDip {
    ShapeDip {
        rect: b,
        radii: Radii::new(radius, radius),
    }
}

/// "Senkronize et" görünür mü.
pub(crate) fn unsynced(
    lyrics: Option<&LyricsState>,
    scroll: Scroll,
    progress: Option<ng_core::Progress>,
    now: Instant,
) -> bool {
    match lyrics {
        Some(LyricsState::Synced(l)) => {
            scroll.unsynced(lyrics, paint::active_line(progress, now, l))
        }
        _ => false,
    }
}

/// Bütün pencereyi çizer (yüzey pencere boyundadır).
pub(crate) fn paint(p: &mut Painter<'_>, c: &FloatCtx<'_>) {
    let l = c.layout;
    let body = rounded(r(0.0, 0.0, l.w, l.h), RADIUS);
    c.body.paint(p, body);
    p.stroke_shape(body, c.c(tokens::color::STROKE), tokens::stroke::HAIRLINE);

    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let disabled = c.c(tokens::color::TEXT_DISABLED);
    let hover_fill = Color::rgba(primary.r, primary.g, primary.b, 0.08);

    // Başlık.
    p.icon(Icon::Tutamac, l.handle(), disabled);
    let media = c.content.and_then(|v| v.media().map(|m| (v, m)));
    if let Some((v, m)) = media {
        let cv = l.cover();
        match c.cover {
            Some(img) => p.image(img, rounded(cv, cv.w * 0.22)),
            None => p.fill_shape(rounded(cv, cv.w * 0.22), c.c(tokens::color::SURFACE_RAISED)),
        }
        let title = if v.primary.is_empty() {
            &c.texts.unknown_title
        } else {
            &v.primary
        };
        p.text(
            title,
            l.title(),
            style(tokens::r#type::TYPE_15, 600, primary, Align::Start),
        );
        p.text(
            &m.artist,
            l.artist(),
            style(tokens::r#type::TYPE_12, 400, secondary, Align::Start),
        );
    }
    for (b, icon, hit) in [
        (l.back(), Icon::NotchaDon, FHit::Back),
        (l.close(), Icon::Kapat, FHit::Close),
    ] {
        if c.hover == hit {
            p.fill_shape(rounded(b, b.w / 2.0), hover_fill);
        }
        p.icon(icon, panel::icon_in(b), primary);
    }

    let Some((v, m)) = media else {
        // Çalan yok: ortada başlık ve açıklama (Figma v2, türetildi).
        let a = l.lines();
        p.text(
            &c.texts.float_idle_title,
            r(a.x, a.y + a.h / 2.0 - 22.0, a.w, 22.0),
            style(17.0, 600, primary, Align::Center),
        );
        p.text(
            &c.texts.float_idle_body,
            r(a.x, a.y + a.h / 2.0 + 4.0, a.w, 18.0),
            style(tokens::r#type::TYPE_13, 400, secondary, Align::Center),
        );
        grip(p, l, disabled);
        return;
    };

    // Söz alanı.
    let a = l.lines();
    match c.lyrics {
        // Satırlar kayan katmanda ([`lines`]).
        Some(LyricsState::Synced(_) | LyricsState::Plain(_)) => {
            let unsynced = unsynced(c.lyrics, c.scroll, v.progress, c.now);
            if !(unsynced && l.synced_side() == 0) {
                source(p, l, c, disabled);
            }
            if unsynced {
                paint::sync_button(
                    p,
                    c.look,
                    l.sync_button(),
                    &c.texts.lyrics_sync,
                    c.hover == FHit::Sync,
                );
            }
        }
        Some(LyricsState::NotFound) => status(
            p,
            a,
            &c.texts.lyrics_not_found,
            &c.texts.lyrics_not_found_source,
            primary,
            secondary,
        ),
        Some(LyricsState::Instrumental) => status(
            p,
            a,
            &c.texts.lyrics_instrumental,
            &c.texts.lyrics_not_found_source,
            primary,
            secondary,
        ),
        Some(LyricsState::Failed { .. }) => {
            status(
                p,
                a,
                &c.texts.lyrics_error_title,
                &c.texts.lyrics_error_manual,
                primary,
                secondary,
            );
            let b = l.retry();
            let raised = c.c(tokens::color::SURFACE_RAISED);
            p.fill_shape(rounded(b, b.h / 2.0), raised);
            if c.hover == FHit::Retry {
                p.fill_shape(rounded(b, b.h / 2.0), hover_fill);
            }
            p.text(
                &c.texts.lyrics_retry,
                b,
                style(tokens::r#type::TYPE_13, 600, primary, Align::Center),
            );
        }
        Some(LyricsState::Loading) | None => {
            p.text(
                &c.texts.lyrics_loading,
                r(a.x, a.y + a.h / 2.0 - 10.0, a.w, 20.0),
                style(tokens::r#type::TYPE_13, 400, disabled, Align::Center),
            );
        }
    }

    if l.controls != Controls::Closed && !c.closing {
        // İlerleme ve süreler.
        if let Some(pr) = v.progress {
            let t = l.track();
            let ratio = pr.ratio_at(c.now).clamp(0.0, 1.0);
            let track = c.c(tokens::color::TRACK);
            let fill_w = t.w * ratio;
            let h = if matches!(c.hover, FHit::Progress(_)) && m.can_seek {
                6.0
            } else {
                4.0
            };
            let tr = r(t.x, t.y + (4.0 - h) / 2.0, t.w, h);
            p.fill_shape(rounded(tr, h / 2.0), track);
            if fill_w > 0.0 {
                p.fill_shape(rounded(r(tr.x, tr.y, fill_w, h), h / 2.0), primary);
            }
            let time = style(tokens::r#type::TYPE_11, 500, secondary, Align::Start);
            p.text(&panel::clock(pr.position_at(c.now)), l.time_left(), time);
            p.text(
                &panel::clock(pr.duration),
                l.time_right(),
                TextStyle {
                    align: Align::End,
                    ..time
                },
            );
        }

        // Kontroller (arka plansız; yalnızca hover katmanı).
        let playing = m.status == PlayStatus::Playing;
        for (b, icon, enabled, hit) in [
            (l.prev(), Icon::Onceki, m.can_prev, FHit::Prev),
            (
                l.toggle(),
                if playing { Icon::Duraklat } else { Icon::Oynat },
                m.can_toggle,
                FHit::Toggle,
            ),
            (l.next(), Icon::Sonraki, m.can_next, FHit::Next),
        ] {
            if enabled && c.hover == hit {
                p.fill_shape(rounded(b, b.w / 2.0), hover_fill);
            }
            p.icon(
                icon,
                panel::icon_in(b),
                if enabled { primary } else { disabled },
            );
        }
        crate::volume::paint_handle(
            p,
            c.look,
            l.volume_handle(),
            c.volume,
            c.volume_open || c.hover == FHit::Volume,
        );
    }
    if l.controls != Controls::Full && !c.closing {
        // Alt çubuk: kontrolleri açar ve kapatır.
        let d = l.drawer();
        let bar = r(d.x, d.y + 4.0, d.w, 4.0);
        let color = if c.hover == FHit::Drawer {
            primary
        } else {
            disabled
        };
        p.fill_shape(rounded(bar, 2.0), color);
    }
    grip(p, l, disabled);
    if let Some(hit) = c.kbd
        && let Some((b, radius)) = l.ring(hit)
    {
        // Figma `128:1898`: `color/focus-ring`, 2 px, öğeden 2 px dışta.
        p.stroke_shape(
            rounded(b.inflate(3.0), radius + 3.0),
            c.c(tokens::color::FOCUS_RING),
            2.0,
        );
    }
}

fn source(p: &mut Painter<'_>, l: FloatLayout, c: &FloatCtx<'_>, disabled: Color) {
    p.text(
        &c.texts.lyrics_source,
        l.source(),
        style(tokens::r#type::TYPE_11, 500, disabled, Align::Center),
    );
}

/// Sağ alt boyut tutamağı: iki çapraz çizgi.
fn grip(p: &mut Painter<'_>, l: FloatLayout, color: Color) {
    let g = l.grip();
    for k in [0.0f32, 5.0] {
        let x = g.x + k;
        let len = g.w - k;
        // Çapraz çizgi, ince dikdörtgenlerle (D2D çizgi yerine dolgu; 1,2 DIP).
        let steps = (len / 1.2).max(1.0) as i32;
        for s in 0..steps {
            let d = s as f32 * 1.2;
            p.fill_shape(
                rounded(r(x + len - d - 1.2, g.y + k + d, 1.2, 1.2), 0.0),
                color,
            );
        }
    }
}

/// Satır katmanı: görünen alan, satır adımı ve kimlik.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LineArea {
    pub key: LayerKey,
    pub step: f32,
}

/// Söz satırlarının katmanı (satır yoksa `None`).
pub(crate) fn line_layer(c: &FloatCtx<'_>) -> Option<LineArea> {
    let v = c.content.filter(|v| v.media().is_some())?;
    let (rect, step) = match c.lyrics? {
        LyricsState::Synced(_) => (c.layout.synced_area(), SYNCED_STEP),
        LyricsState::Plain(_) => (c.layout.plain_area(), PLAIN_STEP),
        _ => return None,
    };
    Some(LineArea {
        key: paint::layer_key(c.lyrics, c.scroll, v.progress, c.now, rect),
        step,
    })
}

/// Katmanın içi (görünen alan `(0, 0)`'dan; `slide` kadar taşan satırlar da çizilir).
/// Senkron: etkin satır büyük ve kalın, komşular ikincil, uzaklar soluk.
pub(crate) fn lines(p: &mut Painter<'_>, c: &FloatCtx<'_>, slide: f32) {
    let Some(LineArea { key, step }) = line_layer(c) else {
        return;
    };
    let primary = c.c(tokens::color::TEXT_PRIMARY);
    let secondary = c.c(tokens::color::TEXT_SECONDARY);
    let disabled = c.c(tokens::color::TEXT_DISABLED);
    let a = key.rect;
    // Konumdaki satırın merkezi: senkronda ortada, düz metinde üstte.
    let anchor = match c.lyrics {
        Some(LyricsState::Plain(_)) => step / 2.0,
        _ => a.h / 2.0,
    };
    let first = ((-slide.max(0.0) - step / 2.0 - anchor) / step).floor() as i64;
    let last = ((a.h - slide.min(0.0) + step / 2.0 - anchor) / step).ceil() as i64;
    for k in first..=last {
        if key.unsynced && k >= c.layout.sync_row() {
            break;
        }
        let idx = key.pos + k;
        let Ok(i) = usize::try_from(idx) else {
            continue;
        };
        let (text, active, color) = match c.lyrics {
            Some(LyricsState::Synced(l)) => {
                let Some(line) = l.get(i) else { continue };
                let color = match k.abs() {
                    _ if idx == key.active => primary,
                    0 | 1 => secondary,
                    _ => disabled,
                };
                (line.text.as_str(), idx == key.active, color)
            }
            Some(LyricsState::Plain(l)) => {
                let Some(line) = l.get(i) else { continue };
                (line.as_str(), false, secondary)
            }
            _ => continue,
        };
        let (size, weight, h) = if active {
            (20.0, 600, 26.0)
        } else {
            (15.0, 500, 20.0)
        };
        p.text(
            if text.is_empty() { "♪" } else { text },
            r(0.0, anchor + k as f32 * step - h / 2.0, a.w, h),
            style(size, weight, color, c.align),
        );
    }
}

fn status(
    p: &mut Painter<'_>,
    a: RectDip,
    title: &str,
    body: &str,
    primary: Color,
    secondary: Color,
) {
    p.text(
        title,
        r(a.x, a.y + a.h / 2.0 - 24.0, a.w, 22.0),
        style(17.0, 600, primary, Align::Center),
    );
    p.text(
        body,
        r(a.x, a.y + a.h / 2.0 + 2.0, a.w, 18.0),
        style(tokens::r#type::TYPE_13, 400, secondary, Align::Center),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_follows_figma_at_default_size() {
        let l = FloatLayout::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        assert_eq!(l.close(), RectDip::new(331.0, 13.0, 32.0, 32.0));
        assert_eq!(l.back(), RectDip::new(289.0, 13.0, 32.0, 32.0));
        assert_eq!(l.toggle().y + l.toggle().h, 296.0 - 21.0);
        // Satırlar başlıkla kaynak yazısı arasında, kaynak ilerlemenin üstünde.
        assert!(l.lines().y >= 57.0 && l.lines().bottom() <= l.source().y);
        assert!(l.source().bottom() <= l.progress_row().y);
        assert!(l.progress_row().bottom() <= l.controls_y());
    }

    #[test]
    fn resizing_grows_the_lines_area_only() {
        let a = FloatLayout::new(380.0, 296.0);
        let b = FloatLayout::new(380.0, 400.0);
        assert_eq!(b.lines().h - a.lines().h, 104.0);
        assert_eq!(a.title().y, b.title().y);
        // En küçük boyutun altına inmez.
        let m = FloatLayout::new(10.0, 10.0);
        assert_eq!((m.w, m.h), MIN_SIZE);
        assert!(m.lines().h > 0.0);
        // Satır alanları her boyutta pencerenin söz alanında kalır.
        for l in [a, b, m] {
            let s = l.synced_area();
            assert!(s.y >= l.lines().y - 1.0 && s.bottom() <= l.lines().bottom() + 1.0);
            assert!(l.plain_area().bottom() <= l.lines().bottom() + 0.01);
            assert!(l.plain_rows() >= 1);
        }
        assert_eq!(a.synced_area().h, 122.0, "varsayılan boyda beş satır");
    }

    #[test]
    fn minimized_controls_give_room_to_lyrics_and_open_below() {
        let full = FloatLayout::new(380.0, 296.0);
        let closed = full.with(Controls::Closed);
        assert!(closed.lines().h > full.lines().h);
        // Açılınca pencere uzar; söz alanı aynı kalır.
        let open = FloatLayout::new(380.0, 296.0 + DRAWER_H).with(Controls::Open);
        assert_eq!(open.lines(), closed.lines());
        assert!(open.volume_handle().bottom() <= open.drawer().y);
        let at = |b: RectDip| (b.x + b.w / 2.0, b.y + b.h / 2.0);
        for l in [closed, open] {
            let (x, y) = at(l.drawer());
            assert_eq!(l.hit(x, y, true, false, false), FHit::Drawer);
        }
        let (x, y) = at(closed.toggle());
        assert_ne!(closed.hit(x, y, true, false, false), FHit::Toggle);
        let (x, y) = at(open.toggle());
        assert_eq!(open.hit(x, y, true, false, false), FHit::Toggle);
    }

    #[test]
    fn hits_and_frame() {
        let l = FloatLayout::new(380.0, 296.0);
        let at = |b: RectDip| (b.x + b.w / 2.0, b.y + b.h / 2.0);
        let (x, y) = at(l.close());
        assert_eq!(l.hit(x, y, true, false, false), FHit::Close);
        assert_eq!(l.nchit(x, y), NcHit::Client, "düğme taşımaz");
        let (x, y) = at(l.toggle());
        assert_eq!(l.hit(x, y, true, false, false), FHit::Toggle);
        assert_eq!(
            l.hit(x, y, false, false, false),
            FHit::None,
            "medya yokken kontrol yok"
        );
        let (x, y) = at(l.volume_handle());
        assert_eq!(l.hit(x, y, true, false, false), FHit::Volume);
        let t = l.track();
        assert_eq!(
            l.hit(t.x + t.w / 2.0, t.y + 2.0, true, false, false),
            FHit::Progress(0.5)
        );
        let a = l.synced_area();
        let mid = a.y + a.h / 2.0;
        assert_eq!(l.hit(190.0, mid, true, false, false), FHit::Line(0));
        assert_eq!(
            l.hit(190.0, mid + SYNCED_STEP, true, false, false),
            FHit::Line(1)
        );
        assert_eq!(l.hit(190.0, mid, false, false, false), FHit::None);
        assert_eq!(l.nchit(150.0, 20.0), NcHit::Caption);
        assert_eq!(l.nchit(375.0, 291.0), NcHit::ResizeBottomRight);
        assert_eq!(l.nchit(190.0, 150.0), NcHit::Client);
    }

    #[test]
    fn sync_button_stays_clear_of_controls() {
        for (w, h) in [MIN_SIZE, DEFAULT_SIZE, (600.0, 600.0)] {
            let l = FloatLayout::new(w, h);
            let b = l.sync_button();
            assert!(b.y >= l.lines().y && b.bottom() <= l.progress_row().y);
            let (x, y) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
            assert_eq!(l.hit(x, y, true, false, true), FHit::Sync);
            assert_ne!(l.hit(x, y, true, false, false), FHit::Sync);
        }
    }
}

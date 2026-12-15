// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Medya içeriğinin yerleşimi ve isabet testi (M-02..M-05). Ölçüler Figma'dandır.
//!
//! Tasarım v2 (2026-11-30, docs/tasarim/arayuz.md): kapalı 220×36, hover 236×40, açık
//! panel 400 genişlik; açık panel düzenleri eski 420'lik ekranlardan 20 dar.
//! - 02 "Medya çalıyor" (`24:148`): solda dalga, ortada yazı, sağda kapak
//! - hover önizlemesi (`24:551`)
//! - 04 "Medya — varsayılan" (`44:666`): 400×224
//! - 04 "oynatıcı seçici" (`44:1138`): 420×368
//! - 04 "ilerleme sürükleniyor" (`44:1018`)
//! - 08 "Medya yok": 420×168
//! - 04 "Medya + şarkı sözleri" (`44:1286`): 420×336
//! - 04 "Medya — söz bulunamadı" (`44:1409`): 420×266
//! - 08 "Söz servisi yanıt vermedi" (`70:811`): 420×266
//!
//! Bütün dikdörtgenler şeklin sol üst köşesine göredir (DIP); çizim ve isabet aynı
//! fonksiyonları kullanır. Saf kod: test edilir.

use ng_render::RectDip;

use crate::scroll;

/// Açık panel yükseklikleri.
pub const OPEN_EMPTY_H: f32 = 168.0;
pub const OPEN_MEDIA_H: f32 = 230.0;
/// Seçicinin altında ses düğmesine kalan yer.
const LIST_FOOT: f32 = 22.0;
/// Seçicide en fazla bu kadar satır (Figma'da 3; daha fazlası gösterilmez).
pub const MAX_ROWS: usize = 3;
/// Seçici açıkken en büyük panel yüksekliği (pencere buna göre ölçülür).
pub const OPEN_MAX_H: f32 = LIST_Y + 6.0 + ROW_STEP * MAX_ROWS as f32 + LIST_FOOT;

/// Modül sekmeleri: x 30'dan 36×28, adım 38 (Figma "Bileşen/Modül Sekmeleri"; v2: 400 genişlik).
pub const TAB_COUNT: usize = 9;
/// Modülü olan sekmeler.
pub const TAB_MEDIA: usize = 0;
pub const TAB_POMODORO: usize = 1;
pub const TAB_CALENDAR: usize = 2;
pub const TAB_SHELF: usize = 3;
pub const TAB_TOOLS: usize = 6;
pub const TAB_AGENT: usize = 7;
pub const TAB_NOTIFY: usize = 8;
const TAB_X: f32 = 30.0;
const TAB_Y: f32 = 16.0;
const TAB_W: f32 = 36.0;
const TAB_H: f32 = 28.0;
const TAB_STEP: f32 = 38.0;

const LIST_Y: f32 = 220.0;
const ROW_STEP: f32 = 42.0;

/// Panelde fare neyin üstünde.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Hit {
    #[default]
    None,
    Tab(usize),
    Prev,
    Toggle,
    Next,
    Lyrics,
    Chip,
    /// İlerleme çubuğu; oran 0–1.
    Progress(f32),
    /// Seçici satırı (sıra).
    Row(usize),
    /// Söz görünümü: "Pencereye al" (M-07).
    PopOut,
    /// Söz servisi hatası: "Tekrar dene".
    Retry,
    /// Ses çubuğunun tutamacı.
    Volume,
    /// Güncelleme bildiriminin düğmesi (kısa genişleme).
    Notice,
    /// Söz satırı: ortadaki satıra göre sıra.
    Line(i8),
    /// "Senkronize et".
    Sync,
    /// Pomodoro panelinin düğmesi.
    Pomodoro(crate::pomodoro::Button),
    Agent(crate::agent::Button),
    /// Raf ve pano panelinin düğmesi (R-01..R-04).
    Shelf(crate::shelf::Button),
    /// Araçlar / Ekran görüntüsü panelinin düğmesi (`X-10`).
    Tools(crate::tools::Button),
    /// Uygulama bildirimleri panelinin düğmesi (`U-01`).
    Notify(crate::notify::Button),
    /// Ekran görüntüsü alındı bildirimindeki hızlı eylem düğmesi (`X-10`).
    CaptureToast(crate::tools::ToastButton),
    /// Sistem olayı HUD kaydırıcı/ikon etkileşimi (E-03, E-09, X-04).
    System(crate::system::SystemHit),
    /// Kapalı/hover notch sağ ucundaki kamera/mikrofon gizlilik noktası (N-12).
    PrivacyDot,
}

impl Hit {
    /// Aynı öğe mi (ilerlemede oran farkı önemsiz).
    pub fn same_target(self, other: Hit) -> bool {
        match (self, other) {
            (Hit::Progress(_), Hit::Progress(_))
            | (Hit::Line(_), Hit::Line(_))
            | (
                Hit::System(crate::system::SystemHit::Slider(_)),
                Hit::System(crate::system::SystemHit::Slider(_)),
            ) => true,
            (a, b) => a == b,
        }
    }
}

fn r(x: f32, y: f32, w: f32, h: f32) -> RectDip {
    RectDip::new(x, y, w, h)
}

// ---- Kapalı ve hover (tasarım v2, Figma `231:2`; docs/tasarim/arayuz.md) ----
//
// Kapalı 220×36: solda dalga 18×14 (x14), ortada yazı, sağda kapak 22 (sağdan 14).
// Hover 236×40: kapak 24 (sağdan 16), dalga x16. Öğeler şeklin genişliğine ve
// yüksekliğine göre yerleşir.

/// Dalga kutusu (DIP; v2 "Dalga" bileşeni).
const PILL_WAVE: (f32, f32) = (18.0, 14.0);

fn pill_inset(h: f32) -> f32 {
    if h > 38.0 { 16.0 } else { 14.0 }
}
fn pill_cover_side(h: f32) -> f32 {
    if h > 38.0 { 24.0 } else { 22.0 }
}
fn pill_cover(w: f32, h: f32) -> RectDip {
    let (c, i) = (pill_cover_side(h), pill_inset(h));
    r(w - i - c, (h - c) / 2.0, c, c)
}
fn pill_wave(h: f32) -> RectDip {
    let (ww, wh) = PILL_WAVE;
    r(pill_inset(h), (h - wh) / 2.0, ww, wh)
}
/// Orta yazı: hapın ortasına göre simetrik, kapağa ve dalgaya değmeyen genişlikte.
fn pill_title(w: f32, h: f32) -> RectDip {
    let side = pill_inset(h) + pill_cover_side(h) + 8.0;
    let half = (w / 2.0 - side).max(0.0);
    r(w / 2.0 - half, 0.0, 2.0 * half, h)
}

/// Boşta kapalı notch'ta Işıl'ın yeri (Figma v2 `248:20172`): solda 16, dikeyde ortada, 24×22.
pub fn mascot(_w: f32, h: f32) -> RectDip {
    r(MASCOT_PAD, (h - 22.0) / 2.0, 24.0, 22.0)
}
/// Işıl'ın ve sağdaki saatin kenar boşluğu.
pub const MASCOT_PAD: f32 = 16.0;
/// Kapalı/hover notch gizlilik noktası çapı ve iki nokta arası boşluk (N-12, Figma `108:4718`).
pub const PRIVACY_DOT: f32 = 7.0;
pub const PRIVACY_GAP: f32 = 4.0;

/// Kapalı/hover notch'ta kamera/mikrofon gizlilik noktalarının alanı (şeklin sol üstüne göre DIP).
pub fn privacy_dots_rect(w: f32, h: f32, has_content: bool, dots: (bool, bool)) -> Option<RectDip> {
    if !dots.0 && !dots.1 {
        return None;
    }
    let dots_w = if dots.0 && dots.1 {
        2.0 * PRIVACY_DOT + PRIVACY_GAP
    } else {
        PRIVACY_DOT
    };
    if has_content {
        Some(r(w - 8.0 - dots_w, 6.0, dots_w, PRIVACY_DOT))
    } else {
        Some(r(
            w - MASCOT_PAD - dots_w,
            (h - PRIVACY_DOT) / 2.0,
            dots_w,
            PRIVACY_DOT,
        ))
    }
}

pub fn closed_cover(w: f32, h: f32) -> RectDip {
    pill_cover(w, h)
}
pub fn closed_title(w: f32, h: f32) -> RectDip {
    pill_title(w, h)
}
pub fn closed_wave(_w: f32, h: f32) -> RectDip {
    pill_wave(h)
}
pub fn hover_cover(w: f32, h: f32) -> RectDip {
    pill_cover(w, h)
}
pub fn hover_wave(_w: f32, h: f32) -> RectDip {
    pill_wave(h)
}
pub fn hover_title(w: f32, h: f32) -> RectDip {
    pill_title(w, h)
}

// ---- Açık panel ----

pub fn tab(i: usize) -> RectDip {
    r(TAB_X + TAB_STEP * i as f32, TAB_Y, TAB_W, TAB_H)
}
/// Gösterilen içeriğin sekmesi: Pomodoro, Takvim, Raf, Agent, aksi halde Medya.
pub fn tab_of(content: Option<&ng_core::ViewState>) -> usize {
    match content {
        Some(v) if v.pomodoro().is_some() => TAB_POMODORO,
        Some(v) if v.calendar().is_some() => TAB_CALENDAR,
        Some(v) if v.shelf().is_some() => TAB_SHELF,
        Some(v) if v.tools().is_some() => TAB_TOOLS,
        Some(v) if v.agent().is_some() => TAB_AGENT,
        Some(v) if v.notify().is_some() => TAB_NOTIFY,
        _ => TAB_MEDIA,
    }
}

pub fn tab_icon(i: usize) -> RectDip {
    let t = tab(i);
    r(t.x + 10.0, t.y + 6.0, 16.0, 16.0)
}
pub fn cover() -> RectDip {
    r(20.0, 56.0, 64.0, 64.0)
}
pub fn title() -> RectDip {
    r(98.0, 69.0, 238.0, 20.0)
}
pub fn subtitle() -> RectDip {
    r(98.0, 91.0, 238.0, 16.0)
}
pub fn wave() -> RectDip {
    r(350.0, 77.0, 30.0, 22.0)
}
pub fn time_left() -> RectDip {
    r(20.0, 135.0, 30.0, 14.0)
}
pub fn time_right() -> RectDip {
    r(340.0, 135.0, 40.0, 14.0)
}
/// İlerleme izi (dinlenme: 4 yüksek).
pub fn track() -> RectDip {
    r(51.0, 140.0, 294.0, 4.0)
}
/// İlerleme izi (hover/sürükleme: 6 yüksek, Figma `44:1018`).
pub fn track_active() -> RectDip {
    r(55.0, 139.0, 290.0, 6.0)
}
/// İlerleme isabet alanı: izin çevresindeki satır.
pub fn progress_hit() -> RectDip {
    r(45.0, 128.0, 306.0, 28.0)
}
/// Sürükleme düğmesi (24,8×16) ve zaman balonu (37×18, düğmenin üstünde).
pub const KNOB: (f32, f32) = (24.8, 16.0);
pub const BUBBLE: (f32, f32) = (37.0, 18.0);

/// Oynatıcı seçici: harf kutusu + ok (kullanıcı isteği 2026-11-29: küçük; ad listede).
pub fn chip() -> RectDip {
    r(20.0, 172.0, 56.0, 28.0)
}
pub fn chip_tile() -> RectDip {
    r(28.0, 176.0, 20.0, 20.0)
}
pub fn chip_arrow() -> RectDip {
    r(54.0, 179.0, 14.0, 14.0)
}
/// Kontroller panelin ortasında (merkez x200; kullanıcı isteği 2026-11-29, v2 genişliği).
pub fn prev() -> RectDip {
    r(140.0, 170.0, 32.0, 32.0)
}
pub fn toggle() -> RectDip {
    r(178.0, 164.0, 44.0, 44.0)
}
pub fn next() -> RectDip {
    r(228.0, 170.0, 32.0, 32.0)
}
pub fn lyrics() -> RectDip {
    r(348.0, 170.0, 32.0, 32.0)
}
/// Ses düğmesi: hoparlör ve o anki düzeyi gösteren ince çizgi (Figma `268:32503`: 93
/// geniş, panelin altında ortalı). `h`: panelin yüksekliği.
pub fn volume_handle(h: f32) -> RectDip {
    r((400.0 - 93.0) / 2.0, h - 19.0, 93.0, 14.0)
}
/// Ses düğmesinin isabet alanı: alt kenar payına kadar.
fn volume_hit(h: f32) -> RectDip {
    r(140.0, h - 21.0, 120.0, 29.0)
}
/// Düğmenin içindeki ikon (32'lik düğmede 20, 44'lükte 24; ortalı).
pub fn icon_in(b: RectDip) -> RectDip {
    let s = if b.w > 40.0 { 24.0 } else { 20.0 };
    r(b.x + (b.w - s) / 2.0, b.y + (b.h - s) / 2.0, s, s)
}

// ---- Oynatıcı seçici ----

pub fn list(rows: usize) -> RectDip {
    r(
        20.0,
        LIST_Y,
        360.0,
        6.0 + ROW_STEP * rows.min(MAX_ROWS) as f32,
    )
}
pub fn row(i: usize) -> RectDip {
    r(24.0, LIST_Y + 4.0 + ROW_STEP * i as f32, 352.0, 40.0)
}
pub fn row_icon(i: usize) -> RectDip {
    let b = row(i);
    r(36.0, b.y + 10.0, 20.0, 20.0)
}
pub fn row_title(i: usize) -> RectDip {
    let b = row(i);
    r(68.0, b.y + 3.0, 255.0, 18.0)
}
pub fn row_sub(i: usize) -> RectDip {
    let b = row(i);
    r(68.0, b.y + 21.0, 255.0, 16.0)
}
pub fn row_right(i: usize) -> RectDip {
    let b = row(i);
    r(323.0, b.y + 12.0, 41.0, 16.0)
}

/// Açık panelin yüksekliği: medya yoksa boş durum, seçici açıksa satır sayısına göre.
pub fn open_height(has_media: bool, selector_rows: Option<usize>) -> f32 {
    match (has_media, selector_rows) {
        (false, _) => OPEN_EMPTY_H,
        (true, None) => OPEN_MEDIA_H,
        (true, Some(n)) => {
            let n = n.clamp(1, MAX_ROWS);
            LIST_Y + 6.0 + ROW_STEP * n as f32 + LIST_FOOT
        }
    }
}

// ---- Boş durum (Figma 08) ----

pub fn empty_icon() -> RectDip {
    r(186.0, 62.0, 28.0, 28.0)
}
pub fn empty_title() -> RectDip {
    r(20.0, 98.0, 360.0, 20.0)
}
pub fn empty_body() -> RectDip {
    r(20.0, 126.0, 360.0, 16.0)
}

// ---- Söz görünümü (M-06) ----

/// Söz görünümünün yerleşimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsLayout {
    /// Senkron ya da düz satırlar (Figma `44:1286`, 420×336).
    Lines,
    /// Yükleniyor, bulunamadı, enstrümantal (Figma `44:1409`, 420×266).
    Status,
    /// Servis yanıt vermedi (Figma 08 `70:811`, 420×266; kontrol satırı yok).
    Error,
}

impl LyricsLayout {
    pub fn height(self) -> f32 {
        match self {
            LyricsLayout::Lines => 342.0,
            LyricsLayout::Status | LyricsLayout::Error => 272.0,
        }
    }

    /// Medya görünümündeki ilerleme ve kontrol satırlarının bu yerleşimdeki kayması
    /// (Figma: söz ekranında 112, bulunamadı ekranında 42). Hata ekranında kontrol yok.
    pub fn controls_dy(self) -> Option<f32> {
        match self {
            LyricsLayout::Lines => Some(112.0),
            LyricsLayout::Status => Some(42.0),
            LyricsLayout::Error => None,
        }
    }
}

/// Dikdörtgeni dikey kaydırır.
pub fn down(b: RectDip, dy: f32) -> RectDip {
    r(b.x, b.y + dy, b.w, b.h)
}

pub fn lyr_cover() -> RectDip {
    r(20.0, 56.0, 40.0, 40.0)
}
/// Başlık: "Pencereye al" düğmesi varsa dar (Figma 236), yoksa geniş (282).
pub fn lyr_title(popout: bool) -> RectDip {
    r(74.0, 57.0, if popout { 216.0 } else { 262.0 }, 20.0)
}
pub fn lyr_subtitle(popout: bool) -> RectDip {
    r(74.0, 79.0, if popout { 216.0 } else { 262.0 }, 16.0)
}
pub fn lyr_wave(popout: bool) -> RectDip {
    r(if popout { 304.0 } else { 350.0 }, 65.0, 30.0, 22.0)
}
pub fn popout() -> RectDip {
    r(348.0, 60.0, 32.0, 32.0)
}
/// Söz satırlarının görünen alanı (kayan katman). Figma 108–232; altına "Sözler: LRCLIB"
/// yazısı sığsın diye 112'ye indi (kullanıcı kararı 2026-11-29).
pub fn lines_area() -> RectDip {
    r(20.0, 108.0, 360.0, 112.0)
}
/// "Senkronize et" (M-06): görünüm etkin satırdan ayrıyken alttaki satırın yerinde
/// (Figma `295:31911`).
pub fn sync_button() -> RectDip {
    r(152.0, 196.0, 96.0, 24.0)
}
/// Kaynak yazısı (SRS 8.1 #13; Figma'da yok, yeri kullanıcı kararı).
pub fn source() -> RectDip {
    r(20.0, 220.0, 360.0, 14.0)
}
/// Satır alanında etkin satırın merkezi ve satır adımı (Figma: komşu 18, etkin 20 yüksek).
pub const LINE_ACTIVE_Y: f32 = 54.0;
/// Adım eşittir: satırlar kayarken aralıkları değişmez (Figma 23 + 22).
pub const LINE_STEP: f32 = 22.5;
/// Görünen satır sayısı.
pub const LINE_ROWS: usize = 5;
/// "Senkronize et" görünürken yerini aldığı satır (ortadakine göre).
pub const SYNC_ROW: i8 = 2;

pub fn status_icon() -> RectDip {
    r(188.0, 116.0, 24.0, 24.0)
}
pub fn status_title() -> RectDip {
    r(20.0, 146.0, 360.0, 18.0)
}
pub fn status_body() -> RectDip {
    r(20.0, 170.0, 360.0, 16.0)
}
pub fn error_icon() -> RectDip {
    r(186.0, 114.0, 28.0, 28.0)
}
pub fn error_title() -> RectDip {
    r(20.0, 150.0, 360.0, 20.0)
}
pub fn error_body() -> RectDip {
    r(20.0, 178.0, 360.0, 32.0)
}
pub fn retry() -> RectDip {
    r(139.0, 218.0, 122.0, 28.0)
}
pub fn retry_icon() -> RectDip {
    r(152.0, 224.0, 16.0, 16.0)
}
pub fn retry_text() -> RectDip {
    r(172.0, 223.0, 76.0, 18.0)
}

/// Söz görünümünde isabet testi.
/// `unsynced`: "Senkronize et" görünüyor.
pub fn hit_test_lyrics(x: f32, y: f32, layout: LyricsLayout, unsynced: bool) -> Hit {
    let inside = |b: RectDip| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    if let Some(i) = (0..TAB_COUNT).find(|&i| inside(tab(i))) {
        return Hit::Tab(i);
    }
    match layout {
        LyricsLayout::Lines => {
            if inside(popout()) {
                return Hit::PopOut;
            }
            if let Some(dy) = layout.controls_dy()
                && inside(down(progress_hit(), dy))
            {
                let t = track();
                return Hit::Progress(((x - t.x) / t.w).clamp(0.0, 1.0));
            }
            if unsynced && inside(sync_button()) {
                return Hit::Sync;
            }
            let a = lines_area();
            if inside(a)
                && let Some(k) = scroll::row_at(y - a.y, a.h, LINE_ACTIVE_Y, LINE_STEP)
                && !(unsynced && k >= SYNC_ROW)
            {
                return Hit::Line(k);
            }
        }
        LyricsLayout::Error => {
            if inside(retry()) {
                return Hit::Retry;
            }
        }
        LyricsLayout::Status => {}
    }
    if let Some(dy) = layout.controls_dy() {
        for (b, h) in [
            (prev(), Hit::Prev),
            (toggle(), Hit::Toggle),
            (next(), Hit::Next),
            (lyrics(), Hit::Lyrics),
            (chip(), Hit::Chip),
        ] {
            if inside(down(b, dy)) {
                return h;
            }
        }
    }
    if inside(volume_hit(layout.height())) {
        return Hit::Volume;
    }
    Hit::None
}

/// İsabet testi (şeklin sol üstüne göre DIP). `media` yoksa yalnızca sekmeler; seçici
/// açıksa satırlar da.
pub fn hit_test(x: f32, y: f32, media: bool, selector_rows: Option<usize>) -> Hit {
    let inside = |b: RectDip| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    if let Some(i) = (0..TAB_COUNT).find(|&i| inside(tab(i))) {
        return Hit::Tab(i);
    }
    if !media {
        return Hit::None;
    }
    if inside(progress_hit()) {
        let t = track();
        return Hit::Progress(((x - t.x) / t.w).clamp(0.0, 1.0));
    }
    for (b, h) in [
        (prev(), Hit::Prev),
        (toggle(), Hit::Toggle),
        (next(), Hit::Next),
        (lyrics(), Hit::Lyrics),
        (chip(), Hit::Chip),
    ] {
        if inside(b) {
            return h;
        }
    }
    if let Some(n) = selector_rows
        && let Some(i) = (0..n.min(MAX_ROWS)).find(|&i| inside(row(i)))
    {
        return Hit::Row(i);
    }
    if inside(volume_hit(open_height(media, selector_rows))) {
        return Hit::Volume;
    }
    Hit::None
}

/// Süre biçimi: `m:ss`, bir saati aşarsa `s:mm:ss`.
pub fn clock(d: std::time::Duration) -> String {
    let s = d.as_secs();
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn center(b: RectDip) -> (f32, f32) {
        (b.x + b.w / 2.0, b.y + b.h / 2.0)
    }

    #[test]
    fn buttons_hit_at_their_centers() {
        for (b, h) in [
            (prev(), Hit::Prev),
            (toggle(), Hit::Toggle),
            (next(), Hit::Next),
            (lyrics(), Hit::Lyrics),
            (chip(), Hit::Chip),
            (tab(0), Hit::Tab(0)),
            (tab(8), Hit::Tab(8)),
        ] {
            let (x, y) = center(b);
            assert_eq!(hit_test(x, y, true, None), h, "{h:?}");
        }
        // Ses düğmesi kontrollere ve seçici listesine değmez.
        assert!(volume_hit(OPEN_MEDIA_H).y >= toggle().y + toggle().h);
        for n in 1..=MAX_ROWS {
            let l = list(n);
            assert!(volume_handle(open_height(true, Some(n))).y >= l.y + l.h);
        }
        let (x, y) = center(volume_handle(OPEN_MEDIA_H));
        assert_eq!(hit_test(x, y, true, None), Hit::Volume);
        assert_eq!(hit_test(x, y, false, None), Hit::None, "medya yokken yok");
        for l in [
            LyricsLayout::Lines,
            LyricsLayout::Status,
            LyricsLayout::Error,
        ] {
            let (x, y) = center(volume_handle(l.height()));
            assert_eq!(hit_test_lyrics(x, y, l, false), Hit::Volume);
        }
        // Boşluklar: kapak, başlık, kenar.
        for (x, y) in [center(cover()), center(title()), (5.0, 5.0), (410.0, 220.0)] {
            assert_eq!(hit_test(x, y, true, None), Hit::None, "({x}, {y})");
        }
    }

    #[test]
    fn progress_ratio_is_clamped() {
        let t = track();
        let y = t.y + 1.0;
        assert_eq!(hit_test(t.x, y, true, None), Hit::Progress(0.0));
        assert_eq!(hit_test(t.x + t.w / 2.0, y, true, None), Hit::Progress(0.5));
        assert_eq!(hit_test(t.x - 4.0, y, true, None), Hit::Progress(0.0));
        assert_eq!(hit_test(t.x + t.w + 4.0, y, true, None), Hit::Progress(1.0));
        assert!(Hit::Progress(0.1).same_target(Hit::Progress(0.9)));
        assert!(!Hit::Prev.same_target(Hit::Next));
    }

    #[test]
    fn rows_only_when_selector_open() {
        let (x, y) = center(row(1));
        assert_eq!(hit_test(x, y, true, None), Hit::None);
        assert_eq!(hit_test(x, y, true, Some(3)), Hit::Row(1));
        assert!(
            !matches!(hit_test(x, y, true, Some(1)), Hit::Row(_)),
            "yalnız bir satır var"
        );
        // Medya yokken yalnızca sekmeler.
        let (x, y) = center(toggle());
        assert_eq!(hit_test(x, y, false, None), Hit::None);
    }

    #[test]
    fn heights_follow_figma() {
        assert_eq!(open_height(false, None), 168.0);
        assert_eq!(open_height(true, None), 230.0);
        assert_eq!(
            open_height(true, Some(3)),
            374.0,
            "Figma 44:1138 + ses düğmesi"
        );
        assert_eq!(open_height(true, Some(9)), OPEN_MAX_H);
        assert_eq!(OPEN_MAX_H, 374.0);
        assert_eq!(list(3).h, 132.0);
        assert_eq!(row(2).y, 308.0);
        // Satırlar listenin içinde.
        assert!(row(2).y + row(2).h <= list(3).y + list(3).h);
    }

    #[test]
    fn controls_are_centered() {
        let (p, n) = (prev(), next());
        assert_eq!((p.x + n.x + n.w) / 2.0, 200.0, "grup panelin ortasında");
        let t = toggle();
        assert_eq!(t.x + t.w / 2.0, 200.0);
        assert!(chip().x + chip().w < p.x, "seçici kontrollerle çakışmaz");
    }

    #[test]
    fn layout_fits_panel_width() {
        for b in [lyrics(), wave(), time_right(), tab(TAB_COUNT - 1), track()] {
            assert!(b.x + b.w <= 400.0 + 1e-3, "{b:?}");
        }
        assert_eq!(tab(8).x + tab(8).w, 370.0, "9 sekme 340 DIP, ortalı");
    }

    #[test]
    fn lyrics_layout_follows_figma() {
        use LyricsLayout::*;
        assert_eq!(Lines.height(), 342.0, "Figma 44:1286 + ses düğmesi");
        assert_eq!(Status.height(), 272.0, "Figma 44:1409 + ses düğmesi");
        assert!(Lines.height() <= OPEN_MAX_H, "pencere 374'e göre ölçülü");
        // Figma 44:1286: ilerleme y244 (bileşen; iz +8), kontroller y276.
        assert_eq!(down(track(), 112.0).y, 252.0);
        assert_eq!(down(toggle(), 112.0).y, 276.0);
        assert_eq!(down(lyrics(), 112.0).y, 282.0);
        // Figma 44:1409: kontroller y206.
        assert_eq!(down(toggle(), 42.0).y, 206.0);
        assert!(down(toggle(), 42.0).bottom() <= Status.height());
        // Satırlar, kaynak yazısı ve ilerleme üst üste binmez.
        assert!(lines_area().bottom() <= source().y);
        assert!(source().bottom() <= down(progress_hit(), 112.0).y + 8.0);
        // Uzak satırlar alanın içinde.
        let half = 9.0;
        assert!(LINE_ACTIVE_Y - 2.0 * LINE_STEP - half >= 0.0);
        assert!(LINE_ACTIVE_Y + 2.0 * LINE_STEP + half <= lines_area().h);
    }

    #[test]
    fn lyrics_hits() {
        use LyricsLayout::*;
        let c = |b: RectDip| center(b);
        let (x, y) = c(popout());
        assert_eq!(hit_test_lyrics(x, y, Lines, false), Hit::PopOut);
        assert_eq!(hit_test_lyrics(x, y, Status, false), Hit::None);
        let (x, y) = c(down(toggle(), 112.0));
        assert_eq!(hit_test_lyrics(x, y, Lines, false), Hit::Toggle);
        let (x, y) = c(down(lyrics(), 42.0));
        assert_eq!(hit_test_lyrics(x, y, Status, false), Hit::Lyrics);
        assert_eq!(
            hit_test_lyrics(x, y, Error, false),
            Hit::None,
            "hata ekranında kontrol yok"
        );
        let (x, y) = c(retry());
        assert_eq!(hit_test_lyrics(x, y, Error, false), Hit::Retry);
        let t = down(track(), 112.0);
        assert_eq!(
            hit_test_lyrics(t.x + t.w / 2.0, t.y + 1.0, Lines, false),
            Hit::Progress(0.5)
        );
        let (x, y) = c(tab(0));
        assert_eq!(hit_test_lyrics(x, y, Error, false), Hit::Tab(0));
        let (x, y) = c(lines_area());
        assert_eq!(hit_test_lyrics(x, y, Lines, false), Hit::Line(0));
        assert_eq!(
            hit_test_lyrics(x, y - LINE_STEP, Lines, false),
            Hit::Line(-1)
        );
        assert_eq!(hit_test_lyrics(x, y, Status, false), Hit::None);
    }

    #[test]
    fn clock_format() {
        assert_eq!(clock(Duration::from_secs(72)), "1:12");
        assert_eq!(clock(Duration::from_secs(5)), "0:05");
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
    }

    #[test]
    fn sync_button_replaces_bottom_line() {
        use LyricsLayout::Lines;
        let b = sync_button();
        let (x, y) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
        assert_eq!(hit_test_lyrics(x, y, Lines, true), Hit::Sync);
        assert_eq!(hit_test_lyrics(x, y, Lines, false), Hit::Line(SYNC_ROW));
        assert_eq!(hit_test_lyrics(40.0, y, Lines, true), Hit::None);
        assert!(b.bottom() <= source().y);
    }

    #[test]
    fn privacy_dots_align_idle_and_module_pills() {
        assert_eq!(privacy_dots_rect(220.0, 36.0, false, (false, false)), None);
        let one = privacy_dots_rect(220.0, 36.0, false, (true, false)).unwrap();
        assert_eq!((one.w, one.h, one.right()), (7.0, 7.0, 204.0));
        let both = privacy_dots_rect(220.0, 36.0, false, (true, true)).unwrap();
        assert_eq!((both.w, both.h, both.right()), (18.0, 7.0, 204.0));
        let media = privacy_dots_rect(220.0, 36.0, true, (true, true)).unwrap();
        assert_eq!((media.y, media.right()), (6.0, 212.0));
    }
}

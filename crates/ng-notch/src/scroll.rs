// SPDX-License-Identifier: MIT
//! Söz satırlarının konumu ve kayması (M-06, M-07): notch ve süzülen pencere ortak kullanır.
//!
//! - Senkron sözlerde görünüm etkin satırı izler. Tekerlek çevrilince serbest gezilir,
//!   [`BROWSE_BACK`] sonra etkin satıra dönülür.
//! - Düz metinde yalnızca tekerlek kaydırır.
//! - Senkron sözlerde satıra tıklamak şarkıyı o satıra sarar; görünüm o satıra gelir.
//! - Konum değişince satırlar eski yerinden yenisine kayar; önceki kayma bitmeden yenisi
//!   başlarsa kalan yol eklenir, sıçrama olmaz.
//!
//! Saf kod: test edilir. Kaymayı compositor oynatır, uygulama kare üretmez.

use std::time::{Duration, Instant};

use ng_core::LyricsState;
use ng_render::RectDip;

/// Tekerlek durduktan sonra etkin satıra dönüş.
pub(crate) const BROWSE_BACK: Duration = Duration::from_secs(4);
/// Figma 04 söz ekranı: "satır geçişi 240 ms yukarı kaydırma".
pub(crate) const SLIDE: f64 = 0.24;
/// Bir tekerlek çentiği 120 birimdir ve iki satır kaydırır.
const UNITS_PER_ROW: i32 = 60;
/// Bundan uzun atlamalar (sarma) kaymaz, doğrudan yeni yerinde belirir.
const MAX_SLIDE_ROWS: f32 = 6.5;

/// Kullanıcının kaydırması.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Scroll {
    /// Gezilen satır (senkron: ortadaki, düz metin: ilk görünen). `None`: kendiliğinden.
    browse: Option<i64>,
    /// Satıra tamamlanmamış tekerlek birimi (dokunmatik yüzey küçük adımlar gönderir).
    rest: i32,
}

impl Scroll {
    /// Görünümün konumu. `active`: etkin satır (`-1`: ilk satırdan önce).
    pub fn position(self, state: Option<&LyricsState>, active: i64) -> i64 {
        match state {
            Some(LyricsState::Synced(_)) => self.browse.unwrap_or(active),
            Some(LyricsState::Plain(_)) => self.browse.unwrap_or(0),
            _ => 0,
        }
    }

    /// Tekerlek. `rows`: görünen satır sayısı. Konum değiştiyse `true`.
    pub fn wheel(
        &mut self,
        delta: i16,
        state: Option<&LyricsState>,
        active: i64,
        rows: usize,
    ) -> bool {
        let max = match state {
            Some(LyricsState::Synced(l)) => l.len().saturating_sub(1),
            Some(LyricsState::Plain(l)) => l.len().saturating_sub(rows),
            _ => return false,
        } as i64;
        let units = self.rest - i32::from(delta);
        self.rest = units % UNITS_PER_ROW;
        let step = i64::from(units / UNITS_PER_ROW);
        if step == 0 {
            return false;
        }
        let from = self.position(state, active);
        let to = (from + step).clamp(0, max);
        self.browse = Some(to);
        to != from
    }

    /// Satıra tıklandı (`row`: ortadaki satıra göre sıra, [`row_at`]). Görünüm o satıra
    /// gelir ve gezinme gibi sonra etkin satıra döner. Dönen değer sarılacak zaman; düz
    /// metinde ve satır olmayan yerde `None`.
    pub fn pick(&mut self, state: Option<&LyricsState>, active: i64, row: i8) -> Option<Duration> {
        let Some(LyricsState::Synced(lines)) = state else {
            return None;
        };
        let idx = self.position(state, active) + i64::from(row);
        let at = lines.get(usize::try_from(idx).ok()?)?.at;
        self.browse = Some(idx);
        self.rest = 0;
        Some(at)
    }

    /// Senkron sözlerde geziliyor mu (dönüş zamanlayıcısı gerekir).
    pub fn browsing(self, state: Option<&LyricsState>) -> bool {
        self.browse.is_some() && matches!(state, Some(LyricsState::Synced(_)))
    }
}

/// Satır alanında `y` (alanın üstünden) hangi satıra denk geliyor: ortadaki satıra göre
/// sıra. `center`: ortadaki satırın merkezi. Merkezi alanın dışında kalan satır sayılmaz.
pub(crate) fn row_at(y: f32, area_h: f32, center: f32, step: f32) -> Option<i8> {
    let k = ((y - center) / step).round();
    let c = center + k * step;
    (y >= 0.0 && y < area_h && c >= 0.0 && c <= area_h).then_some(k as i8)
}

/// Söz katmanının kimliği: aynıysa katman yeniden kurulmaz (süre etiketi, hover gibi
/// yeniden çizimlerde kayma baştan başlamasın).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LayerKey {
    /// Satır tamponunun kimliği (yeni sonuç = yeni tampon; 0: yükleniyor yazısı).
    pub lines: usize,
    /// Etkin satır (`-1`: ilk satırdan önce). Düz metinde hep `-1`.
    pub active: i64,
    /// Görünümün konumu ([`Scroll::position`]).
    pub pos: i64,
    pub rect: RectDip,
}

/// Uygulanmış katman ve süren kayma.
#[derive(Debug, Default)]
pub(crate) struct LineLayer {
    applied: Option<Option<LayerKey>>,
    slide: Option<(f32, Instant)>,
}

impl LineLayer {
    /// Katman yeniden kurulmalıysa içeriğin başlayacağı kayma (DIP; artı: aşağıdan gelir).
    pub fn update(&mut self, key: Option<LayerKey>, step: f32, now: Instant) -> Option<f32> {
        if self.applied == Some(key) {
            return None;
        }
        let prev = self.applied.flatten();
        self.applied = Some(key);
        let from = match (prev, key) {
            (Some(p), Some(k)) if p.lines == k.lines && p.rect == k.rect => {
                self.remaining(now) + (k.pos - p.pos) as f32 * step
            }
            _ => 0.0,
        };
        let from = if from.abs() < 0.5 || from.abs() > MAX_SLIDE_ROWS * step {
            0.0
        } else {
            from
        };
        self.slide = (from != 0.0).then_some((from, now));
        Some(from)
    }

    /// Süren kaymanın kalan yolu (compositor'daki yavaşlayan kübikle aynı eğri).
    fn remaining(&self, now: Instant) -> f32 {
        self.slide.map_or(0.0, |(from, at)| {
            let u = (now.duration_since(at).as_secs_f64() / SLIDE).min(1.0) as f32;
            from * (1.0 - u).powi(3)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_core::LyricLine;
    use std::sync::Arc;

    fn synced(n: usize) -> LyricsState {
        LyricsState::Synced(
            (0..n)
                .map(|i| LyricLine {
                    at: Duration::from_secs(i as u64),
                    text: String::new(),
                })
                .collect(),
        )
    }

    fn plain(n: usize) -> LyricsState {
        LyricsState::Plain(Arc::from(vec![String::new(); n]))
    }

    #[test]
    fn synced_follows_active_until_wheel() {
        let st = synced(20);
        let st = Some(&st);
        let mut s = Scroll::default();
        assert_eq!(s.position(st, 5), 5);
        // Bir çentik aşağı: iki satır ileri.
        assert!(s.wheel(-120, st, 5, 5));
        assert_eq!(s.position(st, 5), 7);
        assert!(s.browsing(st));
        // Gezerken şarkı ilerlese de görünüm yerinde kalır.
        assert_eq!(s.position(st, 9), 7);
        assert!(s.wheel(1200, st, 9, 5));
        assert_eq!(s.position(st, 9), 0, "başta durur");
        assert!(!s.wheel(120, st, 9, 5));
        s = Scroll::default();
        assert_eq!(s.position(st, 9), 9, "dönüş");
        assert!(!s.browsing(st));
        // İlk satırdan önce de çevrilebilir.
        assert!(s.wheel(120, st, -1, 5));
        assert_eq!(s.position(st, -1), 0);
    }

    #[test]
    fn click_picks_visible_synced_line() {
        // Notch satır alanı: 112 yüksek, ortadaki satır 54'te, adım 22,5: beş satır.
        let at = |y| row_at(y, 112.0, 54.0, 22.5);
        assert_eq!(at(54.0), Some(0));
        assert_eq!(at(9.0), Some(-2));
        assert_eq!(at(99.0), Some(2));
        assert_eq!(at(111.5), None, "altıncı satır görünmez");
        assert_eq!(at(-1.0), None);
        assert_eq!(at(112.0), None);

        let st = synced(20);
        let st = Some(&st);
        let mut s = Scroll::default();
        assert_eq!(s.pick(st, 5, 2), Some(Duration::from_secs(7)));
        assert_eq!(s.position(st, 5), 7, "tıklanan satır ortaya gelir");
        assert!(s.browsing(st));
        // Gezerken tıklama görünen satıra göredir.
        assert_eq!(s.pick(st, 7, -1), Some(Duration::from_secs(6)));
        assert_eq!(Scroll::default().pick(st, 0, -2), None, "ilk satırdan önce");
        assert_eq!(
            Scroll::default().pick(st, 19, 1),
            None,
            "son satırdan sonra"
        );
        let st = plain(20);
        assert_eq!(Scroll::default().pick(Some(&st), -1, 0), None, "düz metin");
    }

    #[test]
    fn small_touchpad_steps_accumulate() {
        let st = plain(30);
        let st = Some(&st);
        let mut s = Scroll::default();
        for _ in 0..3 {
            assert!(!s.wheel(-15, st, -1, 5));
        }
        assert!(s.wheel(-15, st, -1, 5));
        assert_eq!(s.position(st, -1), 1);
        s.wheel(-12_000, st, -1, 5);
        assert_eq!(s.position(st, -1), 25, "son satır görünürde kalır");
        assert!(!s.browsing(st), "düz metin kendiliğinden dönmez");
        assert!(!Scroll::default().wheel(-120, None, -1, 5));
    }

    #[test]
    fn layer_slides_by_moved_rows() {
        let k = |lines: usize, pos: i64| {
            Some(LayerKey {
                lines,
                active: pos,
                pos,
                rect: RectDip::new(0.0, 0.0, 10.0, 10.0),
            })
        };
        let t = Instant::now();
        let later = t + Duration::from_secs(1);
        let mut l = LineLayer::default();
        assert_eq!(l.update(k(1, 3), 20.0, t), Some(0.0), "ilk gösterim");
        assert_eq!(l.update(k(1, 3), 20.0, t), None, "aynı");
        assert_eq!(l.update(k(1, 4), 20.0, t), Some(20.0), "bir satır ileri");
        // Kayma bitmeden yenisi: kalan yol eklenir.
        assert_eq!(l.update(k(1, 5), 20.0, t), Some(40.0));
        assert_eq!(l.update(k(1, 3), 20.0, later), Some(-40.0), "geri");
        assert_eq!(l.update(k(1, 40), 20.0, later), Some(0.0), "sarma: atlama");
        assert_eq!(l.update(k(2, 41), 20.0, later), Some(0.0), "yeni şarkı");
        assert_eq!(l.update(None, 20.0, later), Some(0.0));
    }
}

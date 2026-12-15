// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Notch durum makinesi (N-02, N-04): kapalı, hover, kısa genişleme, açık.
//!
//! Saf bir indirgeyicidir: girdi alır, yapılacak işleri ([`Effect`]) döner. Pencere,
//! zamanlayıcı ve çizim çağrılarını çalışma zamanı yapar; bu yüzden her kural birim
//! testiyle denetlenir.
//!
//! Kurallar (kullanıcı kararı 2026-11-28, spike 03, Figma 09):
//! - **Kesintisiz açılış (kullanıcı şartı 2026-11-30, docs/tasarim/arayuz.md §5):**
//!   hover tetikleyicisi açıksa fare gelince hap büyümez; fare [`DWELL`] kalınca ya da
//!   tıklanınca kapalıdan açığa tek yayla geçilir (ara Hover adımı yok). Hover
//!   tetikleyicisi kapalıysa fare gelince 0 ms'de Hover şekli (yalnızca büyür) ve
//!   tıklama açar.
//! - Fare çıkınca [`CLOSE_DELAY`] sonra kapanır (histerezis); süre dolmadan geri gelirse
//!   kapanma iptal olur.
//! - Açıkken tıklama kapatmaz (kullanıcı kararı 2026-11-30); panel fare çıkınca
//!   [`CLOSE_DELAY`] sonra ya da kısayolla kapanır. Kısayolla kapatıldığında fare
//!   üstündeyse bekleme yeniden kurulmaz (aksi halde hemen yeniden açılırdı); fare çıkıp
//!   girince kurulur.
//! - Kısayol aç/kapa yapar. Kısayolla açılan panel fare girip çıkana kadar açık kalır.
//! - Olay gelince ([`Input::Pulse`], tetikleyici açıksa) kapalı notch kısa genişler,
//!   [`PULSE_HOLD`] sonra geri döner; kuyruktakiler [`QUEUE_STEP`] arayla gösterilir.
//!   Hover veya açıkken gelen istek kuyruğa girer, notch kapanınca gösterilir.
//! - Gizliyken (N-07, N-10) gelen istekler düşer.

use std::time::Duration;

/// Hover'dan panele geçiş için fare bekleme süresi.
pub const DWELL: Duration = Duration::from_millis(250);
/// Fare çıktıktan sonra kapanma gecikmesi (spike 03).
pub const CLOSE_DELAY: Duration = Duration::from_millis(300);
/// Kısa genişlemenin ekranda kalma süresi (Figma 09).
pub const PULSE_HOLD: Duration = Duration::from_secs(2);
/// Kuyruktaki her kısa genişleme öğesinin süresi (Figma 09).
pub const QUEUE_STEP: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    Closed,
    Hover,
    Short,
    Open,
}

/// Geçişin yayı (Figma Hareket: açılış 300/26, kapanış 380/34, kısa 420/30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpringKind {
    Open,
    Close,
    Short,
    /// Notch'un gizliden ekrana inişi (kullanıcı isteği 2026-11-29: biraz daha yavaş).
    Reveal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Timer {
    Dwell,
    Close,
    Pulse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    PointerEnter,
    PointerLeave,
    Click,
    Hotkey,
    Pulse,
    Elapsed(Timer),
    /// Görünürlük kararı notch'u gizledi (N-07, N-10).
    Hide,
    Show,
    /// Paneli aç (süzülen pencereden "Notch'a geri dön", M-07).
    Open,
    /// Açık paneli kapat (sözler pencereye alındı, M-07).
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Animate {
        to: Phase,
        spring: SpringKind,
    },
    Start(Timer, Duration),
    Stop(Timer),
    /// Sıradaki kısa genişleme öğesine geç (içeriği çalışma zamanı değiştirir).
    NextPulse,
    Visible(bool),
}

/// N-04 tetikleyicileri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Triggers {
    pub hover: bool,
    pub click: bool,
    pub hotkey: bool,
    pub auto_open: bool,
}

impl Triggers {
    pub const ALL: Self = Self {
        hover: true,
        click: true,
        hotkey: true,
        auto_open: true,
    };
}

impl From<&ng_core::config::Triggers> for Triggers {
    fn from(t: &ng_core::config::Triggers) -> Self {
        Self {
            hover: t.hover,
            click: t.click,
            hotkey: t.hotkey,
            auto_open: t.auto_open,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Machine {
    triggers: Triggers,
    phase: Phase,
    inside: bool,
    /// Fare girdikten sonra bekleme henüz kullanılmadı (tıklayla kapatınca düşer).
    dwell_armed: bool,
    /// Gösterilmeyi bekleyen kısa genişleme sayısı (gösterilen hariç).
    queued: usize,
    hidden: bool,
}

impl Machine {
    pub fn new(triggers: Triggers) -> Self {
        Self {
            triggers,
            phase: Phase::Closed,
            inside: false,
            dwell_armed: false,
            queued: 0,
            hidden: false,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Kullanıcı notch'la ilgileniyor mu (fare üstünde, kapalı değil veya sırada kısa genişleme bekliyor).
    /// Görünürlük kararı gizlemeyi buna göre erteler.
    pub fn engaged(&self) -> bool {
        self.inside || self.phase != Phase::Closed || self.queued > 0
    }

    pub fn step(&mut self, input: Input) -> Vec<Effect> {
        let mut fx = Vec::new();
        if self.hidden && !matches!(input, Input::Show) {
            return fx;
        }
        match input {
            Input::PointerEnter => self.on_enter(&mut fx),
            Input::PointerLeave => {
                self.inside = false;
                self.dwell_armed = false;
                fx.push(Effect::Stop(Timer::Dwell));
                match self.phase {
                    Phase::Hover | Phase::Open => {
                        fx.push(Effect::Start(Timer::Close, CLOSE_DELAY));
                    }
                    // Kısa genişleme fare üstündeyken bekletildi; çıkınca süresi yeniden
                    // başlar.
                    Phase::Short => fx.push(Effect::Start(Timer::Pulse, QUEUE_STEP)),
                    Phase::Closed if self.queued > 0 => {
                        self.queued -= 1;
                        fx.push(Effect::NextPulse);
                        self.go(&mut fx, Phase::Short, SpringKind::Short);
                        fx.push(Effect::Start(Timer::Pulse, PULSE_HOLD));
                    }
                    Phase::Closed => {}
                }
            }
            // Açıkken tıklama kapatmaz (kullanıcı kararı 2026-11-30: yanlışlıkla çok
            // kapanıyordu). Panel fare çıkınca, kısayolla ya da gizlenince kapanır.
            Input::Click if self.triggers.click => match self.phase {
                Phase::Open => {}
                Phase::Closed | Phase::Hover | Phase::Short => self.open(&mut fx),
            },
            Input::Hotkey if self.triggers.hotkey => {
                if self.phase == Phase::Open {
                    self.close(&mut fx);
                } else {
                    self.open(&mut fx);
                }
            }
            Input::Click | Input::Hotkey => {}
            Input::Open => {
                if self.phase != Phase::Open {
                    self.open(&mut fx);
                }
            }
            Input::Close => {
                if self.phase == Phase::Open {
                    self.close(&mut fx);
                }
            }
            Input::Pulse => {
                if !self.triggers.auto_open {
                    return fx;
                }
                if self.phase == Phase::Closed && !self.inside {
                    self.go(&mut fx, Phase::Short, SpringKind::Short);
                    fx.push(Effect::Start(Timer::Pulse, PULSE_HOLD));
                } else {
                    self.queued += 1;
                }
            }
            Input::Elapsed(Timer::Dwell) => {
                fx.push(Effect::Stop(Timer::Dwell));
                if self.inside
                    && self.dwell_armed
                    && matches!(self.phase, Phase::Closed | Phase::Hover | Phase::Short)
                {
                    self.dwell_armed = false;
                    self.go(&mut fx, Phase::Open, SpringKind::Open);
                }
            }
            Input::Elapsed(Timer::Close) => {
                fx.push(Effect::Stop(Timer::Close));
                if !self.inside && matches!(self.phase, Phase::Hover | Phase::Open) {
                    self.collapse(&mut fx);
                }
            }
            Input::Elapsed(Timer::Pulse) => {
                fx.push(Effect::Stop(Timer::Pulse));
                if self.phase != Phase::Short || self.inside {
                    return fx;
                }
                if self.queued > 0 {
                    self.queued -= 1;
                    fx.push(Effect::NextPulse);
                    fx.push(Effect::Animate {
                        to: Phase::Short,
                        spring: SpringKind::Short,
                    });
                    fx.push(Effect::Start(Timer::Pulse, QUEUE_STEP));
                } else {
                    self.go(&mut fx, Phase::Closed, SpringKind::Close);
                }
            }
            Input::Hide => {
                self.hidden = true;
                self.inside = false;
                self.dwell_armed = false;
                self.queued = 0;
                for t in [Timer::Dwell, Timer::Close, Timer::Pulse] {
                    fx.push(Effect::Stop(t));
                }
                if self.phase != Phase::Closed {
                    self.go(&mut fx, Phase::Closed, SpringKind::Close);
                }
                fx.push(Effect::Visible(false));
            }
            Input::Show => {
                if self.hidden {
                    self.hidden = false;
                    fx.push(Effect::Visible(true));
                }
            }
        }
        fx
    }

    fn on_enter(&mut self, fx: &mut Vec<Effect>) {
        if self.inside {
            return;
        }
        self.inside = true;
        self.dwell_armed = true;
        fx.push(Effect::Stop(Timer::Close));
        match self.phase {
            // Hover tetikleyicisi açıkken ara büyüme yok: bekleme dolunca tek yayla açılır.
            Phase::Closed if !self.triggers.hover => self.go(fx, Phase::Hover, SpringKind::Open),
            // Fare üstündeyken kısa genişleme bekletilir.
            Phase::Short => fx.push(Effect::Stop(Timer::Pulse)),
            Phase::Closed | Phase::Hover | Phase::Open => {}
        }
        if self.triggers.hover && matches!(self.phase, Phase::Closed | Phase::Hover | Phase::Short)
        {
            fx.push(Effect::Start(Timer::Dwell, DWELL));
        }
    }

    fn open(&mut self, fx: &mut Vec<Effect>) {
        self.dwell_armed = false;
        for t in [Timer::Dwell, Timer::Close, Timer::Pulse] {
            fx.push(Effect::Stop(t));
        }
        self.go(fx, Phase::Open, SpringKind::Open);
    }

    /// Açık paneli kullanıcı isteğiyle kapatır (tıklama, kısayol).
    fn close(&mut self, fx: &mut Vec<Effect>) {
        self.dwell_armed = false;
        for t in [Timer::Dwell, Timer::Close] {
            fx.push(Effect::Stop(t));
        }
        self.collapse(fx);
    }

    /// Hover veya açık durumdan aşağı iner: fare üstündeyse Hover'a, değilse kuyrukta
    /// kısa genişleme varsa ona, yoksa kapalıya.
    fn collapse(&mut self, fx: &mut Vec<Effect>) {
        if self.inside && !self.triggers.hover {
            self.go(fx, Phase::Hover, SpringKind::Close);
        } else if self.queued > 0 {
            self.queued -= 1;
            fx.push(Effect::NextPulse);
            self.go(fx, Phase::Short, SpringKind::Short);
            fx.push(Effect::Start(Timer::Pulse, PULSE_HOLD));
        } else {
            self.go(fx, Phase::Closed, SpringKind::Close);
        }
    }

    fn go(&mut self, fx: &mut Vec<Effect>, to: Phase, spring: SpringKind) {
        if self.phase != to {
            self.phase = to;
            fx.push(Effect::Animate { to, spring });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn animates(fx: &[Effect]) -> Vec<Phase> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::Animate { to, .. } => Some(*to),
                _ => None,
            })
            .collect()
    }

    fn starts(fx: &[Effect], t: Timer) -> bool {
        fx.contains(&Effect::Start(
            t,
            match t {
                Timer::Dwell => DWELL,
                Timer::Close => CLOSE_DELAY,
                Timer::Pulse => PULSE_HOLD,
            },
        )) || (t == Timer::Pulse && fx.contains(&Effect::Start(t, QUEUE_STEP)))
    }

    #[test]
    fn enter_waits_then_opens_in_one_motion() {
        let mut m = Machine::new(Triggers::ALL);
        let fx = m.step(Input::PointerEnter);
        assert!(animates(&fx).is_empty(), "ara Hover büyümesi yok");
        assert!(starts(&fx, Timer::Dwell));
        let fx = m.step(Input::Elapsed(Timer::Dwell));
        assert_eq!(animates(&fx), [Phase::Open]);
        assert!(fx.contains(&Effect::Animate {
            to: Phase::Open,
            spring: SpringKind::Open
        }));
    }

    #[test]
    fn leave_closes_after_delay_with_close_spring() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::PointerEnter);
        m.step(Input::Elapsed(Timer::Dwell));
        let fx = m.step(Input::PointerLeave);
        assert!(animates(&fx).is_empty(), "hemen kapanmaz");
        assert!(starts(&fx, Timer::Close));
        let fx = m.step(Input::Elapsed(Timer::Close));
        assert_eq!(
            fx.iter().find(|e| matches!(e, Effect::Animate { .. })),
            Some(&Effect::Animate {
                to: Phase::Closed,
                spring: SpringKind::Close
            })
        );
    }

    #[test]
    fn reentry_cancels_close() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::PointerEnter);
        m.step(Input::Elapsed(Timer::Dwell));
        m.step(Input::PointerLeave);
        let fx = m.step(Input::PointerEnter);
        assert!(fx.contains(&Effect::Stop(Timer::Close)));
        // Zamanlayıcı yine de gelirse (yarış) fare içerideyken kapanmaz.
        let fx = m.step(Input::Elapsed(Timer::Close));
        assert!(animates(&fx).is_empty());
        assert_eq!(m.phase(), Phase::Open);
    }

    #[test]
    fn click_before_dwell_opens_once() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::PointerEnter);
        // Tek hareket: kapalıdan açığa.
        assert_eq!(animates(&m.step(Input::Click)), [Phase::Open]);
        assert!(animates(&m.step(Input::Elapsed(Timer::Dwell))).is_empty());
    }

    #[test]
    fn leave_before_dwell_does_not_open() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::PointerEnter);
        m.step(Input::PointerLeave);
        // Çıkıştan sonra gelen bekleme zamanlayıcısı açmaz; hap hiç büyümedi.
        let fx = m.step(Input::Elapsed(Timer::Dwell));
        assert!(animates(&fx).is_empty());
        assert!(animates(&m.step(Input::Elapsed(Timer::Close))).is_empty());
        assert_eq!(m.phase(), Phase::Closed);
    }

    #[test]
    fn hover_trigger_off_only_grows() {
        let mut m = Machine::new(Triggers {
            hover: false,
            ..Triggers::ALL
        });
        let fx = m.step(Input::PointerEnter);
        assert_eq!(animates(&fx), [Phase::Hover]);
        assert!(!starts(&fx, Timer::Dwell));
        let fx = m.step(Input::Click);
        assert_eq!(animates(&fx), [Phase::Open]);
    }

    #[test]
    fn click_opens_but_never_closes() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::PointerEnter);
        assert_eq!(animates(&m.step(Input::Click)), [Phase::Open]);
        assert!(m.step(Input::Click).is_empty(), "açıkken tıklama kapatmaz");
        assert_eq!(m.phase(), Phase::Open);
        // Kısayolla kapanır; fare içeride kalsa da yeniden açılmaz.
        assert_eq!(animates(&m.step(Input::Hotkey)), [Phase::Closed]);
        // Bekleme kurulu değil: fare içeride kalsa da yeniden açılmaz.
        assert!(animates(&m.step(Input::Elapsed(Timer::Dwell))).is_empty());
        // Çıkıp girince yeniden kurulur.
        m.step(Input::PointerLeave);
        let fx = m.step(Input::PointerEnter);
        assert!(starts(&fx, Timer::Dwell));
    }

    #[test]
    fn click_trigger_off_is_ignored() {
        let mut m = Machine::new(Triggers {
            click: false,
            hover: false,
            ..Triggers::ALL
        });
        m.step(Input::PointerEnter);
        assert!(m.step(Input::Click).is_empty());
        assert_eq!(m.phase(), Phase::Hover);
    }

    #[test]
    fn hotkey_toggles_and_stays_open_without_pointer() {
        let mut m = Machine::new(Triggers::ALL);
        assert_eq!(animates(&m.step(Input::Hotkey)), [Phase::Open]);
        // Fare hiç girmedi: kapanma zamanlayıcısı kurulmaz.
        assert_eq!(m.phase(), Phase::Open);
        assert_eq!(animates(&m.step(Input::Hotkey)), [Phase::Closed]);
        let mut off = Machine::new(Triggers {
            hotkey: false,
            ..Triggers::ALL
        });
        assert!(off.step(Input::Hotkey).is_empty());
    }

    #[test]
    fn pulse_expands_then_returns() {
        let mut m = Machine::new(Triggers::ALL);
        let fx = m.step(Input::Pulse);
        assert_eq!(
            fx[0],
            Effect::Animate {
                to: Phase::Short,
                spring: SpringKind::Short
            }
        );
        assert!(fx.contains(&Effect::Start(Timer::Pulse, PULSE_HOLD)));
        let fx = m.step(Input::Elapsed(Timer::Pulse));
        assert_eq!(animates(&fx), [Phase::Closed]);
    }

    #[test]
    fn pulses_queue_in_steps() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::Pulse);
        m.step(Input::Pulse);
        m.step(Input::Pulse);
        let fx = m.step(Input::Elapsed(Timer::Pulse));
        assert!(fx.contains(&Effect::NextPulse));
        assert!(fx.contains(&Effect::Start(Timer::Pulse, QUEUE_STEP)));
        let fx = m.step(Input::Elapsed(Timer::Pulse));
        assert!(fx.contains(&Effect::NextPulse));
        let fx = m.step(Input::Elapsed(Timer::Pulse));
        assert_eq!(animates(&fx), [Phase::Closed]);
    }

    #[test]
    fn pulse_while_open_waits_until_close() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::Hotkey);
        assert!(animates(&m.step(Input::Pulse)).is_empty());
        let fx = m.step(Input::Hotkey);
        assert_eq!(animates(&fx), [Phase::Short]);
        assert!(fx.contains(&Effect::NextPulse));
    }

    #[test]
    fn pointer_holds_short_and_can_open_it() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::Pulse);
        let fx = m.step(Input::PointerEnter);
        assert!(fx.contains(&Effect::Stop(Timer::Pulse)));
        assert!(animates(&fx).is_empty(), "kısa genişleme Hover'a küçülmez");
        assert_eq!(
            animates(&m.step(Input::Elapsed(Timer::Dwell))),
            [Phase::Open]
        );
    }

    #[test]
    fn pointer_leave_restarts_short_timer() {
        let mut m = Machine::new(Triggers {
            hover: false,
            ..Triggers::ALL
        });
        m.step(Input::Pulse);
        m.step(Input::PointerEnter);
        let fx = m.step(Input::PointerLeave);
        assert!(fx.contains(&Effect::Start(Timer::Pulse, QUEUE_STEP)));
        assert_eq!(
            animates(&m.step(Input::Elapsed(Timer::Pulse))),
            [Phase::Closed]
        );
    }

    #[test]
    fn auto_open_off_drops_pulses() {
        let mut m = Machine::new(Triggers {
            auto_open: false,
            ..Triggers::ALL
        });
        assert!(m.step(Input::Pulse).is_empty());
        assert_eq!(m.phase(), Phase::Closed);
    }

    #[test]
    fn hidden_ignores_input_and_closes() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::Hotkey);
        let fx = m.step(Input::Hide);
        assert_eq!(animates(&fx), [Phase::Closed]);
        assert!(fx.contains(&Effect::Visible(false)));
        assert!(m.step(Input::Pulse).is_empty());
        assert!(m.step(Input::PointerEnter).is_empty());
        assert_eq!(m.step(Input::Show), [Effect::Visible(true)]);
        assert!(m.step(Input::Show).is_empty());
    }

    #[test]
    fn open_and_close_inputs() {
        let mut m = Machine::new(Triggers::ALL);
        assert!(
            animates(&m.step(Input::Close)).is_empty(),
            "kapalıyken etkisiz"
        );
        assert_eq!(animates(&m.step(Input::Open)), [Phase::Open]);
        assert!(animates(&m.step(Input::Open)).is_empty(), "açıkken etkisiz");
        assert_eq!(animates(&m.step(Input::Close)), [Phase::Closed]);
    }

    #[test]
    fn engaged_tracks_pointer_and_phase() {
        let mut m = Machine::new(Triggers::ALL);
        assert!(!m.engaged());
        m.step(Input::PointerEnter);
        assert!(m.engaged());
        m.step(Input::Elapsed(Timer::Dwell));
        m.step(Input::PointerLeave);
        assert!(m.engaged(), "açıktan kapanış bekleniyor");
        m.step(Input::Elapsed(Timer::Close));
        assert!(!m.engaged());
    }

    #[test]
    fn queued_pulse_while_closed_with_pointer_shows_on_leave() {
        let mut m = Machine::new(Triggers::ALL);
        m.step(Input::PointerEnter);
        m.step(Input::Click);
        assert_eq!(m.phase(), Phase::Open);
        // Panel kapalıya indirildi ama imleç hâlâ içeride.
        m.step(Input::Close);
        assert_eq!(m.phase(), Phase::Closed);
        assert!(m.engaged());
        // Gelen kısa genişleme kuyruğa alınır ve görünürlük kapatmaz.
        assert!(m.step(Input::Pulse).is_empty());
        assert!(m.engaged());
        // İmleç ayrılınca kuyruktaki bildirim anında gösterilir.
        let fx = m.step(Input::PointerLeave);
        assert_eq!(m.phase(), Phase::Short);
        assert!(fx.contains(&Effect::NextPulse));
        assert!(fx.contains(&Effect::Animate {
            to: Phase::Short,
            spring: SpringKind::Short,
        }));
        assert!(fx.contains(&Effect::Start(Timer::Pulse, PULSE_HOLD)));
    }
}

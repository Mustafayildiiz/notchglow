// SPDX-License-Identifier: MIT
//! Notch'ta klavyeyle gezinme (V-08, ADR 0028).
//!
//! Notch etkinleşmeyen bir penceredir: fare ona odak vermez, oynatıcıdaki klavye de
//! bozulmaz. Klavye yalnızca kullanıcı paneli kısayolla açınca gelir: pencere öne alınır,
//! önceki pencere saklanır. Tab/Shift+Tab ve ok tuşları öğeler arasında dolaşır, Enter/Boşluk
//! etkinleştirir, Esc paneli kapatıp odağı önceki pencereye geri verir. Halka (`color/focus-ring`)
//! ilk tuşa basılınca belirir; fareyle tıklayınca kaybolur.

use ng_core::logging;
use ng_platform::shell;
use ng_platform::window::MenuKey;

use super::{Notch, POMODORO};
use crate::panel::{self, Hit};
use crate::state::{Input, Phase};
use crate::{paint, pomodoro};

/// Açık panelde gezinme sırası; her öğe `Hit` olarak panelin fare yolundaki karşılığıdır.
pub(crate) fn order(pomodoro_tab: bool, body: &[Hit]) -> Vec<Hit> {
    let mut o = vec![Hit::Tab(panel::TAB_MEDIA)];
    if pomodoro_tab {
        o.push(Hit::Tab(panel::TAB_POMODORO));
    }
    o.extend_from_slice(body);
    o
}

/// Bir sonraki ya da önceki öğe (kıyıda başa/sona sarar). `cur`: şimdiki sıra; `None`: henüz
/// odak yok (ileri ilkine, geri sonuncuya gider).
pub(crate) fn step(cur: Option<usize>, n: usize, forward: bool) -> usize {
    match (cur, forward) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(c), true) => (c + 1) % n,
        (Some(c), false) => (c + n - 1) % n,
    }
}

impl Notch {
    /// Panelin şu anki gezinme sırası.
    fn kbd_order(&self, i: usize) -> Vec<Hit> {
        let tab = self.selector.get(POMODORO).is_some();
        let content = self.content_for(i);
        if let Some(d) = content.as_ref().and_then(|c| c.pomodoro()) {
            let mut body = Vec::new();
            if let Some(gpu) = &self.gpu {
                let placed = pomodoro::buttons(d, &self.texts.pomodoro, self.focus.on(), &|s| {
                    gpu.text_width(s, pomodoro::LABEL_SIZE, pomodoro::LABEL_WEIGHT)
                });
                body.extend(
                    placed
                        .iter()
                        .filter(|p| p.enabled)
                        .map(|p| Hit::Pomodoro(p.button)),
                );
            }
            return order(tab, &body);
        }
        let Some(m) = content.as_ref().and_then(|c| c.media()) else {
            return order(tab, &[]);
        };
        let mut body = Vec::new();
        let layout = self.layout_of(content.as_ref());
        if layout.is_some_and(|l| l == panel::LyricsLayout::Lines) {
            body.push(Hit::PopOut);
        }
        if layout.is_none_or(|l| l.controls_dy().is_some()) {
            if let Some(n) = paint::selector_rows(content.as_ref(), self.views[i].ui) {
                body.push(Hit::Chip);
                body.extend((0..n).map(Hit::Row));
            } else {
                for (on, h) in [
                    (m.can_prev, Hit::Prev),
                    (m.can_toggle, Hit::Toggle),
                    (m.can_next, Hit::Next),
                    (true, Hit::Lyrics),
                    (true, Hit::Chip),
                ] {
                    if on {
                        body.push(h);
                    }
                }
            }
        }
        body.push(Hit::Volume);
        order(tab, &body)
    }

    /// Panel kısayolla açıldı: klavye notch'a alınır, önceki pencere saklanır.
    pub(super) fn kbd_acquire(&mut self, i: usize, prev: Option<ng_platform::window::Hwnd>) {
        if self.kbd_view.is_some() {
            return;
        }
        if self.views[i].window.activate() {
            self.kbd_view = Some(i);
            self.kbd_prev = prev;
        } else {
            // Sistem öne almaya izin vermedi (ön plan kilidi): panel yine açık, klavye gelmez.
            logging::info("notch", "kbd_activate_refused");
        }
    }

    /// Klavye gezinmesi bitti (panel kapandı ya da Esc): halka silinir; `restore` ise odak
    /// önceki pencereye döner.
    pub(super) fn kbd_release(&mut self, restore: bool) {
        let prev = self.kbd_prev.take();
        let Some(i) = self.kbd_view.take() else {
            return;
        };
        if self.views.get(i).is_some_and(|v| v.ui.kbd.is_some()) {
            self.views[i].ui.kbd = None;
            self.redraw(i);
        }
        if restore && let Some(h) = prev {
            let _ = shell::restore_foreground(h);
        }
    }

    /// Başka pencere öne geçti: halka silinir, odak geri verilmez.
    pub(super) fn kbd_lost(&mut self) {
        self.kbd_release(false);
    }

    /// Fareyle tıklandı: halka gösterilmez (klavye yine de çalışır).
    pub(super) fn kbd_hide_ring(&mut self, i: usize) {
        if self.views[i].ui.kbd.take().is_some() {
            self.redraw(i);
        }
    }

    pub(super) fn kbd_foreground() -> Option<ng_platform::window::Hwnd> {
        shell::foreground().filter(|f| !f.ignorable).map(|f| f.hwnd)
    }

    pub(super) fn kbd_key(&mut self, i: usize, k: MenuKey) {
        if self.kbd_view != Some(i) || self.views[i].machine.phase() != Phase::Open {
            return;
        }
        if k == MenuKey::Escape {
            self.kbd_release(true);
            self.step(i, Input::Close);
            return;
        }
        let order = self.kbd_order(i);
        let cur = self.views[i]
            .ui
            .kbd
            .and_then(|h| order.iter().position(|o| o.same_target(h)));
        let to = match k {
            MenuKey::Down | MenuKey::Right => step(cur, order.len(), true),
            MenuKey::Up | MenuKey::Left => step(cur, order.len(), false),
            MenuKey::Home => 0,
            MenuKey::End => order.len() - 1,
            MenuKey::Activate => {
                if let Some(c) = cur {
                    // Kullanıcının etkileşimde olduğu öğe (fare tıklamasındaki gibi).
                    let sel = self.open_module();
                    self.selector.set_interaction(sel);
                    self.activate_hit(i, order[c]);
                }
                return;
            }
            MenuKey::Escape => return,
        };
        self.views[i].ui.kbd = Some(order[to]);
        self.redraw(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_starts_with_the_tabs() {
        assert_eq!(order(false, &[Hit::Volume]), [Hit::Tab(0), Hit::Volume]);
        assert_eq!(
            order(true, &[Hit::Prev]),
            [Hit::Tab(0), Hit::Tab(1), Hit::Prev]
        );
    }

    #[test]
    fn stepping_wraps_and_starts_at_the_ends() {
        assert_eq!(step(None, 4, true), 0);
        assert_eq!(step(None, 4, false), 3);
        assert_eq!(step(Some(3), 4, true), 0, "sona gelince başa sarar");
        assert_eq!(step(Some(0), 4, false), 3);
        assert_eq!(step(Some(1), 4, true), 2);
        assert_eq!(step(Some(1), 1, true), 0, "tek öğe");
    }
}

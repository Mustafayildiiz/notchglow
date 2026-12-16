// SPDX-License-Identifier: LicenseRef-NotchGlow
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

use super::Notch;
use crate::panel::{self, Hit};
use crate::state::{Input, Phase};
use crate::{agent, paint, pomodoro, shelf};

/// Açık panelde gezinme sırası; her öğe `Hit` olarak panelin fare yolundaki karşılığıdır.
pub(crate) fn order(tabs: &[usize], body: &[Hit]) -> Vec<Hit> {
    let mut o: Vec<Hit> = tabs.iter().map(|&t| Hit::Tab(t)).collect();
    o.extend_from_slice(body);
    o
}

/// Bir tuşun gezinmedeki anlamı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    /// Sonraki (`true`) ya da önceki öğe.
    Move(bool),
    First,
    Last,
    Activate,
    Close,
    /// Odaktaki kaydırıcıyı ya da listeyi ayarla: +1 artır/ileri, -1 azalt/geri.
    Adjust(i32),
}

/// Tab her zaman öğe değiştirir. Oklar öğe değiştirir; odaktaki öğe ayarlanabilirse
/// (ilerleme, ses, söz satırları) onu ayarlar: sağ/yukarı artırır, sol/aşağı azaltır.
pub(crate) fn act(k: MenuKey, adjustable: bool) -> Act {
    match k {
        MenuKey::Tab => Act::Move(true),
        MenuKey::BackTab => Act::Move(false),
        MenuKey::Home => Act::First,
        MenuKey::End => Act::Last,
        MenuKey::Activate => Act::Activate,
        MenuKey::Escape => Act::Close,
        MenuKey::Right | MenuKey::Up if adjustable => Act::Adjust(1),
        MenuKey::Left | MenuKey::Down if adjustable => Act::Adjust(-1),
        MenuKey::Down | MenuKey::Right => Act::Move(true),
        MenuKey::Up | MenuKey::Left => Act::Move(false),
    }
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
    pub(super) fn kbd_order(&self, i: usize) -> Vec<Hit> {
        let tab = self.tab_pages();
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
            return order(&tab, &body);
        }
        if let Some(d) = content.as_ref().and_then(|c| c.agent()) {
            let body: Vec<Hit> = agent::kbd_items(d, self.views[i].ui.agent)
                .into_iter()
                .map(Hit::Agent)
                .collect();
            return order(&tab, &body);
        }
        if let Some(d) = content.as_ref().and_then(|c| c.shelf()) {
            let body = shelf::kbd_buttons(d, self.views[i].ui.shelf);
            return order(&tab, &body);
        }
        if let Some(d) = content.as_ref().and_then(|c| c.tools()) {
            let body = crate::tools::kbd_buttons(d, self.views[i].ui.tools_menu);
            return order(&tab, &body);
        }
        if let Some(d) = content.as_ref().and_then(|c| c.notify()) {
            let body = crate::notify::kbd_buttons(d, self.views[i].ui.notify_scroll);
            return order(&tab, &body);
        }
        let Some(m) = content.as_ref().and_then(|c| c.media()) else {
            return order(&tab, &[]);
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
                if m.can_seek && content.as_ref().is_some_and(|c| c.progress.is_some()) {
                    body.push(Hit::Progress(0.0));
                }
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
        order(&tab, &body)
    }

    /// Panel kısayolla açıldı: klavye notch'a alınır, önceki pencere saklanır.
    pub(super) fn kbd_acquire(&mut self, i: usize, prev: Option<ng_platform::window::Hwnd>) {
        if self.kbd_view.is_some() || self.kbd_float {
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
        let view = self.kbd_view.take();
        let float = std::mem::take(&mut self.kbd_float);
        if view.is_none() && !float {
            return;
        }
        if let Some(i) = view
            && self.views.get(i).is_some_and(|v| v.ui.kbd.is_some())
        {
            self.views[i].ui.kbd = None;
            if !matches!(self.views[i].ui.hover, Hit::Agent(_))
                && self.views[i]
                    .ui
                    .agent
                    .hover(None, std::time::Instant::now())
            {
                self.update_clock(i);
            }
            self.redraw(i);
        }
        if float {
            self.float_kbd_clear();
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
        let order = self.kbd_order(i);
        if order.is_empty() {
            return;
        }
        let cur = self.views[i]
            .ui
            .kbd
            .and_then(|h| order.iter().position(|o| o.same_target(h)));
        let adjustable = matches!(cur.map(|c| order[c]), Some(Hit::Progress(_) | Hit::Volume));
        let to = match act(k, adjustable) {
            Act::Move(fwd) => step(cur, order.len(), fwd),
            Act::First => 0,
            Act::Last => order.len() - 1,
            Act::Close => {
                self.kbd_release(true);
                self.step(i, Input::Close);
                return;
            }
            Act::Adjust(d) => {
                match cur.map(|c| order[c]) {
                    Some(Hit::Progress(_)) => self.kbd_seek(d),
                    Some(Hit::Volume) => self.kbd_volume(d),
                    _ => {}
                }
                return;
            }
            Act::Activate => {
                if let Some(c) = cur {
                    // Kullanıcının etkileşimde olduğu öğe (fare tıklamasındaki gibi).
                    let sel = self.open_module();
                    self.selector.set_interaction(sel);
                    // İlerleme çubuğu yalnızca ok tuşlarıyla ayarlanır.
                    if !matches!(order[c], Hit::Progress(_)) {
                        self.activate_hit(i, order[c]);
                    }
                }
                return;
            }
        };
        self.views[i].ui.kbd = Some(order[to]);
        let card = match order[to] {
            Hit::Agent(b) => b.row(),
            _ => None,
        };
        let now = std::time::Instant::now();
        let grows = self.views[i].ui.agent.hover(card, now);
        if matches!(
            order[to],
            Hit::Agent(agent::Button::RowGo(_) | agent::Button::RowRemove(_))
        ) {
            self.views[i].ui.agent.snap();
        }
        if grows {
            self.update_clock(i);
        }
        self.redraw(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_starts_with_the_tabs() {
        assert_eq!(order(&[0], &[Hit::Volume]), [Hit::Tab(0), Hit::Volume]);
        assert_eq!(
            order(&[0, 1, 2], &[Hit::Prev]),
            [Hit::Tab(0), Hit::Tab(1), Hit::Tab(2), Hit::Prev]
        );
    }

    #[test]
    fn tab_always_moves_and_arrows_adjust_sliders() {
        assert_eq!(act(MenuKey::Tab, true), Act::Move(true));
        assert_eq!(act(MenuKey::BackTab, false), Act::Move(false));
        assert_eq!(act(MenuKey::Right, false), Act::Move(true));
        assert_eq!(act(MenuKey::Left, false), Act::Move(false));
        assert_eq!(act(MenuKey::Right, true), Act::Adjust(1));
        assert_eq!(act(MenuKey::Up, true), Act::Adjust(1));
        assert_eq!(act(MenuKey::Left, true), Act::Adjust(-1));
        assert_eq!(act(MenuKey::Down, true), Act::Adjust(-1));
        assert_eq!(act(MenuKey::Escape, true), Act::Close);
        assert_eq!(act(MenuKey::Activate, true), Act::Activate);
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

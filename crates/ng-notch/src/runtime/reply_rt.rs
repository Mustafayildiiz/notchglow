// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Yanıt kutusunda klavye (ADR 0037). Notch etkinleşmeyen bir penceredir: klavye yalnızca
//! kullanıcı "Yanıtla"ya ya da kutuya tıklayınca alınır, yazım bitince önceki pencereye döner.
//! Taslak agent modülündedir; buradan yalnızca tuşlar gider.

use ng_core::{AgentCommand, Command, Event, ReplyKey};
use ng_platform::shell;
use ng_platform::window::{Hwnd, TextKey};

use super::{AGENT, Notch};
use crate::agent;
use crate::state::{Input, Phase};

/// Süren yanıt yazımı.
pub(super) struct Typing {
    view: usize,
    id: u64,
    /// Klavye bu pencereye alınmadan önce öndeki pencere.
    prev: Option<Hwnd>,
    /// Modül taslağı açtığını bildirdi.
    armed: bool,
}

fn key_of(k: TextKey) -> ReplyKey {
    match k {
        TextKey::Char(c) => ReplyKey::Insert(c),
        TextKey::Newline => ReplyKey::Insert('\n'),
        TextKey::Submit => ReplyKey::Send,
        TextKey::Cancel => ReplyKey::Dismiss,
        TextKey::Backspace => ReplyKey::Backspace,
        TextKey::Delete => ReplyKey::Delete,
        TextKey::Left => ReplyKey::Left,
        TextKey::Right => ReplyKey::Right,
        TextKey::Home => ReplyKey::Home,
        TextKey::End => ReplyKey::End,
        TextKey::Paste => ReplyKey::Paste,
    }
}

impl Notch {
    fn send_reply(&self, id: u64, key: ReplyKey) {
        let _ = self.events.send(Event::Command {
            module: AGENT,
            command: Command::Agent(AgentCommand::Reply(id, key)),
        });
    }

    /// Yanıt bekleyen tekliflerin kimlikleri.
    pub(super) fn pending_offers(&self) -> Vec<u64> {
        let detail = self.selector.get(AGENT).and_then(|p| p.view.agent());
        detail.map_or_else(Vec::new, |d| {
            d.rows
                .iter()
                .filter_map(|r| r.reply.as_ref().map(|o| o.id))
                .collect()
        })
    }

    /// Bu panelde şu an yazılan teklif.
    pub(super) fn writing(&self, i: usize) -> Option<u64> {
        let v = self.views.get(i)?;
        if v.machine.phase() != Phase::Open {
            return None;
        }
        let content = self.content_for(i)?;
        match agent::page(content.agent()?, v.ui.agent) {
            agent::Page::Detail(r) => r.reply.as_ref().filter(|o| o.draft.is_some()).map(|o| o.id),
            _ => None,
        }
    }

    pub(super) fn start_typing(&mut self, i: usize, id: u64) {
        let front = self.kbd_prev.take().or_else(Self::kbd_foreground);
        if self.kbd_view == Some(i) {
            self.kbd_view = None;
            self.views[i].ui.kbd = None;
        }
        // Sistem öne almayı reddederse kutu "yazmak için tıkla" der.
        let focused = self.views[i].window.activate();
        if !focused {
            ng_core::logging::info("notch", "reply_activate_refused");
        }
        let kept = self.typing.take().filter(|t| t.view == i && t.id == id);
        self.views[i].window.set_text_input(true);
        self.views[i].ui.typing = focused;
        self.typing = Some(Typing {
            view: i,
            id,
            // Kutuya yeniden tıklanınca ilk saklanan pencere korunur.
            prev: front.or_else(|| kept.as_ref().and_then(|t| t.prev)),
            armed: kept.is_some_and(|t| t.armed),
        });
        self.redraw(i);
    }

    /// Klavye başka pencereye geçti: taslak kalır, kutuya tıklayınca sürer.
    pub(super) fn typing_lost(&mut self, i: usize) {
        let Some(t) = self.typing.as_mut().filter(|t| t.view == i) else {
            return;
        };
        t.prev = None;
        self.views[i].window.set_text_input(false);
        self.views[i].ui.typing = false;
        self.redraw(i);
    }

    pub(super) fn reply_key(&mut self, i: usize, k: TextKey) {
        if let Some(id) = self.writing(i) {
            self.send_reply(id, key_of(k));
        }
    }

    /// Yazım sayfası artık ekranda değilse klavye geri verilir. Panel kapandıysa ya da
    /// gizlendiyse teklif de bırakılır.
    pub(super) fn sync_typing(&mut self) {
        let Some(t) = &self.typing else {
            return;
        };
        let (i, id) = (t.view, t.id);
        let open = self
            .views
            .get(i)
            .is_some_and(|v| v.machine.phase() == Phase::Open);
        let alive = self.pending_offers().contains(&id);
        let shown = self.writing(i) == Some(id);
        if open && alive && (shown || !t.armed) {
            if shown && let Some(t) = self.typing.as_mut() {
                t.armed = true;
            }
            return;
        }
        let Some(t) = self.typing.take() else {
            return;
        };
        if !open && alive {
            self.send_reply(id, ReplyKey::Dismiss);
        }
        let Some(v) = self.views.get_mut(i) else {
            return;
        };
        v.window.set_text_input(false);
        let had_focus = std::mem::take(&mut v.ui.typing);
        let outside = !v.pointer_in;
        if had_focus && let Some(h) = t.prev {
            let _ = shell::restore_foreground(h);
        }
        if open {
            self.redraw(i);
            // Yazarken ertelenen kapanma.
            if outside {
                self.step(i, Input::PointerLeave);
            }
        }
    }
}

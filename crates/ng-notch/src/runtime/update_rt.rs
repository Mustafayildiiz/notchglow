// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Güncelleme durumunun notch'taki karşılığı (S-09): menü satırı ve bildirim.

use ng_core::{Command, Event, UpdateStatus, ViewState};
use ng_theme::tokens;

use super::Notch;
use crate::state::Phase;
use crate::update::{self, Action, NOTICE};

/// Güncelleme modülünün kimliği (modüller birbirini çağırmaz; yalnızca olay).
const UPDATE: &str = "update";

impl Notch {
    pub(super) fn on_update(&mut self, status: &UpdateStatus) {
        self.update = Some(status.clone());
        if let UpdateStatus::Ready {
            version,
            announce: true,
        } = status
        {
            let (a, b) = &self.texts.update.ready;
            let view = ViewState {
                icon: NOTICE,
                primary: format!("{a}{version}{b}"),
                secondary: self.texts.update.notice_button.clone(),
                ..ViewState::default()
            };
            // Tam ekranda ya da gizliyken gösterilmez; menü satırı yine "hazır" der.
            self.pulse(UPDATE, &view);
        }
        self.redraw_menu();
    }

    /// Menüdeki güncelleme satırı seçildi.
    pub(super) fn update_pick(&mut self) {
        match self.update.as_ref().map(update::action) {
            Some(Action::Send(c)) => {
                let _ = self.events.send(Event::Command {
                    module: UPDATE,
                    command: Command::Update(c),
                });
            }
            Some(Action::Restart) => {
                self.close_menu();
                self.restart_for_update();
            }
            Some(Action::Nothing) | None => {}
        }
    }

    pub(super) fn restart_for_update(&self) {
        let _ = self.events.send(Event::RestartForUpdate);
    }

    /// Süren iş: menü satırı seçilemez.
    pub(super) fn update_busy(&self) -> bool {
        self.update
            .as_ref()
            .is_some_and(|s| update::action(s) == Action::Nothing)
    }

    /// Görünüm şu an güncelleme bildirimini gösteriyor mu.
    pub(super) fn shows_notice(&self, i: usize) -> bool {
        let v = &self.views[i];
        v.machine.phase() == Phase::Short && v.pulse.as_ref().is_some_and(|(_, s)| s.icon == NOTICE)
    }

    /// Bildirimin ölçüleri (yazı DirectWrite ile ölçülür).
    pub(super) fn notice_of(&self, i: usize) -> Option<update::Notice> {
        if !self.shows_notice(i) {
            return None;
        }
        let (_, s) = self.views[i].pulse.as_ref()?;
        let gpu = self.gpu.as_ref()?;
        let width = |t: &str| gpu.text_width(t, tokens::r#type::TYPE_13, 600);
        Some(update::notice(width(&s.primary), width(&s.secondary)))
    }
}

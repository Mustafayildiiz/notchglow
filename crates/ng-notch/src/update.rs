// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Güncellemenin arayüzü (S-09, ADR 0018): tepsi menüsü satırının içeriği ve "hazır" notch
//! bildiriminin ölçüleri. Saf kod: test edilir. Ölçüler `docs/tasarim/arayuz.md`'de.

use std::time::Duration;

use ng_core::{UpdateCommand, UpdateStatus};
use ng_render::RectDip;

use crate::paint::Texts;

/// Bildirimin görünüm kimliği (`ViewState::icon`).
pub(crate) const NOTICE: &str = "update";
/// Bildirim bu kadar kalır.
pub(crate) const NOTICE_HOLD: Duration = Duration::from_secs(6);
const LOGO: f32 = 16.0;
const LOGO_X: f32 = 14.0;
const TEXT_X: f32 = 40.0;
const GAP: f32 = 10.0;
const BUTTON_H: f32 = 28.0;
const BUTTON_PAD: f32 = 12.0;
const END: f32 = 8.0;
const HEIGHT: f32 = 40.0;
/// Düğmenin köşesi (Figma "Bileşen/Düğme").
pub(crate) const BUTTON_RADIUS: f32 = 10.0;

/// Bildirimin parçaları, şeklin sol üstüne göre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Notice {
    pub width: f32,
    pub logo: RectDip,
    pub text: RectDip,
    pub button: RectDip,
}

/// `text`, `label`: iletinin ve düğme yazısının ölçülen genişlikleri.
pub(crate) fn notice(text: f32, label: f32) -> Notice {
    let (text, label) = (text.ceil(), label.ceil());
    let button = RectDip::new(
        TEXT_X + text + GAP,
        (HEIGHT - BUTTON_H) / 2.0,
        label + 2.0 * BUTTON_PAD,
        BUTTON_H,
    );
    Notice {
        width: button.right() + END,
        logo: RectDip::new(LOGO_X, (HEIGHT - LOGO) / 2.0, LOGO, LOGO),
        // Bir birimlik pay: ölçü yuvarlaması üç noktaya düşürmesin.
        text: RectDip::new(TEXT_X, 11.0, text + 1.0, 18.0),
        button,
    }
}

/// Menü satırında ne yazıyor.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub label: String,
    pub value: Option<String>,
    /// Süren iş: soluk ve seçilemez.
    pub busy: bool,
    /// Hazır: vurgu rengi ve nokta.
    pub ready: bool,
}

pub(crate) fn row(s: &UpdateStatus, t: &Texts) -> Row {
    let u = &t.update;
    let plain = |label: &String| Row {
        label: label.clone(),
        value: None,
        busy: false,
        ready: false,
    };
    match s {
        UpdateStatus::Idle => plain(&u.check),
        UpdateStatus::Checking => Row {
            busy: true,
            ..plain(&u.checking)
        },
        UpdateStatus::Current => Row {
            value: Some(u.current.clone()),
            ..plain(&u.check)
        },
        UpdateStatus::Available { version } => Row {
            value: Some(version.clone()),
            ..plain(&u.available)
        },
        UpdateStatus::Downloading { percent } => {
            let (a, b) = &t.volume_percent;
            Row {
                value: Some(format!("{a}{percent}{b}")),
                busy: true,
                ..plain(&u.downloading)
            }
        }
        UpdateStatus::Ready { .. } => Row {
            ready: true,
            ..plain(&u.restart)
        },
        UpdateStatus::Failed => Row {
            value: Some(u.retry.clone()),
            ..plain(&u.failed)
        },
    }
}

/// Satıra tıklamanın karşılığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Send(UpdateCommand),
    Restart,
    Nothing,
}

pub(crate) fn action(s: &UpdateStatus) -> Action {
    match s {
        UpdateStatus::Idle | UpdateStatus::Current | UpdateStatus::Failed => {
            Action::Send(UpdateCommand::Check)
        }
        UpdateStatus::Available { .. } => Action::Send(UpdateCommand::Download),
        UpdateStatus::Ready { .. } => Action::Restart,
        UpdateStatus::Checking | UpdateStatus::Downloading { .. } => Action::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_follows_figma_and_grows_with_the_text() {
        // Figma `250:137810`: 311 genişlik, düğme 115, sağda 8.
        let n = notice(138.0, 91.0);
        assert_eq!(n.button, RectDip::new(188.0, 6.0, 115.0, 28.0));
        assert_eq!(n.width, 311.0);
        assert_eq!(notice(184.2, 91.0).width, 358.0);
    }

    #[test]
    fn busy_rows_do_nothing() {
        assert_eq!(action(&UpdateStatus::Checking), Action::Nothing);
        assert_eq!(
            action(&UpdateStatus::Downloading { percent: 3 }),
            Action::Nothing
        );
        let ready = UpdateStatus::Ready {
            version: "1.0.0".into(),
            announce: false,
        };
        assert_eq!(action(&ready), Action::Restart);
    }
}

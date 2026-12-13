// SPDX-License-Identifier: LicenseRef-NotchGlow
//! İlk açılış karşılaması (S-07; Figma "10 İlk açılış"): 720×520, 5 adım, her adım
//! atlanabilir. Seçimler hemen ayar olarak yazılır; böylece notch ve pencerenin kendisi
//! seçilen temada anında görünür (S-10, canlı önizleme). Henüz yazılmamış özellikler
//! gösterilmez. Saf kod: test edilir.

use ng_core::config::{OpenScreen, ShapeChoice, ThemeChoice, ToneChoice, Visibility};
use ng_core::i18n::Language;
use ng_core::{SettingChange, Trigger};
use ng_render::{Icon, RectDip};

use crate::pages::{Env, State, Ui, hotkey_text, label, widget};
use crate::scene::{Act, Font, Kind, Layer, Modal, Scene, WIZARD_STEPS, Widget, WizardAct};

pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 520.0;

const PAD: f32 = 36.0;
const INNER: f32 = WIDTH - 2.0 * PAD;
const GAP: f32 = 10.0;
const TOP: f32 = 113.0;
const BUTTON_H: f32 = 32.0;
const FOOTER_Y: f32 = 467.0;
const CHIP_H: f32 = 24.0;
const ROW_H: f32 = 52.0;

/// Kimlikler: sayfa denetimleriyle çakışmaz.
pub const ID_BACK: u32 = 7000;
pub const ID_NEXT: u32 = 7001;
pub const ID_SKIP: u32 = 7002;
pub const ID_LANG: u32 = 7010;
pub const ID_THEME: u32 = 7020;
pub const ID_SHAPE: u32 = 7030;
pub const ID_TONE: u32 = 7040;
pub const ID_VIS: u32 = 7050;
pub const ID_OPEN_SCREEN: u32 = 7060;
pub const ID_TRIGGER: u32 = 7070;
pub const ID_AUTOSTART: u32 = 7080;
pub const ID_UPDATE: u32 = 7081;
/// Yalnızca okunan yazılar.
const SPOKEN: u32 = 7100;

struct W<'a> {
    env: &'a Env<'a>,
    state: &'a State,
    out: Vec<Widget>,
    spoken: u32,
}

pub fn build(env: &Env<'_>, state: &State, _ui: &Ui, step: u8) -> Scene {
    let mut w = W {
        env,
        state,
        out: Vec::new(),
        spoken: 0,
    };
    let step = step.min(WIZARD_STEPS - 1);
    match step {
        0 => w.welcome(),
        1 => w.look(),
        2 => w.when(),
        3 => w.start(),
        _ => w.keys(),
    }
    w.footer(step);
    Scene {
        widgets: w.out,
        view: RectDip::new(0.0, 0.0, env.size.0, env.size.1),
        content_h: 0.0,
        modal: None::<Modal>,
    }
}

impl W<'_> {
    fn t(&self, key: &str) -> String {
        self.env.i18n.t(key)
    }

    fn push(&mut self, w: Widget) {
        self.out.push(w);
    }

    fn spoken_id(&mut self) -> u32 {
        self.spoken += 1;
        SPOKEN + self.spoken
    }

    fn text(&mut self, r: RectDip, text: String, font: Font) {
        let mut l = label(r, text, font, Layer::Chrome);
        l.id = self.spoken_id();
        self.push(l);
    }

    fn width(&self, text: &str, size: f32, weight: u16) -> f32 {
        (self.env.measure)(text, size, weight)
    }

    /// Başlık ve açıklama (adım 2..5).
    fn head(&mut self, title: &str, desc: &str) {
        let (title, desc) = (self.t(title), self.t(desc));
        self.text(RectDip::new(PAD, 36.0, INNER, 36.0), title, Font::Title);
        self.text(RectDip::new(PAD, 80.0, INNER, 20.0), desc, Font::Caption);
    }

    fn button(&mut self, id: u32, right: f32, key: &str, ghost: bool, act: Act) -> f32 {
        let text = self.t(key);
        let w = (self.width(&text, 13.0, 600) + if ghost { 24.0 } else { 40.0 }).ceil();
        let r = RectDip::new(right - w, FOOTER_Y, w, BUTTON_H);
        let kind = if ghost {
            Kind::Ghost
        } else {
            Kind::Button { accent: true }
        };
        let mut b = widget(id, r, kind, Layer::Chrome);
        b.name = text.clone();
        b.text = text;
        b.act = Some(act);
        self.push(b);
        right - w
    }

    fn footer(&mut self, step: u8) {
        let dots = RectDip::new(PAD, FOOTER_Y + 13.0, 72.0, 6.0);
        self.push(widget(0, dots, Kind::Dots { step }, Layer::Chrome));
        let last = step == WIZARD_STEPS - 1;
        let main = match step {
            0 => "wizard-start",
            _ if last => "wizard-finish",
            _ => "wizard-next",
        };
        let act = if last {
            Act::Wizard(WizardAct::Done)
        } else {
            Act::Wizard(WizardAct::Next)
        };
        let left = self.button(ID_NEXT, WIDTH - PAD, main, false, act);
        if step == 0 {
            self.button(
                ID_SKIP,
                left - 8.0,
                "wizard-skip",
                true,
                Act::Wizard(WizardAct::Done),
            );
        } else {
            self.button(
                ID_BACK,
                left - 8.0,
                "wizard-back",
                true,
                Act::Wizard(WizardAct::Back),
            );
        }
    }

    /// Seçim düğmesi; `x` sol kenar, sağ kenarı döner.
    fn chip(&mut self, id: u32, x: f32, y: f32, text: String, selected: bool, act: Act) -> f32 {
        let w = (self.width(&text, 12.0, 400) + 20.0).ceil();
        let mut c = widget(
            id,
            RectDip::new(x, y, w, CHIP_H),
            Kind::Chip { selected },
            Layer::Chrome,
        );
        c.name = text.clone();
        c.text = text;
        c.act = Some(act);
        self.push(c);
        x + w + 6.0
    }

    fn welcome(&mut self) {
        let logo = RectDip::new((WIDTH - 88.0) / 2.0, 104.0, 88.0, 88.0);
        self.push(widget(0, logo, Kind::Logo, Layer::Chrome));
        let (title, desc) = (
            self.t("wizard-welcome-title"),
            self.t("wizard-welcome-desc"),
        );
        let mut t = label(
            RectDip::new(PAD, 224.0, INNER, 36.0),
            title,
            Font::Title,
            Layer::Chrome,
        );
        t.kind = Kind::Centered {
            font: Font::Title,
            wrap: false,
        };
        t.id = self.spoken_id();
        self.push(t);
        let mut d = label(
            RectDip::new(96.0, 274.0, WIDTH - 192.0, 48.0),
            desc,
            Font::Caption,
            Layer::Chrome,
        );
        d.kind = Kind::Centered {
            font: Font::Caption,
            wrap: true,
        };
        d.id = self.spoken_id();
        self.push(d);
        // Dil seçimi: değişince arayüz hemen yeni dilde kurulur (S-03).
        let lang = self.state.config.general.language;
        let items = [(Language::Tr, "Türkçe"), (Language::En, "English")];
        let total: f32 = items
            .iter()
            .map(|(_, n)| (self.width(n, 12.0, 400) + 20.0).ceil() + 6.0)
            .sum::<f32>()
            - 6.0;
        let mut x = (WIDTH - total) / 2.0;
        for (i, (l, name)) in items.into_iter().enumerate() {
            x = self.chip(
                ID_LANG + i as u32,
                x,
                344.0,
                name.to_owned(),
                lang == l,
                Act::Change(SettingChange::Language(l)),
            );
        }
    }

    fn look(&mut self) {
        self.head("wizard-look-title", "wizard-look-desc");
        let n = &self.state.config.notch;
        let names = [
            (ThemeChoice::LiquidGlass, "theme-liquid-glass"),
            (ThemeChoice::MaterialYou, "theme-material-you"),
            (ThemeChoice::BuzluCam, "theme-frosted-glass"),
            (ThemeChoice::Duz, "theme-flat"),
        ];
        let card_w = (INNER - 3.0 * GAP) / names.len() as f32;
        for (i, (theme, key)) in names.into_iter().enumerate() {
            let selected = n.theme == theme;
            let mut c = widget(
                ID_THEME + i as u32,
                RectDip::new(PAD + i as f32 * (card_w + GAP), TOP, card_w, 108.0),
                Kind::ThemeCard { theme, selected },
                Layer::Chrome,
            );
            c.text = self.t(key);
            c.act = Some(Act::Change(SettingChange::Theme(theme)));
            self.push(c);
        }
        // Şekil ve ton: iki kutu yan yana.
        let half = (INNER - GAP) / 2.0;
        let y = TOP + 108.0 + 16.0;
        let shapes = [
            (ShapeChoice::YuzenAda, "settings-shape-island"),
            (ShapeChoice::Notch, "shape-notch"),
        ];
        let tones = [
            (ToneChoice::Koyu, "tone-dark"),
            (ToneChoice::Acik, "tone-light"),
        ];
        for (col, title) in ["wizard-shape", "wizard-tone"].into_iter().enumerate() {
            let x = PAD + col as f32 * (half + GAP);
            self.push(widget(
                0,
                RectDip::new(x, y, half, 62.0),
                Kind::Card,
                Layer::Chrome,
            ));
            let t = self.t(title);
            self.text(
                RectDip::new(x + 12.0, y + 8.0, half - 24.0, 16.0),
                t,
                Font::Caption,
            );
            let mut cx = x + 12.0;
            if col == 0 {
                for (i, (s, key)) in shapes.into_iter().enumerate() {
                    cx = self.chip(
                        ID_SHAPE + i as u32,
                        cx,
                        y + 30.0,
                        self.t(key),
                        n.shape == s,
                        Act::Change(SettingChange::Shape(s)),
                    );
                }
            } else {
                for (i, (v, key)) in tones.into_iter().enumerate() {
                    cx = self.chip(
                        ID_TONE + i as u32,
                        cx,
                        y + 30.0,
                        self.t(key),
                        n.tone == v,
                        Act::Change(SettingChange::Tone(v)),
                    );
                }
            }
        }
        // Canlı önizleme (S-10) ekrandaki gerçek notch'tur.
        let y = y + 62.0 + 16.0;
        let r = RectDip::new(PAD, y, INNER, 40.0);
        self.push(widget(0, r, Kind::Card, Layer::Chrome));
        self.push(widget(
            0,
            RectDip::new(PAD + 14.0, y + 10.0, 20.0, 20.0),
            Kind::Icon {
                icon: Icon::Goz,
                accent: false,
            },
            Layer::Chrome,
        ));
        let text = self.t("wizard-preview");
        self.text(
            RectDip::new(PAD + 46.0, y + 11.0, INNER - 60.0, 18.0),
            text,
            Font::Body,
        );
    }

    fn when(&mut self) {
        self.head("wizard-when-title", "wizard-when-desc");
        let n = &self.state.config.notch;
        let cards = [
            (
                Visibility::Smart,
                Icon::Odak,
                "settings-visibility-smart",
                "wizard-vis-smart-desc",
            ),
            (
                Visibility::Peek,
                Icon::GozKapali,
                "settings-visibility-peek",
                "wizard-vis-peek-desc",
            ),
            (
                Visibility::Fixed,
                Icon::Tutamac,
                "settings-visibility-fixed",
                "wizard-vis-fixed-desc",
            ),
        ];
        let card_w = (INNER - 2.0 * GAP) / 3.0;
        for (i, (v, icon, key, desc)) in cards.into_iter().enumerate() {
            let mut c = widget(
                ID_VIS + i as u32,
                RectDip::new(PAD + i as f32 * (card_w + GAP), TOP, card_w, 120.0),
                Kind::OptionCard {
                    icon,
                    selected: n.visibility == v,
                },
                Layer::Chrome,
            );
            c.text = self.t(key);
            c.help = self.t(desc);
            c.name = format!("{}. {}", c.text, c.help);
            c.act = Some(Act::Change(SettingChange::Visibility(v)));
            self.push(c);
        }
        let y = TOP + 120.0 + 16.0;
        self.chip_row(
            y,
            "wizard-open-screen",
            "wizard-open-screen-desc",
            &[
                (
                    "settings-open-screen-smart",
                    n.open_screen == OpenScreen::Smart,
                    Act::Change(SettingChange::OpenScreen(OpenScreen::Smart)),
                ),
                (
                    "settings-open-screen-last",
                    n.open_screen == OpenScreen::Last,
                    Act::Change(SettingChange::OpenScreen(OpenScreen::Last)),
                ),
            ],
            ID_OPEN_SCREEN,
        );
        let tr = &n.triggers;
        self.chip_row(
            y + ROW_H + 10.0,
            "wizard-open-how",
            "wizard-open-how-desc",
            &[
                (
                    "wizard-hover",
                    tr.hover,
                    Act::Change(SettingChange::Trigger(Trigger::Hover, !tr.hover)),
                ),
                (
                    "wizard-click",
                    tr.click,
                    Act::Change(SettingChange::Trigger(Trigger::Click, !tr.click)),
                ),
                (
                    "wizard-hotkey",
                    tr.hotkey,
                    Act::Change(SettingChange::Trigger(Trigger::Hotkey, !tr.hotkey)),
                ),
            ],
            ID_TRIGGER,
        );
    }

    /// Solda başlık ve açıklama, sağda seçim düğmeleri olan satır.
    fn chip_row(&mut self, y: f32, title: &str, desc: &str, chips: &[(&str, bool, Act)], id: u32) {
        self.push(widget(
            0,
            RectDip::new(PAD, y, INNER, ROW_H),
            Kind::Card,
            Layer::Chrome,
        ));
        let (title, desc) = (self.t(title), self.t(desc));
        self.text(
            RectDip::new(PAD + 16.0, y + 9.0, 300.0, 18.0),
            title,
            Font::Body,
        );
        self.text(
            RectDip::new(PAD + 16.0, y + 27.0, 300.0, 16.0),
            desc,
            Font::Caption,
        );
        let texts: Vec<String> = chips.iter().map(|(k, _, _)| self.t(k)).collect();
        let total: f32 = texts
            .iter()
            .map(|t| (self.width(t, 12.0, 400) + 20.0).ceil() + 6.0)
            .sum::<f32>()
            - 6.0;
        let mut x = PAD + INNER - 16.0 - total;
        for (i, ((_, on, act), text)) in chips.iter().zip(texts).enumerate() {
            x = self.chip(
                id + i as u32,
                x,
                y + (ROW_H - CHIP_H) / 2.0,
                text,
                *on,
                act.clone(),
            );
        }
    }

    /// Simgeli satır; sağ uçtaki denetimin soluna yazı ayrılır.
    fn row(&mut self, y: f32, icon: Icon, title: &str, desc: &str) -> RectDip {
        let card = RectDip::new(PAD, y, INNER, 60.0);
        self.push(widget(0, card, Kind::Card, Layer::Chrome));
        self.push(widget(
            0,
            RectDip::new(card.x + 16.0, y + 20.0, 20.0, 20.0),
            Kind::Icon {
                icon,
                accent: false,
            },
            Layer::Chrome,
        ));
        let (title, desc) = (self.t(title), self.t(desc));
        self.text(
            RectDip::new(card.x + 52.0, y + 11.0, card.w - 52.0 - 140.0, 18.0),
            title,
            Font::Body,
        );
        self.text(
            RectDip::new(card.x + 52.0, y + 31.0, card.w - 52.0 - 140.0, 16.0),
            desc,
            Font::Caption,
        );
        card
    }

    fn switch(&mut self, id: u32, card: RectDip, on: bool, enabled: bool, name: String, act: Act) {
        let r = RectDip::new(card.right() - 16.0 - 104.0, card.y + 16.0, 104.0, 28.0);
        let mut s = widget(id, r, Kind::Switch { on }, Layer::Chrome);
        s.text = self.t(if on { "settings-on" } else { "settings-off" });
        s.name = name;
        s.enabled = enabled;
        s.act = Some(act);
        self.push(s);
    }

    fn start(&mut self) {
        self.head("wizard-start-title", "wizard-start-desc");
        let c = &self.state.config;
        let auto = self.state.autostart;
        let card = self.row(
            TOP,
            Icon::Guc,
            "settings-autostart",
            "wizard-autostart-desc",
        );
        let on = auto.unwrap_or(false);
        let name = self.t("settings-autostart");
        self.switch(
            ID_AUTOSTART,
            card,
            on,
            auto.is_some(),
            name,
            Act::Autostart(!on),
        );
        let card = self.row(
            TOP + 70.0,
            Icon::Yenile,
            "settings-update-auto",
            "wizard-update-desc",
        );
        let on = c.update.check;
        let name = self.t("settings-update-auto");
        self.switch(
            ID_UPDATE,
            card,
            on,
            self.state.update.is_some(),
            name,
            Act::Change(SettingChange::UpdateCheck(!on)),
        );
    }

    fn keys(&mut self) {
        self.head("wizard-keys-title", "wizard-keys-desc");
        let c = &self.state.config;
        let off = self.t("settings-off");
        let rows = [
            (
                "settings-keys-notch",
                if c.notch.triggers.hotkey {
                    c.notch.hotkey.clone()
                } else {
                    String::new()
                },
            ),
            ("settings-keys-focus", c.focus.hotkey.clone()),
        ];
        for (i, (key, spec)) in rows.into_iter().enumerate() {
            let y = TOP + i as f32 * 48.0;
            let name = self.t(key);
            let mut x = PAD;
            if spec.trim().is_empty() {
                self.text(
                    RectDip::new(x, y + 4.0, 120.0, 24.0),
                    off.clone(),
                    Font::Caption,
                );
            } else {
                let spec_text = hotkey_text(&spec, &off);
                for part in spec_text.split(" + ") {
                    let w = (self.width(part, 12.0, 400) + 20.0).ceil();
                    let mut k = widget(0, RectDip::new(x, y, w, 28.0), Kind::KeyCap, Layer::Chrome);
                    k.text = part.to_owned();
                    self.push(k);
                    x += w + 8.0;
                }
            }
            let mut t = label(
                RectDip::new(PAD + INNER / 2.0, y + 5.0, INNER / 2.0, 18.0),
                name,
                Font::Body,
                Layer::Chrome,
            );
            t.kind = Kind::Text {
                font: Font::Caption,
                wrap: false,
                end: true,
            };
            t.id = self.spoken_id();
            self.push(t);
        }
    }
}

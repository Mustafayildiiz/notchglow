// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Denetim Merkezi paneli (`T-11`, `T-17`, `T-20`, `T-22`).
//!
//! Modüler macOS tarzı kartlar: 2×2 bağlantı düğmeleri (Wi-Fi, Bluetooth, Uçak modu,
//! Mikrofon), Ses ve Parlaklık kaydırıcıları, çalan medya kartı, Bluetooth aygıt
//! pilleri (`T-20`), özelleştirilebilir hızlı düğmeler + Düzenle modu (`T-22`) ve
//! Ses Çıkış/Giriş Aygıtları (`T-17`), Gece Işığı, Rahatsız Etme alt sayfaları.

use ng_core::config::QuickTile;
use ng_core::i18n::I18n;
use ng_platform::audio_watch::AudioEndpoint;
use ng_render::{Align, Icon, Painter, Radii, RectDip, ShapeDip, TextStyle};
use ng_theme::{Color, Look, tokens};

const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
pub const PANEL_W: f32 = 340.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlTexts {
    pub title: String,
    pub wifi: String,
    pub bluetooth: String,
    pub airplane: String,
    pub mic: String,
    pub volume: String,
    pub brightness: String,
    pub on: String,
    pub off: String,
    pub muted: String,
    pub devices_title: String,
    pub media_empty: String,
    pub quick_title: String,
    pub edit: String,
    pub done: String,
    pub back: String,
    pub audio_title: String,
    pub audio_outputs: String,
    pub audio_inputs: String,
    pub open_win_sound: String,
    pub open_win_night: String,
    pub open_win_dnd: String,
    pub sub_note_night: String,
    pub sub_note_dnd: String,
    pub tile_hotspot: String,
    pub tile_night: String,
    pub tile_dnd: String,
    pub tile_battery: String,
    pub tile_project: String,
    pub tile_audio: String,
}

impl Default for ControlTexts {
    fn default() -> Self {
        Self {
            title: "Denetim Merkezi".into(),
            wifi: "Wi-Fi".into(),
            bluetooth: "Bluetooth".into(),
            airplane: "Uçak modu".into(),
            mic: "Mikrofon".into(),
            volume: "Ses".into(),
            brightness: "Parlaklık".into(),
            on: "Açık".into(),
            off: "Kapalı".into(),
            muted: "Sessiz".into(),
            devices_title: "Cihaz pilleri".into(),
            media_empty: "Medya çalmıyor".into(),
            quick_title: "Hızlı düğmeler".into(),
            edit: "Düzenle".into(),
            done: "Bitti".into(),
            back: "Geri".into(),
            audio_title: "Ses çıkış ve giriş aygıtları".into(),
            audio_outputs: "Çıkış aygıtları".into(),
            audio_inputs: "Giriş aygıtları".into(),
            open_win_sound: "Windows Ses Ayarları'nı aç".into(),
            open_win_night: "Windows Gece Işığı Ayarları'nı aç".into(),
            open_win_dnd: "Windows Odak / Rahatsız Etme Ayarları'nı aç".into(),
            sub_note_night: "Zamanlama ve renk sıcaklığı Windows Gece Işığı üzerinden yönetilir."
                .into(),
            sub_note_dnd:
                "Süre ve izin verilen uygulamalar Windows Odak / Bildirimler üzerinden yönetilir."
                    .into(),
            tile_hotspot: "Etkin nokta".into(),
            tile_night: "Gece ışığı".into(),
            tile_dnd: "Rahatsız etme".into(),
            tile_battery: "Pil tasarrufu".into(),
            tile_project: "Yansıt".into(),
            tile_audio: "Ses aygıtları".into(),
        }
    }
}

impl ControlTexts {
    pub fn from_i18n(i18n: &I18n) -> Self {
        Self {
            title: i18n.t("taskbar-cc-title"),
            wifi: i18n.t("taskbar-cc-wifi"),
            bluetooth: i18n.t("taskbar-cc-bluetooth"),
            airplane: i18n.t("taskbar-cc-airplane"),
            mic: i18n.t("taskbar-cc-mic"),
            volume: i18n.t("taskbar-cc-volume"),
            brightness: i18n.t("taskbar-cc-brightness"),
            on: i18n.t("taskbar-cc-on"),
            off: i18n.t("taskbar-cc-off"),
            muted: i18n.t("taskbar-cc-muted"),
            devices_title: i18n.t("taskbar-cc-devices"),
            media_empty: i18n.t("taskbar-cc-media-empty"),
            quick_title: i18n.t("taskbar-cc-quick"),
            edit: i18n.t("taskbar-cc-edit"),
            done: i18n.t("taskbar-cc-done"),
            back: i18n.t("taskbar-cc-back"),
            audio_title: i18n.t("taskbar-cc-audio-title"),
            audio_outputs: i18n.t("taskbar-cc-audio-outputs"),
            audio_inputs: i18n.t("taskbar-cc-audio-inputs"),
            open_win_sound: i18n.t("taskbar-cc-open-sound"),
            open_win_night: i18n.t("taskbar-cc-open-night"),
            open_win_dnd: i18n.t("taskbar-cc-open-dnd"),
            sub_note_night: i18n.t("taskbar-cc-night-note"),
            sub_note_dnd: i18n.t("taskbar-cc-dnd-note"),
            tile_hotspot: i18n.t("taskbar-tile-hotspot"),
            tile_night: i18n.t("taskbar-tile-night"),
            tile_dnd: i18n.t("taskbar-tile-dnd"),
            tile_battery: i18n.t("taskbar-tile-battery"),
            tile_project: i18n.t("taskbar-tile-project"),
            tile_audio: i18n.t("taskbar-tile-audio"),
        }
    }

    pub fn tile_label(&self, tile: QuickTile) -> &str {
        match tile {
            QuickTile::Hotspot => &self.tile_hotspot,
            QuickTile::NightLight => &self.tile_night,
            QuickTile::DoNotDisturb => &self.tile_dnd,
            QuickTile::BatterySaver => &self.tile_battery,
            QuickTile::Project => &self.tile_project,
            QuickTile::AudioDevices => &self.tile_audio,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtDeviceState {
    pub name: String,
    pub battery: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSummary {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlState {
    pub wifi_on: bool,
    pub wifi_ssid: String,
    pub bt_on: bool,
    pub radios_off: bool,
    pub vol_pct: u8,
    pub vol_muted: bool,
    pub mic_muted: bool,
    pub output_device: String,
    pub brightness_pct: u8,
    pub media: Option<MediaSummary>,
    pub bt_devices: Vec<BtDeviceState>,
    pub outputs: Vec<AudioEndpoint>,
    pub inputs: Vec<AudioEndpoint>,
}

impl Default for ControlState {
    fn default() -> Self {
        Self {
            wifi_on: false,
            wifi_ssid: String::new(),
            bt_on: false,
            radios_off: false,
            vol_pct: 50,
            vol_muted: false,
            mic_muted: false,
            output_device: String::new(),
            brightness_pct: 70,
            media: None,
            bt_devices: Vec::new(),
            outputs: Vec::new(),
            inputs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlPage {
    Main,
    Edit,
    Audio,
    NightLight,
    DoNotDisturb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlHit {
    Wifi,
    Bluetooth,
    Airplane,
    Mic,
    VolumeMute,
    VolumeSlider,
    BrightnessSlider,
    AudioPageBtn,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    QuickTile(QuickTile),
    EditBtn,
    BackBtn,
    EditToggle(QuickTile),
    EditMoveLeft(usize),
    EditMoveRight(usize),
    OpenWinSound,
    OpenWinNightLight,
    OpenWinDnd,
}

#[derive(Debug, Clone)]
pub struct ControlLayout {
    pub win_w: f32,
    pub win_h: f32,
    pub card: ShapeDip,
    pub items: Vec<(ControlHit, RectDip)>,
    pub volume_bar: Option<RectDip>,
    pub brightness_bar: Option<RectDip>,
}

fn contains(r: RectDip, x: f32, y: f32) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

/// Yatay kaydırıcı üzerindeki tıklama/sürükleme konumunu `0..=100` yüzdesine çevirir.
pub fn slider_percent(rect: RectDip, x_dip: f32) -> u8 {
    let ratio = ((x_dip - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
    (ratio * 100.0).round() as u8
}

pub fn compute_layout(
    page: ControlPage,
    state: &ControlState,
    quick_tiles: &[QuickTile],
) -> ControlLayout {
    let inner_w = PANEL_W - PAD * 2.0;
    let mut items = Vec::new();
    let mut volume_bar = None;
    let mut brightness_bar = None;
    let mut y = PAD;

    match page {
        ControlPage::Main => {
            // Başlık + Düzenle düğmesi.
            items.push((
                ControlHit::EditBtn,
                RectDip::new(PANEL_W - PAD - 68.0, y, 68.0, 24.0),
            ));
            y += 30.0;

            // 2×2 bağlantı kartları: Wi-Fi, Bluetooth, Uçak modu, Mikrofon.
            let cw = (inner_w - GAP) * 0.5;
            let ch = 44.0;
            items.push((ControlHit::Wifi, RectDip::new(PAD, y, cw, ch)));
            items.push((
                ControlHit::Bluetooth,
                RectDip::new(PAD + cw + GAP, y, cw, ch),
            ));
            y += ch + GAP;
            items.push((ControlHit::Airplane, RectDip::new(PAD, y, cw, ch)));
            items.push((ControlHit::Mic, RectDip::new(PAD + cw + GAP, y, cw, ch)));
            y += ch + GAP;

            // Ses kaydırıcısı + çıkış aygıtı düğmesi.
            let slider_row_h = 46.0;
            items.push((
                ControlHit::VolumeMute,
                RectDip::new(PAD + 8.0, y + 11.0, 24.0, 24.0),
            ));
            items.push((
                ControlHit::AudioPageBtn,
                RectDip::new(PANEL_W - PAD - 32.0, y + 11.0, 24.0, 24.0),
            ));
            let vbar = RectDip::new(PAD + 38.0, y + 15.0, inner_w - 78.0, 16.0);
            volume_bar = Some(vbar);
            items.push((ControlHit::VolumeSlider, vbar.inflate(4.0)));
            y += slider_row_h + GAP;

            // Parlaklık kaydırıcısı.
            let bbar = RectDip::new(PAD + 38.0, y + 15.0, inner_w - 50.0, 16.0);
            brightness_bar = Some(bbar);
            items.push((ControlHit::BrightnessSlider, bbar.inflate(4.0)));
            y += slider_row_h + GAP;

            // Çalan medya kartı (varsa).
            if state.media.is_some() {
                let my = y;
                items.push((
                    ControlHit::MediaPrev,
                    RectDip::new(PANEL_W - PAD - 92.0, my + 12.0, 24.0, 24.0),
                ));
                items.push((
                    ControlHit::MediaPlayPause,
                    RectDip::new(PANEL_W - PAD - 62.0, my + 12.0, 24.0, 24.0),
                ));
                items.push((
                    ControlHit::MediaNext,
                    RectDip::new(PANEL_W - PAD - 32.0, my + 12.0, 24.0, 24.0),
                ));
                y += 48.0 + GAP;
            }

            // Cihaz pilleri modülü (`T-20`, bağlı cihaz varsa).
            if !state.bt_devices.is_empty() {
                let shown = state.bt_devices.len().min(3);
                y += 22.0 + shown as f32 * 24.0 + GAP;
            }

            // Hızlı düğmeler (2 sütun).
            if !quick_tiles.is_empty() {
                let rows = quick_tiles.len().div_ceil(2);
                for (i, &t) in quick_tiles.iter().enumerate() {
                    let col = (i % 2) as f32;
                    let row = (i / 2) as f32;
                    items.push((
                        ControlHit::QuickTile(t),
                        RectDip::new(PAD + col * (cw + GAP), y + row * (34.0 + 6.0), cw, 34.0),
                    ));
                }
                y += rows as f32 * 34.0 + (rows.saturating_sub(1) as f32) * 6.0 + PAD;
            } else {
                y += PAD;
            }
        }
        ControlPage::Edit => {
            items.push((ControlHit::BackBtn, RectDip::new(PAD, y, 64.0, 24.0)));
            y += 32.0;
            for &tile in &QuickTile::ALL {
                items.push((
                    ControlHit::EditToggle(tile),
                    RectDip::new(PAD, y, inner_w - 64.0, 30.0),
                ));
                if let Some(pos) = quick_tiles.iter().position(|t| *t == tile) {
                    items.push((
                        ControlHit::EditMoveLeft(pos),
                        RectDip::new(PANEL_W - PAD - 56.0, y + 3.0, 24.0, 24.0),
                    ));
                    items.push((
                        ControlHit::EditMoveRight(pos),
                        RectDip::new(PANEL_W - PAD - 28.0, y + 3.0, 24.0, 24.0),
                    ));
                }
                y += 34.0;
            }
            y += PAD;
        }
        ControlPage::Audio => {
            items.push((ControlHit::BackBtn, RectDip::new(PAD, y, 64.0, 24.0)));
            y += 34.0;
            let outs = state.outputs.len().clamp(1, 4);
            let ins = state.inputs.len().clamp(1, 3);
            y += 20.0 + outs as f32 * 24.0 + 8.0 + 20.0 + ins as f32 * 24.0 + 10.0;
            items.push((
                ControlHit::OpenWinSound,
                RectDip::new(PAD, y, inner_w, 30.0),
            ));
            y += 30.0 + PAD;
        }
        ControlPage::NightLight => {
            items.push((ControlHit::BackBtn, RectDip::new(PAD, y, 64.0, 24.0)));
            y += 36.0 + 48.0;
            items.push((
                ControlHit::OpenWinNightLight,
                RectDip::new(PAD, y, inner_w, 32.0),
            ));
            y += 32.0 + PAD;
        }
        ControlPage::DoNotDisturb => {
            items.push((ControlHit::BackBtn, RectDip::new(PAD, y, 64.0, 24.0)));
            y += 36.0 + 48.0;
            items.push((ControlHit::OpenWinDnd, RectDip::new(PAD, y, inner_w, 32.0)));
            y += 32.0 + PAD;
        }
    }

    let h = y.max(120.0);
    ControlLayout {
        win_w: PANEL_W,
        win_h: h,
        card: ShapeDip {
            rect: RectDip::new(0.0, 0.0, PANEL_W, h),
            radii: Radii::new(14.0, 14.0),
        },
        items,
        volume_bar,
        brightness_bar,
    }
}

pub fn hit_test(l: &ControlLayout, x: f32, y: f32) -> Option<ControlHit> {
    l.items
        .iter()
        .find(|(_, r)| contains(*r, x, y))
        .map(|(h, _)| *h)
}

pub struct ControlPaintCtx<'a> {
    pub page: ControlPage,
    pub state: &'a ControlState,
    pub quick_tiles: &'a [QuickTile],
    pub layout: &'a ControlLayout,
    pub look: Look,
    pub texts: &'a ControlTexts,
    pub hovered: Option<ControlHit>,
}

fn find_rect(l: &ControlLayout, target: ControlHit) -> Option<RectDip> {
    l.items.iter().find(|(h, _)| *h == target).map(|(_, r)| *r)
}

#[expect(clippy::too_many_arguments)]
fn draw_tile_card(
    p: &mut Painter<'_>,
    r: RectDip,
    icon: Icon,
    label: &str,
    sub: &str,
    active: bool,
    hovered: bool,
    look: Look,
) {
    let primary = tokens::color::TEXT_PRIMARY.at(look);
    let secondary = tokens::color::TEXT_SECONDARY.at(look);
    let accent = look.accent();
    let bg = if active {
        Color {
            a: if hovered { 0.34 } else { 0.24 },
            ..accent
        }
    } else if hovered {
        Color { a: 0.14, ..primary }
    } else {
        tokens::color::SURFACE_RAISED.at(look)
    };
    let shape = ShapeDip {
        rect: r,
        radii: Radii::new(10.0, 10.0),
    };
    p.fill_shape(shape, bg);
    p.stroke_shape(
        shape,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );
    p.icon(
        icon,
        RectDip::new(r.x + 10.0, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0),
        if active { accent } else { primary },
    );
    if sub.is_empty() {
        p.text(
            label,
            RectDip::new(r.x + 32.0, r.y, (r.w - 38.0).max(20.0), r.h),
            TextStyle {
                size: tokens::r#type::TYPE_12,
                weight: 600,
                color: primary,
                align: Align::Start,
            },
        );
    } else {
        p.text(
            label,
            RectDip::new(r.x + 32.0, r.y + 6.0, (r.w - 38.0).max(20.0), 16.0),
            TextStyle {
                size: tokens::r#type::TYPE_12,
                weight: 600,
                color: primary,
                align: Align::Start,
            },
        );
        p.text(
            sub,
            RectDip::new(r.x + 32.0, r.y + 23.0, (r.w - 38.0).max(20.0), 14.0),
            TextStyle {
                size: tokens::r#type::TYPE_11,
                weight: 400,
                color: secondary,
                align: Align::Start,
            },
        );
    }
}

fn draw_slider(
    p: &mut Painter<'_>,
    bar: RectDip,
    pct: u8,
    accent: Color,
    primary: Color,
    look: Look,
) {
    let track = ShapeDip {
        rect: RectDip::new(bar.x, bar.y + 5.0, bar.w, 6.0),
        radii: Radii::new(3.0, 3.0),
    };
    p.fill_shape(track, Color { a: 0.16, ..primary });
    let fill_w = (bar.w * f32::from(pct.min(100)) / 100.0).max(6.0);
    p.fill_shape(
        ShapeDip {
            rect: RectDip::new(bar.x, bar.y + 5.0, fill_w, 6.0),
            radii: Radii::new(3.0, 3.0),
        },
        accent,
    );
    let knob_x = (bar.x + fill_w - 6.0).clamp(bar.x, bar.right() - 12.0);
    p.fill_shape(
        ShapeDip {
            rect: RectDip::new(knob_x, bar.y + 2.0, 12.0, 12.0),
            radii: Radii::new(6.0, 6.0),
        },
        primary,
    );
    let _ = look;
}

fn draw_button_box(
    p: &mut Painter<'_>,
    r: RectDip,
    text: &str,
    hovered: bool,
    look: Look,
    primary: Color,
) {
    let shape = ShapeDip {
        rect: r,
        radii: Radii::new(8.0, 8.0),
    };
    p.fill_shape(
        shape,
        if hovered {
            Color { a: 0.16, ..primary }
        } else {
            tokens::color::SURFACE_RAISED.at(look)
        },
    );
    p.stroke_shape(
        shape,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );
    p.text(
        text,
        r,
        TextStyle {
            size: tokens::r#type::TYPE_11,
            weight: 600,
            color: primary,
            align: Align::Center,
        },
    );
}

pub fn paint(p: &mut Painter<'_>, c: &ControlPaintCtx<'_>) {
    let l = c.layout;
    let look = c.look;
    let primary = tokens::color::TEXT_PRIMARY.at(look);
    let secondary = tokens::color::TEXT_SECONDARY.at(look);
    let accent = look.accent();

    p.fill_shape(l.card, look.surface());
    let grain = look.grain();
    if grain > 0.0 {
        p.grain(l.card, grain);
    }
    p.stroke_shape(
        l.card,
        tokens::color::STROKE.at(look),
        tokens::stroke::HAIRLINE,
    );

    match c.page {
        ControlPage::Main => {
            p.text(
                &c.texts.title,
                RectDip::new(PAD, PAD, l.win_w - PAD * 2.0 - 76.0, 24.0),
                TextStyle {
                    size: tokens::r#type::TYPE_12,
                    weight: 600,
                    color: primary,
                    align: Align::Start,
                },
            );
            if let Some(eb) = find_rect(l, ControlHit::EditBtn) {
                draw_button_box(
                    p,
                    eb,
                    &c.texts.edit,
                    c.hovered == Some(ControlHit::EditBtn),
                    look,
                    primary,
                );
            }

            if let Some(r) = find_rect(l, ControlHit::Wifi) {
                let sub = if c.state.wifi_on {
                    if c.state.wifi_ssid.is_empty() {
                        &c.texts.on
                    } else {
                        &c.state.wifi_ssid
                    }
                } else {
                    &c.texts.off
                };
                draw_tile_card(
                    p,
                    r,
                    Icon::Wifi,
                    &c.texts.wifi,
                    sub,
                    c.state.wifi_on,
                    c.hovered == Some(ControlHit::Wifi),
                    look,
                );
            }
            if let Some(r) = find_rect(l, ControlHit::Bluetooth) {
                let sub = if c.state.bt_on {
                    &c.texts.on
                } else {
                    &c.texts.off
                };
                draw_tile_card(
                    p,
                    r,
                    Icon::Bluetooth,
                    &c.texts.bluetooth,
                    sub,
                    c.state.bt_on,
                    c.hovered == Some(ControlHit::Bluetooth),
                    look,
                );
            }
            if let Some(r) = find_rect(l, ControlHit::Airplane) {
                let sub = if c.state.radios_off {
                    &c.texts.on
                } else {
                    &c.texts.off
                };
                draw_tile_card(
                    p,
                    r,
                    Icon::Ucak,
                    &c.texts.airplane,
                    sub,
                    c.state.radios_off,
                    c.hovered == Some(ControlHit::Airplane),
                    look,
                );
            }
            if let Some(r) = find_rect(l, ControlHit::Mic) {
                let active = !c.state.mic_muted;
                let sub = if c.state.mic_muted {
                    &c.texts.muted
                } else {
                    &c.texts.on
                };
                draw_tile_card(
                    p,
                    r,
                    if c.state.mic_muted {
                        Icon::MikrofonKapali
                    } else {
                        Icon::Mikrofon
                    },
                    &c.texts.mic,
                    sub,
                    active,
                    c.hovered == Some(ControlHit::Mic),
                    look,
                );
            }

            if let Some(vbar) = l.volume_bar {
                let row = RectDip::new(PAD, vbar.y - 15.0, l.win_w - PAD * 2.0, 46.0);
                let shape = ShapeDip {
                    rect: row,
                    radii: Radii::new(10.0, 10.0),
                };
                p.fill_shape(shape, tokens::color::SURFACE_RAISED.at(look));
                p.stroke_shape(
                    shape,
                    tokens::color::STROKE.at(look),
                    tokens::stroke::HAIRLINE,
                );
                if let Some(mr) = find_rect(l, ControlHit::VolumeMute) {
                    p.icon(
                        if c.state.vol_muted {
                            Icon::SesKapali
                        } else {
                            Icon::Ses
                        },
                        RectDip::new(mr.x + 4.0, mr.y + 4.0, 16.0, 16.0),
                        primary,
                    );
                }
                draw_slider(p, vbar, c.state.vol_pct, accent, primary, look);
                if let Some(ar) = find_rect(l, ControlHit::AudioPageBtn) {
                    p.icon(
                        Icon::Sag,
                        RectDip::new(ar.x + 4.0, ar.y + 4.0, 16.0, 16.0),
                        if c.hovered == Some(ControlHit::AudioPageBtn) {
                            accent
                        } else {
                            secondary
                        },
                    );
                }
            }

            if let Some(bbar) = l.brightness_bar {
                let row = RectDip::new(PAD, bbar.y - 15.0, l.win_w - PAD * 2.0, 46.0);
                let shape = ShapeDip {
                    rect: row,
                    radii: Radii::new(10.0, 10.0),
                };
                p.fill_shape(shape, tokens::color::SURFACE_RAISED.at(look));
                p.stroke_shape(
                    shape,
                    tokens::color::STROKE.at(look),
                    tokens::stroke::HAIRLINE,
                );
                p.icon(
                    Icon::Parlaklik,
                    RectDip::new(PAD + 12.0, row.y + 15.0, 16.0, 16.0),
                    primary,
                );
                draw_slider(p, bbar, c.state.brightness_pct, accent, primary, look);
            }

            if let Some(m) = &c.state.media
                && let Some(prev_r) = find_rect(l, ControlHit::MediaPrev)
            {
                let mrow = RectDip::new(PAD, prev_r.y - 12.0, l.win_w - PAD * 2.0, 48.0);
                let shape = ShapeDip {
                    rect: mrow,
                    radii: Radii::new(10.0, 10.0),
                };
                p.fill_shape(shape, tokens::color::SURFACE_RAISED.at(look));
                p.stroke_shape(
                    shape,
                    tokens::color::STROKE.at(look),
                    tokens::stroke::HAIRLINE,
                );
                let tw = (prev_r.x - PAD - 16.0).max(40.0);
                p.text(
                    &m.title,
                    RectDip::new(PAD + 10.0, mrow.y + 7.0, tw, 16.0),
                    TextStyle {
                        size: tokens::r#type::TYPE_12,
                        weight: 600,
                        color: primary,
                        align: Align::Start,
                    },
                );
                p.text(
                    &m.artist,
                    RectDip::new(PAD + 10.0, mrow.y + 24.0, tw, 14.0),
                    TextStyle {
                        size: tokens::r#type::TYPE_11,
                        weight: 400,
                        color: secondary,
                        align: Align::Start,
                    },
                );
                for (hit, ic) in [
                    (ControlHit::MediaPrev, Icon::Onceki),
                    (
                        ControlHit::MediaPlayPause,
                        if m.playing {
                            Icon::Duraklat
                        } else {
                            Icon::Oynat
                        },
                    ),
                    (ControlHit::MediaNext, Icon::Sonraki),
                ] {
                    if let Some(br) = find_rect(l, hit) {
                        p.icon(
                            ic,
                            RectDip::new(br.x + 4.0, br.y + 4.0, 16.0, 16.0),
                            if c.hovered == Some(hit) {
                                accent
                            } else {
                                primary
                            },
                        );
                    }
                }
            }

            if !c.state.bt_devices.is_empty() {
                let top = l
                    .items
                    .iter()
                    .find(|(h, _)| matches!(h, ControlHit::QuickTile(_)))
                    .map_or(l.win_h - 60.0, |(_, r)| r.y)
                    - GAP
                    - (22.0 + c.state.bt_devices.len().min(3) as f32 * 24.0);
                let box_h = 22.0 + c.state.bt_devices.len().min(3) as f32 * 24.0;
                let drect = RectDip::new(PAD, top, l.win_w - PAD * 2.0, box_h);
                let shape = ShapeDip {
                    rect: drect,
                    radii: Radii::new(10.0, 10.0),
                };
                p.fill_shape(shape, tokens::color::SURFACE_RAISED.at(look));
                p.stroke_shape(
                    shape,
                    tokens::color::STROKE.at(look),
                    tokens::stroke::HAIRLINE,
                );
                p.text(
                    &c.texts.devices_title,
                    RectDip::new(drect.x + 10.0, drect.y + 4.0, drect.w - 20.0, 16.0),
                    TextStyle {
                        size: tokens::r#type::TYPE_11,
                        weight: 600,
                        color: secondary,
                        align: Align::Start,
                    },
                );
                for (di, dev) in c.state.bt_devices.iter().take(3).enumerate() {
                    let dy = drect.y + 22.0 + di as f32 * 24.0;
                    p.text(
                        &dev.name,
                        RectDip::new(drect.x + 10.0, dy, drect.w - 72.0, 20.0),
                        TextStyle {
                            size: tokens::r#type::TYPE_11,
                            weight: 500,
                            color: primary,
                            align: Align::Start,
                        },
                    );
                    let pct_s = dev.battery.map_or_else(|| "—".into(), |b| format!("{b}%"));
                    p.text(
                        &pct_s,
                        RectDip::new(drect.right() - 56.0, dy, 46.0, 20.0),
                        TextStyle {
                            size: tokens::r#type::TYPE_11,
                            weight: 600,
                            color: accent,
                            align: Align::End,
                        },
                    );
                }
            }

            for &t in c.quick_tiles {
                if let Some(r) = find_rect(l, ControlHit::QuickTile(t)) {
                    let ic = match t {
                        QuickTile::Hotspot => Icon::Baglanti,
                        QuickTile::NightLight => Icon::Parlaklik,
                        QuickTile::DoNotDisturb => Icon::Zil,
                        QuickTile::BatterySaver => Icon::Pil,
                        QuickTile::Project => Icon::Ekran,
                        QuickTile::AudioDevices => Icon::Ses,
                    };
                    draw_tile_card(
                        p,
                        r,
                        ic,
                        c.texts.tile_label(t),
                        "",
                        false,
                        c.hovered == Some(ControlHit::QuickTile(t)),
                        look,
                    );
                }
            }
        }
        ControlPage::Edit => {
            if let Some(br) = find_rect(l, ControlHit::BackBtn) {
                draw_button_box(
                    p,
                    br,
                    &c.texts.done,
                    c.hovered == Some(ControlHit::BackBtn),
                    look,
                    primary,
                );
            }
            p.text(
                &c.texts.quick_title,
                RectDip::new(PAD + 72.0, PAD, l.win_w - PAD * 2.0 - 72.0, 24.0),
                TextStyle {
                    size: tokens::r#type::TYPE_12,
                    weight: 600,
                    color: primary,
                    align: Align::Start,
                },
            );
            for &tile in &QuickTile::ALL {
                let on = c.quick_tiles.contains(&tile);
                if let Some(tr) = find_rect(l, ControlHit::EditToggle(tile)) {
                    draw_tile_card(
                        p,
                        tr,
                        if on { Icon::Onay } else { Icon::Arti },
                        c.texts.tile_label(tile),
                        "",
                        on,
                        c.hovered == Some(ControlHit::EditToggle(tile)),
                        look,
                    );
                }
                if let Some(pos) = c.quick_tiles.iter().position(|t| *t == tile) {
                    if let Some(lr) = find_rect(l, ControlHit::EditMoveLeft(pos)) {
                        draw_button_box(
                            p,
                            lr,
                            "↑",
                            c.hovered == Some(ControlHit::EditMoveLeft(pos)),
                            look,
                            primary,
                        );
                    }
                    if let Some(rr) = find_rect(l, ControlHit::EditMoveRight(pos)) {
                        draw_button_box(
                            p,
                            rr,
                            "↓",
                            c.hovered == Some(ControlHit::EditMoveRight(pos)),
                            look,
                            primary,
                        );
                    }
                }
            }
        }
        ControlPage::Audio => {
            if let Some(br) = find_rect(l, ControlHit::BackBtn) {
                draw_button_box(
                    p,
                    br,
                    &c.texts.back,
                    c.hovered == Some(ControlHit::BackBtn),
                    look,
                    primary,
                );
            }
            p.text(
                &c.texts.audio_title,
                RectDip::new(PAD + 72.0, PAD, l.win_w - PAD * 2.0 - 72.0, 24.0),
                TextStyle {
                    size: tokens::r#type::TYPE_12,
                    weight: 600,
                    color: primary,
                    align: Align::Start,
                },
            );
            let mut ry = PAD + 34.0;
            p.text(
                &c.texts.audio_outputs,
                RectDip::new(PAD, ry, l.win_w - PAD * 2.0, 18.0),
                TextStyle {
                    size: tokens::r#type::TYPE_11,
                    weight: 600,
                    color: secondary,
                    align: Align::Start,
                },
            );
            ry += 20.0;
            for ep in c.state.outputs.iter().take(4) {
                let prefix = if ep.is_default { "● " } else { "  " };
                p.text(
                    &format!("{prefix}{}", ep.name),
                    RectDip::new(PAD + 6.0, ry, l.win_w - PAD * 2.0 - 12.0, 22.0),
                    TextStyle {
                        size: tokens::r#type::TYPE_12,
                        weight: if ep.is_default { 600 } else { 400 },
                        color: if ep.is_default { accent } else { primary },
                        align: Align::Start,
                    },
                );
                ry += 24.0;
            }
            if c.state.outputs.is_empty() {
                ry += 24.0;
            }
            ry += 8.0;
            p.text(
                &c.texts.audio_inputs,
                RectDip::new(PAD, ry, l.win_w - PAD * 2.0, 18.0),
                TextStyle {
                    size: tokens::r#type::TYPE_11,
                    weight: 600,
                    color: secondary,
                    align: Align::Start,
                },
            );
            ry += 20.0;
            for ep in c.state.inputs.iter().take(3) {
                let prefix = if ep.is_default { "● " } else { "  " };
                p.text(
                    &format!("{prefix}{}", ep.name),
                    RectDip::new(PAD + 6.0, ry, l.win_w - PAD * 2.0 - 12.0, 22.0),
                    TextStyle {
                        size: tokens::r#type::TYPE_12,
                        weight: if ep.is_default { 600 } else { 400 },
                        color: if ep.is_default { accent } else { primary },
                        align: Align::Start,
                    },
                );
                ry += 24.0;
            }
            if let Some(wr) = find_rect(l, ControlHit::OpenWinSound) {
                draw_button_box(
                    p,
                    wr,
                    &c.texts.open_win_sound,
                    c.hovered == Some(ControlHit::OpenWinSound),
                    look,
                    primary,
                );
            }
        }
        ControlPage::NightLight | ControlPage::DoNotDisturb => {
            if let Some(br) = find_rect(l, ControlHit::BackBtn) {
                draw_button_box(
                    p,
                    br,
                    &c.texts.back,
                    c.hovered == Some(ControlHit::BackBtn),
                    look,
                    primary,
                );
            }
            let (title, note, hit, btn) = match c.page {
                ControlPage::NightLight => (
                    &c.texts.tile_night,
                    &c.texts.sub_note_night,
                    ControlHit::OpenWinNightLight,
                    &c.texts.open_win_night,
                ),
                _ => (
                    &c.texts.tile_dnd,
                    &c.texts.sub_note_dnd,
                    ControlHit::OpenWinDnd,
                    &c.texts.open_win_dnd,
                ),
            };
            p.text(
                title,
                RectDip::new(PAD + 72.0, PAD, l.win_w - PAD * 2.0 - 72.0, 24.0),
                TextStyle {
                    size: tokens::r#type::TYPE_12,
                    weight: 600,
                    color: primary,
                    align: Align::Start,
                },
            );
            p.text(
                note,
                RectDip::new(PAD, PAD + 36.0, l.win_w - PAD * 2.0, 44.0),
                TextStyle {
                    size: tokens::r#type::TYPE_11,
                    weight: 400,
                    color: secondary,
                    align: Align::Start,
                },
            );
            if let Some(wr) = find_rect(l, hit) {
                draw_button_box(p, wr, btn, c.hovered == Some(hit), look, primary);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_layout_exposes_sliders_connectivity_and_quick_tiles() {
        let state = ControlState {
            media: Some(MediaSummary {
                title: "Parça".into(),
                artist: "Sanatçı".into(),
                playing: true,
            }),
            bt_devices: vec![BtDeviceState {
                name: "Kulaklık".into(),
                battery: Some(85),
            }],
            ..Default::default()
        };
        let l = compute_layout(ControlPage::Main, &state, &QuickTile::DEFAULT);
        assert!(l.volume_bar.is_some());
        assert!(l.brightness_bar.is_some());
        let wifi = find_rect(&l, ControlHit::Wifi).expect("wifi");
        assert_eq!(
            hit_test(&l, wifi.x + 8.0, wifi.y + 8.0),
            Some(ControlHit::Wifi)
        );
        let vbar = l.volume_bar.expect("vbar");
        assert_eq!(slider_percent(vbar, vbar.x), 0);
        assert_eq!(slider_percent(vbar, vbar.x + vbar.w * 0.5), 50);
        assert_eq!(slider_percent(vbar, vbar.right() + 20.0), 100);
    }

    #[test]
    fn edit_and_audio_subpages_expose_back_and_controls() {
        let state = ControlState::default();
        let edit = compute_layout(ControlPage::Edit, &state, &QuickTile::DEFAULT);
        let back = find_rect(&edit, ControlHit::BackBtn).expect("back");
        assert_eq!(
            hit_test(&edit, back.x + 4.0, back.y + 4.0),
            Some(ControlHit::BackBtn)
        );

        let audio = compute_layout(ControlPage::Audio, &state, &QuickTile::DEFAULT);
        let open = find_rect(&audio, ControlHit::OpenWinSound).expect("win_sound");
        assert_eq!(
            hit_test(&audio, open.x + 8.0, open.y + 8.0),
            Some(ControlHit::OpenWinSound)
        );
    }
}

// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Sayfaların yerleşimi (Figma v2 `319:35476`): durumdan [`Scene`] üretir. Saf kod.

use ng_core::config::{
    Config, DEFAULT_FOCUS_HOTKEY, DEFAULT_HOTKEY, DEFAULT_OPEN_MODULE, DEFAULT_SCREENSHOT_HOTKEY,
    DEFAULT_SNAP_HOTKEY, FocusScope, IdleContent, LyricsAlign, LyricsPlace, MonitorMode,
    OpenScreen, ProgressStyle, ShapeChoice, TaskbarMonitors, TaskbarStyle, ThemeChoice, ToneChoice,
    Visibility,
};
use ng_core::hotkey::HotkeySlot;
use ng_core::i18n::{FluentArgs, I18n, Language};
use ng_core::setting::SHOWN_PRIORITY;
use ng_core::{
    NotifyAccess, NotifyApp, NotifyCommand, PriorityItem, SettingChange, SystemEventKind, Trigger,
    UpdateCommand, UpdateStatus,
};
use ng_render::{Icon, RectDip};

use crate::scene::{
    Act, Dialog, Font, ID_CANCEL, ID_CLOSE, ID_CONFIRM, ID_KEYS, ID_MINIMIZE, ID_MYTHEME,
    ID_MYTHEME_DEL, ID_PICK, ID_POPUP, ID_SWATCH, ID_THUMB, KeyNote, Kind, Layer, Modal, NAV_W,
    SYSTEM_W, Scene, Slider, TITLE_H, Tab, Widget,
};

// Denetim kimlikleri: sayfalar arasında tekil ve yeniden kurmada kararlı.
pub const AUTOSTART: u32 = 100;
pub const LANGUAGE: u32 = 101;
pub const FOLDER: u32 = 102;
pub const RESET: u32 = 103;
pub const THEME: u32 = 200;
pub const SHAPE: u32 = 210;
pub const TONE: u32 = 220;
pub const TRIGGER: u32 = 300;
pub const VISIBILITY: u32 = 310;
pub const OPEN_SCREEN: u32 = 311;
pub const OPEN_MODULE: u32 = 312;
pub const MONITOR: u32 = 313;
pub const DEVICE: u32 = 314;
pub const MASCOT: u32 = 315;
pub const IDLE_CONTENT: u32 = 316;
pub const MOVE_UP: u32 = 320;
pub const MOVE_DOWN: u32 = 340;
pub const LYRICS: u32 = 400;
pub const GLOW: u32 = 401;
pub const PROGRESS: u32 = 402;
pub const DANCER: u32 = 403;
pub const FLOAT_COMPACT: u32 = 404;
pub const LYRICS_ALIGN: u32 = 405;
pub const SCOPE: u32 = 500;
pub const FOCUS_AUTO: u32 = 501;
pub const ALLOW_ADD: u32 = 502;
pub const SOUND: u32 = 503;
/// "Bitince yanıtla" (Notch sekmesi).
pub const REPLY: u32 = 360;
/// Taskbar sekmesi denetimleri.
pub const TASKBAR_ENABLED: u32 = 370;
pub const TASKBAR_STYLE: u32 = 371;
pub const TASKBAR_VISIBILITY: u32 = 372;
pub const TASKBAR_MONITORS: u32 = 373;
pub const TASKBAR_HEIGHT: u32 = 374;
pub const TASKBAR_ICON_SIZE: u32 = 375;
pub const TASKBAR_BOTTOM_GAP: u32 = 376;
pub const ALLOW_REMOVE: u32 = 600;
pub const SHELF_LIMIT: u32 = 680;
pub const SHELF_SKIP_PW: u32 = 681;
pub const SHELF_SAVE_IMG: u32 = 682;
pub const SHELF_CLEAR: u32 = 683;
pub const CAPTURE: u32 = 700;
pub const UPDATE_MAIN: u32 = 800;
pub const UPDATE_NOTES: u32 = 801;
pub const UPDATE_AUTO: u32 = 802;
pub const BETA: u32 = 803;
pub const LICENSE: u32 = 804;
pub const SOURCE: u32 = 805;
pub const FOLLOW: u32 = 900_100;
pub const SURFACE: u32 = 900_101;
pub const BLUR: u32 = 900_102;
pub const SHADOW: u32 = 900_103;
pub const RIM: u32 = 900_104;
pub const GRAIN: u32 = 900_105;
pub const TINT: u32 = 900_106;
pub const SIZE: u32 = 900_107;
pub const CORNER: u32 = 900_108;
pub const FONT: u32 = 900_109;
pub const SPEED: u32 = 900_110;
pub const REDUCE: u32 = 900_111;
pub const RESET_CUSTOM: u32 = 900_112;
pub const IMPORT: u32 = 900_113;
pub const EXPORT: u32 = 900_114;
/// Yalnızca okunan yazılar (ekran okuyucu).
const SPOKEN: u32 = 900;

// Figma ölçüleri (DIP).
const MARGIN: f32 = 20.0;
const ROW_H: f32 = 68.0;
const ROW_GAP: f32 = 12.0;
const FIRST: f32 = 58.0;
/// İlk bölüm başlığından önceki ek boşluk (Notch ve Odak sayfaları).
const LEAD: f32 = 16.0;
const HEADING_H: f32 = 18.0;
const AFTER_ROW: f32 = 28.0;
const AFTER_BLOCK: f32 = 20.0;
const TITLE_X: f32 = 53.0;
const CONTROL_END: f32 = 18.0;
const TOGGLE_W: f32 = 104.0;
const COMBO_W: f32 = 180.0;
const BUTTON_H: f32 = 28.0;
const BUTTON_PAD: f32 = 25.0;
const CHOICE_H: f32 = 32.0;
const POPUP_PAD: f32 = 4.0;
const VIEW_TOP: f32 = 50.0;
const BOTTOM: f32 = 16.0;
const PICK_ROWS: usize = 5;
const BADGE_H: f32 = 22.0;
const BADGE_PAD: f32 = 20.0;
pub const CAL_ADD: u32 = 1500;
pub const CAL_REFRESH: u32 = 1501;
pub const CAL_AUTO: u32 = 1502;
pub const CAL_REMOVE: u32 = 1510;
pub const SYS_DURATION: u32 = 1600;
pub const SYS_POWER: u32 = 1601;
pub const SYS_DISPLAY: u32 = 1602;
pub const SYS_LOCKS: u32 = 1603;
pub const SYS_POWER_MODE: u32 = 1604;
pub const SYS_AUDIO: u32 = 1605;
pub const SYS_BLUETOOTH: u32 = 1606;
pub const SYS_WIFI: u32 = 1607;
pub const SYS_RADIOS: u32 = 1608;
pub const SYS_CAMERA: u32 = 1609;
pub const SYS_WELCOME: u32 = 1610;
pub const NOTIFY_ACTION: u32 = 1700;
pub const NOTIFY_ACTION_2: u32 = 1701;
pub const NOTIFY_APP_BASE: u32 = 1710;
pub const ID_CAL_ADD_OK: u32 = 2200;
pub const ID_CAL_FIELD: u32 = 2201;
/// Alanda görünen en çok karakter.
const FIELD_CHARS: usize = 44;
const DIALOG_W: f32 = 400.0;
const SWATCH: f32 = 24.0;
const SWATCH_STEP: f32 = 32.0;
const TRACK_W: f32 = 160.0;
const VALUE_W: f32 = 48.0;
const TILE_W: f32 = 110.0;
const TILE_H: f32 = 108.0;
const TILE_STEP: f32 = 122.0;
const TILES_PER_ROW: usize = 4;

/// Vurgu rengi paleti (Figma `326:953`).
pub const PALETTE: [[u8; 3]; 8] = [
    [0x7A, 0xB4, 0xFF],
    [0xC9, 0xB6, 0xFF],
    [0x5B, 0xC8, 0xFF],
    [0x35, 0xC7, 0x59],
    [0xFF, 0x9F, 0x43],
    [0xFF, 0x6B, 0x8B],
    [0xF5, 0xD0, 0x33],
    [0x9A, 0x9A, 0xA8],
];

/// Bağlı ekran (sabit monitör seçimi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub device: String,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

/// Penceresi açık uygulama (karartılmayacak uygulama seçimi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub exe: String,
    pub name: String,
}

/// Pencerenin gösterdiği, uygulamadan gelen durum.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub config: Config,
    /// "Windows ile başlat"; `None`: bu derlemede değiştirilemez.
    pub autostart: Option<bool>,
    /// `None`: güncelleme özelliği derlemede yok.
    pub update: Option<UpdateStatus>,
    pub version: String,
    /// Ön sürüm çalışıyor: ön sürümler zaten alınır.
    pub prerelease: bool,
    /// Ayar dosyasının gösterilen yolu.
    pub config_path: String,
    /// "Klasörü aç" düğmesinin açacağı gerçek klasör.
    pub folder: String,
    pub apps: Vec<App>,
    pub screens: Vec<Screen>,
    /// Kısayol kaydı başka uygulamada ya da sistemde (S-08).
    pub notch_blocked: bool,
    pub focus_blocked: bool,
    pub screenshot_blocked: bool,
    pub snap_blocked: bool,
    /// Takvim bağlantılarının durumu (ayar sırasıyla; boşsa henüz bilinmiyor).
    pub calendar: Vec<ng_core::CalendarSourceStatus>,
    /// Panodaki metin (takvim adresi eklerken okunur).
    pub clip: Option<String>,
    /// Uygulama bildirimleri durumu (`U-01..U-04`).
    pub notify_access: NotifyAccess,
    pub notify_apps: Vec<NotifyApp>,
    pub notify_identity_msix_ready: bool,
}

/// Pencerenin kendi durumu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ui {
    pub tab: Tab,
    pub scroll: f32,
    pub hover: Option<u32>,
    pub pressed: Option<u32>,
    pub focus: Option<u32>,
    /// Odak halkası yalnızca klavye kullanılınca çizilir.
    pub ring: bool,
    /// Açık açılır liste.
    pub open: Option<u32>,
    pub dialog: Option<Dialog>,
    /// Uygulama seçicide ilk görünen satır.
    pub picker_top: usize,
    /// Takvim adresi elle yazılıyor: alan yazılanı gösterir (yapıştırılan gizlenir).
    pub typed: bool,
    /// İletişim kutusu kapanınca odağın döneceği öğe.
    pub opener: Option<u32>,
    /// Sürüklenen ya da yazılmayı bekleyen kaydırıcı değeri (öğe kimliği, değer).
    pub slide: Option<(u32, i32)>,
    /// Tuş bekleyen kısayol yuvası (S-08).
    pub capture: Option<HotkeySlot>,
    pub note: Option<KeyNote>,
    /// İlk açılış karşılaması açıksa geçerli adım (0 tabanlı); ayar sayfaları gösterilmez.
    pub wizard: Option<u8>,
}

pub struct Env<'a> {
    pub i18n: &'a I18n,
    /// Pencere boyutu (DIP).
    pub size: (f32, f32),
    /// Yazı genişliği (DIP): boyut, kalınlık.
    pub measure: &'a dyn Fn(&str, f32, u16) -> f32,
}

#[derive(Debug, Clone, Copy)]
enum Prev {
    Start,
    Row(f32),
    Heading(f32),
    Block(f32),
}

struct Choices {
    at: RectDip,
    list: Vec<(String, SettingChange, bool)>,
}

struct Builder<'a> {
    env: &'a Env<'a>,
    state: &'a State,
    ui: &'a Ui,
    out: Vec<Widget>,
    prev: Prev,
    popup: Option<Choices>,
    spoken: u32,
}

pub(crate) fn widget(id: u32, rect: RectDip, kind: Kind, layer: Layer) -> Widget {
    Widget {
        id,
        rect,
        kind,
        layer,
        text: String::new(),
        name: String::new(),
        help: String::new(),
        act: None,
        enabled: true,
    }
}

pub(crate) fn label(rect: RectDip, text: impl Into<String>, font: Font, layer: Layer) -> Widget {
    Widget {
        text: text.into(),
        ..widget(
            0,
            rect,
            Kind::Text {
                font,
                wrap: false,
                end: false,
            },
            layer,
        )
    }
}

/// "Win+Alt+N" → "Win + Alt + N"; boşsa "Kapalı".
pub fn hotkey_text(hotkey: &str, off: &str) -> String {
    if hotkey.trim().is_empty() {
        return off.to_owned();
    }
    hotkey
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Exe adından görünen ad: `visual-studio.exe` → `visual-studio`.
fn stem(exe: &str) -> &str {
    exe.strip_suffix(".exe").unwrap_or(exe)
}

/// Seçicide listelenecek uygulamalar: izin listesinde olmayanlar.
pub fn candidates(state: &State) -> Vec<&App> {
    state
        .apps
        .iter()
        .filter(|a| !state.config.focus.allow.contains(&a.exe))
        .collect()
}

impl Builder<'_> {
    /// `…-desc` anahtarı yoksa boş döner: açıklaması olmayan satır yalnızca başlık gösterir.
    fn t(&self, key: &str) -> String {
        let text = self.env.i18n.t(key);
        if text == key && key.ends_with("-desc") {
            String::new()
        } else {
            text
        }
    }

    fn t1(&self, key: &str, name: &'static str, value: &str) -> String {
        let mut a = FluentArgs::new();
        a.set(name, value.to_owned());
        self.env.i18n.t_args(key, Some(&a))
    }

    fn row_width(&self) -> f32 {
        self.env.size.0 - NAV_W - 2.0 * MARGIN - 10.0
    }

    /// İçerik koordinatını pencere koordinatına çevirir.
    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> RectDip {
        RectDip::new(NAV_W + MARGIN + x, TITLE_H + y - self.ui.scroll, w, h)
    }

    fn next_top(&mut self, h: f32) -> f32 {
        let top = match self.prev {
            Prev::Start => FIRST,
            Prev::Row(b) | Prev::Heading(b) | Prev::Block(b) => b + ROW_GAP,
        };
        self.prev = Prev::Row(top + h);
        top
    }

    fn spoken_id(&mut self) -> u32 {
        self.spoken += 1;
        SPOKEN + self.spoken
    }

    fn push(&mut self, w: Widget) {
        self.out.push(w);
    }

    fn heading(&mut self, key: &str) {
        let top = match self.prev {
            Prev::Start => FIRST,
            Prev::Row(b) => b + AFTER_ROW,
            Prev::Heading(b) | Prev::Block(b) => b + AFTER_BLOCK,
        };
        self.prev = Prev::Heading(top + HEADING_H);
        let id = self.spoken_id();
        let r = self.at(0.0, top, self.row_width(), HEADING_H);
        let text = self.t(key);
        self.push(Widget {
            id,
            ..label(r, text, Font::Heading, Layer::Content)
        });
    }

    fn lead(&mut self) {
        self.prev = Prev::Heading(FIRST + LEAD - AFTER_BLOCK);
    }

    /// Satırın zemini, ikonu ve yazıları. `end`: sağdaki denetime ayrılan genişlik.
    /// Denetimi olmayan satır (`spoken`) ekran okuyucuya yazı olarak verilir.
    fn row(&mut self, icon: Icon, title: &str, desc: &str, end: f32, spoken: bool) -> RectDip {
        let top = self.next_top(ROW_H);
        let card = self.at(0.0, top, self.row_width(), ROW_H);
        self.push(widget(0, card, Kind::Card, Layer::Content));
        self.push(widget(
            0,
            RectDip::new(card.x + 17.0, card.y + 24.0, 20.0, 20.0),
            Kind::Icon {
                icon,
                accent: false,
            },
            Layer::Content,
        ));
        let w = card.w - TITLE_X - end - ROW_GAP;
        let lone = desc.is_empty();
        let mut t = label(
            RectDip::new(
                card.x + TITLE_X,
                card.y + if lone { 25.0 } else { 17.0 },
                w,
                18.0,
            ),
            title,
            Font::Body,
            Layer::Content,
        );
        if spoken {
            t.id = self.spoken_id();
            t.name = format!("{title}. {desc}");
        }
        self.push(t);
        if !lone {
            self.push(label(
                RectDip::new(card.x + TITLE_X, card.y + 35.0, w, 16.0),
                desc,
                Font::Caption,
                Layer::Content,
            ));
        }
        card
    }

    fn switch_row(
        &mut self,
        id: u32,
        icon: Icon,
        title: &str,
        desc: &str,
        on: bool,
        act: Act,
    ) -> usize {
        let card = self.row(icon, title, desc, TOGGLE_W + CONTROL_END, false);
        let r = RectDip::new(
            card.right() - CONTROL_END - TOGGLE_W,
            card.y + 20.0,
            TOGGLE_W,
            28.0,
        );
        let text = self.t(if on { "settings-on" } else { "settings-off" });
        let mut w = widget(id, r, Kind::Switch { on }, Layer::Content);
        w.text = text;
        w.name = title.to_owned();
        w.help = desc.to_owned();
        w.act = Some(act);
        self.push(w);
        self.out.len() - 1
    }

    fn toggle(
        &mut self,
        id: u32,
        icon: Icon,
        key: &str,
        on: bool,
        change: fn(bool) -> SettingChange,
    ) {
        let (title, desc) = (self.t(key), self.t(&format!("{key}-desc")));
        self.switch_row(id, icon, &title, &desc, on, Act::Change(change(!on)));
    }

    fn combo(&mut self, id: u32, icon: Icon, key: &str, list: Vec<(String, SettingChange, bool)>) {
        let (title, desc) = (self.t(key), self.t(&format!("{key}-desc")));
        let card = self.row(icon, &title, &desc, COMBO_W + CONTROL_END, false);
        let r = RectDip::new(
            card.right() - CONTROL_END - COMBO_W + 1.0,
            card.y + 18.0,
            COMBO_W,
            32.0,
        );
        let open = self.ui.open == Some(id);
        let value = list
            .iter()
            .find(|(_, _, s)| *s)
            .map(|(t, _, _)| t.clone())
            .unwrap_or_default();
        let mut w = widget(id, r, Kind::Combo { open }, Layer::Content);
        w.text = value;
        w.name = title;
        w.help = desc;
        w.act = Some(Act::Toggle(id));
        self.push(w);
        if open {
            self.popup = Some(Choices { at: r, list });
        }
    }

    fn button_width(&self, text: &str) -> f32 {
        ((self.env.measure)(text, 13.0, 600) + BUTTON_PAD).ceil()
    }

    /// Sağ kenarı `right` olan düğme; sol kenarını döner.
    #[allow(clippy::too_many_arguments)]
    fn button(
        &mut self,
        id: u32,
        right: f32,
        y: f32,
        key: &str,
        name: String,
        accent: bool,
        act: Act,
    ) -> f32 {
        let text = self.t(key);
        let w = self.button_width(&text);
        let mut b = widget(
            id,
            RectDip::new(right - w, y, w, BUTTON_H),
            Kind::Button { accent },
            Layer::Content,
        );
        b.text = text;
        b.name = name;
        b.act = Some(act);
        self.push(b);
        right - w
    }

    #[allow(clippy::too_many_arguments)]
    fn button_row(&mut self, id: u32, icon: Icon, title: &str, desc: &str, key: &str, act: Act) {
        let end = self.button_width(&self.t(key)) + CONTROL_END;
        let card = self.row(icon, title, desc, end, false);
        let name = format!("{title}: {}", self.t(key));
        self.button(
            id,
            card.right() - CONTROL_END,
            card.y + 20.0,
            key,
            name,
            false,
            act,
        );
    }

    fn info_row(&mut self, icon: Icon, key: &str) {
        let (title, desc) = (self.t(key), self.t(&format!("{key}-desc")));
        self.row(icon, &title, &desc, 0.0, true);
    }

    fn general(&mut self) {
        let c = &self.state.config;
        let on = self.state.autostart.unwrap_or(false);
        let (title, desc) = (
            self.t("settings-autostart"),
            self.t("settings-autostart-desc"),
        );
        let i = self.switch_row(AUTOSTART, Icon::Guc, &title, &desc, on, Act::Autostart(!on));
        self.out[i].enabled = self.state.autostart.is_some();
        let language = [
            (Language::Tr, "settings-language-tr"),
            (Language::En, "settings-language-en"),
        ]
        .map(|(l, k)| {
            (
                self.t(k),
                SettingChange::Language(l),
                c.general.language == l,
            )
        });
        self.combo(LANGUAGE, Icon::Dunya, "settings-language", language.into());
        let path = self.state.config_path.clone();
        let title = self.t("settings-file");
        self.button_row(
            FOLDER,
            Icon::Dosya,
            &title,
            &path,
            "settings-file-open",
            Act::OpenFolder,
        );
        let (title, desc) = (self.t("settings-reset"), self.t("settings-reset-desc"));
        self.button_row(
            RESET,
            Icon::Sifirla,
            &title,
            &desc,
            "settings-reset-button",
            Act::Ask(Dialog::Reset),
        );
    }

    fn slider_row(&mut self, id: u32, icon: Icon, key: &str, slider: Slider, value: i32) {
        let (title, desc) = (self.t(key), self.t(&format!("{key}-desc")));
        let end = TRACK_W + VALUE_W + CONTROL_END + 8.0;
        let card = self.row(icon, &title, &desc, end, false);
        let (min, max) = slider.range();
        let value = self
            .ui
            .slide
            .filter(|(i, _)| *i == id)
            .map_or(value, |(_, v)| v)
            .clamp(min, max);
        let text = match slider {
            Slider::SystemDuration => format!("{}.{}", value / 10, value % 10),
            Slider::ShelfLimit => value.to_string(),
            Slider::TaskbarHeight | Slider::TaskbarIconSize | Slider::TaskbarBottomGap => {
                format!("{value} px")
            }
            _ if self.state.config.general.language == Language::Tr => format!("%{value}"),
            _ => format!("{value}%"),
        };
        let track = RectDip::new(
            card.right() - CONTROL_END - VALUE_W - 8.0 - TRACK_W,
            card.y + 22.0,
            TRACK_W,
            24.0,
        );
        let mut w = widget(id, track, Kind::Slider { value, min, max }, Layer::Content);
        w.text.clone_from(&text);
        w.name = title;
        w.help = desc;
        w.act = Some(Act::Slide(slider));
        self.push(w);
        let mut v = label(
            RectDip::new(
                card.right() - CONTROL_END - VALUE_W,
                card.y + 25.0,
                VALUE_W,
                18.0,
            ),
            text,
            Font::Body,
            Layer::Content,
        );
        v.kind = Kind::Text {
            font: Font::Body,
            wrap: false,
            end: true,
        };
        self.push(v);
    }

    fn custom(&mut self) {
        let c = &self.state.config;
        let base = ng_notch::layout::look_of(&c.notch, &ng_core::config::Custom::default());
        let look = ng_notch::layout::look_of(&c.notch, &c.custom);
        let cu = c.custom;
        self.lead();
        self.heading("settings-custom-color");
        let (title, desc) = (self.t("settings-accent"), self.t("settings-accent-desc"));
        let palette_w = 9.0 * SWATCH + 8.0 * (SWATCH_STEP - SWATCH);
        let card = self.row(Icon::Palet, &title, &desc, palette_w + CONTROL_END, false);
        let left = card.right() - CONTROL_END - palette_w;
        for (i, color) in PALETTE.into_iter().enumerate() {
            let selected = cu.accent == Some(color) && !cu.follow_windows;
            let mut w = widget(
                ID_SWATCH + i as u32,
                RectDip::new(left + i as f32 * SWATCH_STEP, card.y + 22.0, SWATCH, SWATCH),
                Kind::Swatch { color, selected },
                Layer::Content,
            );
            w.name = format!("{title}: #{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
            w.act = Some(Act::Change(SettingChange::Accent(Some(color))));
            self.push(w);
        }
        let mut plus = widget(
            ID_SWATCH + PALETTE.len() as u32,
            RectDip::new(
                left + PALETTE.len() as f32 * SWATCH_STEP,
                card.y + 22.0,
                SWATCH,
                SWATCH,
            ),
            Kind::SwatchPlus,
            Layer::Content,
        );
        plus.name = self.t("settings-accent-custom");
        plus.act = Some(Act::PickColor);
        self.push(plus);
        self.toggle(
            FOLLOW,
            Icon::Ekran,
            "settings-follow",
            cu.follow_windows,
            SettingChange::FollowWindows,
        );
        self.slider_row(
            SURFACE,
            Icon::Gorsel,
            "settings-surface",
            Slider::Surface,
            (look.surface().a * 100.0).round() as i32,
        );
        self.heading("settings-custom-glass");
        let (title, desc) = (self.t("settings-blur"), self.t("settings-blur-desc"));
        let glass = base.blur() > 0.0;
        let on = look.blur() > 0.0;
        let i = self.switch_row(
            BLUR,
            Icon::Gorsel,
            &title,
            &desc,
            on,
            Act::Change(SettingChange::Blur(!on)),
        );
        self.out[i].enabled = glass;
        self.toggle(
            SHADOW,
            Icon::NotchKutu,
            "settings-shadow",
            look.shadow(),
            SettingChange::Shadow,
        );
        self.toggle(
            RIM,
            Icon::Palet,
            "settings-rim",
            look.rim(),
            SettingChange::Rim,
        );
        self.slider_row(
            GRAIN,
            Icon::Dosya,
            "settings-grain",
            Slider::Grain,
            look.grain().round() as i32,
        );
        self.slider_row(
            TINT,
            Icon::Muzik,
            "settings-tint",
            Slider::Tint,
            look.tint().round() as i32,
        );
        self.heading("settings-custom-size");
        self.slider_row(
            SIZE,
            Icon::NotchKutu,
            "settings-size",
            Slider::Size,
            (look.size_scale() * 100.0).round() as i32,
        );
        self.slider_row(
            CORNER,
            Icon::Genel,
            "settings-corner",
            Slider::Corner,
            (look.corner_scale() * 100.0).round() as i32,
        );
        self.heading("settings-custom-motion");
        let percent = (look.font_scale() * 100.0).round() as i32;
        let fonts = [90u8, 100, 110, 125].map(|v| {
            (
                format!("%{v}"),
                SettingChange::FontScale(v),
                percent == i32::from(v),
            )
        });
        let fonts: Vec<_> = if self.state.config.general.language == Language::Tr {
            fonts.into()
        } else {
            fonts
                .into_iter()
                .map(|(t, c, s)| (format!("{}%", &t[1..]), c, s))
                .collect()
        };
        self.combo(FONT, Icon::Kod, "settings-font", fonts);
        self.slider_row(
            SPEED,
            Icon::Zamanlayici,
            "settings-speed",
            Slider::Speed,
            (look.speed_scale() * 100.0).round() as i32,
        );
        self.toggle(
            REDUCE,
            Icon::GozKapali,
            "settings-reduce",
            cu.reduce_motion,
            SettingChange::ReduceMotion,
        );
        let (title, desc) = (
            self.t("settings-custom-reset"),
            self.t("settings-custom-reset-desc"),
        );
        self.button_row(
            RESET_CUSTOM,
            Icon::Sifirla,
            &title,
            &desc,
            "settings-custom-reset-button",
            Act::Change(SettingChange::ResetCustom),
        );
        self.my_themes();
    }

    fn my_themes(&mut self) {
        self.heading("settings-mythemes");
        let c = &self.state.config;
        let list = c.themes.clone();
        let tiles = list.len() + 1;
        let rows = tiles.div_ceil(TILES_PER_ROW);
        let height = 24.0 + rows as f32 * (TILE_H + 12.0) + 32.0;
        let top = self.next_top(height);
        let block = self.at(0.0, top, self.row_width(), height);
        self.push(widget(0, block, Kind::Card, Layer::Content));
        let tile = |i: usize| {
            RectDip::new(
                block.x + 12.0 + (i % TILES_PER_ROW) as f32 * TILE_STEP,
                block.y + 12.0 + (i / TILES_PER_ROW) as f32 * (TILE_H + 12.0),
                TILE_W,
                TILE_H,
            )
        };
        let (current, shown) = (c.custom, (c.notch.theme, c.notch.tone, c.notch.shape));
        let delete = self.t("settings-mytheme-delete");
        for (i, t) in list.iter().enumerate() {
            let r = tile(i);
            let selected = t.custom == current && (t.theme, t.tone, t.shape) == shown;
            let mut w = widget(
                ID_MYTHEME + i as u32,
                r,
                Kind::MyTheme {
                    theme: t.theme,
                    shape: t.shape,
                    accent: t.custom.accent,
                },
                Layer::Content,
            );
            w.text.clone_from(&t.name);
            w.help = if selected {
                self.t("settings-mytheme-current")
            } else {
                String::new()
            };
            w.act = Some(Act::Change(SettingChange::ApplyTheme(i)));
            if selected {
                w.name = format!("{}. {}", t.name, w.help);
            }
            self.push(w);
            let mut d = widget(
                ID_MYTHEME_DEL + i as u32,
                RectDip::new(r.right() - 28.0, r.y + 6.0, 22.0, 22.0),
                Kind::IconButton { icon: Icon::Kapat },
                Layer::Content,
            );
            d.name = format!("{delete}: {}", t.name);
            d.act = Some(Act::Change(SettingChange::DeleteTheme(i)));
            self.push(d);
        }
        let mut save = widget(
            ID_MYTHEME + 100,
            tile(list.len()),
            Kind::SaveTile,
            Layer::Content,
        );
        save.text = self.t("settings-mytheme-save");
        let name = self.t1("settings-mytheme-name", "n", &(list.len() + 1).to_string());
        let name = (1..)
            .map(|n| self.t1("settings-mytheme-name", "n", &n.to_string()))
            .find(|c| !list.iter().any(|t| &t.name == c))
            .unwrap_or(name);
        save.act = Some(Act::Change(SettingChange::SaveTheme(name)));
        save.enabled = list.len() < ng_core::saved_theme::MAX_THEMES;
        self.push(save);
        let y = block.y + 12.0 + rows as f32 * (TILE_H + 12.0);
        let mut x = block.x + 12.0;
        for (id, key, act) in [
            (IMPORT, "settings-mytheme-import", Act::ImportTheme),
            (EXPORT, "settings-mytheme-export", Act::ExportTheme),
        ] {
            let text = self.t(key);
            let w = self.button_width(&text) + 20.0;
            let mut b = widget(
                id,
                RectDip::new(x, y, w, 32.0),
                Kind::Button { accent: false },
                Layer::Content,
            );
            b.text = text;
            b.act = Some(act);
            self.push(b);
            x += w + 8.0;
        }
    }

    fn look(&mut self) {
        let n = &self.state.config.notch;
        self.heading("settings-theme");
        let top = self.next_top(108.0);
        let names = [
            (ThemeChoice::LiquidGlass, "theme-liquid-glass"),
            (ThemeChoice::MaterialYou, "theme-material-you"),
            (ThemeChoice::BuzluCam, "theme-frosted-glass"),
            (ThemeChoice::Duz, "theme-flat"),
            (ThemeChoice::YuksekKontrast, "theme-high-contrast"),
        ];
        let step = (self.row_width() + 10.0) / names.len() as f32;
        for (i, (theme, key)) in names.into_iter().enumerate() {
            let selected = n.theme == theme;
            let mut w = widget(
                THEME + i as u32,
                self.at(i as f32 * step, top, step - 10.0, 108.0),
                Kind::ThemeCard { theme, selected },
                Layer::Content,
            );
            w.text = self.t(key);
            w.act = Some(Act::Change(SettingChange::Theme(theme)));
            self.push(w);
        }
        self.prev = Prev::Block(top + 108.0);
        self.heading("settings-shape");
        let top = self.next_top(66.0);
        let half = (self.row_width() - 10.0) / 2.0;
        let shapes = [
            (
                ShapeChoice::Notch,
                "shape-notch",
                "settings-shape-notch-desc",
            ),
            (
                ShapeChoice::YuzenAda,
                "settings-shape-island",
                "settings-shape-island-desc",
            ),
        ];
        for (i, (shape, key, desc)) in shapes.into_iter().enumerate() {
            let selected = n.shape == shape;
            let mut w = widget(
                SHAPE + i as u32,
                self.at(i as f32 * (half + 10.0), top, half, 66.0),
                Kind::ShapeCard { shape, selected },
                Layer::Content,
            );
            w.text = self.t(key);
            w.help = self.t(desc);
            w.act = Some(Act::Change(SettingChange::Shape(shape)));
            self.push(w);
        }
        self.prev = Prev::Block(top + 66.0);
        self.heading("settings-tone");
        let tones = [
            (ToneChoice::Koyu, "tone-dark"),
            (ToneChoice::Acik, "tone-light"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::Tone(v), n.tone == v));
        self.combo(TONE, Icon::Ekran, "settings-tone-row", tones.into());
    }

    fn notch(&mut self) {
        let n = &self.state.config.notch;
        let tr = &n.triggers;
        self.lead();
        self.heading("settings-open");
        self.toggle(TRIGGER, Icon::NotchKutu, "settings-hover", tr.hover, |v| {
            SettingChange::Trigger(Trigger::Hover, v)
        });
        self.toggle(
            TRIGGER + 1,
            Icon::NotchKutu,
            "settings-click",
            tr.click,
            |v| SettingChange::Trigger(Trigger::Click, v),
        );
        let title = self.t("settings-hotkey");
        let keys = hotkey_text(&n.hotkey, &self.t("settings-off"));
        self.switch_row(
            TRIGGER + 2,
            Icon::Klavye,
            &title,
            &keys,
            tr.hotkey,
            Act::Change(SettingChange::Trigger(Trigger::Hotkey, !tr.hotkey)),
        );
        self.toggle(
            TRIGGER + 3,
            Icon::Zil,
            "settings-auto-open",
            tr.auto_open,
            |v| SettingChange::Trigger(Trigger::AutoOpen, v),
        );
        self.heading("settings-behaviour");
        let visibility = [
            (Visibility::Fixed, "settings-visibility-fixed"),
            (Visibility::Peek, "settings-visibility-peek"),
            (Visibility::Smart, "settings-visibility-smart"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::Visibility(v), n.visibility == v));
        self.combo(
            VISIBILITY,
            Icon::GozKapali,
            "settings-visibility",
            visibility.into(),
        );
        self.toggle(
            MASCOT,
            Icon::Palet,
            "settings-mascot",
            n.mascot,
            SettingChange::Mascot,
        );
        let idle = [
            (IdleContent::Clock, "settings-idle-clock"),
            (IdleContent::Date, "settings-idle-date"),
            (IdleContent::Battery, "settings-idle-battery"),
            (IdleContent::Empty, "settings-idle-empty"),
        ]
        .map(|(v, k)| {
            (
                self.t(k),
                SettingChange::IdleContent(v),
                n.idle_content == v,
            )
        });
        self.combo(
            IDLE_CONTENT,
            Icon::Zamanlayici,
            "settings-idle-content",
            idle.into(),
        );
        let screen = [
            (OpenScreen::Smart, "settings-open-screen-smart"),
            (OpenScreen::Last, "settings-open-screen-last"),
            (OpenScreen::Fixed, "settings-open-screen-fixed"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::OpenScreen(v), n.open_screen == v));
        self.combo(
            OPEN_SCREEN,
            Icon::NotchKutu,
            "settings-open-screen",
            screen.into(),
        );
        if n.open_screen == OpenScreen::Fixed {
            let modules = [
                (DEFAULT_OPEN_MODULE, "settings-module-media"),
                ("pomodoro", "settings-module-pomodoro"),
            ]
            .map(|(id, k)| {
                (
                    self.t(k),
                    SettingChange::OpenScreenModule(id.to_owned()),
                    n.open_screen_module == id,
                )
            });
            self.combo(OPEN_MODULE, Icon::Genel, "settings-module", modules.into());
        }
        let monitor = [
            (MonitorMode::Fixed, "settings-monitor-fixed"),
            (MonitorMode::Active, "settings-monitor-active"),
            (MonitorMode::Each, "settings-monitor-each"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::Monitor(v), n.monitor == v));
        self.combo(MONITOR, Icon::Ekran, "settings-monitor", monitor.into());
        if n.monitor == MonitorMode::Fixed {
            let devices = self.devices();
            self.combo(DEVICE, Icon::Ekran, "settings-device", devices);
        }
        self.priority();
        self.heading("settings-agent");
        let reply = self.state.config.agent.reply_on_done;
        self.toggle(
            REPLY,
            Icon::Zil,
            "settings-reply",
            reply,
            SettingChange::ReplyOnDone,
        );
    }

    fn taskbar(&mut self) {
        let tb = self.state.config.taskbar.clone();
        self.lead();
        self.toggle(
            TASKBAR_ENABLED,
            Icon::Ekran,
            "settings-taskbar-enable",
            tb.enabled,
            SettingChange::TaskbarEnabled,
        );
        let style = [
            (TaskbarStyle::Island, "settings-taskbar-style-island"),
            (TaskbarStyle::FullWidth, "settings-taskbar-style-full"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::TaskbarStyle(v), tb.style == v));
        self.combo(
            TASKBAR_STYLE,
            Icon::Palet,
            "settings-taskbar-style",
            style.into(),
        );
        let visibility = [
            (Visibility::Fixed, "settings-visibility-fixed"),
            (Visibility::Peek, "settings-visibility-peek"),
            (Visibility::Smart, "settings-visibility-smart"),
        ]
        .map(|(v, k)| {
            (
                self.t(k),
                SettingChange::TaskbarVisibility(v),
                tb.visibility == v,
            )
        });
        self.combo(
            TASKBAR_VISIBILITY,
            Icon::GozKapali,
            "settings-taskbar-visibility",
            visibility.into(),
        );
        let monitors = [
            (TaskbarMonitors::PerMonitor, "settings-taskbar-monitors-per"),
            (TaskbarMonitors::AllOnEvery, "settings-taskbar-monitors-all"),
        ]
        .map(|(v, k)| {
            (
                self.t(k),
                SettingChange::TaskbarMonitors(v),
                tb.monitors == v,
            )
        });
        self.combo(
            TASKBAR_MONITORS,
            Icon::Ekran,
            "settings-taskbar-monitors",
            monitors.into(),
        );
        self.heading("settings-taskbar-sizing");
        self.slider_row(
            TASKBAR_HEIGHT,
            Icon::Ekran,
            "settings-taskbar-height",
            Slider::TaskbarHeight,
            i32::from(tb.height),
        );
        self.slider_row(
            TASKBAR_ICON_SIZE,
            Icon::Genel,
            "settings-taskbar-icon-size",
            Slider::TaskbarIconSize,
            i32::from(tb.icon_size),
        );
        if tb.style == TaskbarStyle::Island {
            self.slider_row(
                TASKBAR_BOTTOM_GAP,
                Icon::NotchKutu,
                "settings-taskbar-bottom-gap",
                Slider::TaskbarBottomGap,
                i32::from(tb.bottom_gap),
            );
        }
        self.info_row(Icon::Kalkan, "settings-taskbar-recovery");
    }

    /// "Ana ekran" ve bağlı ekranlar. Kayıtlı aygıt bağlı değilse ana ekran seçili görünür.
    fn devices(&self) -> Vec<(String, SettingChange, bool)> {
        let chosen = &self.state.config.notch.monitor_device;
        let known = self.state.screens.iter().any(|s| &s.device == chosen);
        let mut out = vec![(
            self.t("settings-device-primary"),
            SettingChange::MonitorDevice(String::new()),
            !known,
        )];
        for (i, s) in self.state.screens.iter().enumerate() {
            let mut a = FluentArgs::new();
            a.set("n", (i + 1) as i64);
            a.set("size", format!("{}×{}", s.width, s.height));
            out.push((
                self.env.i18n.t_args("settings-device-name", Some(&a)),
                SettingChange::MonitorDevice(s.device.clone()),
                &s.device == chosen,
            ));
        }
        out
    }

    fn priority(&mut self) {
        let shown: Vec<PriorityItem> = self
            .state
            .config
            .notch
            .priority
            .iter()
            .copied()
            .filter(|p| SHOWN_PRIORITY.contains(p))
            .collect();
        self.heading("settings-priority");
        for (i, item) in shown.iter().copied().enumerate() {
            let (key, icon) = match item {
                PriorityItem::Interaction => ("settings-priority-interaction", Icon::Genel),
                PriorityItem::Pomodoro => ("settings-priority-pomodoro", Icon::Zamanlayici),
                _ => ("settings-priority-media", Icon::Muzik),
            };
            let name = self.t(key);
            let top = self.next_top(40.0);
            let card = self.at(0.0, top, self.row_width(), 40.0);
            self.push(widget(0, card, Kind::Card, Layer::Content));
            self.push(label(
                RectDip::new(card.x + 17.0, card.y + 11.0, 14.0, 18.0),
                (i + 1).to_string(),
                Font::Caption,
                Layer::Content,
            ));
            self.push(widget(
                0,
                RectDip::new(card.x + 41.0, card.y + 10.0, 20.0, 20.0),
                Kind::Icon {
                    icon,
                    accent: false,
                },
                Layer::Content,
            ));
            let id = self.spoken_id();
            let mut t = label(
                RectDip::new(card.x + 73.0, card.y + 11.0, 400.0, 18.0),
                name.clone(),
                Font::Body,
                Layer::Content,
            );
            t.id = id;
            t.name = format!("{}. {name}", i + 1);
            self.push(t);
            let moves = [
                (MOVE_UP, 68.0, Icon::Asagi2, true, "settings-move-up", i > 0),
                (
                    MOVE_DOWN,
                    34.0,
                    Icon::Asagi,
                    false,
                    "settings-move-down",
                    i + 1 < shown.len(),
                ),
            ];
            for (base, from_end, arrow, up, key, enabled) in moves {
                let mut b = widget(
                    base + item as u32,
                    RectDip::new(card.right() - from_end, card.y + 6.0, 28.0, 28.0),
                    Kind::IconButton { icon: arrow },
                    Layer::Content,
                );
                b.name = self.t1(key, "item", &name);
                b.act = Some(Act::Change(SettingChange::MovePriority { item, up }));
                b.enabled = enabled;
                self.push(b);
            }
        }
    }

    fn media(&mut self) {
        let (m, l) = (&self.state.config.media, &self.state.config.lyrics);
        let places = [
            (LyricsPlace::Notch, "settings-lyrics-notch"),
            (LyricsPlace::Window, "settings-lyrics-window"),
            (LyricsPlace::Last, "settings-lyrics-last"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::LyricsOpenIn(v), l.open_in == v));
        self.combo(
            LYRICS,
            Icon::PencereyeAl,
            "settings-lyrics-place",
            places.into(),
        );
        let aligns = [
            (LyricsAlign::Left, "settings-lyrics-align-left"),
            (LyricsAlign::Center, "settings-lyrics-align-center"),
            (LyricsAlign::Right, "settings-lyrics-align-right"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::LyricsAlign(v), l.align == v));
        self.combo(
            LYRICS_ALIGN,
            Icon::Soz,
            "settings-lyrics-align",
            aligns.into(),
        );
        self.toggle(
            FLOAT_COMPACT,
            Icon::PencereyeAl,
            "settings-float-compact",
            l.float_compact,
            SettingChange::FloatCompact,
        );
        self.toggle(
            GLOW,
            Icon::Palet,
            "settings-glow",
            m.glow,
            SettingChange::Glow,
        );
        self.toggle(
            DANCER,
            Icon::Muzik,
            "settings-dancer",
            m.dancer,
            SettingChange::Dancer,
        );
        let styles = [
            (ProgressStyle::Line, "settings-progress-line"),
            (ProgressStyle::Wave, "settings-progress-wave"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::Progress(v), m.progress_style == v));
        self.combo(PROGRESS, Icon::Muzik, "settings-progress", styles.into());
        self.info_row(Icon::Baglanti, "settings-lyrics-source");
    }

    fn focus(&mut self) {
        let f = &self.state.config.focus;
        self.lead();
        self.heading("focus-name");
        let scopes = [
            (FocusScope::Active, "settings-scope-active"),
            (FocusScope::All, "settings-scope-all"),
        ]
        .map(|(v, k)| (self.t(k), SettingChange::FocusScope(v), f.scope == v));
        self.combo(SCOPE, Icon::Ekran, "settings-scope", scopes.into());
        self.toggle(
            FOCUS_AUTO,
            Icon::Zamanlayici,
            "settings-focus-auto",
            f.auto,
            SettingChange::FocusAuto,
        );
        let (title, desc) = (
            self.t("settings-focus-hotkey"),
            self.t("settings-focus-hotkey-desc"),
        );
        let keys = hotkey_text(&f.hotkey, &self.t("settings-off"));
        let card = self.row(Icon::Klavye, &title, &desc, 160.0, false);
        let mut value = label(
            RectDip::new(
                card.right() - CONTROL_END - 160.0,
                card.y + 25.0,
                160.0,
                18.0,
            ),
            keys.clone(),
            Font::Body,
            Layer::Content,
        );
        value.id = self.spoken_id();
        value.name = format!("{title}: {keys}. {desc}");
        value.kind = Kind::Text {
            font: Font::Body,
            wrap: false,
            end: true,
        };
        self.push(value);
        let (title, desc) = (self.t("settings-allow"), self.t("settings-allow-desc"));
        self.button_row(
            ALLOW_ADD,
            Icon::Yapilacaklar,
            &title,
            &desc,
            "settings-allow-add",
            Act::Ask(Dialog::Picker),
        );
        for (i, exe) in f.allow.iter().enumerate() {
            let name = self
                .state
                .apps
                .iter()
                .find(|a| &a.exe == exe)
                .map_or_else(|| stem(exe).to_owned(), |a| a.name.clone());
            let end = self.button_width(&self.t("settings-allow-remove")) + CONTROL_END;
            let card = self.row(Icon::PencereyeAl, &name, exe, end, false);
            let spoken = self.t1("settings-allow-remove-name", "app", &name);
            self.button(
                ALLOW_REMOVE + i as u32,
                card.right() - CONTROL_END,
                card.y + 20.0,
                "settings-allow-remove",
                spoken,
                false,
                Act::Change(SettingChange::AllowRemove(exe.clone())),
            );
        }
        self.heading("settings-pomodoro");
        let sound = self.state.config.pomodoro.sound;
        self.toggle(
            SOUND,
            Icon::Zil,
            "settings-sound",
            sound,
            SettingChange::PomodoroSound,
        );
    }

    /// Kısayollar (S-08): her işlev için tuş yakalama, çakışma uyarısı ve sıfırlama.
    fn shortcuts(&mut self) {
        let c = &self.state.config;
        self.lead();
        self.heading("settings-keys-global");
        for (i, slot) in HotkeySlot::ALL.into_iter().enumerate() {
            let (name, spec, busy) = match slot {
                HotkeySlot::Notch => (
                    "settings-keys-notch",
                    if c.notch.triggers.hotkey {
                        c.notch.hotkey.as_str()
                    } else {
                        ""
                    },
                    self.state.notch_blocked,
                ),
                HotkeySlot::Focus => (
                    "settings-keys-focus",
                    c.focus.hotkey.as_str(),
                    self.state.focus_blocked,
                ),
                HotkeySlot::Screenshot => (
                    "settings-keys-screenshot",
                    c.screenshot.hotkey.as_str(),
                    self.state.screenshot_blocked,
                ),
                HotkeySlot::SnapLayout => (
                    "settings-keys-snap",
                    c.taskbar.snap_hotkey.as_str(),
                    self.state.snap_blocked,
                ),
            };
            let capturing = self.ui.capture == Some(slot);
            let mut title = self.t(name);
            let keys = hotkey_text(spec, &self.t("settings-off"));
            let (desc, warn, key, act) = if capturing {
                title = format!("{title} ({})", self.t("settings-keys-waiting"));
                let (text, warn) = match self.ui.note {
                    Some(KeyNote::Invalid) => (self.t("settings-keys-invalid"), true),
                    Some(KeyNote::Taken) => (self.t("settings-keys-taken"), true),
                    None => (self.t("settings-keys-hint"), false),
                };
                (text, warn, "settings-keys-cancel", Act::CancelCapture)
            } else if busy && !spec.is_empty() {
                let text = format!("{keys} · {}", self.t("settings-keys-busy"));
                (text, true, "settings-keys-change", Act::Capture(slot))
            } else {
                (keys, false, "settings-keys-change", Act::Capture(slot))
            };
            let id = ID_KEYS + i as u32;
            let end = self.button_width(&self.t(key)) + CONTROL_END;
            let card = self.row(Icon::Klavye, &title, &desc, end, false);
            if warn
                && let Some(w) = self.out.iter_mut().rev().find(|w| {
                    matches!(
                        w.kind,
                        Kind::Text {
                            font: Font::Caption,
                            ..
                        }
                    )
                })
            {
                w.kind = Kind::Text {
                    font: Font::Warning,
                    wrap: false,
                    end: false,
                };
            }
            let name = format!("{title}: {}", self.t(key));
            self.button(
                id,
                card.right() - CONTROL_END,
                card.y + 20.0,
                key,
                name,
                false,
                act,
            );
        }
        self.heading("settings-keys-rules");
        self.info_row(Icon::Bilgi, "settings-keys-rules-info");
        let defaults = format!(
            "{}, {}, {}, {}",
            hotkey_text(DEFAULT_HOTKEY, ""),
            hotkey_text(DEFAULT_FOCUS_HOTKEY, ""),
            hotkey_text(DEFAULT_SCREENSHOT_HOTKEY, ""),
            hotkey_text(DEFAULT_SNAP_HOTKEY, "")
        );
        let title = self.t("settings-keys-reset");
        self.button_row(
            ID_KEYS + HotkeySlot::ALL.len() as u32,
            Icon::Sifirla,
            &title,
            &defaults,
            "settings-keys-reset-btn",
            Act::Change(SettingChange::ResetHotkeys),
        );
    }

    /// Sistem olayları (E-01, E-10; Figma `250:133851`): gösterim süresi ve olay türleri.
    fn system_events(&mut self) {
        let s = self.state.config.system_events;
        self.slider_row(
            SYS_DURATION,
            Icon::Zamanlayici,
            "settings-system-duration",
            Slider::SystemDuration,
            i32::from(s.duration_ms / 100),
        );
        self.heading("settings-system-types");
        let rows = [
            (
                SYS_POWER,
                Icon::Sarj,
                "settings-system-power",
                s.power,
                SystemEventKind::Power,
            ),
            (
                SYS_AUDIO,
                Icon::Ses,
                "settings-system-audio",
                s.audio,
                SystemEventKind::Audio,
            ),
            (
                SYS_DISPLAY,
                Icon::Parlaklik,
                "settings-system-display",
                s.display,
                SystemEventKind::Display,
            ),
            (
                SYS_LOCKS,
                Icon::Caps,
                "settings-system-locks",
                s.locks,
                SystemEventKind::Locks,
            ),
            (
                SYS_BLUETOOTH,
                Icon::Bluetooth,
                "settings-system-bluetooth",
                s.bluetooth,
                SystemEventKind::Bluetooth,
            ),
            (
                SYS_POWER_MODE,
                Icon::Yaprak,
                "settings-system-power-mode",
                s.power_mode,
                SystemEventKind::PowerMode,
            ),
            (
                SYS_WIFI,
                Icon::Wifi,
                "settings-system-wifi",
                s.wifi,
                SystemEventKind::Wifi,
            ),
            (
                SYS_RADIOS,
                Icon::Ucak,
                "settings-system-radios",
                s.radios,
                SystemEventKind::Radios,
            ),
            (
                SYS_CAMERA,
                Icon::Kamera,
                "settings-system-camera",
                s.camera,
                SystemEventKind::Camera,
            ),
            (
                SYS_WELCOME,
                Icon::Guc,
                "settings-system-welcome",
                s.welcome,
                SystemEventKind::Welcome,
            ),
        ];
        for (id, icon, key, on, kind) in rows {
            let (title, desc) = (self.t(key), self.t(&format!("{key}-desc")));
            self.switch_row(
                id,
                icon,
                &title,
                &desc,
                on,
                Act::Change(SettingChange::SystemToggle(kind, !on)),
            );
        }
    }

    /// Takvim (C-01, C-05): bağlantılar, yenileme sıklığı, kendiliğinden açma.
    fn calendar(&mut self) {
        let cal = &self.state.config.calendar;
        self.lead();
        self.heading("settings-calendar-sources");
        let (title, desc) = (
            self.t("settings-calendar-add"),
            self.t("settings-calendar-add-desc"),
        );
        self.button_row(
            CAL_ADD,
            Icon::Baglanti,
            &title,
            &desc,
            "settings-calendar-add-button",
            Act::Ask(Dialog::AddCalendar),
        );
        if cal.sources.len() >= ng_core::config::Calendar::MAX_SOURCES
            && let Some(w) = self.out.last_mut()
        {
            w.enabled = false;
        }
        for (i, s) in cal.sources.iter().enumerate() {
            let status = self.state.calendar.get(i).copied();
            let badge = match status {
                Some(st) if !st.ok => Some((self.t("calendar-stale"), false)),
                Some(st) => st.updated.map(|(h, m)| {
                    (
                        self.t1("calendar-updated", "time", &format!("{h:02}:{m:02}")),
                        true,
                    )
                }),
                None => None,
            };
            let remove = self.button_width(&self.t("settings-calendar-remove"));
            let badge_w = badge
                .as_ref()
                .map_or(0.0, |(t, _)| (self.env.measure)(t, 12.0, 500) + BADGE_PAD);
            let gap = if badge.is_some() { 8.0 } else { 0.0 };
            let end = remove + gap + badge_w + CONTROL_END;
            let card = self.row(Icon::Takvim, &s.name, &mask_url(&s.url), end, false);
            let spoken = self.t1("settings-calendar-remove-name", "name", &s.name);
            let left = self.button(
                CAL_REMOVE + i as u32,
                card.right() - CONTROL_END,
                card.y + 20.0,
                "settings-calendar-remove",
                spoken,
                false,
                Act::Change(SettingChange::CalendarRemove(i)),
            );
            if let Some((text, good)) = badge {
                let r = RectDip::new(left - gap - badge_w, card.y + 23.0, badge_w, BADGE_H);
                let mut b = widget(0, r, Kind::Badge { good }, Layer::Content);
                b.text = text;
                self.push(b);
            }
        }
        self.heading("settings-calendar-options");
        let list = ng_core::config::Calendar::REFRESH_CHOICES
            .into_iter()
            .map(|m| {
                (
                    self.t1("settings-calendar-every", "n", &m.to_string()),
                    SettingChange::CalendarRefresh(m),
                    cal.refresh_minutes == m,
                )
            })
            .collect();
        self.combo(
            CAL_REFRESH,
            Icon::Zamanlayici,
            "settings-calendar-refresh",
            list,
        );
        self.toggle(
            CAL_AUTO,
            Icon::Zil,
            "settings-calendar-auto",
            cal.auto_open,
            SettingChange::CalendarAutoOpen,
        );
    }

    fn shelf(&mut self) {
        let s = &self.state.config.shelf;
        self.lead();
        self.heading("settings-shelf-clipboard");
        self.slider_row(
            SHELF_LIMIT,
            Icon::Raf,
            "settings-shelf-limit",
            Slider::ShelfLimit,
            i32::from(s.limit),
        );
        self.toggle(
            SHELF_SKIP_PW,
            Icon::Kalkan,
            "settings-shelf-skip-passwords",
            s.skip_passwords,
            SettingChange::ShelfSkipPasswords,
        );
        self.toggle(
            SHELF_SAVE_IMG,
            Icon::Gorsel,
            "settings-shelf-save-images",
            s.save_images,
            SettingChange::ShelfSaveImages,
        );
        let (title, desc) = (
            self.t("settings-shelf-clear"),
            self.t("settings-shelf-clear-desc"),
        );
        self.button_row(
            SHELF_CLEAR,
            Icon::Kapat,
            &title,
            &desc,
            "settings-shelf-clear-button",
            Act::Change(SettingChange::ShelfClearClipboard),
        );
        self.heading("settings-shelf-files");
        self.info_row(Icon::Dosya, "settings-shelf-location");
    }

    fn privacy(&mut self) {
        let hide = self.state.config.general.hide_from_capture;
        self.toggle(
            CAPTURE,
            Icon::GozKapali,
            "settings-capture",
            hide,
            SettingChange::HideFromCapture,
        );
        self.info_row(Icon::Kalkan, "settings-telemetry");
        self.info_row(Icon::Dosya, "settings-data");
    }

    /// Uygulama bildirimleri (`U-01..U-04`): izin/kimlik durumu, uygulama anahtarları ve
    /// bellek-içi gizlilik ilkesi.
    fn notifications(&mut self) {
        let access = self.state.notify_access;
        let status_key = match access {
            NotifyAccess::Allowed => "settings-notifications-allowed",
            NotifyAccess::Unspecified => "settings-notifications-ask",
            NotifyAccess::Denied => "settings-notifications-denied",
            NotifyAccess::NoIdentity => "settings-notifications-no-id",
        };
        let status = self.t(status_key);
        let title = self.t("settings-notifications-access");

        let primary_btn = match access {
            NotifyAccess::NoIdentity => Some((
                "settings-notifications-register-id",
                true,
                Act::Notify(NotifyCommand::RegisterIdentity),
            )),
            NotifyAccess::Unspecified => Some((
                "settings-notifications-request",
                true,
                Act::Notify(NotifyCommand::RequestAccess),
            )),
            NotifyAccess::Denied | NotifyAccess::Allowed => Some((
                "settings-notifications-open-win",
                false,
                Act::Notify(NotifyCommand::OpenWindowsSettings),
            )),
        };
        let secondary_btn = (access != NotifyAccess::NoIdentity).then_some((
            "settings-notifications-unregister-id",
            false,
            Act::Notify(NotifyCommand::UnregisterIdentity),
        ));

        let mut end = CONTROL_END;
        if let Some((k, _, _)) = primary_btn {
            end += self.button_width(&self.t(k));
        }
        if let Some((k, _, _)) = secondary_btn {
            end += self.button_width(&self.t(k)) + 8.0;
        }
        let card = self.row(Icon::Zil, &title, &status, end, false);
        let mut right = card.right() - CONTROL_END;
        if let Some((k, accent, act)) = primary_btn {
            let spoken = format!("{title}: {}", self.t(k));
            right = self.button(NOTIFY_ACTION, right, card.y + 20.0, k, spoken, accent, act) - 8.0;
        }
        if let Some((k, accent, act)) = secondary_btn {
            let spoken = format!("{title}: {}", self.t(k));
            self.button(
                NOTIFY_ACTION_2,
                right,
                card.y + 20.0,
                k,
                spoken,
                accent,
                act,
            );
        }

        if access == NotifyAccess::NoIdentity {
            let helper_key = if self.state.notify_identity_msix_ready {
                "settings-notifications-id-ready"
            } else {
                "settings-notifications-id-missing"
            };
            let helper = self.t(helper_key);
            self.row(Icon::Bilgi, &helper, "", 0.0, true);
        }

        self.heading("settings-notifications-apps");
        if self.state.notify_apps.is_empty() {
            let empty = self.t("settings-notifications-apps-empty");
            self.row(Icon::Bilgi, &empty, "", 0.0, true);
        } else {
            let enabled = access == NotifyAccess::Allowed;
            for (i, app) in self.state.notify_apps.iter().enumerate() {
                let idx = self.switch_row(
                    NOTIFY_APP_BASE + i as u32,
                    Icon::Zil,
                    &app.name,
                    &app.id,
                    app.enabled,
                    Act::Change(SettingChange::NotifyApp {
                        app_id: app.id.clone(),
                        enabled: !app.enabled,
                    }),
                );
                self.out[idx].enabled = enabled;
            }
        }

        self.info_row(Icon::Kalkan, "settings-notifications-privacy");
    }

    fn about(&mut self) {
        let top = self.next_top(82.0);
        let card = self.at(0.0, top, self.row_width(), 82.0);
        self.push(widget(0, card, Kind::Card, Layer::Content));
        self.push(widget(
            0,
            RectDip::new(card.x + 17.0, card.y + 17.0, 48.0, 48.0),
            Kind::Logo,
            Layer::Content,
        ));
        let version = self.t1("settings-version", "version", &self.state.version);
        let mut name = label(
            RectDip::new(card.x + 81.0, card.y + 17.0, card.w - 97.0, 26.0),
            self.t("app-name"),
            Font::Large,
            Layer::Content,
        );
        name.id = self.spoken_id();
        name.name = format!("{}. {version}", name.text);
        self.push(name);
        self.push(label(
            RectDip::new(card.x + 81.0, card.y + 47.0, card.w - 97.0, 16.0),
            version,
            Font::Caption,
            Layer::Content,
        ));
        // Başlıktan sonra Figma'da 14 boşluk.
        self.prev = Prev::Row(top + 84.0);
        if let Some(status) = &self.state.update {
            self.update_card(status);
        }
        let u = &self.state.config.update;
        self.toggle(
            UPDATE_AUTO,
            Icon::Yenile,
            "settings-update-auto",
            u.check,
            SettingChange::UpdateCheck,
        );
        let on = u.beta || self.state.prerelease;
        let title = self.t("settings-beta");
        let desc = self.t(if self.state.prerelease {
            "settings-beta-pre"
        } else {
            "settings-beta-desc"
        });
        let i = self.switch_row(
            BETA,
            Icon::Kod,
            &title,
            &desc,
            on,
            Act::Change(SettingChange::Beta(!on)),
        );
        self.out[i].enabled = !self.state.prerelease;
        let (title, desc) = (self.t("settings-license"), self.t("settings-license-desc"));
        self.button_row(
            LICENSE,
            Icon::Kod,
            &title,
            &desc,
            "settings-license-open",
            Act::Licenses,
        );
        let title = self.t("settings-source");
        self.button_row(
            SOURCE,
            Icon::Baglanti,
            &title,
            "github.com/Mustafayildiiz/notchglow",
            "settings-source-open",
            Act::Source,
        );
        self.info_row(Icon::Bilgi, "settings-thanks");
    }

    fn update_card(&mut self, status: &UpdateStatus) {
        let check = Act::Update(UpdateCommand::Check);
        let (title, desc, main, notes) = match status {
            UpdateStatus::Idle => (
                self.t("settings-update-idle"),
                self.t("settings-update-idle-desc"),
                Some(("settings-update-check", check, false)),
                None,
            ),
            UpdateStatus::Checking => (
                self.t("settings-update-checking"),
                self.t("settings-update-checking-desc"),
                None,
                None,
            ),
            UpdateStatus::Current => (
                self.t("settings-update-current"),
                self.t1(
                    "settings-update-current-desc",
                    "version",
                    &self.state.version,
                ),
                Some(("settings-update-check", check, false)),
                None,
            ),
            UpdateStatus::Available { version } => (
                self.t1("settings-update-available", "release", version),
                self.t("settings-update-available-desc"),
                Some((
                    "settings-update-install",
                    Act::Update(UpdateCommand::Download),
                    true,
                )),
                Some(version.clone()),
            ),
            UpdateStatus::Downloading { percent } => (
                self.t1(
                    "settings-update-downloading",
                    "percent",
                    &percent.to_string(),
                ),
                self.t("settings-update-downloading-desc"),
                None,
                None,
            ),
            UpdateStatus::Ready { version, .. } => (
                self.t1("settings-update-ready", "release", version),
                self.t("settings-update-ready-desc"),
                Some(("settings-update-restart", Act::Restart, true)),
                None,
            ),
            UpdateStatus::Failed => (
                self.t("settings-update-failed"),
                self.t("settings-update-failed-desc"),
                Some(("settings-update-retry", check, false)),
                None,
            ),
        };
        let top = self.next_top(72.0);
        let card = self.at(0.0, top, self.row_width(), 72.0);
        self.push(widget(0, card, Kind::Card, Layer::Content));
        let good = matches!(status, UpdateStatus::Current | UpdateStatus::Ready { .. });
        self.push(widget(
            0,
            RectDip::new(card.x + 17.0, card.y + 26.0, 20.0, 20.0),
            Kind::Icon {
                icon: if good { Icon::Onay } else { Icon::Yenile },
                accent: good,
            },
            Layer::Content,
        ));
        let mut right = card.right() - CONTROL_END;
        if let Some((key, act, accent)) = main {
            let name = self.t(key);
            right = self.button(UPDATE_MAIN, right, card.y + 22.0, key, name, accent, act) - 8.0;
        }
        if let Some(version) = notes {
            let name = self.t("settings-update-notes");
            right = self.button(
                UPDATE_NOTES,
                right,
                card.y + 22.0,
                "settings-update-notes",
                name,
                false,
                Act::ReleaseNotes(version),
            ) - 8.0;
        }
        let w = right - card.x - TITLE_X - ROW_GAP;
        let mut t = label(
            RectDip::new(
                card.x + TITLE_X,
                card.y
                    + if desc.is_empty() {
                        (card.h - 18.0) / 2.0
                    } else {
                        11.0
                    },
                w,
                18.0,
            ),
            title.clone(),
            Font::Body,
            Layer::Content,
        );
        t.id = self.spoken_id();
        t.name = format!("{title}. {desc}");
        self.push(t);
        let mut d = label(
            RectDip::new(card.x + TITLE_X, card.y + 31.0, w, 34.0),
            desc,
            Font::Caption,
            Layer::Content,
        );
        d.kind = Kind::Text {
            font: Font::Caption,
            wrap: true,
            end: false,
        };
        self.push(d);
    }

    fn chrome(&mut self) {
        let w = self.env.size.0;
        self.push(widget(
            0,
            RectDip::new(16.0, 12.0, 16.0, 16.0),
            Kind::Logo,
            Layer::Chrome,
        ));
        let title = self.t("settings-window");
        self.push(label(
            RectDip::new(44.0, 11.0, 300.0, 18.0),
            title,
            Font::Window,
            Layer::Chrome,
        ));
        let buttons = [
            (
                ID_MINIMIZE,
                2.0,
                Icon::Kucult,
                "settings-minimize",
                Act::Minimize,
            ),
            (ID_CLOSE, 1.0, Icon::Kapat, "settings-close", Act::Close),
        ];
        for (id, from_end, icon, key, act) in buttons {
            let mut b = widget(
                id,
                RectDip::new(w - from_end * SYSTEM_W, 0.0, SYSTEM_W, TITLE_H),
                Kind::SystemButton { icon },
                Layer::Chrome,
            );
            b.name = self.t(key);
            b.act = Some(act);
            self.push(b);
        }
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
            let (key, icon) = tab.parts();
            let mut n = widget(
                tab.id(),
                RectDip::new(8.0, TITLE_H + 8.0 + i as f32 * 34.0, NAV_W - 16.0, 32.0),
                Kind::Nav {
                    icon,
                    selected: self.ui.tab == tab,
                },
                Layer::Chrome,
            );
            n.text = self.t(key);
            n.act = Some(Act::Show(tab));
            self.push(n);
        }
        let heading = self.t(self.ui.tab.parts().0);
        let id = self.spoken_id();
        let mut h = label(
            RectDip::new(
                NAV_W + MARGIN,
                TITLE_H + 4.0,
                w - NAV_W - 2.0 * MARGIN,
                38.0,
            ),
            heading,
            Font::Title,
            Layer::Chrome,
        );
        h.id = id;
        self.push(h);
    }

    fn popup(&mut self) {
        let Some(p) = self.popup.take() else {
            return;
        };
        let height = p.list.len() as f32 * CHOICE_H + 2.0 * POPUP_PAD;
        let (below, above) = (p.at.bottom() + 4.0, p.at.y - 4.0 - height);
        let top = if below + height <= self.env.size.1 - 8.0 || above < TITLE_H {
            below.min(self.env.size.1 - 8.0 - height)
        } else {
            above
        };
        let back = RectDip::new(p.at.x, top, p.at.w, height);
        self.push(widget(0, back, Kind::Popup, Layer::Over));
        for (i, (text, change, selected)) in p.list.into_iter().enumerate() {
            let r = RectDip::new(
                back.x + POPUP_PAD,
                back.y + POPUP_PAD + i as f32 * CHOICE_H,
                back.w - 2.0 * POPUP_PAD,
                CHOICE_H,
            );
            let mut c = widget(
                ID_POPUP + i as u32,
                r,
                Kind::Choice { selected },
                Layer::Over,
            );
            c.text = text;
            c.act = Some(Act::Change(change));
            self.push(c);
        }
    }

    fn over(&mut self, id: u32, r: RectDip, key: &str, accent: bool, act: Act) {
        let mut b = widget(id, r, Kind::Button { accent }, Layer::Over);
        b.text = self.t(key);
        b.act = Some(act);
        self.push(b);
    }

    fn panel(&mut self, h: f32) -> RectDip {
        let (w, wh) = self.env.size;
        self.push(widget(
            0,
            RectDip::new(0.0, TITLE_H, w, wh - TITLE_H),
            Kind::Scrim,
            Layer::Over,
        ));
        let r = RectDip::new((w - DIALOG_W) / 2.0, (wh - h) / 2.0, DIALOG_W, h);
        self.push(widget(0, r, Kind::Panel, Layer::Over));
        r
    }

    fn over_text(&mut self, r: RectDip, key: &str, font: Font, wrap: bool) {
        let mut t = label(r, self.t(key), font, Layer::Over);
        t.id = self.spoken_id();
        t.kind = Kind::Text {
            font,
            wrap,
            end: false,
        };
        self.push(t);
    }

    fn dialog(&mut self, d: Dialog) {
        match d {
            Dialog::Reset => {
                let p = self.panel(168.0);
                self.over_text(
                    RectDip::new(p.x + 24.0, p.y + 20.0, 352.0, 18.0),
                    "settings-reset-title",
                    Font::Strong,
                    false,
                );
                self.over_text(
                    RectDip::new(p.x + 24.0, p.y + 50.0, 352.0, 52.0),
                    "settings-reset-body",
                    Font::Body,
                    true,
                );
                self.over(
                    ID_CANCEL,
                    RectDip::new(p.x + 208.0, p.y + 120.0, 72.0, BUTTON_H),
                    "settings-cancel",
                    false,
                    Act::Dismiss,
                );
                self.over(
                    ID_CONFIRM,
                    RectDip::new(p.x + 288.0, p.y + 120.0, 88.0, BUTTON_H),
                    "settings-reset-button",
                    true,
                    Act::ConfirmReset,
                );
            }
            Dialog::AddCalendar => {
                let p = self.panel(224.0);
                self.over_text(
                    RectDip::new(p.x + 24.0, p.y + 20.0, 352.0, 26.0),
                    "settings-calendar-dialog-title",
                    Font::Large,
                    false,
                );
                self.over_text(
                    RectDip::new(p.x + 24.0, p.y + 54.0, 352.0, 36.0),
                    "settings-calendar-dialog-desc",
                    Font::Caption,
                    true,
                );
                let draft = self.state.clip.as_deref().unwrap_or_default();
                let url = calendar_url(draft);
                let field = RectDip::new(p.x + 24.0, p.y + 100.0, 352.0, 36.0);
                // Alan tıklanınca panodan yapıştırır; yazmak ve Ctrl+V de buraya gider.
                let mut input = widget(ID_CAL_FIELD, field, Kind::Card, Layer::Over);
                input.name = self.t("settings-calendar-field");
                input.act = Some(Act::PasteCalendar);
                self.push(input);
                let (text, font) = match &url {
                    _ if self.ui.typed => {
                        let skip = draft.chars().count().saturating_sub(FIELD_CHARS);
                        let tail: String = draft.chars().skip(skip).collect();
                        let more = if skip > 0 { "…" } else { "" };
                        (format!("{more}{tail}|"), Font::Body)
                    }
                    Some(u) => (mask_url(u), Font::Body),
                    // Uygun olmayan yapıştırma gösterilmez ama sessizce de yutulmaz.
                    None if !draft.is_empty() => {
                        (self.t("settings-calendar-invalid"), Font::Warning)
                    }
                    None => (self.t("settings-calendar-field"), Font::Caption),
                };
                let id = self.spoken_id();
                self.push(Widget {
                    id,
                    kind: Kind::Text {
                        font,
                        wrap: false,
                        end: false,
                    },
                    ..label(
                        RectDip::new(field.x + 12.0, field.y + 9.0, field.w - 24.0, 18.0),
                        text,
                        font,
                        Layer::Over,
                    )
                });
                self.over(
                    ID_CANCEL,
                    RectDip::new(p.x + 208.0, p.y + 176.0, 72.0, BUTTON_H),
                    "settings-cancel",
                    false,
                    Act::Dismiss,
                );
                self.over(
                    ID_CAL_ADD_OK,
                    RectDip::new(p.x + 288.0, p.y + 176.0, 88.0, BUTTON_H),
                    "settings-calendar-add-button",
                    true,
                    url.clone().map_or(Act::Dismiss, Act::PickCalendar),
                );
                if url.is_none()
                    && let Some(w) = self.out.last_mut()
                {
                    w.enabled = false;
                }
            }
            Dialog::Picker => {
                let p = self.panel(372.0);
                self.over_text(
                    RectDip::new(p.x + 24.0, p.y + 20.0, 352.0, 26.0),
                    "settings-picker-title",
                    Font::Large,
                    false,
                );
                self.over_text(
                    RectDip::new(p.x + 24.0, p.y + 52.0, 352.0, 16.0),
                    "settings-picker-desc",
                    Font::Caption,
                    false,
                );
                let list: Vec<(String, String)> = candidates(self.state)
                    .into_iter()
                    .map(|a| (a.name.clone(), a.exe.clone()))
                    .collect();
                if list.is_empty() {
                    self.over_text(
                        RectDip::new(p.x + 24.0, p.y + 92.0, 352.0, 18.0),
                        "settings-picker-empty",
                        Font::Body,
                        false,
                    );
                }
                let top = self.ui.picker_top.min(list.len().saturating_sub(PICK_ROWS));
                for (i, (name, exe)) in list.into_iter().enumerate().skip(top).take(PICK_ROWS) {
                    let r = RectDip::new(
                        p.x + 16.0,
                        p.y + 80.0 + (i - top) as f32 * 46.0,
                        368.0,
                        42.0,
                    );
                    let mut row = widget(ID_PICK + i as u32, r, Kind::PickRow, Layer::Over);
                    row.text = name;
                    row.help = exe.clone();
                    row.act = Some(Act::Pick(exe));
                    self.push(row);
                }
                self.over(
                    ID_CANCEL,
                    RectDip::new(p.x + 304.0, p.y + 326.0, 72.0, BUTTON_H),
                    "settings-cancel",
                    false,
                    Act::Dismiss,
                );
            }
        }
    }
}

/// Metin bir takvim bağlantısıysa kullanılacak hali. Köşeli ayraç ve tırnak atılır; şemasız
/// (`site.com/yol`) ve `http://` adres `https://` yapılır (indirme yalnızca HTTPS).
pub fn calendar_url(text: &str) -> Option<String> {
    let t = text.trim().trim_matches(['<', '>', '"', '\'']).trim();
    let lower = t.to_ascii_lowercase();
    let url = if ["https://", "webcal://", "webcals://"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        t.to_owned()
    } else if lower.starts_with("http://") {
        format!("https://{}", &t["http://".len()..])
    } else {
        // Şemasız adreste yol şart: tek başına "ad.soyad" gibi metinler adres sayılmaz.
        let (host, _) = t.split_once('/')?;
        if !host.contains('.') || lower.contains("://") {
            return None;
        }
        format!("https://{t}")
    };
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (!host.is_empty() && !host.contains('@') && !url.chars().any(char::is_whitespace))
        .then_some(url)
}

/// Adresin yalnızca ana makinesi; gizli anahtar içeren yol ekranda görünmez.
pub fn mask_url(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    format!("{host}/…")
}

/// Seçicinin görünen satır sayısı.
pub const fn picker_rows() -> usize {
    PICK_ROWS
}

pub fn build(env: &Env<'_>, state: &State, ui: &Ui) -> Scene {
    if let Some(step) = ui.wizard {
        return crate::wizard::build(env, state, ui, step);
    }
    let (w, h) = env.size;
    let mut b = Builder {
        env,
        state,
        ui,
        out: Vec::new(),
        prev: Prev::Start,
        popup: None,
        spoken: 0,
    };
    b.chrome();
    match ui.tab {
        Tab::General => b.general(),
        Tab::Look => b.look(),
        Tab::Custom => b.custom(),
        Tab::Notch => b.notch(),
        Tab::Taskbar => b.taskbar(),
        Tab::Media => b.media(),
        Tab::Focus => b.focus(),
        Tab::SystemEvents => b.system_events(),
        Tab::Calendar => b.calendar(),
        Tab::Shelf => b.shelf(),
        Tab::Notifications => b.notifications(),
        Tab::Privacy => b.privacy(),
        Tab::Shortcuts => b.shortcuts(),
        Tab::About => b.about(),
    }
    let bottom = match b.prev {
        Prev::Start => FIRST,
        Prev::Row(v) | Prev::Heading(v) | Prev::Block(v) => v,
    };
    let view = RectDip::new(NAV_W, TITLE_H + VIEW_TOP, w - NAV_W, h - TITLE_H - VIEW_TOP);
    let content_h = bottom + BOTTOM - VIEW_TOP;
    let mut modal = None;
    if let Some(d) = ui.dialog {
        b.dialog(d);
        modal = Some(Modal::Dialog);
    } else if b.popup.is_some() {
        b.popup();
        modal = Some(Modal::Popup);
    } else if content_h > view.h {
        let th = (view.h * view.h / content_h).max(32.0);
        let ty = view.y + (view.h - th) * (ui.scroll / (content_h - view.h)).clamp(0.0, 1.0);
        let mut t = widget(
            ID_THUMB,
            RectDip::new(w - 12.0, ty, 12.0, th),
            Kind::Thumb,
            Layer::Chrome,
        );
        t.act = Some(Act::Dismiss);
        b.push(t);
    }
    Scene {
        widgets: b.out,
        view,
        content_h,
        modal,
    }
}

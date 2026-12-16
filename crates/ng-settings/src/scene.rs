// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Pencerenin içeriği: tek bir öğe listesi. Çizim, fare isabeti, klavye sırası ve UI
//! Automation ağacı aynı listeden üretilir. Saf kod: test edilir.
//!
//! Koordinatlar pencereye göre DIP'tir; kaydırma uygulanmıştır.

use ng_core::config::{ShapeChoice, ThemeChoice};
use ng_core::hotkey::HotkeySlot;
use ng_core::{SettingChange, UpdateCommand};
use ng_render::{Icon, RectDip};

/// Tasarım boyutu (Figma v2 `319:35476`). Küçük ekranda pencere çalışma alanına sığar.
pub const WIDTH: f32 = 900.0;
pub const HEIGHT: f32 = 640.0;
pub const TITLE_H: f32 = 40.0;
pub const NAV_W: f32 = 260.0;
/// Başlık çubuğundaki sistem düğmesinin eni.
pub const SYSTEM_W: f32 = 46.0;

pub const ID_MINIMIZE: u32 = 1;
pub const ID_CLOSE: u32 = 2;
pub const ID_NAV: u32 = 10;
pub const ID_POPUP: u32 = 1000;
pub const ID_CANCEL: u32 = 2000;
pub const ID_CONFIRM: u32 = 2001;
pub const ID_PICK: u32 = 2100;
pub const ID_THUMB: u32 = 3000;
/// Vurgu rengi paleti ve Temalarım kimlikleri (sayfa denetimleriyle çakışmaz).
pub const ID_SWATCH: u32 = 1200;
pub const ID_MYTHEME: u32 = 1300;
pub const ID_MYTHEME_DEL: u32 = 1320;
/// Kısayollar sayfası: iki yuvanın düğmesi, sonra "Sıfırla".
pub const ID_KEYS: u32 = 1400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    General,
    Look,
    Custom,
    Notch,
    Taskbar,
    Media,
    Focus,
    SystemEvents,
    Calendar,
    Shelf,
    Notifications,
    Privacy,
    Shortcuts,
    About,
}

impl Tab {
    pub const ALL: [Tab; 14] = [
        Tab::General,
        Tab::Look,
        Tab::Custom,
        Tab::Notch,
        Tab::Taskbar,
        Tab::Media,
        Tab::Focus,
        Tab::SystemEvents,
        Tab::Calendar,
        Tab::Shelf,
        Tab::Notifications,
        Tab::Privacy,
        Tab::Shortcuts,
        Tab::About,
    ];

    /// Metin anahtarı ve gezinme ikonu.
    pub fn parts(self) -> (&'static str, Icon) {
        match self {
            Tab::General => ("settings-tab-general", Icon::Genel),
            Tab::Look => ("settings-tab-look", Icon::Gorsel),
            Tab::Custom => ("settings-tab-custom", Icon::Palet),
            Tab::Notch => ("settings-tab-notch", Icon::NotchKutu),
            Tab::Taskbar => ("settings-tab-taskbar", Icon::Ekran),
            Tab::Media => ("settings-tab-media", Icon::Muzik),
            Tab::Focus => ("settings-tab-focus", Icon::Zamanlayici),
            Tab::SystemEvents => ("settings-tab-system", Icon::Bilgi),
            Tab::Calendar => ("settings-tab-calendar", Icon::Takvim),
            Tab::Shelf => ("settings-tab-shelf", Icon::Raf),
            Tab::Notifications => ("settings-tab-notifications", Icon::Zil),
            Tab::Privacy => ("settings-tab-privacy", Icon::Kalkan),
            Tab::Shortcuts => ("settings-tab-shortcuts", Icon::Klavye),
            Tab::About => ("settings-tab-about", Icon::Bilgi),
        }
    }

    pub fn id(self) -> u32 {
        ID_NAV + self as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    /// "Bütün ayarlar sıfırlansın mı?"
    Reset,
    /// Karartılmayacak uygulama seçimi (F-03).
    Picker,
    /// Panodaki takvim adresini ekle (C-01).
    AddCalendar,
}

/// Öğeye basınca ne olur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Minimize,
    Close,
    Show(Tab),
    Change(SettingChange),
    Autostart(bool),
    /// Açılır listeyi aç ya da kapat (açılır listenin kimliği).
    Toggle(u32),
    OpenFolder,
    Ask(Dialog),
    ConfirmReset,
    Dismiss,
    Pick(String),
    /// Panodaki adresi takvim bağlantısı olarak ekle.
    PickCalendar(String),
    PasteCalendar,
    Update(UpdateCommand),
    Notify(ng_core::NotifyCommand),
    Restart,
    ReleaseNotes(String),
    Licenses,
    Source,
    /// Kaydırıcıyı sürükle ya da ok tuşuyla ayarla.
    Slide(Slider),
    /// Windows renk seçicisini aç (özel vurgu rengi).
    PickColor,
    ImportTheme,
    ExportTheme,
    /// Kısayol yakalamayı başlat (S-08).
    Capture(HotkeySlot),
    CancelCapture,
    /// İlk açılış adımı (S-07).
    Wizard(WizardAct),
}

/// İlk açılış düğmeleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardAct {
    Back,
    Next,
    /// Atla ve Bitir: karşılama tamamlandı sayılır, pencere kapanır.
    Done,
}

/// Karşılamanın adım sayısı.
pub const WIZARD_STEPS: u8 = 5;

/// Yakalamada kullanıcıya gösterilen uyarı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyNote {
    /// Değiştirici ya da desteklenen tuş yok.
    Invalid,
    /// Aynı birleşim öbür işlevde.
    Taken,
}

/// Özelleştirme sayfasının kaydırıcıları.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    Surface,
    Grain,
    Tint,
    Size,
    Corner,
    Speed,
    /// Sistem olayı gösterim süresi (E-01; ondalık saniye, 10..=50 → 1,0..=5,0 sn).
    SystemDuration,
    /// Pano geçmişi üst sınırı (R-02; 10..=200).
    ShelfLimit,
    /// Taskbar yüksekliği (`V-06`).
    TaskbarHeight,
    /// Dok ikon boyutu (`V-06`).
    TaskbarIconSize,
    /// Ada alt boşluğu (`V-06`).
    TaskbarBottomGap,
}

/// Ok tuşunun adımı.
pub const SLIDER_STEP: i32 = 5;

impl Slider {
    /// En küçük ve en büyük değer.
    pub fn range(self) -> (i32, i32) {
        use ng_core::config::{Shelf, Taskbar, ranges as r};
        let pair = |(lo, hi): (u8, u8)| (i32::from(lo), i32::from(hi));
        match self {
            Slider::Surface | Slider::Grain | Slider::Tint => (0, 100),
            Slider::Size => pair(r::SIZE),
            Slider::Corner => pair(r::CORNER),
            Slider::Speed => pair(r::SPEED),
            Slider::SystemDuration => (10, 50),
            Slider::ShelfLimit => (i32::from(Shelf::MIN_LIMIT), i32::from(Shelf::MAX_LIMIT)),
            Slider::TaskbarHeight => (
                i32::from(Taskbar::MIN_HEIGHT),
                i32::from(Taskbar::MAX_HEIGHT),
            ),
            Slider::TaskbarIconSize => (
                i32::from(Taskbar::MIN_ICON_SIZE),
                i32::from(Taskbar::MAX_ICON_SIZE),
            ),
            Slider::TaskbarBottomGap => (
                i32::from(Taskbar::MIN_BOTTOM_GAP),
                i32::from(Taskbar::MAX_BOTTOM_GAP),
            ),
        }
    }

    pub fn change(self, v: i32) -> SettingChange {
        let (lo, hi) = self.range();
        let v = v.clamp(lo, hi);
        match self {
            Slider::Surface => SettingChange::Surface(v as u8),
            Slider::Grain => SettingChange::Grain(v as u8),
            Slider::Tint => SettingChange::Tint(v as u8),
            Slider::Size => SettingChange::Size(v as u8),
            Slider::Corner => SettingChange::Corner(v as u8),
            Slider::Speed => SettingChange::Speed(v as u8),
            Slider::SystemDuration => SettingChange::SystemDuration(v as u16 * 100),
            Slider::ShelfLimit => SettingChange::ShelfLimit(v as u16),
            Slider::TaskbarHeight => SettingChange::TaskbarHeight(v as u16),
            Slider::TaskbarIconSize => SettingChange::TaskbarIconSize(v as u16),
            Slider::TaskbarBottomGap => SettingChange::TaskbarBottomGap(v as u16),
        }
    }
}

/// Yazı biçimi (Figma metin stilleri).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// Sayfa başlığı: 28 yarı kalın.
    Title,
    /// Bölüm başlığı: 13 yarı kalın.
    Heading,
    /// 20 yarı kalın (iletişim kutusu ve Hakkında).
    Large,
    /// 15 yarı kalın.
    Strong,
    /// 13.
    Body,
    /// Başlık çubuğu yazısı: 12.
    Window,
    /// 12, ikincil renk.
    Caption,
    /// 12, uyarı rengi (çakışma).
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Düz yazı. `wrap`: satır kaydırılır.
    Text {
        font: Font,
        wrap: bool,
        end: bool,
    },
    /// Ayar satırının zemini.
    Card,
    Icon {
        icon: Icon,
        accent: bool,
    },
    /// Simge kutusu (başlık çubuğu ve Hakkında).
    Logo,
    Switch {
        on: bool,
    },
    Combo {
        open: bool,
    },
    Button {
        accent: bool,
    },
    IconButton {
        icon: Icon,
    },
    Nav {
        icon: Icon,
        selected: bool,
    },
    SystemButton {
        icon: Icon,
    },
    ThemeCard {
        theme: ThemeChoice,
        selected: bool,
    },
    ShapeCard {
        shape: ShapeChoice,
        selected: bool,
    },
    /// Açılır listenin zemini (gölgeli).
    Popup,
    Choice {
        selected: bool,
    },
    /// İletişim kutusunun arkasındaki perde.
    Scrim,
    Panel,
    /// Uygulama seçicideki satır.
    PickRow,
    /// Kaydırma çubuğunun tutamağı.
    Thumb,
    /// Kaydırıcının izi ve tutamağı; yazı ayrı bir öğedir.
    Slider {
        value: i32,
        min: i32,
        max: i32,
    },
    /// Vurgu rengi paletindeki renk.
    Swatch {
        color: [u8; 3],
        selected: bool,
    },
    /// Paletin sonundaki "özel renk" düğmesi.
    SwatchPlus,
    /// Temalarım'daki kayıtlı tema kartı.
    MyTheme {
        theme: ThemeChoice,
        shape: ShapeChoice,
        accent: Option<[u8; 3]>,
    },
    /// Temalarım'daki "Kaydet" kutusu (kesik çizgili).
    SaveTile,
    /// İlk açılış: küçük seçim düğmesi.
    Chip {
        selected: bool,
    },
    /// İlk açılış: ikonlu, açıklamalı seçim kartı (`text` başlık, `help` açıklama).
    OptionCard {
        icon: Icon,
        selected: bool,
    },
    /// İlk açılış: yalnızca yazılı hayalet düğme (Atla, Geri).
    Ghost,
    /// İlk açılış: adım noktaları.
    Dots {
        step: u8,
    },
    /// Kısayol tuşu (`text`).
    KeyCap,
    /// Durum rozeti (takvim bağlantısı): `good` yeşil, değilse kırmızı.
    Badge {
        good: bool,
    },
    /// Ortalanmış yazı.
    Centered {
        font: Font,
        wrap: bool,
    },
}

/// Öğenin katmanı; çizim listedeki sırayladır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// Başlık çubuğu ve gezinme.
    Chrome,
    /// Kaydırılan sayfa içeriği: [`Scene::view`] ile kırpılır.
    Content,
    /// Açılır liste ve iletişim kutusu.
    Over,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    /// 0: etkileşimsiz.
    pub id: u32,
    pub rect: RectDip,
    pub kind: Kind,
    pub layer: Layer,
    /// Görünen yazı.
    pub text: String,
    /// Erişilebilir ad (görünen yazıdan farklıysa).
    pub name: String,
    pub help: String,
    pub act: Option<Act>,
    pub enabled: bool,
}

impl Widget {
    pub fn interactive(&self) -> bool {
        self.id != 0 && self.enabled && self.act.is_some()
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.rect.x && x < self.rect.right() && y >= self.rect.y && y < self.rect.bottom()
    }

    /// Ekran okuyucuya verilen ad.
    pub fn accessible_name(&self) -> &str {
        if self.name.is_empty() {
            &self.text
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub widgets: Vec<Widget>,
    /// Kaydırılan alan.
    pub view: RectDip,
    /// Kaydırılan içeriğin yüksekliği.
    pub content_h: f32,
    /// Açık açılır liste ya da iletişim kutusu: klavye ve fare yalnızca bu öğelerde.
    pub modal: Option<Modal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    Popup,
    Dialog,
}

impl Scene {
    pub fn max_scroll(&self) -> f32 {
        (self.content_h - self.view.h).max(0.0)
    }

    pub fn get(&self, id: u32) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.id == id && id != 0)
    }

    /// Öğe şu an kullanılabilir mi (açık katman varken altındakiler değil).
    pub fn reachable(&self, w: &Widget) -> bool {
        w.interactive()
            && match self.modal {
                None => true,
                Some(Modal::Popup) => w.layer == Layer::Over,
                Some(Modal::Dialog) => {
                    w.layer == Layer::Over || matches!(w.kind, Kind::SystemButton { .. })
                }
            }
    }

    /// Noktadaki kullanılabilir öğe; kırpılan içerik isabet almaz.
    pub fn hit(&self, x: f32, y: f32) -> Option<&Widget> {
        let in_view = y >= self.view.y && y < self.view.bottom();
        self.widgets.iter().rev().find(|w| {
            self.reachable(w) && w.contains(x, y) && (w.layer != Layer::Content || in_view)
        })
    }

    /// Klavye sırası.
    pub fn focusable(&self) -> Vec<u32> {
        self.widgets
            .iter()
            .filter(|w| self.reachable(w) && !matches!(w.kind, Kind::Thumb))
            .map(|w| w.id)
            .collect()
    }

    /// Öğeyi tam göstermek için gereken kaydırma değişimi (pozitif: aşağı).
    pub fn reveal(&self, id: u32) -> f32 {
        const MARGIN: f32 = 8.0;
        let Some(w) = self.get(id).filter(|w| w.layer == Layer::Content) else {
            return 0.0;
        };
        let above = w.rect.y - MARGIN - self.view.y;
        let below = w.rect.bottom() + MARGIN - self.view.bottom();
        if above < 0.0 {
            above
        } else if below > 0.0 {
            below.min(above)
        } else {
            0.0
        }
    }
}

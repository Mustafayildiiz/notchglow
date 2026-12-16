// SPDX-License-Identifier: LicenseRef-NotchGlow
use ng_core::config::Config;
use ng_core::i18n::{I18n, Language};
use ng_core::{NotifyAccess, NotifyApp, NotifyCommand, PriorityItem, SettingChange, UpdateStatus};
use ng_platform::appwin::AppKey;

use super::*;
use crate::pages::{self, App, Env, State, Ui};
use crate::scene::{Font, HEIGHT, ID_CLOSE, ID_NAV, Layer, WIDTH};

fn state() -> State {
    State {
        config: Config::default(),
        autostart: Some(false),
        update: Some(UpdateStatus::Current),
        version: "0.2.0".into(),
        prerelease: false,
        config_path: "%APPDATA%\\NotchGlow\\config.toml".into(),
        folder: String::new(),
        apps: vec![
            App {
                exe: "code.exe".into(),
                name: "Visual Studio Code".into(),
            },
            App {
                exe: "notepad.exe".into(),
                name: "Not Defteri".into(),
            },
        ],
        screens: Vec::new(),
        notch_blocked: false,
        calendar: Vec::new(),
        clip: None,
        focus_blocked: false,
        screenshot_blocked: false,
        snap_blocked: false,
        notify_access: NotifyAccess::NoIdentity,
        notify_apps: Vec::new(),
        notify_identity_msix_ready: false,
    }
}

fn scene_of(st: &State, ui: &Ui) -> Scene {
    let i18n = I18n::new(Language::Tr);
    // Gerçek ölçü DirectWrite'tan gelir; yerleşim testi için yaklaşık ölçü yeter.
    let measure = |t: &str, size: f32, _w: u16| t.chars().count() as f32 * size * 0.55;
    let env = Env {
        i18n: &i18n,
        size: (WIDTH, HEIGHT),
        measure: &measure,
    };
    pages::build(&env, st, ui)
}

/// Girdiyi uygular, sahneyi yeniden kurar ve odağı geçerli kılar.
struct Rig {
    st: State,
    ui: Ui,
    scene: Scene,
}

impl Rig {
    fn new(tab: Tab) -> Self {
        let st = state();
        let ui = Ui {
            tab,
            ..Ui::default()
        };
        let scene = scene_of(&st, &ui);
        Self { st, ui, scene }
    }

    fn rebuild(&mut self) {
        for _ in 0..4 {
            self.scene = scene_of(&self.st, &self.ui);
            if !settle(&mut self.ui, &self.scene) {
                break;
            }
        }
    }

    fn press(&mut self, id: u32) -> Vec<Effect> {
        let e = activate(&mut self.ui, &self.scene, id);
        self.rebuild();
        e
    }

    fn key(&mut self, k: AppKey) -> Vec<Effect> {
        let e = key(&mut self.ui, &self.scene, &self.st, k);
        self.rebuild();
        e
    }

    fn click(&mut self, x: f32, y: f32) -> Vec<Effect> {
        let mut drag = None;
        pointer_down(&mut self.ui, &self.scene, &mut drag, x, y);
        let e = pointer_up(&mut self.ui, &self.scene, &mut drag, x, y);
        self.rebuild();
        e
    }
}

#[test]
fn general_rows_follow_figma() {
    let r = Rig::new(Tab::General);
    // Figma: satırlar içerikte 58, 138, 218, 298; içerik penceresinde 40 aşağıda başlar.
    let ys: Vec<f32> = [
        pages::AUTOSTART,
        pages::LANGUAGE,
        pages::FOLDER,
        pages::RESET,
    ]
    .into_iter()
    .map(|id| r.scene.get(id).expect("denetim").rect.y)
    .collect();
    // Anahtar satırın içinde 20, açılır liste 18, düğme 20 aşağıdadır.
    assert_eq!(ys, [98.0 + 20.0, 178.0 + 18.0, 258.0 + 20.0, 338.0 + 20.0]);
    let combo = r.scene.get(pages::LANGUAGE).expect("dil");
    assert_eq!((combo.rect.w, combo.rect.h), (180.0, 32.0));
    assert_eq!(combo.rect.right(), 280.0 + 590.0 - 18.0 + 1.0);
}

#[test]
fn look_page_follows_figma() {
    let r = Rig::new(Tab::Look);
    let theme = r.scene.get(pages::THEME).expect("kart");
    assert_eq!(
        (theme.rect.y, theme.rect.w, theme.rect.h),
        (128.0, 110.0, 108.0)
    );
    let shape = r.scene.get(pages::SHAPE).expect("şekil");
    assert_eq!(shape.rect.y, 40.0 + 246.0);
    assert_eq!(shape.rect.h, 66.0);
    let tone = r.scene.get(pages::TONE).expect("ton");
    assert_eq!(tone.rect.y, 40.0 + 362.0 + 18.0);
}

#[test]
fn switch_and_button_report_their_change() {
    let mut r = Rig::new(Tab::General);
    assert_eq!(r.press(pages::AUTOSTART), [Effect::Autostart(true)]);
    r.st.autostart = None;
    r.rebuild();
    assert!(
        r.press(pages::AUTOSTART).is_empty(),
        "bu derlemede değiştirilemez"
    );
    let mut r = Rig::new(Tab::Privacy);
    assert_eq!(
        r.press(pages::CAPTURE),
        [Effect::Change(SettingChange::HideFromCapture(true))]
    );
}

#[test]
fn dropdown_opens_commits_on_enter_and_returns_focus() {
    let mut r = Rig::new(Tab::General);
    assert!(r.press(pages::LANGUAGE).is_empty());
    assert_eq!(r.scene.modal, Some(Modal::Popup));
    assert_eq!(r.ui.focus, Some(ID_POPUP), "seçili seçenek odakta");
    // Ok tuşu yalnızca odağı taşır, ayar değişmez.
    assert!(r.key(AppKey::Down).is_empty());
    assert_eq!(r.ui.focus, Some(ID_POPUP + 1));
    let e = r.key(AppKey::Enter);
    assert_eq!(e, [Effect::Change(SettingChange::Language(Language::En))]);
    assert_eq!(r.scene.modal, None);
    assert_eq!(r.ui.focus, Some(pages::LANGUAGE));
}

#[test]
fn escape_closes_only_the_popup_then_the_dialog() {
    let mut r = Rig::new(Tab::General);
    r.press(pages::LANGUAGE);
    assert!(r.key(AppKey::Escape).is_empty());
    assert_eq!(r.scene.modal, None);
    assert_eq!(r.ui.focus, Some(pages::LANGUAGE));
    // Esc pencereyi kapatmaz.
    assert!(r.key(AppKey::Escape).is_empty());
    r.press(pages::RESET);
    assert_eq!(r.scene.modal, Some(Modal::Dialog));
    assert_eq!(r.ui.focus, Some(ID_CANCEL), "güvenli düğme odakta");
    r.key(AppKey::Escape);
    assert_eq!(r.scene.modal, None);
    assert_eq!(r.ui.focus, Some(pages::RESET));
}

#[test]
fn reset_needs_confirmation() {
    let mut r = Rig::new(Tab::General);
    r.press(pages::RESET);
    // Enter odaktaki "Vazgeç"i basar.
    assert!(r.key(AppKey::Enter).is_empty());
    r.press(pages::RESET);
    assert_eq!(
        r.press(crate::scene::ID_CONFIRM),
        [Effect::Change(SettingChange::Reset)]
    );
    assert_eq!(r.scene.modal, None);
}

#[test]
fn modal_blocks_what_is_underneath() {
    let mut r = Rig::new(Tab::General);
    r.press(pages::RESET);
    assert!(r.press(pages::AUTOSTART).is_empty());
    assert!(r.press(ID_NAV + 1).is_empty(), "gezinme de kapalı");
    // Kapat düğmesi iletişim kutusu açıkken de çalışır.
    assert_eq!(r.press(ID_CLOSE), [Effect::Close]);
    // Tab yalnızca iletişim kutusunun öğeleri ve başlık düğmeleri arasında döner.
    let list = r.scene.focusable();
    assert!(list.iter().all(|id| {
        let w = r.scene.get(*id).expect("öğe");
        w.layer == Layer::Over || *id == ID_CLOSE || *id == crate::scene::ID_MINIMIZE
    }));
}

#[test]
fn tab_walks_the_page_and_scrolls_the_focus_into_view() {
    let mut r = Rig::new(Tab::Notch);
    assert!(r.scene.max_scroll() > 0.0, "Notch sayfası kaydırılır");
    let first = r.scene.focusable()[0];
    r.key(AppKey::Tab { back: false });
    assert_eq!(r.ui.focus, Some(first));
    r.key(AppKey::Tab { back: true });
    let last = *r.scene.focusable().last().expect("öğe");
    assert_eq!(r.ui.focus, Some(last), "uçta başa döner");
    let w = r.scene.get(last).expect("öğe").rect;
    assert!(w.bottom() <= r.scene.view.bottom() + 0.5, "görünür alanda");
    assert!(r.ui.scroll > 0.0);
    // Başa dönünce odak ilk öğeye gelir (başlık/gezinme alanında; içerik kaymaz).
    r.key(AppKey::Tab { back: false });
    assert_eq!(r.ui.focus, Some(first));
}

#[test]
fn wheel_clamps_and_closes_an_open_list() {
    let mut r = Rig::new(Tab::Notch);
    wheel(&mut r.ui, &r.scene, &r.st, -120);
    assert_eq!(r.ui.scroll, 48.0);
    wheel(&mut r.ui, &r.scene, &r.st, 120);
    wheel(&mut r.ui, &r.scene, &r.st, 120);
    assert_eq!(r.ui.scroll, 0.0, "başın üstüne çıkmaz");
    wheel(&mut r.ui, &r.scene, &r.st, i16::MIN);
    r.key(AppKey::End);
    assert_eq!(r.ui.scroll, r.scene.max_scroll());
    let mut g = Rig::new(Tab::General);
    g.press(pages::LANGUAGE);
    wheel(&mut g.ui, &g.scene, &g.st, -120);
    g.rebuild();
    assert_eq!(g.scene.modal, None);
}

#[test]
fn priority_moves_and_focus_follows_a_disabled_button() {
    let mut r = Rig::new(Tab::Notch);
    let up = |item: PriorityItem| pages::MOVE_UP + item as u32;
    let down = |item: PriorityItem| pages::MOVE_DOWN + item as u32;
    // Varsayılan: Interaction, Pomodoro, Media (gösterilenler).
    assert!(
        !r.scene
            .get(up(PriorityItem::Interaction))
            .expect("düğme")
            .enabled
    );
    assert!(
        !r.scene
            .get(down(PriorityItem::Media))
            .expect("düğme")
            .enabled
    );
    let e = r.press(down(PriorityItem::Interaction));
    assert_eq!(
        e,
        [Effect::Change(SettingChange::MovePriority {
            item: PriorityItem::Interaction,
            up: false
        })]
    );
    // Uygulama yazınca durum değişir.
    SettingChange::MovePriority {
        item: PriorityItem::Interaction,
        up: false,
    }
    .apply(&mut r.st.config);
    r.ui.focus = Some(down(PriorityItem::Media));
    r.rebuild();
    // Media artık en altta: "aşağı" kapalı olduğundan odak eşine geçer.
    assert_eq!(r.ui.focus, Some(up(PriorityItem::Media)));
}

#[test]
fn picker_lists_apps_not_yet_allowed() {
    let mut r = Rig::new(Tab::Focus);
    let e = r.press(pages::ALLOW_ADD);
    assert_eq!(e, [Effect::LoadApps]);
    assert_eq!(r.ui.focus, Some(ID_PICK));
    let rows = |r: &Rig| {
        r.scene
            .widgets
            .iter()
            .filter(|w| matches!(w.kind, Kind::PickRow))
            .map(|w| w.help.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(&r), ["code.exe", "notepad.exe"]);
    r.key(AppKey::Down);
    assert_eq!(r.ui.focus, Some(ID_PICK + 1));
    let e = r.key(AppKey::Enter);
    assert_eq!(
        e,
        [Effect::Change(SettingChange::AllowAdd(
            "notepad.exe".into()
        ))]
    );
    SettingChange::AllowAdd("notepad.exe".into()).apply(&mut r.st.config);
    r.press(pages::ALLOW_ADD);
    assert_eq!(rows(&r), ["code.exe"], "eklenen listeden düşer");
    // Eklenen uygulama satır olarak görünür ve kaldırılır.
    r.key(AppKey::Escape);
    assert_eq!(
        r.press(pages::ALLOW_REMOVE),
        [Effect::Change(SettingChange::AllowRemove(
            "notepad.exe".into()
        ))]
    );
}

#[test]
fn clicks_need_press_and_release_on_the_same_control() {
    let mut r = Rig::new(Tab::General);
    let w = r.scene.get(pages::AUTOSTART).expect("anahtar").rect;
    let (x, y) = (w.x + 5.0, w.y + 5.0);
    let mut drag = None;
    pointer_down(&mut r.ui, &r.scene, &mut drag, x, y);
    assert!(pointer_up(&mut r.ui, &r.scene, &mut drag, 300.0, 600.0).is_empty());
    assert_eq!(r.click(x, y), [Effect::Autostart(true)]);
    assert!(!r.ui.ring, "fareyle odak halkası çıkmaz");
    assert_eq!(r.ui.focus, Some(pages::AUTOSTART));
    // Kapat düğmesi.
    let x = WIDTH - 20.0;
    assert_eq!(r.click(x, 20.0), [Effect::Close]);
}

#[test]
fn clicking_outside_an_open_list_only_closes_it() {
    let mut r = Rig::new(Tab::General);
    r.press(pages::LANGUAGE);
    let auto = r.scene.get(pages::AUTOSTART).expect("anahtar").rect;
    // Liste dışındaki anahtar basılmaz.
    assert!(r.click(auto.x + 5.0, auto.y + 5.0).is_empty());
    assert_eq!(r.scene.modal, None);
}

#[test]
fn nav_arrows_move_focus_and_enter_opens_the_tab() {
    let mut r = Rig::new(Tab::General);
    r.ui.focus = Some(Tab::General.id());
    r.key(AppKey::Down);
    assert_eq!(r.ui.focus, Some(Tab::Look.id()));
    assert_eq!(r.ui.tab, Tab::General, "ok yalnızca odağı taşır");
    r.key(AppKey::Enter);
    assert_eq!(r.ui.tab, Tab::Look);
    assert_eq!(r.ui.scroll, 0.0);
}

#[test]
fn theme_cards_move_with_left_and_right() {
    let mut r = Rig::new(Tab::Look);
    r.ui.focus = Some(pages::THEME);
    r.key(AppKey::Right);
    assert_eq!(r.ui.focus, Some(pages::THEME + 1));
    r.key(AppKey::Left);
    r.key(AppKey::Left);
    assert_eq!(r.ui.focus, Some(pages::THEME + 4), "uçta başa döner");
}

#[test]
fn beta_follows_the_build_and_is_locked_on_a_prerelease() {
    let mut r = Rig::new(Tab::About);
    assert_eq!(
        r.press(pages::BETA),
        [Effect::Change(SettingChange::Beta(true))]
    );
    r.st.prerelease = true;
    r.rebuild();
    let w = r.scene.get(pages::BETA).expect("beta");
    assert!(matches!(w.kind, Kind::Switch { on: true }));
    assert!(r.press(pages::BETA).is_empty());
}

#[test]
fn update_card_offers_the_right_action() {
    let mut r = Rig::new(Tab::About);
    for (status, expect) in [
        (UpdateStatus::Idle, Some(ng_core::UpdateCommand::Check)),
        (UpdateStatus::Current, Some(ng_core::UpdateCommand::Check)),
        (
            UpdateStatus::Available {
                version: "0.3.0".into(),
            },
            Some(ng_core::UpdateCommand::Download),
        ),
        (UpdateStatus::Failed, Some(ng_core::UpdateCommand::Check)),
        (UpdateStatus::Checking, None),
        (UpdateStatus::Downloading { percent: 40 }, None),
    ] {
        r.st.update = Some(status);
        r.rebuild();
        let got = r.scene.get(pages::UPDATE_MAIN).and_then(|w| w.act.clone());
        assert_eq!(got, expect.map(Act::Update), "{:?}", r.st.update);
    }
    r.st.update = Some(UpdateStatus::Ready {
        version: "0.3.0".into(),
        announce: false,
    });
    r.rebuild();
    assert_eq!(r.press(pages::UPDATE_MAIN), [Effect::Restart]);
    r.st.update = None;
    r.rebuild();
    assert!(r.scene.get(pages::UPDATE_MAIN).is_none(), "güncelleme yok");
}

const N: u32 = b'N' as u32;
const WIN_ALT: [bool; 4] = [true, false, true, false];

#[test]
fn shortcuts_capture_writes_cancels_and_turns_off() {
    use ng_core::hotkey::HotkeySlot;
    let mut r = Rig::new(Tab::Shortcuts);
    let notch = crate::scene::ID_KEYS;
    // Düğme yakalamayı açar; satır "tuş bekleniyor" olur ve düğme "Vazgeç"e döner.
    assert!(r.press(notch).is_empty());
    assert_eq!(r.ui.capture, Some(HotkeySlot::Notch));
    assert!(matches!(
        r.scene.get(notch).and_then(|w| w.act.clone()),
        Some(Act::CancelCapture)
    ));
    // Geçerli birleşim yazılır ve yakalama biter.
    let e = chord(
        &mut r.ui,
        &r.st,
        [false, true, true, false],
        u32::from(b'K'),
    );
    assert_eq!(
        e,
        [Effect::Change(SettingChange::NotchHotkey(Some(
            "Ctrl+Alt+K".into()
        )))]
    );
    assert_eq!(r.ui.capture, None);
    // Esc vazgeçer; Delete kapatır.
    r.press(notch);
    assert!(chord(&mut r.ui, &r.st, [false; 4], 0x1B).is_empty());
    assert_eq!(r.ui.capture, None);
    r.press(notch + 1);
    assert_eq!(
        chord(&mut r.ui, &r.st, [false; 4], 0x2E),
        [Effect::Change(SettingChange::FocusHotkey(String::new()))]
    );
    // Sıfırla bir değişiklik bildirir.
    assert_eq!(
        r.press(notch + ng_core::hotkey::HotkeySlot::ALL.len() as u32),
        [Effect::Change(SettingChange::ResetHotkeys)]
    );
}

#[test]
fn shortcuts_capture_rejects_duplicates_and_bare_keys() {
    use crate::scene::KeyNote;
    let mut r = Rig::new(Tab::Shortcuts);
    r.press(crate::scene::ID_KEYS);
    // Odak kısayolunun aynısı (Win+Alt+O) verilmez; yakalama sürer ve uyarı çıkar.
    assert!(chord(&mut r.ui, &r.st, WIN_ALT, u32::from(b'O')).is_empty());
    assert_eq!(r.ui.note, Some(KeyNote::Taken));
    assert!(r.ui.capture.is_some());
    // Değiştiricisiz tuş ve desteklenmeyen tuş geçersizdir.
    assert!(chord(&mut r.ui, &r.st, [false; 4], N).is_empty());
    assert_eq!(r.ui.note, Some(KeyNote::Invalid));
    assert!(chord(&mut r.ui, &r.st, WIN_ALT, 0x0D).is_empty());
    assert_eq!(r.ui.note, Some(KeyNote::Invalid));
    // Uyarı ekranda görünür.
    r.rebuild();
    let warned = r.scene.widgets.iter().any(|w| {
        matches!(
            w.kind,
            Kind::Text {
                font: Font::Warning,
                ..
            }
        )
    });
    assert!(warned);
    // Kendi kısayolunu yeniden vermek serbest.
    assert!(!chord(&mut r.ui, &r.st, WIN_ALT, N).is_empty());
    // Kapalı odak kısayolu çakışma sayılmaz.
    r.st.config.focus.hotkey.clear();
    r.rebuild();
    r.press(crate::scene::ID_KEYS);
    assert!(!chord(&mut r.ui, &r.st, WIN_ALT, u32::from(b'O')).is_empty());
}

#[test]
fn shortcuts_show_a_conflict_with_another_app() {
    let mut r = Rig::new(Tab::Shortcuts);
    r.st.focus_blocked = true;
    r.rebuild();
    let warned = r.scene.widgets.iter().any(|w| {
        matches!(
            w.kind,
            Kind::Text {
                font: Font::Warning,
                ..
            }
        ) && w.text.contains("Win + Alt + O")
    });
    assert!(warned);
    // Sekme değişince yakalama kapanır.
    r.press(crate::scene::ID_KEYS);
    r.press(Tab::About.id());
    assert_eq!(r.ui.capture, None);
}

fn wizard_rig() -> Rig {
    let mut r = Rig::new(Tab::General);
    r.ui.wizard = Some(0);
    r.rebuild();
    r
}

#[test]
fn wizard_steps_build_with_unique_ids_and_stay_inside_the_window() {
    for step in 0..crate::scene::WIZARD_STEPS {
        let mut st = state();
        st.autostart = Some(true);
        let ui = Ui {
            wizard: Some(step),
            ..Ui::default()
        };
        let i18n = I18n::new(Language::Tr);
        let measure = |t: &str, size: f32, _w: u16| t.chars().count() as f32 * size * 0.55;
        let env = Env {
            i18n: &i18n,
            size: (crate::wizard::WIDTH, crate::wizard::HEIGHT),
            measure: &measure,
        };
        let scene = pages::build(&env, &st, &ui);
        let mut ids: Vec<u32> = scene
            .widgets
            .iter()
            .filter(|w| w.id != 0)
            .map(|w| w.id)
            .collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "adım {step}: kimlikler tekil");
        for w in &scene.widgets {
            assert!(
                w.rect.x >= 0.0
                    && w.rect.right() <= crate::wizard::WIDTH
                    && w.rect.bottom() <= crate::wizard::HEIGHT,
                "adım {step}: {:?} pencerenin içinde",
                w.kind
            );
        }
        assert!(scene.get(crate::wizard::ID_NEXT).is_some(), "ana düğme");
    }
}

#[test]
fn wizard_navigates_applies_choices_and_finishes() {
    use crate::wizard::{ID_BACK, ID_LANG, ID_NEXT, ID_SKIP, ID_THEME};
    let mut r = wizard_rig();
    assert!(r.scene.get(ID_SKIP).is_some() && r.scene.get(ID_BACK).is_none());
    // Dil seçimi ayar olarak gider.
    assert_eq!(
        r.press(ID_LANG + 1),
        [Effect::Change(SettingChange::Language(Language::En))]
    );
    assert!(r.press(ID_NEXT).is_empty());
    assert_eq!(r.ui.wizard, Some(1));
    // Tema kartı ayar gönderir (canlı önizleme: pencere ve notch ayardan temalanır).
    assert_eq!(
        r.press(ID_THEME + 2),
        [Effect::Change(SettingChange::Theme(
            ng_core::config::ThemeChoice::BuzluCam
        ))]
    );
    assert!(r.press(ID_BACK).is_empty());
    assert_eq!(r.ui.wizard, Some(0));
    // Bitiş: önce tamamlandı işareti, sonra pencere kapanır.
    for _ in 0..4 {
        r.press(ID_NEXT);
    }
    assert_eq!(r.ui.wizard, Some(4));
    assert_eq!(
        r.press(ID_NEXT),
        [Effect::Change(SettingChange::FirstRunDone), Effect::Close]
    );
    // Atla da aynıdır.
    let mut r = wizard_rig();
    assert_eq!(
        r.press(ID_SKIP),
        [Effect::Change(SettingChange::FirstRunDone), Effect::Close]
    );
}

#[test]
fn wizard_disables_autostart_when_unavailable() {
    let mut r = wizard_rig();
    r.st.autostart = None;
    r.ui.wizard = Some(3);
    r.rebuild();
    let sw = r.scene.get(crate::wizard::ID_AUTOSTART).expect("anahtar");
    assert!(!sw.enabled);
    assert!(r.press(crate::wizard::ID_AUTOSTART).is_empty());
}

#[test]
fn hotkeys_read_as_words() {
    assert_eq!(pages::hotkey_text("Win+Alt+N", "Kapalı"), "Win + Alt + N");
    assert_eq!(pages::hotkey_text("", "Kapalı"), "Kapalı");
}

#[test]
fn every_tab_builds_with_unique_ids_and_fits_the_content() {
    for tab in Tab::ALL {
        let mut st = state();
        st.config.notch.open_screen = ng_core::config::OpenScreen::Fixed;
        st.config.notch.monitor = ng_core::config::MonitorMode::Fixed;
        st.config.focus.allow = vec!["code.exe".into(), "notepad.exe".into()];
        let ui = Ui {
            tab,
            ..Ui::default()
        };
        let scene = scene_of(&st, &ui);
        let mut ids: Vec<u32> = scene
            .widgets
            .iter()
            .filter(|w| w.id != 0)
            .map(|w| w.id)
            .collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "{tab:?}: yinelenen kimlik");
        // İçeriğin hiçbir öğesi sağ kenardan taşmaz.
        for w in scene.widgets.iter().filter(|w| w.layer == Layer::Content) {
            assert!(
                w.rect.right() <= WIDTH - 20.0 + 1.0,
                "{tab:?}: {:?}",
                w.kind
            );
        }
    }
}

#[test]
fn small_screens_shrink_the_window_and_scroll() {
    let st = state();
    let ui = Ui::default();
    let i18n = I18n::new(Language::Tr);
    let measure = |t: &str, size: f32, _w: u16| t.chars().count() as f32 * size * 0.55;
    let env = Env {
        i18n: &i18n,
        size: (WIDTH, 420.0),
        measure: &measure,
    };
    let scene = pages::build(&env, &st, &ui);
    assert!(scene.max_scroll() > 0.0);
    assert!(scene.get(crate::scene::ID_THUMB).is_some(), "çubuk çizilir");
}

#[test]
fn custom_slider_commits_on_release_and_by_keyboard() {
    let mut r = Rig::new(Tab::Custom);
    // Satır pencerenin altında: önce görünür kılınır.
    r.ui.scroll += r.scene.reveal(pages::SIZE).max(0.0);
    r.rebuild();
    let w = r.scene.get(pages::SIZE).expect("kaydırıcı").clone();
    let mid = w.rect.x + w.rect.w / 2.0;
    let y = w.rect.y + w.rect.h / 2.0;
    let mut drag = None;
    pointer_down(&mut r.ui, &r.scene, &mut drag, mid, y);
    assert!(r.ui.slide.is_some(), "sürüklerken değer bekler");
    r.rebuild();
    let shown = r.scene.get(pages::SIZE).expect("öğe");
    let Kind::Slider { value, .. } = shown.kind else {
        panic!("kaydırıcı");
    };
    assert!((100..=110).contains(&value), "iz ortası: {value}");
    let e = pointer_up(&mut r.ui, &r.scene, &mut drag, mid, y);
    assert_eq!(e, [Effect::Change(SettingChange::Size(value as u8))]);
    // Klavye: odaktaki kaydırıcı bir adım oynar; en küçükte sabit kalır.
    let mut r = Rig::new(Tab::Custom);
    r.ui.focus = Some(pages::SIZE);
    assert_eq!(
        r.key(AppKey::Right),
        [Effect::Change(SettingChange::Size(105))]
    );
    let mut r = Rig::new(Tab::Custom);
    r.ui.focus = Some(pages::SIZE);
    for _ in 0..5 {
        r.key(AppKey::Left);
    }
    assert_eq!(r.ui.slide, Some((pages::SIZE, 80)), "alt sınırda durur");
}

#[test]
fn custom_page_palette_blur_and_my_themes() {
    use ng_core::config::ThemeChoice;
    let mut r = Rig::new(Tab::Custom);
    let first = r.scene.get(crate::scene::ID_SWATCH).expect("renk");
    assert_eq!((first.rect.w, first.rect.h), (24.0, 24.0));
    assert_eq!(
        first.act,
        Some(Act::Change(SettingChange::Accent(Some(pages::PALETTE[0]))))
    );
    let plus = r
        .scene
        .get(crate::scene::ID_SWATCH + pages::PALETTE.len() as u32)
        .expect("özel renk");
    assert_eq!(plus.act, Some(Act::PickColor));
    // Cam efekti yalnızca cam temalarda açılabilir.
    assert!(r.scene.get(pages::BLUR).expect("cam").enabled);
    r.st.config.notch.theme = ThemeChoice::Duz;
    r.rebuild();
    assert!(!r.scene.get(pages::BLUR).expect("cam").enabled);
    // Kaydet kutusu otomatik ad verir; sınırda kapanır.
    let save = r.scene.get(crate::scene::ID_MYTHEME + 100).expect("kaydet");
    assert_eq!(
        save.act,
        Some(Act::Change(SettingChange::SaveTheme("Tema 1".into())))
    );
    for i in 0..ng_core::saved_theme::MAX_THEMES {
        SettingChange::SaveTheme(format!("T{i}")).apply(&mut r.st.config);
    }
    r.rebuild();
    assert!(
        !r.scene
            .get(crate::scene::ID_MYTHEME + 100)
            .expect("kaydet")
            .enabled
    );
    assert!(r.scene.get(crate::scene::ID_MYTHEME + 11).is_some());
    assert!(r.scene.get(crate::scene::ID_MYTHEME_DEL + 11).is_some());
}

#[test]
fn calendar_add_reads_clipboard_and_hides_the_secret_path() {
    let mut r = Rig::new(Tab::Calendar);
    assert_eq!(r.press(pages::CAL_ADD), [Effect::LoadClipboard]);
    // Panoda geçerli adres yoksa Ekle kapalıdır.
    r.st.clip = Some("merhaba".into());
    r.rebuild();
    assert!(!r.scene.get(pages::ID_CAL_ADD_OK).expect("Ekle").enabled);
    let invalid = I18n::new(Language::Tr).t("settings-calendar-invalid");
    assert!(r.scene.widgets.iter().any(|w| w.text == invalid));
    r.st.clip = Some(" webcal://takvim.okul.edu.tr/gizli/anahtar.ics ".into());
    r.rebuild();
    let shown: Vec<_> = r.scene.widgets.iter().map(|w| w.text.as_str()).collect();
    assert!(shown.contains(&"takvim.okul.edu.tr/…"));
    assert!(shown.iter().all(|t| !t.contains("gizli")));
    assert_eq!(
        r.press(pages::ID_CAL_ADD_OK),
        [Effect::Change(SettingChange::CalendarAdd(
            "webcal://takvim.okul.edu.tr/gizli/anahtar.ics".into()
        ))]
    );
}

#[test]
fn calendar_url_accepts_only_calendar_schemes() {
    assert!(pages::calendar_url("https://a.com/x.ics").is_some());
    assert!(pages::calendar_url("WEBCALS://a.com/x").is_some());
    let https = Some("https://a.com/x.ics".to_owned());
    assert_eq!(pages::calendar_url("http://a.com/x.ics"), https);
    assert_eq!(pages::calendar_url("a.com/x.ics"), https);
    assert_eq!(pages::calendar_url(" <https://a.com/x.ics> "), https);
    assert!(pages::calendar_url("ftp://a.com/x.ics").is_none());
    assert!(pages::calendar_url("ad.soyad").is_none());
    assert!(pages::calendar_url("https://u:p@a.com/x").is_none());
    assert!(pages::calendar_url("https://a.com/x y").is_none());
    assert!(pages::calendar_url("https://").is_none());
}

#[test]
fn calendar_page_lists_sources_and_removes_them() {
    let mut r = Rig::new(Tab::Calendar);
    SettingChange::CalendarAdd("https://a.com/x.ics".into()).apply(&mut r.st.config);
    r.st.calendar = vec![ng_core::CalendarSourceStatus {
        ok: false,
        updated: None,
    }];
    r.rebuild();
    assert!(
        r.scene
            .widgets
            .iter()
            .any(|w| matches!(w.kind, Kind::Badge { good: false }))
    );
    assert_eq!(
        r.press(pages::CAL_REMOVE),
        [Effect::Change(SettingChange::CalendarRemove(0))]
    );
}

#[test]
fn calendar_address_can_be_typed() {
    let mut r = Rig::new(Tab::Calendar);
    r.press(pages::CAL_ADD);
    r.st.clip = Some("pano-parolasi".into());
    r.rebuild();
    assert!(r.scene.widgets.iter().all(|w| !w.text.contains("parola")));
    for c in "https://a.co/xy\u{8}".chars() {
        assert!(typed(&mut r.ui, &mut r.st, c).is_empty());
    }
    r.rebuild();
    assert!(r.scene.widgets.iter().any(|w| w.text == "https://a.co/x|"));
    assert_eq!(
        r.key(AppKey::Enter),
        [Effect::Change(SettingChange::CalendarAdd(
            "https://a.co/x".into()
        ))]
    );
}

#[test]
fn system_events_page_has_duration_and_toggles() {
    use ng_core::SystemEventKind;

    let mut r = Rig::new(Tab::SystemEvents);
    let dur = r.scene.get(pages::SYS_DURATION).expect("süre");
    assert_eq!(dur.text, "2.0");
    // Sağ ok 5 adım (0,5 sn = +500 ms) artırır.
    r.ui.focus = Some(pages::SYS_DURATION);
    assert_eq!(
        r.key(AppKey::Right),
        [Effect::Change(SettingChange::SystemDuration(2500))]
    );
    assert_eq!(
        r.press(pages::SYS_POWER),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::Power,
            false
        ))]
    );
    assert_eq!(
        r.press(pages::SYS_LOCKS),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::Locks,
            false
        ))]
    );
    assert_eq!(
        r.press(pages::SYS_DISPLAY),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::Display,
            false
        ))]
    );
    assert_eq!(
        r.press(pages::SYS_POWER_MODE),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::PowerMode,
            false
        ))]
    );
    assert_eq!(
        r.press(pages::SYS_AUDIO),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::Audio,
            false
        ))]
    );
    assert_eq!(
        r.press(pages::SYS_BLUETOOTH),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::Bluetooth,
            false
        ))]
    );
    assert_eq!(
        r.press(pages::SYS_WIFI),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::Wifi,
            false
        ))]
    );
    assert_eq!(
        r.press(pages::SYS_RADIOS),
        [Effect::Change(SettingChange::SystemToggle(
            SystemEventKind::Radios,
            false
        ))]
    );
}

#[test]
fn notifications_tab_shows_access_reason_and_app_toggles() {
    let mut st = state();
    st.notify_access = NotifyAccess::Allowed;
    st.notify_apps = vec![
        NotifyApp {
            id: "com.slack".into(),
            name: "Slack".into(),
            enabled: true,
        },
        NotifyApp {
            id: "org.telegram".into(),
            name: "Telegram".into(),
            enabled: false,
        },
    ];
    let mut r = Rig {
        st: st.clone(),
        ui: Ui {
            tab: Tab::Notifications,
            ..Ui::default()
        },
        scene: scene_of(
            &st,
            &Ui {
                tab: Tab::Notifications,
                ..Ui::default()
            },
        ),
    };
    assert_eq!(
        r.press(pages::NOTIFY_ACTION),
        [Effect::Notify(NotifyCommand::OpenWindowsSettings)]
    );
    assert_eq!(
        r.press(pages::NOTIFY_ACTION_2),
        [Effect::Notify(NotifyCommand::UnregisterIdentity)]
    );
    assert_eq!(
        r.press(pages::NOTIFY_APP_BASE),
        [Effect::Change(SettingChange::NotifyApp {
            app_id: "com.slack".into(),
            enabled: false,
        })]
    );

    r.st.notify_access = NotifyAccess::Denied;
    r.rebuild();
    assert!(
        !r.scene
            .get(pages::NOTIFY_APP_BASE)
            .expect("anahtar")
            .enabled
    );
    assert_eq!(
        r.press(pages::NOTIFY_ACTION),
        [Effect::Notify(NotifyCommand::OpenWindowsSettings)]
    );
}

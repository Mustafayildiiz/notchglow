// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Fare, tekerlek ve klavye: pencerenin kendi durumunu değiştirir ve uygulamadan istenenleri
//! döner. Saf kod: test edilir. Her çağrı o anda çizili [`Scene`] ile yapılır; çağıran
//! ardından sahneyi yeniden kurar ve [`settle`]'ı uygular.

use ng_core::{NotifyCommand, SettingChange, UpdateCommand};
use ng_platform::appwin::AppKey;

use crate::pages::{ID_CAL_ADD_OK, ID_CAL_FIELD};
use crate::pages::{MOVE_DOWN, MOVE_UP, SHAPE, State, THEME, Ui, candidates, picker_rows};
use crate::scene::{
    Act, Dialog, ID_CANCEL, ID_NAV, ID_PICK, ID_POPUP, ID_THUMB, KeyNote, Kind, Modal, SLIDER_STEP,
    Scene, Slider, Tab, WIZARD_STEPS, Widget, WizardAct,
};

/// Tekerleğin bir çentiğinde ve ok tuşunda kaydırma (DIP).
const WHEEL: f32 = 48.0;
const LINE: f32 = 40.0;

/// Pencerenin dışında yapılacak iş.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Close,
    Minimize,
    Change(SettingChange),
    Autostart(bool),
    Update(UpdateCommand),
    Notify(NotifyCommand),
    Restart,
    OpenFolder,
    ReleaseNotes(String),
    Licenses,
    Source,
    PickColor,
    ImportTheme,
    ExportTheme,
    /// Penceresi açık uygulamalar yeniden okunsun.
    LoadApps,
    /// Panodaki metin yeniden okunsun.
    LoadClipboard,
}

/// Sürüklenen kaydırma çubuğu: başlangıç imleci ve kaydırması.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    y: f32,
    scroll: f32,
}

fn scroll_to(ui: &mut Ui, scene: &Scene, v: f32) {
    ui.scroll = v.clamp(0.0, scene.max_scroll());
}

fn focus_on(ui: &mut Ui, scene: &Scene, id: u32) {
    ui.focus = Some(id);
    let by = scene.reveal(id);
    if by != 0.0 {
        scroll_to(ui, scene, ui.scroll + by);
    }
}

fn close_dialog(ui: &mut Ui) {
    ui.dialog = None;
    ui.focus = ui.opener.take();
}

fn close_popup(ui: &mut Ui) {
    if let Some(combo) = ui.open.take() {
        ui.focus = Some(combo);
    }
}

/// Kullanılabilir öğeye basar.
pub fn activate(ui: &mut Ui, scene: &Scene, id: u32) -> Vec<Effect> {
    let Some(w) = scene.get(id).filter(|w| scene.reachable(w)) else {
        return Vec::new();
    };
    let Some(act) = w.act.clone() else {
        return Vec::new();
    };
    match act {
        Act::Minimize => vec![Effect::Minimize],
        Act::Close => vec![Effect::Close],
        Act::Show(tab) => {
            show(ui, tab);
            Vec::new()
        }
        Act::Change(c) => {
            if let Kind::Choice { selected } = w.kind {
                close_popup(ui);
                if selected {
                    return Vec::new();
                }
            }
            vec![Effect::Change(c)]
        }
        Act::Autostart(on) => vec![Effect::Autostart(on)],
        Act::Toggle(combo) => {
            if ui.open == Some(combo) {
                close_popup(ui);
            } else {
                ui.open = Some(combo);
                // Seçili seçenek bir sonraki sahnede odaklanır ([`settle`]).
                ui.focus = Some(ID_POPUP);
                ui.opener = Some(combo);
            }
            Vec::new()
        }
        Act::Wizard(a) => match a {
            WizardAct::Back => {
                ui.wizard = ui.wizard.map(|s| s.saturating_sub(1));
                Vec::new()
            }
            WizardAct::Next => {
                ui.wizard = ui.wizard.map(|s| (s + 1).min(WIZARD_STEPS - 1));
                Vec::new()
            }
            WizardAct::Done => vec![Effect::Change(SettingChange::FirstRunDone), Effect::Close],
        },
        Act::Capture(slot) => {
            ui.capture = Some(slot);
            ui.note = None;
            Vec::new()
        }
        Act::CancelCapture => {
            cancel_capture(ui);
            Vec::new()
        }
        Act::OpenFolder => vec![Effect::OpenFolder],
        Act::Ask(d) => {
            ui.dialog = Some(d);
            ui.opener = Some(id);
            ui.open = None;
            ui.picker_top = 0;
            match d {
                // Geri alınamayan işte güvenli düğme odakta.
                Dialog::Reset => {
                    ui.focus = Some(ID_CANCEL);
                    Vec::new()
                }
                Dialog::Picker => {
                    ui.focus = Some(ID_PICK);
                    vec![Effect::LoadApps]
                }
                Dialog::AddCalendar => {
                    ui.focus = Some(ID_CAL_FIELD);
                    ui.typed = false;
                    vec![Effect::LoadClipboard]
                }
            }
        }
        Act::ConfirmReset => {
            close_dialog(ui);
            vec![Effect::Change(SettingChange::Reset)]
        }
        Act::Dismiss => {
            if ui.dialog.is_some() {
                close_dialog(ui);
            } else {
                close_popup(ui);
            }
            Vec::new()
        }
        Act::Pick(exe) => {
            close_dialog(ui);
            vec![Effect::Change(SettingChange::AllowAdd(exe))]
        }
        Act::PickCalendar(url) => {
            close_dialog(ui);
            vec![Effect::Change(SettingChange::CalendarAdd(url))]
        }
        Act::PasteCalendar => {
            ui.typed = false;
            vec![Effect::LoadClipboard]
        }
        Act::Update(c) => vec![Effect::Update(c)],
        Act::Notify(c) => vec![Effect::Notify(c)],
        Act::Restart => vec![Effect::Restart],
        Act::ReleaseNotes(v) => vec![Effect::ReleaseNotes(v)],
        Act::Licenses => vec![Effect::Licenses],
        Act::Source => vec![Effect::Source],
        Act::Slide(_) => Vec::new(),
        Act::PickColor => vec![Effect::PickColor],
        Act::ImportTheme => vec![Effect::ImportTheme],
        Act::ExportTheme => vec![Effect::ExportTheme],
    }
}

/// Kaydırıcının izindeki `x` konumunun değeri (tutamak kenarlardan 8 DIP içeridedir).
fn slider_at(w: &Widget, x: f32) -> Option<(Slider, i32)> {
    let (Kind::Slider { min, max, .. }, Some(Act::Slide(s))) = (&w.kind, &w.act) else {
        return None;
    };
    let t = ((x - w.rect.x - 8.0) / (w.rect.w - 16.0).max(1.0)).clamp(0.0, 1.0);
    Some((*s, min + (t * (max - min) as f32).round() as i32))
}

/// Kaydırıcıyı sürüklerken bekleyen değer; bırakınca yazılır.
fn drag_slider(ui: &mut Ui, scene: &Scene, id: u32, x: f32) {
    if let Some((_, v)) = scene.get(id).and_then(|w| slider_at(w, x)) {
        ui.slide = Some((id, v));
    }
}

/// Odaktaki kaydırıcıyı `by` adım oynatır ve yazılacak değişikliği döner.
fn nudge(ui: &mut Ui, scene: &Scene, by: i32) -> Option<Effect> {
    let w = scene.get(ui.focus?)?;
    let (Kind::Slider { value, min, max }, Some(Act::Slide(s))) = (&w.kind, &w.act) else {
        return None;
    };
    let now = ui
        .slide
        .filter(|(id, _)| *id == w.id)
        .map_or(*value, |(_, v)| v);
    let v = (now + by * SLIDER_STEP).clamp(*min, *max);
    ui.slide = Some((w.id, v));
    (v != now).then(|| Effect::Change(s.change(v)))
}

/// Erişilebilirlik istemcisinin kaydırıcıya verdiği değer.
pub fn set_slider(ui: &mut Ui, scene: &Scene, id: u32, v: i32) -> Vec<Effect> {
    let Some(w) = scene.get(id).filter(|w| scene.reachable(w)) else {
        return Vec::new();
    };
    let Some(Act::Slide(s)) = w.act.clone() else {
        return Vec::new();
    };
    let (lo, hi) = s.range();
    let v = v.clamp(lo, hi);
    ui.slide = Some((id, v));
    vec![Effect::Change(s.change(v))]
}

/// Tuş beklemeyi bırakır (S-08).
pub fn cancel_capture(ui: &mut Ui) {
    ui.capture = None;
    ui.note = None;
}

/// Yakalama açıkken basılan birleşim: Esc vazgeçer, Delete kısayolu kapatır, geçerli
/// birleşim yazılır. Öbür işlevin kısayoluyla aynıysa yazılmaz, uyarı gösterilir.
pub fn chord(ui: &mut Ui, state: &State, mods: [bool; 4], vk: u32) -> Vec<Effect> {
    use ng_core::hotkey::{self, HotkeySlot as Slot};
    let Some(slot) = ui.capture else {
        return Vec::new();
    };
    let [win, ctrl, alt, shift] = mods;
    let bare = !(win || ctrl || alt || shift);
    if bare && vk == 0x1B {
        cancel_capture(ui);
        return Vec::new();
    }
    if bare && vk == 0x2E {
        cancel_capture(ui);
        return vec![Effect::Change(match slot {
            Slot::Notch => SettingChange::NotchHotkey(None),
            Slot::Focus => SettingChange::FocusHotkey(String::new()),
            Slot::Screenshot => SettingChange::ScreenshotHotkey(String::new()),
            Slot::SnapLayout => SettingChange::SnapHotkey(String::new()),
        })];
    }
    let Some(spec) = ng_platform::hotkey::spec_from(win, ctrl, alt, shift, vk) else {
        ui.note = Some(KeyNote::Invalid);
        return Vec::new();
    };
    let c = &state.config;
    let conflict = slot.others().into_iter().any(|other| {
        let s = match other {
            Slot::Notch => c.notch.triggers.hotkey.then_some(&c.notch.hotkey),
            Slot::Focus => Some(&c.focus.hotkey),
            Slot::Screenshot => Some(&c.screenshot.hotkey),
            Slot::SnapLayout => Some(&c.taskbar.snap_hotkey),
        };
        s.is_some_and(|o| hotkey::same(o, &spec))
    });
    if conflict {
        ui.note = Some(KeyNote::Taken);
        return Vec::new();
    }
    cancel_capture(ui);
    vec![Effect::Change(match slot {
        Slot::Notch => SettingChange::NotchHotkey(Some(spec)),
        Slot::Focus => SettingChange::FocusHotkey(spec),
        Slot::Screenshot => SettingChange::ScreenshotHotkey(spec),
        Slot::SnapLayout => SettingChange::SnapHotkey(spec),
    })]
}

pub fn show(ui: &mut Ui, tab: Tab) {
    cancel_capture(ui);
    if ui.tab != tab {
        ui.tab = tab;
        ui.scroll = 0.0;
    }
    ui.open = None;
}

/// Sahne yeniden kurulduktan sonra odağı ve kaydırmayı geçerli kılar. `true`: sahne bir
/// kez daha kurulmalı.
pub fn settle(ui: &mut Ui, scene: &Scene) -> bool {
    let mut again = false;
    if ui.scroll > scene.max_scroll() {
        ui.scroll = scene.max_scroll();
        again = true;
    }
    // Açık liste sahnede yoksa (öğesi kayboldu) kapanır.
    if ui.open.is_some() && scene.modal != Some(Modal::Popup) && ui.dialog.is_none() {
        close_popup(ui);
        again = true;
    }
    let Some(focus) = ui.focus else {
        return again;
    };
    let list = scene.focusable();
    let fixed = match scene.modal {
        // Liste yeni açıldı: seçili seçenek.
        Some(Modal::Popup) if focus == ID_POPUP || !list.contains(&focus) => scene
            .widgets
            .iter()
            .find(|w| matches!(w.kind, Kind::Choice { selected: true }))
            .map(|w| w.id)
            .or_else(|| list.first().copied()),
        Some(Modal::Dialog) if !list.contains(&focus) => list
            .iter()
            .copied()
            .find(|id| *id >= ID_PICK)
            .or_else(|| list.iter().copied().find(|id| *id == ID_CANCEL)),
        None if !list.contains(&focus) => paired(focus).filter(|p| list.contains(p)),
        _ => Some(focus),
    };
    if fixed != ui.focus {
        ui.focus = fixed;
        again = true;
    }
    again
}

/// Öncelik düğmesi uca gelip kapanınca odak eşine geçer.
fn paired(id: u32) -> Option<u32> {
    let step = MOVE_DOWN - MOVE_UP;
    if (MOVE_UP..MOVE_DOWN).contains(&id) {
        Some(id + step)
    } else if (MOVE_DOWN..MOVE_DOWN + step).contains(&id) {
        Some(id - step)
    } else {
        None
    }
}

pub fn pointer_move(ui: &mut Ui, scene: &Scene, drag: &Option<Drag>, x: f32, y: f32) {
    if let Some(d) = drag {
        if let Some(t) = scene.get(ID_THUMB) {
            let travel = (scene.view.h - t.rect.h).max(1.0);
            scroll_to(
                ui,
                scene,
                d.scroll + (y - d.y) * scene.max_scroll() / travel,
            );
        }
        return;
    }
    ui.hover = scene.hit(x, y).map(|w| w.id);
    if let Some(id) = ui.pressed {
        drag_slider(ui, scene, id, x);
    }
}

pub fn pointer_down(ui: &mut Ui, scene: &Scene, drag: &mut Option<Drag>, x: f32, y: f32) {
    ui.ring = false;
    let hit = scene.hit(x, y).map(|w| w.id);
    if scene.modal == Some(Modal::Popup) && hit.is_none() {
        // Liste dışına basmak yalnızca listeyi kapatır.
        close_popup(ui);
        ui.pressed = None;
        return;
    }
    if hit == Some(ID_THUMB) {
        *drag = Some(Drag {
            y,
            scroll: ui.scroll,
        });
    }
    ui.pressed = hit;
    if let Some(id) = hit {
        drag_slider(ui, scene, id, x);
    }
}

pub fn pointer_up(
    ui: &mut Ui,
    scene: &Scene,
    drag: &mut Option<Drag>,
    x: f32,
    y: f32,
) -> Vec<Effect> {
    let pressed = ui.pressed.take();
    if drag.take().is_some() {
        return Vec::new();
    }
    // Kaydırıcı bırakılınca değer yazılır.
    if let Some((id, v)) = ui.slide.filter(|(id, _)| pressed == Some(*id)) {
        ui.focus = Some(id);
        return set_slider(ui, scene, id, v);
    }
    match scene.hit(x, y).map(|w| w.id) {
        Some(id) if pressed == Some(id) => {
            ui.focus = Some(id);
            activate(ui, scene, id)
        }
        _ => Vec::new(),
    }
}

pub fn wheel(ui: &mut Ui, scene: &Scene, state: &State, delta: i16) {
    let notches = f32::from(delta) / 120.0;
    match ui.dialog {
        Some(Dialog::Picker) => scroll_picker(ui, state, if delta > 0 { -1 } else { 1 }),
        Some(Dialog::Reset | Dialog::AddCalendar) => {}
        None => {
            close_popup(ui);
            scroll_to(ui, scene, ui.scroll - notches * WHEEL);
        }
    }
}

fn scroll_picker(ui: &mut Ui, state: &State, by: isize) {
    let max = candidates(state).len().saturating_sub(picker_rows());
    ui.picker_top = ui.picker_top.saturating_add_signed(by).min(max);
}

/// Takvim adresi alanına yazılan karakter; iletişim kutusu kapalıysa yok sayılır.
pub fn typed(ui: &mut Ui, state: &mut State, c: char) -> Vec<Effect> {
    const MAX: usize = 2048;
    if ui.dialog != Some(Dialog::AddCalendar) {
        return Vec::new();
    }
    match c {
        '\u{16}' => {
            ui.typed = false;
            return vec![Effect::LoadClipboard];
        }
        '\u{8}' => {
            // Gizli duran yapıştırma bütün olarak silinir.
            match &mut state.clip {
                Some(s) if ui.typed => {
                    s.pop();
                }
                clip => *clip = None,
            }
        }
        c if !c.is_control() && !c.is_whitespace() => {
            if !ui.typed {
                state.clip = None;
            }
            let s = state.clip.get_or_insert_default();
            if s.chars().count() < MAX {
                s.push(c);
            }
        }
        _ => return Vec::new(),
    }
    ui.typed = true;
    Vec::new()
}

/// Listedeki komşu; uçta başa döner.
fn neighbour(list: &[u32], from: Option<u32>, forward: bool) -> Option<u32> {
    let n = list.len();
    if n == 0 {
        return None;
    }
    let at = match (
        from.and_then(|f| list.iter().position(|i| *i == f)),
        forward,
    ) {
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    Some(list[at])
}

/// `focus` ile aynı gruptaki öğeler arasında ok tuşu.
fn within(ui: &mut Ui, scene: &Scene, group: impl Fn(u32) -> bool, forward: bool) -> bool {
    let Some(focus) = ui.focus.filter(|f| group(*f)) else {
        return false;
    };
    let list: Vec<u32> = scene
        .focusable()
        .into_iter()
        .filter(|i| group(*i))
        .collect();
    if let Some(next) = neighbour(&list, Some(focus), forward) {
        focus_on(ui, scene, next);
    }
    true
}

fn vertical(ui: &mut Ui, scene: &Scene, state: &State, forward: bool) {
    match scene.modal {
        Some(Modal::Popup) => {
            within(ui, scene, |i| i >= ID_POPUP, forward);
        }
        Some(Modal::Dialog) if ui.dialog == Some(Dialog::Picker) => {
            let total = candidates(state).len();
            let row = |i: u32| (i >= ID_PICK).then(|| (i - ID_PICK) as usize);
            let Some(at) = ui.focus.and_then(row) else {
                if total > 0 {
                    ui.focus = Some(ID_PICK + ui.picker_top as u32);
                }
                return;
            };
            let to = if forward {
                (at + 1).min(total.saturating_sub(1))
            } else {
                at.saturating_sub(1)
            };
            if to < ui.picker_top {
                scroll_picker(ui, state, -1);
            } else if to >= ui.picker_top + picker_rows() {
                scroll_picker(ui, state, 1);
            }
            ui.focus = Some(ID_PICK + to as u32);
        }
        Some(Modal::Dialog) => {}
        None => {
            let nav = |i: u32| (ID_NAV..ID_NAV + Tab::ALL.len() as u32).contains(&i);
            if !within(ui, scene, nav, forward) {
                let by = if forward { LINE } else { -LINE };
                scroll_to(ui, scene, ui.scroll + by);
            }
        }
    }
}

fn horizontal(ui: &mut Ui, scene: &Scene, forward: bool) {
    let groups: [fn(u32) -> bool; 3] = [
        |i| (THEME..SHAPE).contains(&i),
        |i| (SHAPE..SHAPE + 10).contains(&i),
        |i| i == ID_CANCEL || i == ID_CANCEL + 1,
    ];
    for g in groups {
        if within(ui, scene, g, forward) {
            return;
        }
    }
    if let Some(p) = ui.focus.and_then(paired)
        && scene.focusable().contains(&p)
    {
        ui.focus = Some(p);
    }
}

pub fn key(ui: &mut Ui, scene: &Scene, state: &State, key: AppKey) -> Vec<Effect> {
    ui.ring = true;
    // Adres iletişim kutusunda Enter, Vazgeç odakta değilse ekler.
    if ui.dialog == Some(Dialog::AddCalendar) && key == AppKey::Enter && ui.focus != Some(ID_CANCEL)
    {
        let ready = scene.get(ID_CAL_ADD_OK).is_some_and(|w| w.enabled);
        return if ready {
            activate(ui, scene, ID_CAL_ADD_OK)
        } else {
            Vec::new()
        };
    }
    match key {
        AppKey::Escape => {
            if ui.dialog.is_some() {
                close_dialog(ui);
            } else {
                close_popup(ui);
            }
        }
        AppKey::Tab { back } => {
            let mut list = scene.focusable();
            let mut from = ui.focus;
            if scene.modal == Some(Modal::Popup) {
                // Listeden Tab ile çıkılır: sıra açılır listenin yerinden sürer.
                close_popup(ui);
                from = ui.focus;
                list = scene
                    .widgets
                    .iter()
                    .filter(|w| {
                        w.interactive() && !matches!(w.kind, Kind::Thumb | Kind::Choice { .. })
                    })
                    .map(|w| w.id)
                    .collect();
            }
            if ui.dialog == Some(Dialog::Picker) {
                // Başlık düğmeleri seçicide de Tab sırasındadır.
                list.retain(|i| *i != ID_THUMB);
            }
            if let Some(next) = neighbour(&list, from, !back) {
                focus_on(ui, scene, next);
            }
        }
        AppKey::Enter | AppKey::Space => {
            if let Some(f) = ui.focus {
                return activate(ui, scene, f);
            }
        }
        AppKey::Up => vertical(ui, scene, state, false),
        AppKey::Down => vertical(ui, scene, state, true),
        AppKey::Left | AppKey::Right => {
            let forward = key == AppKey::Right;
            if let Some(e) = nudge(ui, scene, if forward { 1 } else { -1 }) {
                return vec![e];
            }
            if ui
                .focus
                .and_then(|f| scene.get(f))
                .is_none_or(|w| !matches!(w.kind, Kind::Slider { .. }))
            {
                horizontal(ui, scene, forward);
            }
        }
        AppKey::PageUp | AppKey::PageDown if scene.modal.is_none() => {
            let page = scene.view.h - LINE;
            let by = if key == AppKey::PageDown { page } else { -page };
            scroll_to(ui, scene, ui.scroll + by);
        }
        AppKey::Home | AppKey::End => {
            let end = key == AppKey::End;
            if scene.modal == Some(Modal::Popup) {
                let list = scene.focusable();
                ui.focus = if end {
                    list.last().copied()
                } else {
                    list.first().copied()
                };
            } else if scene.modal.is_none() {
                scroll_to(ui, scene, if end { f32::MAX } else { 0.0 });
            }
        }
        AppKey::PageUp | AppKey::PageDown => {}
    }
    Vec::new()
}

#[cfg(test)]
mod tests;

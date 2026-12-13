// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Kendi çizdiğimiz pencerenin UI Automation sağlayıcısı (ayarlar; erişilebilirlik).
//!
//! Arayüz ağacı düz bir listedir: bütün öğeler pencerenin çocuğudur. Çizen taraf her
//! değişiklikte [`Tree`]'yi [`Shared`] içine yazar; istemcinin istekleri [`Action`] olarak
//! kuyruğa girer ve arayüz uyandırılır. Sağlayıcı `ProviderOptions_UseComThreading`
//! kullanır: çağrılar pencerenin iş parçacığında, mesaj döngüsünden gelir ve arayüzün
//! koduna yeniden girilmez.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    ExpandCollapseState, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded,
    IExpandCollapseProvider, IExpandCollapseProvider_Impl, IInvokeProvider, IInvokeProvider_Impl,
    IRangeValueProvider, IRangeValueProvider_Impl, IRawElementProviderFragment,
    IRawElementProviderFragment_Impl, IRawElementProviderFragmentRoot,
    IRawElementProviderFragmentRoot_Impl, IRawElementProviderSimple,
    IRawElementProviderSimple_Impl, ISelectionItemProvider, ISelectionItemProvider_Impl,
    IToggleProvider, IToggleProvider_Impl, IValueProvider, IValueProvider_Impl, NavigateDirection,
    NavigateDirection_FirstChild, NavigateDirection_LastChild, NavigateDirection_NextSibling,
    NavigateDirection_Parent, NavigateDirection_PreviousSibling, ProviderOptions,
    ProviderOptions_ServerSideProvider, ProviderOptions_UseComThreading,
    StructureChangeType_ChildrenInvalidated, ToggleState, ToggleState_Off, ToggleState_On,
    UIA_AutomationFocusChangedEventId, UIA_ButtonControlTypeId, UIA_ComboBoxControlTypeId,
    UIA_ControlTypePropertyId, UIA_ExpandCollapsePatternId, UIA_HasKeyboardFocusPropertyId,
    UIA_HelpTextPropertyId, UIA_InvokePatternId, UIA_IsEnabledPropertyId,
    UIA_IsKeyboardFocusablePropertyId, UIA_ListItemControlTypeId, UIA_NamePropertyId,
    UIA_PATTERN_ID, UIA_PROPERTY_ID, UIA_RangeValuePatternId, UIA_RangeValueValuePropertyId,
    UIA_SelectionItemPatternId, UIA_SliderControlTypeId, UIA_TextControlTypeId,
    UIA_TogglePatternId, UIA_ToggleToggleStatePropertyId, UIA_ValuePatternId,
    UIA_ValueValuePropertyId, UiaAppendRuntimeId, UiaClientsAreListening, UiaDisconnectProvider,
    UiaHostProviderFromHwnd, UiaRaiseAutomationEvent, UiaRaiseAutomationPropertyChangedEvent,
    UiaRaiseStructureChangedEvent, UiaRect, UiaReturnRawElementProvider, UiaRootObjectId,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows::core::{BOOL, BSTR, Error, IUnknown, Interface, PCWSTR, Result};
use windows_core::implement;

use crate::geom::RectPx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Button,
    /// Açık/kapalı anahtarı.
    Switch,
    /// Açılır liste; değeri [`Node::value`].
    Combo,
    /// Kaydırıcı; aralık ve değer [`Node::range`] (RangeValue deseni).
    Slider,
    /// Seçilebilir öğe: sekme, liste seçeneği, kart.
    Item,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Ağaç içinde tekil ve sayfalar arasında kararlı kimlik.
    pub id: u32,
    pub role: Role,
    pub name: String,
    /// Açıklama (satırın ikinci yazısı).
    pub help: String,
    /// İstemci pikseli.
    pub rect: RectPx,
    /// [`Role::Switch`]: açık mı.
    pub on: bool,
    /// [`Role::Item`]: seçili mi.
    pub selected: bool,
    /// [`Role::Combo`]: liste açık mı.
    pub expanded: bool,
    pub value: String,
    /// [`Role::Slider`]: en küçük, en büyük ve şimdiki değer.
    pub range: (i32, i32, i32),
    pub enabled: bool,
    pub focusable: bool,
}

impl Node {
    pub fn new(id: u32, role: Role, name: impl Into<String>, rect: RectPx) -> Self {
        Self {
            id,
            role,
            name: name.into(),
            help: String::new(),
            rect,
            on: false,
            selected: false,
            expanded: false,
            value: String::new(),
            range: (0, 0, 0),
            enabled: true,
            focusable: role != Role::Text,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tree {
    /// Pencerenin adı.
    pub name: String,
    /// Okuma sırasıyla.
    pub nodes: Vec<Node>,
    pub focus: Option<u32>,
}

impl Tree {
    fn index(&self, id: u32) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }
}

/// Erişilebilirlik istemcisinin isteği.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Düğmeye bas, anahtarı çevir, öğeyi seç.
    Activate(u32),
    Expand(u32),
    Collapse(u32),
    Focus(u32),
    /// Kaydırıcıya değer ver.
    SetValue(u32, i32),
}

#[derive(Default)]
pub struct Inner {
    pub tree: Tree,
    pub actions: VecDeque<Action>,
    wake: Option<Box<dyn Fn() + Send>>,
}

impl Inner {
    /// İstek kuyruğa girdiğinde arayüzü uyandıracak çağrı.
    pub fn set_wake(&mut self, wake: impl Fn() + Send + 'static) {
        self.wake = Some(Box::new(wake));
    }

    fn push(&mut self, a: Action) {
        self.actions.push_back(a);
        if let Some(w) = &self.wake {
            w();
        }
    }
}

pub type Shared = Arc<Mutex<Inner>>;

pub fn shared() -> Shared {
    Arc::default()
}

/// Kilit zehirlenmişse de içerik kullanılabilir: yalnızca veri taşır.
pub fn lock(s: &Shared) -> MutexGuard<'_, Inner> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ağaç güncellendikten sonra istemcilere bildirilecek değişiklik.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Öğeler değişti (sekme, açılan liste, iletişim kutusu, dil).
    Structure,
    /// Klavye odağı [`Tree::focus`]'a geçti.
    Focus,
    /// Anahtarın durumu ya da açılır listenin değeri değişti.
    Value(u32),
}

/// Pencerenin sağlayıcısı: ilk istemci sorduğunda kurulur.
pub(crate) struct Host {
    shared: Shared,
    root: RefCell<Option<IRawElementProviderSimple>>,
}

impl Host {
    pub(crate) fn new(shared: Shared) -> Self {
        Self {
            shared,
            root: RefCell::new(None),
        }
    }

    fn element(&self, hwnd: HWND, id: Option<u32>) -> IRawElementProviderSimple {
        Element {
            shared: Arc::clone(&self.shared),
            hwnd: hwnd.0 as isize,
            id,
        }
        .into()
    }

    /// `WM_GETOBJECT`; kök istenmiyorsa `None`.
    pub(crate) fn get_object(&self, hwnd: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        if l.0 as i32 != UiaRootObjectId {
            return None;
        }
        let root = self
            .root
            .borrow_mut()
            .get_or_insert_with(|| self.element(hwnd, None))
            .clone();
        // SAFETY: Pencere geçerli; sağlayıcı çağrı boyunca yaşar.
        Some(unsafe { UiaReturnRawElementProvider(hwnd, w, l, &root) })
    }

    pub(crate) fn changed(&self, hwnd: HWND, change: Change) {
        let Some(root) = self.root.borrow().clone() else {
            return;
        };
        // SAFETY: Parametresiz sorgu.
        if !unsafe { UiaClientsAreListening() }.as_bool() {
            return;
        }
        let tree = lock(&self.shared).tree.clone();
        // Bildirimin başarısız olması arayüzü etkilemez.
        match change {
            // SAFETY: Sağlayıcı yaşıyor; çalışma kimliği verilmiyor.
            Change::Structure => unsafe {
                let _ = UiaRaiseStructureChangedEvent(
                    &root,
                    StructureChangeType_ChildrenInvalidated,
                    std::ptr::null_mut(),
                    0,
                );
            },
            Change::Focus => {
                if let Some(id) = tree.focus {
                    let el = self.element(hwnd, Some(id));
                    // SAFETY: Sağlayıcı çağrı boyunca yaşar.
                    let _ =
                        unsafe { UiaRaiseAutomationEvent(&el, UIA_AutomationFocusChangedEventId) };
                }
            }
            Change::Value(id) => {
                let Some(n) = tree.index(id).map(|i| &tree.nodes[i]) else {
                    return;
                };
                let el = self.element(hwnd, Some(id));
                let (property, old, new) = match n.role {
                    Role::Switch => (
                        UIA_ToggleToggleStatePropertyId,
                        VARIANT::from(toggle_state(!n.on).0),
                        VARIANT::from(toggle_state(n.on).0),
                    ),
                    Role::Slider => (
                        UIA_RangeValueValuePropertyId,
                        VARIANT::default(),
                        VARIANT::from(f64::from(n.range.2)),
                    ),
                    _ => (
                        UIA_ValueValuePropertyId,
                        VARIANT::default(),
                        VARIANT::from(BSTR::from(n.value.as_str())),
                    ),
                };
                // SAFETY: Sağlayıcı ve değerler çağrı boyunca yaşar.
                let _ =
                    unsafe { UiaRaiseAutomationPropertyChangedEvent(&el, property, &old, &new) };
            }
        }
    }

    /// Pencere yok edilmeden önce: istemcilerin tuttuğu sağlayıcılar bırakılır.
    pub(crate) fn disconnect(&self, hwnd: HWND) {
        let Some(root) = self.root.borrow_mut().take() else {
            return;
        };
        // SAFETY: Boş sağlayıcıyla çağrı, pencerenin UIA bağlantısını bırakır; ardından
        // kök sağlayıcı kopmuş sayılır. İkisi de belgelenen kapanış sırasıdır.
        unsafe {
            let _ = UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
            let _ = UiaDisconnectProvider(&root);
        }
        let mut inner = lock(&self.shared);
        inner.tree = Tree::default();
        inner.actions.clear();
        inner.wake = None;
    }
}

fn toggle_state(on: bool) -> ToggleState {
    if on { ToggleState_On } else { ToggleState_Off }
}

/// `None` kimliği pencerenin kendisidir.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IInvokeProvider,
    IToggleProvider,
    ISelectionItemProvider,
    IExpandCollapseProvider,
    IValueProvider,
    IRangeValueProvider
)]
struct Element {
    shared: Shared,
    hwnd: isize,
    id: Option<u32>,
}

/// COM'da "sonuç yok": `S_OK` ve boş işaretçi.
fn none<T>() -> Result<T> {
    Err(Error::empty())
}

impl Element {
    fn handle(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    fn node(&self) -> Option<Node> {
        let id = self.id?;
        let inner = lock(&self.shared);
        inner.tree.index(id).map(|i| inner.tree.nodes[i].clone())
    }

    fn fragment(&self, id: Option<u32>) -> Result<IRawElementProviderFragment> {
        let e: IRawElementProviderFragment = Element {
            shared: Arc::clone(&self.shared),
            hwnd: self.hwnd,
            id,
        }
        .into();
        Ok(e)
    }

    fn origin(&self) -> (i32, i32) {
        let mut r = RECT::default();
        // SAFETY: Yalnızca okuma; yapı yereldir. İstemci alanı pencerenin tamamıdır.
        let _ = unsafe { GetWindowRect(self.handle(), &mut r) };
        (r.left, r.top)
    }

    fn push(&self, make: impl FnOnce(u32) -> Action) -> Result<()> {
        if let Some(n) = self.node()
            && n.enabled
        {
            lock(&self.shared).push(make(n.id));
        }
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Element_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let Some(n) = self.node() else {
            return none();
        };
        let supported = match n.role {
            Role::Button => pattern == UIA_InvokePatternId,
            Role::Switch => pattern == UIA_TogglePatternId,
            Role::Combo => pattern == UIA_ExpandCollapsePatternId || pattern == UIA_ValuePatternId,
            Role::Slider => pattern == UIA_RangeValuePatternId,
            Role::Item => pattern == UIA_SelectionItemPatternId,
            Role::Text => false,
        };
        if !supported {
            return none();
        }
        let me: IRawElementProviderSimple = Element {
            shared: Arc::clone(&self.shared),
            hwnd: self.hwnd,
            id: self.id,
        }
        .into();
        me.cast()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let text = |s: &str| VARIANT::from(BSTR::from(s));
        let Some(n) = self.node() else {
            // Pencerenin kalan özellikleri ana sağlayıcıdan gelir.
            return Ok(match property {
                p if p == UIA_NamePropertyId && self.id.is_none() => {
                    text(&lock(&self.shared).tree.name)
                }
                _ => VARIANT::default(),
            });
        };
        let focus = lock(&self.shared).tree.focus;
        Ok(match property {
            p if p == UIA_NamePropertyId => text(&n.name),
            p if p == UIA_HelpTextPropertyId && !n.help.is_empty() => text(&n.help),
            p if p == UIA_ControlTypePropertyId => VARIANT::from(
                match n.role {
                    Role::Button | Role::Switch => UIA_ButtonControlTypeId,
                    Role::Combo => UIA_ComboBoxControlTypeId,
                    Role::Slider => UIA_SliderControlTypeId,
                    Role::Item => UIA_ListItemControlTypeId,
                    Role::Text => UIA_TextControlTypeId,
                }
                .0,
            ),
            p if p == UIA_IsEnabledPropertyId => VARIANT::from(n.enabled),
            p if p == UIA_IsKeyboardFocusablePropertyId => VARIANT::from(n.focusable),
            p if p == UIA_HasKeyboardFocusPropertyId => VARIANT::from(focus == Some(n.id)),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.id.is_some() {
            return none();
        }
        // SAFETY: Yalnızca tanıtıcı verilir; geçersizse hata döner.
        unsafe { UiaHostProviderFromHwnd(self.handle()) }
    }
}

impl IRawElementProviderFragment_Impl for Element_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let to = {
            let inner = lock(&self.shared);
            let nodes = &inner.tree.nodes;
            match self.id {
                None => match direction {
                    d if d == NavigateDirection_FirstChild => nodes.first().map(|n| Some(n.id)),
                    d if d == NavigateDirection_LastChild => nodes.last().map(|n| Some(n.id)),
                    _ => None,
                },
                Some(id) => {
                    let at = inner.tree.index(id);
                    match direction {
                        d if d == NavigateDirection_Parent => Some(None),
                        d if d == NavigateDirection_NextSibling => {
                            at.and_then(|i| nodes.get(i + 1)).map(|n| Some(n.id))
                        }
                        d if d == NavigateDirection_PreviousSibling => {
                            at.and_then(|i| i.checked_sub(1)).map(|i| Some(nodes[i].id))
                        }
                        _ => None,
                    }
                }
            }
        };
        match to {
            Some(id) => self.fragment(id),
            None => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let Some(id) = self.id else {
            // Pencerenin çalışma kimliği ana sağlayıcınındır.
            return Ok(std::ptr::null_mut());
        };
        let parts = [UiaAppendRuntimeId as i32, id as i32];
        // SAFETY: Dizi iki 32 bit öğeyle oluşturulur; her yazım sınır içindedir ve
        // kaynak yereldir. Başarısızlıkta dizi bırakılır; başarıda sahiplik çağırana geçer.
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, parts.len() as u32);
            if array.is_null() {
                return Err(Error::from(windows::Win32::Foundation::E_OUTOFMEMORY));
            }
            for (i, v) in parts.iter().enumerate() {
                let at = i as i32;
                if let Err(e) = SafeArrayPutElement(array, &at, std::ptr::from_ref(v).cast()) {
                    let _ = SafeArrayDestroy(array);
                    return Err(e);
                }
            }
            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let Some(n) = self.node() else {
            return Ok(UiaRect::default());
        };
        let (x, y) = self.origin();
        Ok(screen_rect(n.rect, x, y))
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        self.push(Action::Focus)
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        let e: IRawElementProviderFragmentRoot = Element {
            shared: Arc::clone(&self.shared),
            hwnd: self.hwnd,
            id: None,
        }
        .into();
        Ok(e)
    }
}

fn screen_rect(r: RectPx, x: i32, y: i32) -> UiaRect {
    UiaRect {
        left: f64::from(x + r.left),
        top: f64::from(y + r.top),
        width: f64::from(r.width()),
        height: f64::from(r.height()),
    }
}

/// Noktayı içeren en üstteki (listede sonraki) öğe.
fn at_point(tree: &Tree, x: i32, y: i32) -> Option<u32> {
    tree.nodes
        .iter()
        .rev()
        .find(|n| x >= n.rect.left && x < n.rect.right && y >= n.rect.top && y < n.rect.bottom)
        .map(|n| n.id)
}

impl IRawElementProviderFragmentRoot_Impl for Element_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let (ox, oy) = self.origin();
        let id = at_point(&lock(&self.shared).tree, x as i32 - ox, y as i32 - oy);
        match id {
            Some(id) => self.fragment(Some(id)),
            None => none(),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let focus = lock(&self.shared).tree.focus;
        match focus {
            Some(id) => self.fragment(Some(id)),
            None => none(),
        }
    }
}

impl IInvokeProvider_Impl for Element_Impl {
    fn Invoke(&self) -> Result<()> {
        self.push(Action::Activate)
    }
}

impl IToggleProvider_Impl for Element_Impl {
    fn Toggle(&self) -> Result<()> {
        self.push(Action::Activate)
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(toggle_state(self.node().is_some_and(|n| n.on)))
    }
}

impl ISelectionItemProvider_Impl for Element_Impl {
    fn Select(&self) -> Result<()> {
        self.push(Action::Activate)
    }

    fn AddToSelection(&self) -> Result<()> {
        self.push(Action::Activate)
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Ok(())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.node().is_some_and(|n| n.selected).into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IExpandCollapseProvider_Impl for Element_Impl {
    fn Expand(&self) -> Result<()> {
        self.push(Action::Expand)
    }

    fn Collapse(&self) -> Result<()> {
        self.push(Action::Collapse)
    }

    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        Ok(if self.node().is_some_and(|n| n.expanded) {
            ExpandCollapseState_Expanded
        } else {
            ExpandCollapseState_Collapsed
        })
    }
}

impl IRangeValueProvider_Impl for Element_Impl {
    fn SetValue(&self, value: f64) -> Result<()> {
        if !value.is_finite() {
            return Err(Error::from(windows::Win32::Foundation::E_INVALIDARG));
        }
        let v = value
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
        self.push(|id| Action::SetValue(id, v))
    }

    fn Value(&self) -> Result<f64> {
        Ok(self.node().map_or(0.0, |n| f64::from(n.range.2)))
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn Maximum(&self) -> Result<f64> {
        Ok(self.node().map_or(0.0, |n| f64::from(n.range.1)))
    }

    fn Minimum(&self) -> Result<f64> {
        Ok(self.node().map_or(0.0, |n| f64::from(n.range.0)))
    }

    fn LargeChange(&self) -> Result<f64> {
        Ok(10.0)
    }

    fn SmallChange(&self) -> Result<f64> {
        Ok(1.0)
    }
}

impl IValueProvider_Impl for Element_Impl {
    fn SetValue(&self, _value: &PCWSTR) -> Result<()> {
        // Değer yalnızca listeden seçilir.
        Err(Error::from(windows::Win32::Foundation::E_ACCESSDENIED))
    }

    fn Value(&self) -> Result<BSTR> {
        Ok(BSTR::from(
            self.node().map(|n| n.value).unwrap_or_default().as_str(),
        ))
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(true.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Tree {
        let r = |top| RectPx::new(0, top, 100, top + 20);
        Tree {
            name: "t".into(),
            nodes: vec![
                Node::new(1, Role::Switch, "a", r(0)),
                Node::new(2, Role::Item, "b", r(10)),
            ],
            focus: None,
        }
    }

    #[test]
    fn point_picks_the_topmost_node() {
        let t = tree();
        assert_eq!(at_point(&t, 5, 5), Some(1));
        assert_eq!(at_point(&t, 5, 15), Some(2), "sonraki üstte");
        assert_eq!(at_point(&t, 5, 40), None);
    }

    #[test]
    fn text_is_not_focusable() {
        assert!(!Node::new(1, Role::Text, "x", RectPx::new(0, 0, 1, 1)).focusable);
        assert!(Node::new(1, Role::Button, "x", RectPx::new(0, 0, 1, 1)).focusable);
    }
}

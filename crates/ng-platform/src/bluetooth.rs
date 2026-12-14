// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Bluetooth aygıt bağlanma/ayrılma ve pil düzeyi olayları (E-05, X-07).
//!
//! Belgelenmiş WinRT `Windows.Devices.Bluetooth::{BluetoothDevice, BluetoothLEDevice}` ve
//! `DeviceWatcher` (`Added`/`Removed` + `ConnectionStatusChanged`) ile çalışır; polling yok
//! (NF-04). Klasik ve BLE uç noktaları `ContainerId` üzerinden tekilleştirilir, pil düzeyi
//! yalnızca bağlanma anında CfgMgr32 (`DEVPKEY_Bluetooth_Battery`) üzerinden okunur.
//! Aygıt adları kişisel veri olabilir; yalnızca ekranda göstermek için geçicidir ve
//! saklanmaz/loglanmaz (NF-09).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use windows::Devices::Bluetooth::{
    BluetoothConnectionStatus, BluetoothDevice, BluetoothLEAppearanceCategories, BluetoothLEDevice,
    BluetoothMajorClass,
};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationUpdate, DeviceWatcher};
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_ID_List_SizeW,
    CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_ContainerId, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_GUID, DEVPROPTYPE,
};
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HANDLE};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::core::{GUID, HSTRING, Interface, PCWSTR};

use crate::com::MtaGuard;

/// Bluetooth hands-free / LE pil yüzdesi özelliği (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`, pid 2).
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};

/// Bluetooth aygıt bağlanma/ayrılma olayı (E-05, X-07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDeviceEvent {
    pub name: String,
    pub audio: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

/// Bir BT aygıtının geçiş bilgisini iç izlemeden dışarı taşır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrackedTransition {
    pub name: String,
    pub container: String,
    pub audio: bool,
    pub connected: bool,
}

#[derive(Debug, Clone)]
struct EndpointState {
    container: String,
    name: String,
    audio: bool,
    connected: bool,
}

/// Klasik ve BLE uç noktalarını kap (`container`) kimliğinde birleştiren saf izleyici (test edilir).
#[derive(Debug, Default)]
pub(crate) struct BluetoothTracker {
    endpoints: HashMap<String, EndpointState>,
    container_connected: HashMap<String, bool>,
}

impl BluetoothTracker {
    /// Başlangıçta eşli uç noktayı tohumlar; olay üretmez.
    pub(crate) fn seed_endpoint(
        &mut self,
        id: String,
        container: String,
        name: String,
        audio: bool,
        connected: bool,
    ) {
        self.endpoints.insert(
            id,
            EndpointState {
                container: container.clone(),
                name,
                audio,
                connected,
            },
        );
        self.recompute_container(&container);
    }

    /// Uç noktayı ekler/günceller ve yalnızca kap düzeyindeki bağlantı değişiminde olay döner.
    pub(crate) fn on_status_change(
        &mut self,
        id: &str,
        connected: bool,
    ) -> Option<TrackedTransition> {
        let ep = self.endpoints.get_mut(id)?;
        if ep.connected == connected {
            return None;
        }
        ep.connected = connected;
        let container = ep.container.clone();
        self.transition_for(&container)
    }

    /// Eşleştirme sonrası yeni uç nokta geldiğinde bağlanmışsa geçiş üretir.
    pub(crate) fn add_live_endpoint(
        &mut self,
        id: String,
        container: String,
        name: String,
        audio: bool,
        connected: bool,
    ) -> Option<TrackedTransition> {
        self.endpoints.insert(
            id,
            EndpointState {
                container: container.clone(),
                name,
                audio,
                connected,
            },
        );
        self.transition_for(&container)
    }

    /// Eşleştirme kaldırıldığında uç noktayı siler.
    pub(crate) fn remove_endpoint(&mut self, id: &str) -> Option<TrackedTransition> {
        let ep = self.endpoints.remove(id)?;
        let container = ep.container;
        let out = self.transition_for(&container);
        if !self.endpoints.values().any(|e| e.container == container) {
            self.container_connected.remove(&container);
        }
        out
    }

    fn recompute_container(&mut self, container: &str) -> bool {
        let any = self
            .endpoints
            .values()
            .any(|e| e.container == container && e.connected);
        self.container_connected.insert(container.to_owned(), any);
        any
    }

    fn transition_for(&mut self, container: &str) -> Option<TrackedTransition> {
        let before = self
            .container_connected
            .get(container)
            .copied()
            .unwrap_or(false);
        let now = self
            .endpoints
            .values()
            .any(|e| e.container == container && e.connected);
        self.container_connected.insert(container.to_owned(), now);
        if now == before {
            return None;
        }
        let audio = self
            .endpoints
            .values()
            .any(|e| e.container == container && e.audio);
        let name = self
            .endpoints
            .values()
            .filter(|e| e.container == container && !e.name.trim().is_empty())
            .max_by_key(|e| (e.audio, e.connected))
            .map(|e| e.name.clone())
            .unwrap_or_default();
        Some(TrackedTransition {
            name,
            container: container.to_owned(),
            audio,
            connected: now,
        })
    }
}

/// Düşünce arka plan MTA iş parçacığını ve Bluetooth izlemelerini temizler.
pub struct BluetoothWatch {
    stop_ev: isize,
    thread: Option<JoinHandle<()>>,
}

impl BluetoothWatch {
    pub fn start(on_event: impl Fn(BluetoothDeviceEvent) + Send + Sync + 'static) -> Option<Self> {
        // SAFETY: İsimsiz kapanış olayı.
        let stop_ev = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        let stop_raw = stop_ev.0 as isize;
        let emit: Arc<dyn Fn(BluetoothDeviceEvent) + Send + Sync> = Arc::new(on_event);
        let thread = std::thread::Builder::new()
            .name("ng-bt".into())
            .spawn(move || run(stop_raw, emit))
            .ok();
        let Some(thread) = thread else {
            // SAFETY: İş parçacığı başlamadığı için tanıtıcı yalnızca burada kapanır.
            let _ = unsafe { CloseHandle(stop_ev) };
            return None;
        };
        Some(Self {
            stop_ev: stop_raw,
            thread: Some(thread),
        })
    }
}

impl Drop for BluetoothWatch {
    fn drop(&mut self) {
        // SAFETY: İş parçacığı katılana dek tanıtıcı açık.
        let _ = unsafe { SetEvent(HANDLE(self.stop_ev as *mut _)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // SAFETY: İş parçacığı bitti.
        let _ = unsafe { CloseHandle(HANDLE(self.stop_ev as *mut _)) };
    }
}

enum WatchedDevice {
    Classic(BluetoothDevice, i64, String, u64, Option<GUID>),
    Ble(BluetoothLEDevice, i64, String, u64, Option<GUID>),
}

impl WatchedDevice {
    fn unregister(&self) {
        match self {
            Self::Classic(d, tok, _, _, _) => {
                let _ = d.RemoveConnectionStatusChanged(*tok);
            }
            Self::Ble(d, tok, _, _, _) => {
                let _ = d.RemoveConnectionStatusChanged(*tok);
            }
        }
    }

    fn id(&self) -> &str {
        match self {
            Self::Classic(_, _, id, _, _) | Self::Ble(_, _, id, _, _) => id,
        }
    }

    fn matches_addr_container(&self, container: &str) -> Option<(Option<GUID>, u64)> {
        match self {
            Self::Classic(_, _, id, addr, guid) | Self::Ble(_, _, id, addr, guid) => {
                let key = container_key(*guid, id);
                (key == container).then_some((*guid, *addr))
            }
        }
    }
}

fn container_key(guid: Option<GUID>, fallback_id: &str) -> String {
    match guid {
        Some(g) if g != GUID::zeroed() => format!("{g:?}"),
        _ => fallback_id.to_owned(),
    }
}

fn info_container_guid(info: &DeviceInformation) -> Option<GUID> {
    let props = info.Properties().ok()?;
    let val = props
        .Lookup(&HSTRING::from("System.Devices.ContainerId"))
        .ok()?;
    val.cast::<IPropertyValue>().ok()?.GetGuid().ok()
}

fn is_ble_audio(dev: &BluetoothLEDevice) -> bool {
    let Ok(app) = dev.Appearance() else {
        return false;
    };
    let Ok(cat) = app.Category() else {
        return false;
    };
    let media_player = BluetoothLEAppearanceCategories::MediaPlayer().ok();
    // BT SIG Appearance kategorileri: 10 = MediaPlayer, 13..=17 = Audio/Headphones/Headset.
    media_player == Some(cat) || matches!(cat, 13..=17)
}

fn emit_transition(
    tr: TrackedTransition,
    devs: &Mutex<HashMap<String, WatchedDevice>>,
    emit: &Arc<dyn Fn(BluetoothDeviceEvent) + Send + Sync>,
) {
    let battery = if tr.connected {
        let hint = devs.lock().ok().and_then(|map| {
            map.values()
                .find_map(|d| d.matches_addr_container(&tr.container))
        });
        hint.and_then(|(guid, addr)| query_battery(guid, addr))
    } else {
        None
    };
    emit(BluetoothDeviceEvent {
        name: tr.name,
        audio: tr.audio,
        connected: tr.connected,
        battery,
    });
}

fn run(stop_raw: isize, emit: Arc<dyn Fn(BluetoothDeviceEvent) + Send + Sync>) {
    let _mta = MtaGuard::enter();
    let tracker = Arc::new(Mutex::new(BluetoothTracker::default()));
    let devs: Arc<Mutex<HashMap<String, WatchedDevice>>> = Arc::new(Mutex::new(HashMap::new()));

    let mut watchers = Vec::new();
    if let Ok(sel) = BluetoothDevice::GetDeviceSelectorFromPairingState(true)
        && let Some(w) = start_watcher(false, &sel, &tracker, &devs, &emit)
    {
        watchers.push(w);
    }
    if let Ok(sel) = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)
        && let Some(w) = start_watcher(true, &sel, &tracker, &devs, &emit)
    {
        watchers.push(w);
    }

    // SAFETY: `stop_raw` iş parçacığı kapanana dek geçerlidir; polling yoktur.
    unsafe { WaitForSingleObject(HANDLE(stop_raw as *mut _), INFINITE) };

    for (w, t_add, t_rem, t_done) in watchers {
        let _ = w.Stop();
        let _ = w.RemoveAdded(t_add);
        let _ = w.RemoveRemoved(t_rem);
        let _ = w.RemoveEnumerationCompleted(t_done);
    }
    if let Ok(mut map) = devs.lock() {
        for (_, d) in map.drain() {
            d.unregister();
        }
    }
}

fn start_watcher(
    ble: bool,
    selector: &HSTRING,
    tracker: &Arc<Mutex<BluetoothTracker>>,
    devs: &Arc<Mutex<HashMap<String, WatchedDevice>>>,
    emit: &Arc<dyn Fn(BluetoothDeviceEvent) + Send + Sync>,
) -> Option<(DeviceWatcher, i64, i64, i64)> {
    let watcher = DeviceInformation::CreateWatcherAqsFilter(selector).ok()?;
    let enumerated = Arc::new(AtomicBool::new(false));

    let tr_add = Arc::clone(tracker);
    let devs_add = Arc::clone(devs);
    let emit_add = Arc::clone(emit);
    let enum_add = Arc::clone(&enumerated);
    let add_handler = TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, args| {
        let Some(info) = args.as_ref() else {
            return Ok(());
        };
        let Ok(id_hs) = info.Id() else {
            return Ok(());
        };
        let id = id_hs.to_string_lossy();
        let guid = info_container_guid(info);
        let ckey = container_key(guid, &id);
        let live = enum_add.load(Ordering::Acquire);
        if ble {
            let Ok(op) = BluetoothLEDevice::FromIdAsync(&id_hs) else {
                return Ok(());
            };
            let Ok(dev) = op.join() else {
                return Ok(());
            };
            let name = dev
                .Name()
                .map(|s| s.to_string_lossy())
                .unwrap_or_else(|_| info.Name().map(|s| s.to_string_lossy()).unwrap_or_default());
            let audio = is_ble_audio(&dev);
            let connected = dev
                .ConnectionStatus()
                .is_ok_and(|s| s == BluetoothConnectionStatus::Connected);
            let addr = dev.BluetoothAddress().unwrap_or(0);
            let id_cb = id.clone();
            let tr_cb = Arc::clone(&tr_add);
            let devs_cb = Arc::clone(&devs_add);
            let emit_cb = Arc::clone(&emit_add);
            let handler = TypedEventHandler::<BluetoothLEDevice, windows_core::IInspectable>::new(
                move |sender, _| {
                    if let Some(s) = sender.as_ref()
                        && let Ok(st) = s.ConnectionStatus()
                    {
                        let on = st == BluetoothConnectionStatus::Connected;
                        let tr = tr_cb
                            .lock()
                            .ok()
                            .and_then(|mut t| t.on_status_change(&id_cb, on));
                        if let Some(t) = tr {
                            emit_transition(t, &devs_cb, &emit_cb);
                        }
                    }
                    Ok(())
                },
            );
            let Ok(tok) = dev.ConnectionStatusChanged(&handler) else {
                return Ok(());
            };
            if let Ok(mut map) = devs_add.lock() {
                if let Some(old) = map.insert(
                    id.clone(),
                    WatchedDevice::Ble(dev, tok, id.clone(), addr, guid),
                ) {
                    old.unregister();
                }
            }
            let transition = tr_add.lock().ok().and_then(|mut t| {
                if live {
                    t.add_live_endpoint(id, ckey, name, audio, connected)
                } else {
                    t.seed_endpoint(id, ckey, name, audio, connected);
                    None
                }
            });
            if let Some(t) = transition {
                emit_transition(t, &devs_add, &emit_add);
            }
        } else {
            let Ok(op) = BluetoothDevice::FromIdAsync(&id_hs) else {
                return Ok(());
            };
            let Ok(dev) = op.join() else {
                return Ok(());
            };
            let name = dev
                .Name()
                .map(|s| s.to_string_lossy())
                .unwrap_or_else(|_| info.Name().map(|s| s.to_string_lossy()).unwrap_or_default());
            let audio = dev
                .ClassOfDevice()
                .and_then(|c| c.MajorClass())
                .is_ok_and(|m| m == BluetoothMajorClass::AudioVideo);
            let connected = dev
                .ConnectionStatus()
                .is_ok_and(|s| s == BluetoothConnectionStatus::Connected);
            let addr = dev.BluetoothAddress().unwrap_or(0);
            let id_cb = id.clone();
            let tr_cb = Arc::clone(&tr_add);
            let devs_cb = Arc::clone(&devs_add);
            let emit_cb = Arc::clone(&emit_add);
            let handler = TypedEventHandler::<BluetoothDevice, windows_core::IInspectable>::new(
                move |sender, _| {
                    if let Some(s) = sender.as_ref()
                        && let Ok(st) = s.ConnectionStatus()
                    {
                        let on = st == BluetoothConnectionStatus::Connected;
                        let tr = tr_cb
                            .lock()
                            .ok()
                            .and_then(|mut t| t.on_status_change(&id_cb, on));
                        if let Some(t) = tr {
                            emit_transition(t, &devs_cb, &emit_cb);
                        }
                    }
                    Ok(())
                },
            );
            let Ok(tok) = dev.ConnectionStatusChanged(&handler) else {
                return Ok(());
            };
            if let Ok(mut map) = devs_add.lock() {
                if let Some(old) = map.insert(
                    id.clone(),
                    WatchedDevice::Classic(dev, tok, id.clone(), addr, guid),
                ) {
                    old.unregister();
                }
            }
            let transition = tr_add.lock().ok().and_then(|mut t| {
                if live {
                    t.add_live_endpoint(id, ckey, name, audio, connected)
                } else {
                    t.seed_endpoint(id, ckey, name, audio, connected);
                    None
                }
            });
            if let Some(t) = transition {
                emit_transition(t, &devs_add, &emit_add);
            }
        }
        Ok(())
    });

    let tr_rem = Arc::clone(tracker);
    let devs_rem = Arc::clone(devs);
    let emit_rem = Arc::clone(emit);
    let rem_handler =
        TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, args| {
            if let Some(upd) = args.as_ref()
                && let Ok(id_hs) = upd.Id()
            {
                let id = id_hs.to_string_lossy();
                let removed = devs_rem.lock().ok().and_then(|mut m| m.remove(&id));
                if let Some(d) = removed {
                    let _ = d.id();
                    d.unregister();
                }
                let tr = tr_rem.lock().ok().and_then(|mut t| t.remove_endpoint(&id));
                if let Some(t) = tr {
                    emit_transition(t, &devs_rem, &emit_rem);
                }
            }
            Ok(())
        });

    let enum_done = Arc::clone(&enumerated);
    let done_handler =
        TypedEventHandler::<DeviceWatcher, windows_core::IInspectable>::new(move |_, _| {
            enum_done.store(true, Ordering::Release);
            Ok(())
        });

    let tok_add = watcher.Added(&add_handler).ok()?;
    let tok_rem = watcher.Removed(&rem_handler).ok()?;
    let tok_done = watcher.EnumerationCompleted(&done_handler).ok()?;
    if watcher.Start().is_err() {
        let _ = watcher.RemoveAdded(tok_add);
        let _ = watcher.RemoveRemoved(tok_rem);
        let _ = watcher.RemoveEnumerationCompleted(tok_done);
        return None;
    }
    Some((watcher, tok_add, tok_rem, tok_done))
}

/// Bağlı Bluetooth aygıtının PnP düğümlerinden `DEVPKEY_Bluetooth_Battery` değerini okur (X-07).
fn query_battery(container: Option<GUID>, addr: u64) -> Option<u8> {
    let mut len = 0u32;
    // SAFETY: Sadece mevcut PnP aygıt kimlik listesinin boyutunu sorgular.
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut len, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT) }
        != CR_SUCCESS
        || len <= 1
    {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    // SAFETY: `buf` uzunluğu `CM_Get_Device_ID_List_SizeW` ile alındı ve çift-nul ile biter.
    if unsafe { CM_Get_Device_ID_ListW(PCWSTR::null(), &mut buf, CM_GETIDLIST_FILTER_PRESENT) }
        != CR_SUCCESS
    {
        return None;
    }
    let addr_tag = (addr != 0).then(|| format!("{addr:012X}"));
    let mut best: Option<u8> = None;
    for slice in buf.split(|&c| c == 0) {
        if slice.is_empty() {
            break;
        }
        let id = String::from_utf16_lossy(slice);
        if !id.starts_with("BTH") {
            continue;
        }
        let mut wide: Vec<u16> = slice.to_vec();
        wide.push(0);
        let mut devinst = 0u32;
        // SAFETY: `wide` sıfırla sonlanan geçerli bir UTF-16 dizesidir.
        if unsafe {
            CM_Locate_DevNodeW(
                &mut devinst,
                PCWSTR(wide.as_ptr()),
                CM_LOCATE_DEVNODE_NORMAL,
            )
        } != CR_SUCCESS
        {
            continue;
        }
        let container_ok = container
            .filter(|g| *g != GUID::zeroed())
            .is_some_and(|want| devnode_container(devinst) == Some(want));
        let addr_ok = addr_tag.as_ref().is_some_and(|tag| id.contains(tag));
        if !container_ok && !addr_ok {
            continue;
        }
        if let Some(pct) = devnode_battery(devinst) {
            best = Some(best.map_or(pct, |b| b.max(pct)));
        }
    }
    best
}

fn devnode_container(devinst: u32) -> Option<GUID> {
    let mut ty = DEVPROPTYPE::default();
    let mut g = GUID::zeroed();
    let mut size = size_of::<GUID>() as u32;
    // SAFETY: Tampon yerel `GUID` boyutundadır.
    let cr = unsafe {
        CM_Get_DevNode_PropertyW(
            devinst,
            &DEVPKEY_Device_ContainerId,
            &mut ty,
            Some(std::ptr::from_mut(&mut g).cast::<u8>()),
            &mut size,
            0,
        )
    };
    (cr == CR_SUCCESS && ty == DEVPROP_TYPE_GUID && size == size_of::<GUID>() as u32).then_some(g)
}

fn devnode_battery(devinst: u32) -> Option<u8> {
    let mut ty = DEVPROPTYPE::default();
    let mut byte = 0u8;
    let mut size = size_of::<u8>() as u32;
    // SAFETY: Tampon yerel `u8` boyutundadır.
    let cr = unsafe {
        CM_Get_DevNode_PropertyW(
            devinst,
            &DEVPKEY_BLUETOOTH_BATTERY,
            &mut ty,
            Some(&mut byte),
            &mut size,
            0,
        )
    };
    (cr == CR_SUCCESS && ty == DEVPROP_TYPE_BYTE && size == 1 && byte <= 100).then_some(byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_seeds_without_emitting_and_deduplicates_classic_ble_containers() {
        let mut t = BluetoothTracker::default();
        // Başlangıçta çift (Classic + BLE) uç nokta tohumlanır -> olay yok.
        t.seed_endpoint(
            "classic-1".into(),
            "c-buds".into(),
            "Buds3".into(),
            true,
            false,
        );
        t.seed_endpoint(
            "ble-1".into(),
            "c-buds".into(),
            "Buds3".into(),
            false,
            false,
        );

        // İlk uç nokta bağlanınca tek bir Bağlandı olayı ve audio = true çıkar.
        let tr = t.on_status_change("ble-1", true).unwrap();
        assert_eq!(tr.name, "Buds3");
        assert!(tr.audio);
        assert!(tr.connected);

        // İkinci uç nokta aynı kapta bağlanınca yinelenmez.
        assert!(t.on_status_change("classic-1", true).is_none());

        // Biri koparken diğeri hâlâ bağlıysa ayrıldı olayı çıkmaz.
        assert!(t.on_status_change("ble-1", false).is_none());

        // Son uç nokta da kopunca tek bir Ayrıldı olayı çıkar.
        let tr = t.on_status_change("classic-1", false).unwrap();
        assert!(tr.audio);
        assert!(!tr.connected);
    }
}

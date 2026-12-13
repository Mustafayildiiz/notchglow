// SPDX-License-Identifier: LicenseRef-NotchGlow
//! GPU cihazları: D3D11 (en az güç bağdaştırıcısı), Direct2D, DirectComposition.
//!
//! Spike 01: dGPU belleği iki katına çıkarıyor; cihaz her zaman
//! `EnumAdapterByGpuPreference(MINIMUM_POWER)` ile seçilir. Bulunamazsa varsayılan
//! donanım, o da olmazsa WARP (ör. CI) kullanılır. Bütün pencereler tek cihazı paylaşır.
//! Cihaz kaybında (`RenderError::is_device_lost`) `Gpu` ve bütün `Surface`'lar atılıp
//! yeniden kurulur.

use std::cell::Cell;
use std::rc::Rc;

use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Device, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_TEXT_METRICS, DWriteCreateFactory, IDWriteFactory,
    IDWriteFontCollection,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter,
    IDXGIDevice, IDXGIFactory2, IDXGIFactory6,
};
use windows::core::Interface;

use crate::error::{RenderError, Result, e};

/// Hangi sürücüyle kuruldu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// En az güç tüketen donanım bağdaştırıcısı (iGPU varsa o).
    MinimumPower,
    /// Varsayılan donanım bağdaştırıcısı.
    Hardware,
    /// Yazılım (WARP).
    Warp,
}

pub struct Gpu {
    pub(crate) d3d: ID3D11Device,
    pub(crate) dxgi_factory: IDXGIFactory2,
    pub(crate) d2d_factory: ID2D1Factory1,
    pub(crate) d2d: ID2D1Device,
    pub(crate) dcomp: IDCompositionDevice,
    pub(crate) dwrite: IDWriteFactory,
    /// Gömülü yazı tipi (ADR 0014); kurulamazsa `None` ve sistem yazı tipi kullanılır.
    pub(crate) fonts: Option<crate::font::Fonts>,
    backend: Backend,
    adapter: String,
    simulate_lost: Cell<bool>,
    /// Yazı ölçeği (V-06); metin boyutu ve ölçümü bununla çarpılır.
    text_scale: Cell<f32>,
}

fn create_d3d(adapter: Option<&IDXGIAdapter>, driver: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut d3d: Option<ID3D11Device> = None;
    // SAFETY: Çıkış parametresi yerel; bağdaştırıcı (varsa) çağrı boyunca geçerli.
    unsafe {
        D3D11CreateDevice(
            adapter,
            driver,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            None,
        )
        .map_err(e("d3d_device"))?;
    }
    d3d.ok_or(RenderError::new("d3d_device_null", 0))
}

/// Metin genişliği. Ölçülemezse kaba bir tahmin döner: yazı üç noktayla kısalır ama
/// yerleşim bozulmaz.
pub(crate) fn measure(
    dwrite: &IDWriteFactory,
    fonts: Option<&IDWriteFontCollection>,
    text: &str,
    size: f32,
    weight: u16,
) -> f32 {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let exact = || -> Result<f32> {
        let format = crate::painter::text_format(dwrite, fonts, size, weight)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: Biçim geçerli; metin ve çıkış yapısı çağrı boyunca yaşar.
        unsafe {
            let layout = dwrite
                .CreateTextLayout(&wide, &format, 10_000.0, 100.0)
                .map_err(e("dwrite_layout"))?;
            layout.GetMetrics(&mut m).map_err(e("dwrite_layout"))?;
        }
        Ok(m.widthIncludingTrailingWhitespace)
    };
    exact().unwrap_or_else(|_| text.chars().count() as f32 * size * 0.6)
}

/// `width` genişliğe sarılan metnin yüksekliği (DIP). Ölçülemezse sonsuz: sığmaz sayılır.
pub(crate) fn wrapped_height(
    dwrite: &IDWriteFactory,
    fonts: Option<&IDWriteFontCollection>,
    text: &str,
    width: f32,
    size: f32,
    weight: u16,
) -> f32 {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let exact = || -> Result<f32> {
        let format = crate::painter::text_format(dwrite, fonts, size, weight)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: Biçim geçerli; metin ve çıkış yapısı çağrı boyunca yaşar.
        unsafe {
            let layout = dwrite
                .CreateTextLayout(&wide, &format, width, 10_000.0)
                .map_err(e("dwrite_layout"))?;
            layout.GetMetrics(&mut m).map_err(e("dwrite_layout"))?;
        }
        Ok(m.height)
    };
    exact().unwrap_or(f32::INFINITY)
}

impl Gpu {
    pub fn new() -> Result<Rc<Self>> {
        // SAFETY: Fabrika ve bağdaştırıcı sorguları; dönen COM nesneleri sahiplenilir.
        let preferred: Option<IDXGIAdapter> = unsafe {
            CreateDXGIFactory2::<IDXGIFactory6>(DXGI_CREATE_FACTORY_FLAGS(0))
                .and_then(|f| f.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER))
                .ok()
        };
        let (d3d, backend) = match preferred
            .as_ref()
            .map(|a| create_d3d(Some(a), D3D_DRIVER_TYPE_UNKNOWN))
        {
            Some(Ok(d)) => (d, Backend::MinimumPower),
            _ => match create_d3d(None, D3D_DRIVER_TYPE_HARDWARE) {
                Ok(d) => (d, Backend::Hardware),
                Err(_) => (create_d3d(None, D3D_DRIVER_TYPE_WARP)?, Backend::Warp),
            },
        };
        // SAFETY: Bütün COM nesneleri bu iş parçacığında oluşturulur ve `Gpu` içinde yaşar.
        unsafe {
            let dxgi: IDXGIDevice = d3d.cast().map_err(e("dxgi_device"))?;
            let adapter = dxgi.GetAdapter().map_err(e("dxgi_adapter"))?;
            let desc = adapter.GetDesc().map_err(e("dxgi_adapter_desc"))?;
            let n = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let adapter_name = String::from_utf16_lossy(&desc.Description[..n]);
            let dxgi_factory: IDXGIFactory2 = adapter.GetParent().map_err(e("dxgi_factory"))?;
            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(e("d2d_factory"))?;
            let d2d = d2d_factory.CreateDevice(&dxgi).map_err(e("d2d_device"))?;
            let dcomp: IDCompositionDevice =
                DCompositionCreateDevice(&dxgi).map_err(e("dcomp_device"))?;
            let dwrite: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(e("dwrite_factory"))?;
            let fonts = crate::font::Fonts::new(&dwrite);
            if fonts.is_none() {
                ng_core::logging::warn("render", "font_fallback");
            }
            Ok(Rc::new(Self {
                d3d,
                dxgi_factory,
                d2d_factory,
                d2d,
                dcomp,
                dwrite,
                fonts,
                backend,
                adapter: adapter_name,
                simulate_lost: Cell::new(false),
                text_scale: Cell::new(1.0),
            }))
        }
    }

    /// Tek satır metnin genişliği (DIP); yerleşimi yazıya göre kurmak için.
    pub fn text_width(&self, text: &str, size: f32, weight: u16) -> f32 {
        let fonts = self.fonts.as_ref().map(|f| &f.collection);
        measure(
            &self.dwrite,
            fonts,
            text,
            size * self.text_scale.get(),
            weight,
        )
    }

    /// Yazı ölçeğini ayarlar (1.0: token boyutu). Sonraki çizim ve ölçümler kullanır.
    pub fn set_text_scale(&self, scale: f32) {
        self.text_scale.set(scale.clamp(0.5, 2.0));
    }

    pub(crate) fn text_scale(&self) -> f32 {
        self.text_scale.get()
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// Bağdaştırıcının adı (yalnızca tanılama; log'a yazılmaz).
    pub fn adapter_name(&self) -> &str {
        &self.adapter
    }

    /// Bekleyen DirectComposition değişikliklerini tek seferde uygular.
    pub fn commit(&self) -> Result<()> {
        // SAFETY: Cihaz bu iş parçacığına aittir.
        unsafe { self.dcomp.Commit().map_err(e("dcomp_commit")) }
    }

    /// Cihaz kaybolduysa hata döner (taklit dahil).
    pub fn check(&self) -> Result<()> {
        if self.simulate_lost.get() {
            return Err(RenderError::simulated_device_lost());
        }
        // SAFETY: Salt okuma sorgusu.
        unsafe {
            self.d3d
                .GetDeviceRemovedReason()
                .map_err(e("device_removed"))
        }
    }

    /// Bir sonraki çizimde cihaz kaybı taklit edilir (`--simulate-device-lost`).
    pub fn simulate_device_lost(&self) {
        self.simulate_lost.set(true);
    }
}

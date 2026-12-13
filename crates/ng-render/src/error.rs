// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Çizim hataları. Log'a yalnızca sabit tür yazılır (kişisel veri yok).

/// `DXGI_ERROR_DEVICE_REMOVED`
const DEVICE_REMOVED: i32 = 0x887A_0005_u32 as i32;
/// `DXGI_ERROR_DEVICE_RESET`
const DEVICE_RESET: i32 = 0x887A_0007_u32 as i32;
/// `D2DERR_RECREATE_TARGET`
const RECREATE_TARGET: i32 = 0x8899_000C_u32 as i32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderError {
    /// Sabit hata türü (ör. `"d3d_device"`).
    pub kind: &'static str,
    /// HRESULT.
    pub code: i32,
}

impl RenderError {
    pub const fn new(kind: &'static str, code: i32) -> Self {
        Self { kind, code }
    }

    /// GPU cihazı kayboldu; `Gpu` ve bütün `Surface`'lar yeniden kurulmalı.
    pub const fn is_device_lost(&self) -> bool {
        matches!(self.code, DEVICE_REMOVED | DEVICE_RESET | RECREATE_TARGET)
    }

    /// Cihaz kaybını taklit eden hata (yeniden kurma yolunu sınamak için).
    pub const fn simulated_device_lost() -> Self {
        Self::new("simulated_device_lost", DEVICE_REMOVED)
    }
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (0x{:08X})", self.kind, self.code as u32)
    }
}

impl std::error::Error for RenderError {}

pub type Result<T> = std::result::Result<T, RenderError>;

/// `windows::core::Error` → sabit türlü hata.
pub(crate) fn e(kind: &'static str) -> impl Fn(windows::core::Error) -> RenderError {
    move |err| RenderError::new(kind, err.code().0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_lost_codes() {
        assert!(RenderError::new("x", DEVICE_REMOVED).is_device_lost());
        assert!(RenderError::new("x", DEVICE_RESET).is_device_lost());
        assert!(RenderError::new("x", RECREATE_TARGET).is_device_lost());
        assert!(RenderError::simulated_device_lost().is_device_lost());
        assert!(!RenderError::new("x", 0x8007_0057_u32 as i32).is_device_lost());
    }
}

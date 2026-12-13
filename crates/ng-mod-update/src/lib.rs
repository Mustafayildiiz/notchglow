// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow güncelleme modülü (S-09, ADR 0018).
//!
//! - [`version`]: sürüm numarası (SemVer, saf)
//! - [`manifest`]: imzalı sürüm bildirimi
//! - [`feed`]: GitHub sürüm listesi (saf)
//! - [`store`]: son denetim ve bekleyen sürüm kaydı
//! - [`install`]: bekleyen sürümü exe'nin yerine koyma
//! - `worker`: denetim ve indirme iş parçacığı
//!
//! Güncellemeye yalnızca gömülü açık anahtarla imzalanmış bildirim izin verir; GitHub'ın
//! yanıtı tek başına yeterli değildir. Modül durumu `Event::Update` ile verir, notch'tan
//! `Command::Update` alır. Anahtarsız derlemede modül kaydedilmez ve arayüz güncelleme
//! satırını göstermez.
#![forbid(unsafe_code)]

pub mod feed;
pub mod install;
pub mod manifest;
pub mod store;
pub mod version;
mod worker;

use std::path::PathBuf;
use std::sync::mpsc::Sender;

use ng_core::{Command, Ctx, Event, Module, ModuleError, ModuleId, UpdateCommand, UpdateStatus};
use ng_platform::crypto::PUBLIC_LEN;

pub use feed::Source;
pub use store::Store;
pub use version::Version;

pub const ID: ModuleId = "update";

/// Güncellemenin neyi, nereden ve hangi anahtarla alacağı.
#[derive(Debug, Clone)]
pub struct Settings {
    pub source: Source,
    pub public: [u8; PUBLIC_LEN],
    pub store: Store,
    /// Çalışan sürüm.
    pub current: Version,
    /// Değiştirilecek exe (çalışan).
    pub target: PathBuf,
    /// Günde bir kendiliğinden denetim (`[update] check`).
    pub auto: bool,
    /// Beta kanalı (`[update] beta`): kararlı sürümdeyken ön sürümler de alınır.
    pub beta: bool,
}

impl Settings {
    /// Bekleyen sürüm varsa uygular; `Ok(true)`: exe değişti, yeniden başlatılmalı.
    pub fn apply_pending(&self) -> Result<bool, &'static str> {
        install::apply(&self.store, &self.target, &self.current, &self.public)
    }
}

/// `update-key.pub` içeriği: 128 onaltılık karakter. Boşsa ya da bozuksa `None`.
pub fn public_key(text: &str) -> Option<[u8; PUBLIC_LEN]> {
    manifest::from_hex(text.trim())
}

pub struct UpdateModule {
    settings: Settings,
    tx: Option<Sender<worker::Msg>>,
}

impl UpdateModule {
    pub fn new(settings: Settings) -> Self {
        Self { settings, tx: None }
    }
}

impl Module for UpdateModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        let tx = worker::spawn(ctx.events.clone(), self.settings.clone())
            .ok_or(ModuleError::new("update_thread_failed"))?;
        self.tx = Some(tx);
        // Arayüz bu olayla güncelleme satırını göstermeye başlar.
        let _ = ctx.events.send(Event::Update(UpdateStatus::Idle));
        Ok(())
    }

    fn on_event(&mut self, ev: &Event, _ctx: &mut Ctx<'_>) {
        if let Event::Command {
            module,
            command: Command::Update(c),
        } = ev
            && *module == ID
            && let Some(tx) = &self.tx
        {
            let _ = tx.send(match c {
                UpdateCommand::SetAuto(on) => worker::Msg::SetAuto(*on),
                UpdateCommand::SetBeta(on) => worker::Msg::SetBeta(*on),
                UpdateCommand::Check => worker::Msg::Check,
                UpdateCommand::Download => worker::Msg::Download,
            });
        }
    }

    /// Beklenmez: süren bir indirme kapanmayı geciktirmesin; yarım dosya sonra silinir.
    fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(worker::Msg::Stop);
        }
    }
}

#[cfg(test)]
mod tests;

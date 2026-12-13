// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow medya modülü (M-01..M-05, X-01).
//!
//! - [`model`]: oturum anlık görüntüleri, gösterilen oturumun seçimi, yerel ilerleme,
//!   `ViewState`'e çeviri (saf, test edilir)
//! - [`color`]: kapağın baskın rengi (X-01)
//! - `worker`: SMTC iş parçacığı (olay güdümlü, polling yok; spike 07)
//!
//! Modül notch'u çağırmaz: içeriği `Event::Present` / `Event::Withdraw` ile verir,
//! komutları `Event::Command` ile alır (ADR 0008). `unsafe` içermez; MTA girişi
//! `ng_platform::com`, kapak çözme `ng_render::image` içindedir.
#![forbid(unsafe_code)]

pub mod color;
pub mod model;
mod worker;

use std::sync::mpsc::Sender;

use ng_core::{Command, Ctx, Event, Module, ModuleError, ModuleId};

/// Modül kimliği (notch'un açılış ekranı ayarı da bunu kullanır).
pub const ID: ModuleId = "media";

#[derive(Default)]
pub struct MediaModule {
    tx: Option<Sender<worker::Msg>>,
}

impl MediaModule {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Module for MediaModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        let tx =
            worker::spawn(ctx.events.clone()).ok_or(ModuleError::new("media_thread_failed"))?;
        self.tx = Some(tx);
        Ok(())
    }

    fn on_event(&mut self, ev: &Event, _ctx: &mut Ctx<'_>) {
        if let Event::Command {
            module,
            command: Command::Media(c),
        } = ev
            && *module == ID
            && let Some(tx) = &self.tx
        {
            let _ = tx.send(worker::Msg::Command(*c));
        }
    }

    /// İş parçacığına durmasını söyler ama beklemez: takılmış bir SMTC çağrısı
    /// uygulamanın kapanmasını engellemesin. Süreç bitince iş parçacığı da biter.
    fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(worker::Msg::Stop);
        }
    }
}

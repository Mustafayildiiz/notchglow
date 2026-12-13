// SPDX-License-Identifier: LicenseRef-NotchGlow
//! NotchGlow söz modülü (M-06, SRS 8.1 #13, ADR 0013).
//!
//! - [`lrc`]: LRC ayrıştırma (saf)
//! - [`api`]: LRCLIB istek adresi ve yanıt sınıflama
//! - [`query`]: oynatıcının verdiği başlık ve sanatçıyı temizleme (saf)
//! - [`cache`]: yerel disk önbelleği
//! - `worker`: istek iş parçacığı (sözler ekrandayken, şarkı başına en fazla iki istek)
//!
//! Modül çalan şarkıyı medya modülünün `Present`/`Withdraw` olaylarından okur, sonucu
//! `Event::Lyrics` ile verir; notch'tan `Command::Lyrics` alır (ADR 0008 eki 2). Ne
//! notch'u ne de medya modülünü çağırır. Servis çökerse medya etkilenmez (M-06): ayrı
//! iş parçacığı, ayrı modül yuvası.
#![forbid(unsafe_code)]

pub mod api;
pub mod cache;
pub mod lrc;
pub mod query;
mod worker;

use std::sync::mpsc::Sender;

use ng_core::{Command, Ctx, Event, LyricsCommand, Module, ModuleError, ModuleId, TrackKey};

pub use worker::Settings;

pub const ID: ModuleId = "lyrics";
/// Şarkıyı sunan modül.
const MEDIA: ModuleId = "media";

pub struct LyricsModule {
    settings: Settings,
    tx: Option<Sender<worker::Msg>>,
    /// Son gönderilen şarkı ve süresi (saniye): medya modülü sık `Present` gönderir;
    /// yalnızca değişiklik iletilir.
    last: Option<(TrackKey, u64)>,
}

impl LyricsModule {
    pub fn new() -> Self {
        Self::with_settings(Settings::product())
    }

    pub fn with_settings(settings: Settings) -> Self {
        Self {
            settings,
            tx: None,
            last: None,
        }
    }

    fn send(&self, m: worker::Msg) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(m);
        }
    }
}

impl Default for LyricsModule {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for LyricsModule {
    fn id(&self) -> ModuleId {
        ID
    }

    fn start(&mut self, ctx: &mut Ctx<'_>) -> Result<(), ModuleError> {
        let tx = worker::spawn(ctx.events.clone(), self.settings.clone())
            .ok_or(ModuleError::new("lyrics_thread_failed"))?;
        self.tx = Some(tx);
        Ok(())
    }

    fn on_event(&mut self, ev: &Event, _ctx: &mut Ctx<'_>) {
        match ev {
            Event::Present { module, view, .. } if *module == MEDIA => {
                let Some(key) = TrackKey::of_view(view) else {
                    if self.last.take().is_some() {
                        self.send(worker::Msg::Track(None));
                    }
                    return;
                };
                let duration = view.progress.map(|p| p.duration).filter(|d| !d.is_zero());
                let marker = (key, duration.map_or(0, |d| d.as_secs()));
                if self.last == Some(marker) {
                    return;
                }
                self.last = Some(marker);
                let m = view.media().map(|m| (m.artist.clone(), m.album.clone()));
                let (artist, album) = m.unwrap_or_default();
                self.send(worker::Msg::Track(Some(worker::Song {
                    key,
                    track: api::Track {
                        title: view.primary.clone(),
                        artist,
                        album,
                        duration,
                    },
                })));
            }
            Event::Withdraw { module } if *module == MEDIA => {
                self.last = None;
                self.send(worker::Msg::Track(None));
            }
            Event::Command {
                module,
                command: Command::Lyrics(c),
            } if *module == ID => self.send(match c {
                LyricsCommand::Want(v) => worker::Msg::Want(*v),
                LyricsCommand::Retry => worker::Msg::Retry,
            }),
            _ => {}
        }
    }

    /// Durma mesajı gönderilir ama beklenmez: süren bir istek (en fazla zaman aşımı
    /// kadar) uygulamanın kapanmasını geciktirmesin.
    fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(worker::Msg::Stop);
        }
    }
}

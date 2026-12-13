// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Spike 07 — SMTC (GlobalSystemMediaTransportControlsSessionManager): oturumlar, kapak,
//! olay güdümlü medya bilgisi (M-01, M-02, M-05).
//!
//! Gizlilik: şarkı adı / sanatçı / albüm YAZDIRILMAZ. Yalnızca uygulama kimliği
//! (SourceAppUserModelId), alanların dolu olup olmadığı, olay sayıları ve kapak çözme
//! süresi/boyutu raporlanır.
//!
//! Kullanım: `spike-07-smtc [--secs N] [--toggle]`
//!   --secs N   N saniye olayları dinle (varsayılan 60)
//!   --toggle   (M-02) dinleme sonunda geçerli oturumda oynat/duraklat'ı iki kez çağır
//!              (önceki duruma döner)

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ng_platform::process::Process;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, IStream,
};
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;

type Log = Arc<Mutex<Vec<(f64, String)>>>;

fn now(t0: Instant) -> f64 {
    t0.elapsed().as_secs_f64()
}

fn app_of(s: &Session) -> String {
    s.SourceAppUserModelId()
        .map(|h| h.to_string())
        .unwrap_or_else(|_| "?".into())
}

/// Kapağı WIC ile 32bpp PBGRA'ya çözer (D2D'ye verilecek biçim). (genişlik, yükseklik, ms)
fn decode_cover(s: &Session) -> windows::core::Result<Option<(u32, u32, f64)>> {
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let Ok(thumb) = props.Thumbnail() else {
        return Ok(None);
    };
    let t = Instant::now();
    let stream = thumb.OpenReadAsync()?.join()?;
    // SAFETY: WIC fabrikası ve akış yerel; piksel tamponu boyutu WIC'in verdiği ölçüden.
    unsafe {
        let istream: IStream = CreateStreamOverRandomAccessStream(&stream)?;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let dec = wic.CreateDecoderFromStream(
            &istream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = dec.GetFrame(0)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h)?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok(Some((w, h, t.elapsed().as_secs_f64() * 1e3)))
    }
}

fn describe(s: &Session, t0: Instant, log: &Log) {
    let app = app_of(s);
    let props = s.TryGetMediaPropertiesAsync().and_then(|op| op.join());
    let (has_title, has_artist, has_album) = match &props {
        Ok(p) => (
            p.Title().map(|v| !v.is_empty()).unwrap_or(false),
            p.Artist().map(|v| !v.is_empty()).unwrap_or(false),
            p.AlbumTitle().map(|v| !v.is_empty()).unwrap_or(false),
        ),
        Err(_) => (false, false, false),
    };
    let status = s
        .GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .map(|st| format!("{st:?}"))
        .unwrap_or_default();
    let cover = match decode_cover(s) {
        Ok(Some((w, h, ms))) => format!("kapak {w}×{h}, çözme {ms:.1} ms"),
        Ok(None) => "kapak yok".into(),
        Err(e) => format!("kapak hatası 0x{:08X}", e.code().0 as u32),
    };
    let line = format!(
        "oturum {app}: başlık={has_title} sanatçı={has_artist} albüm={has_album} durum={status} {cover}"
    );
    eprintln!("[{:7.3}s] {line}", now(t0));
    log.lock().expect("log").push((now(t0), line));
}

fn subscribe(s: &Session, t0: Instant, log: &Log) -> windows::core::Result<()> {
    let app = app_of(s);
    let rec = |kind: &'static str| {
        let l = Arc::clone(log);
        let a = app.clone();
        move || {
            l.lock()
                .expect("log")
                .push((now(t0), format!("{kind} {a}")))
        }
    };
    let f = rec("MediaPropertiesChanged");
    s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        f();
        Ok(())
    }))?;
    let f = rec("PlaybackInfoChanged");
    s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        f();
        Ok(())
    }))?;
    let f = rec("TimelinePropertiesChanged");
    s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        f();
        Ok(())
    }))?;
    Ok(())
}

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let secs: u64 = args
        .iter()
        .position(|a| a == "--secs")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let toggle = args.iter().any(|a| a == "--toggle");
    // SAFETY: Süreç ömrü boyunca MTA.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let t0 = Instant::now();
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let me = Process::current();
    let m0 = me.sample()?;

    let mgr = Manager::RequestAsync()?.join()?;
    eprintln!("[{:7.3}s] SMTC yöneticisi hazır", now(t0));
    let sessions = mgr.GetSessions()?;
    eprintln!("[{:7.3}s] oturum sayısı: {}", now(t0), sessions.Size()?);
    for s in &sessions {
        describe(&s, t0, &log);
        subscribe(&s, t0, &log)?;
    }
    if let Ok(cur) = mgr.GetCurrentSession() {
        eprintln!("[{:7.3}s] geçerli oturum: {}", now(t0), app_of(&cur));
    }
    {
        let l = Arc::clone(&log);
        mgr.SessionsChanged(&TypedEventHandler::new(
            move |m: windows::core::Ref<Manager>, _| {
                let n = m
                    .as_ref()
                    .and_then(|m| m.GetSessions().ok())
                    .and_then(|v| v.Size().ok());
                l.lock()
                    .expect("log")
                    .push((now(t0), format!("SessionsChanged → {n:?} oturum")));
                Ok(())
            },
        ))?;
        let l = Arc::clone(&log);
        mgr.CurrentSessionChanged(&TypedEventHandler::new(
            move |m: windows::core::Ref<Manager>, _| {
                let app = m
                    .as_ref()
                    .and_then(|m| m.GetCurrentSession().ok())
                    .map(|s| app_of(&s))
                    .unwrap_or_else(|| "yok".into());
                l.lock()
                    .expect("log")
                    .push((now(t0), format!("CurrentSessionChanged → {app}")));
                Ok(())
            },
        ))?;
    }
    let m1 = me.sample()?;
    eprintln!(
        "[{:7.3}s] {secs} s dinleniyor (oynat/duraklat/sonraki/oynatıcı değiştir)...",
        now(t0)
    );
    let c0 = me.sample()?;
    std::thread::sleep(Duration::from_secs(secs));
    let c1 = me.sample()?;

    if toggle {
        if let Ok(cur) = mgr.GetCurrentSession() {
            let a = cur.TryTogglePlayPauseAsync()?.join()?;
            std::thread::sleep(Duration::from_millis(1500));
            let b = cur.TryTogglePlayPauseAsync()?.join()?;
            eprintln!("[{:7.3}s] M-02 oynat/duraklat ×2: {a} / {b}", now(t0));
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    let log = log.lock().expect("log");
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for (_, l) in log.iter() {
        let key = l.split(' ').next().unwrap_or("").to_string();
        *counts.entry(key).or_default() += 1;
    }
    println!("| Olay | Sayı |");
    println!("| --- | --- |");
    for (k, n) in &counts {
        println!("| {k} | {n} |");
    }
    let mb = |x: u64| x as f64 / 1048576.0;
    println!();
    println!(
        "- SMTC + kapak çözme sonrası private WS: {:.2} → {:.2} MB (commit {:.2} → {:.2} MB)",
        mb(m0.private_working_set),
        mb(m1.private_working_set),
        mb(m0.private_bytes),
        mb(m1.private_bytes)
    );
    println!(
        "- Dinleme sırasında CPU zamanı {:.3} s / {secs} s, {:.0} döngü/s",
        (c1.cpu_100ns - c0.cpu_100ns) as f64 / 1e7,
        (c1.cycles - c0.cycles) as f64 / secs as f64
    );
    let timeline: Vec<f64> = log
        .iter()
        .filter(|(_, l)| l.starts_with("TimelinePropertiesChanged"))
        .map(|(t, _)| *t)
        .collect();
    if timeline.len() > 1 {
        let gaps: Vec<f64> = timeline.windows(2).map(|w| w[1] - w[0]).collect();
        let avg = gaps.iter().sum::<f64>() / gaps.len() as f64;
        println!("- TimelinePropertiesChanged ortalama aralık: {avg:.2} s");
    }
    Ok(())
}

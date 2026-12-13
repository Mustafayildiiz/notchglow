// SPDX-License-Identifier: LicenseRef-NotchGlow
//! SMTC'den bağımsız medya modeli: oturum anlık görüntüleri, gösterilecek oturumun
//! seçimi (M-05), yerel ilerleme (M-04, spike 07) ve `ViewState`'e çeviri (ADR 0008).
//! Saf kod; iş parçacığı ve WinRT çağrıları `worker` içindedir.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use ng_core::{Detail, ImageHandle, MediaDetail, PlayStatus, Progress, SessionItem, ViewState};

/// Notch'taki ikon kimliği.
pub const ICON: &str = "media";

/// Oynatıcının bildirdiği kontrol yetenekleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Caps {
    pub prev: bool,
    pub next: bool,
    pub toggle: bool,
    pub seek: bool,
}

/// Zaman çizelgesi: `position`, `updated_ago` önce okunmuş konumdur (SMTC
/// `LastUpdatedTime`). Oynatıcılar seyrek bildirir (~19 s, spike 07); konum yerelde
/// ilerletilir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeline {
    pub position: Duration,
    /// Parça süresi (`EndTime - StartTime`).
    pub duration: Duration,
    pub updated_ago: Duration,
}

/// Bir SMTC oturumunun okunmuş hali. Metinler veridir; log'a yazılmaz.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    /// Seçici satırının ikonu (iş parçacığı doldurur; bkz. `SessionItem::icon`).
    pub icon: Option<ImageHandle>,
    /// Modülün verdiği kimlik (oturum nesnesinin kimliğinden; AUMID'den değil).
    pub key: u64,
    /// Oynatıcının görünen adı; bilinmiyorsa boş (notch i18n yer tutucusunu çizer).
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: PlayStatus,
    /// Oynatma hızı (SMTC vermezse 1).
    pub rate: f64,
    pub timeline: Option<Timeline>,
    pub caps: Caps,
}

impl Snapshot {
    /// Notch'ta gösterilmeye değer mi: başlığı var ya da çalıyor/duraklatılmış.
    pub fn presentable(&self) -> bool {
        !self.title.is_empty() || self.status != PlayStatus::Stopped
    }

    /// Kapağın yeniden okunması gerekip gerekmediğini anlamak için meta veri özeti.
    pub fn meta_key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (self.key, &self.title, &self.artist, &self.album).hash(&mut h);
        h.finish()
    }
}

/// Gösterilecek oturum (M-05):
/// 1. kullanıcının seçtiği oturum hâlâ varsa o,
/// 2. yoksa sistemin geçerli oturumu (`GetCurrentSession`),
/// 3. yoksa ilk çalan, 4. yoksa ilk gösterilebilir oturum.
pub fn choose(sessions: &[Snapshot], current: Option<u64>, pick: Option<u64>) -> Option<usize> {
    let find = |key: Option<u64>| {
        key.and_then(|k| sessions.iter().position(|s| s.key == k && s.presentable()))
    };
    find(pick)
        .or_else(|| find(current))
        .or_else(|| {
            sessions
                .iter()
                .position(|s| s.status == PlayStatus::Playing && s.presentable())
        })
        .or_else(|| sessions.iter().position(Snapshot::presentable))
}

/// Zaman çizelgesinden notch'un başlangıç noktası (ADR 0008): çalıyorsa okunduğundan beri
/// geçen süre hızla çarpılıp eklenir; duraklatılmışsa hız 0. Süre bilinmiyorsa `None`.
pub fn progress(t: &Timeline, status: PlayStatus, rate: f64, now: Instant) -> Option<Progress> {
    if t.duration.is_zero() {
        return None;
    }
    let playing = status == PlayStatus::Playing;
    let rate = if playing && rate.is_finite() && rate > 0.0 {
        rate
    } else if playing {
        1.0
    } else {
        0.0
    };
    let pos = t.position.as_secs_f64() + t.updated_ago.as_secs_f64() * rate;
    let pos = pos.clamp(0.0, t.duration.as_secs_f64());
    Some(Progress {
        position: Duration::from_secs_f64(pos),
        at: now,
        duration: t.duration,
        rate: rate as f32,
    })
}

/// Seçilen oturumdan notch görünümü.
pub fn view(
    sessions: &[Snapshot],
    chosen: usize,
    cover: Option<ImageHandle>,
    accent: Option<[f32; 4]>,
    now: Instant,
) -> ViewState {
    let s = &sessions[chosen];
    let items = sessions
        .iter()
        .enumerate()
        .filter(|(_, x)| x.presentable())
        .map(|(i, x)| SessionItem {
            key: x.key,
            app: x.app.clone(),
            title: x.title.clone(),
            playing: x.status == PlayStatus::Playing,
            active: i == chosen,
            icon: x.icon.clone(),
        })
        .collect();
    ViewState {
        icon: ICON,
        primary: s.title.clone(),
        secondary: s.artist.clone(),
        progress: s
            .timeline
            .as_ref()
            .and_then(|t| progress(t, s.status, s.rate, now)),
        accent,
        image: cover,
        live: s.status == PlayStatus::Playing,
        detail: Some(Box::new(Detail::Media(MediaDetail {
            player: s.app.clone(),
            artist: s.artist.clone(),
            album: s.album.clone(),
            status: s.status,
            can_prev: s.caps.prev,
            can_next: s.caps.next,
            can_toggle: s.caps.toggle,
            can_seek: s.caps.seek && s.timeline.is_some_and(|t| !t.duration.is_zero()),
            sessions: items,
        }))),
    }
}

/// Sarmadan sonra oynatıcının eski konumu bildirebildiği süre.
pub const SEEK_HOLD: Duration = Duration::from_secs(3);
/// Bildirilen konum hedefe bu kadar yakınsa sarma işlenmiş sayılır.
const SEEK_SLACK: Duration = Duration::from_millis(1500);

/// Gönderilen sarma. Oynatıcı yeni konumu hemen bildirmez; süre dolana kadar hedefle
/// uyuşmayan bildirimler yerine beklenen konum gösterilir (çubuk eski yerine sıçramasın).
#[derive(Debug, Clone, PartialEq)]
pub struct SeekHold {
    pub key: u64,
    pub title: String,
    pub duration: Duration,
    pub target: Duration,
    pub at: Instant,
}

impl SeekHold {
    pub fn until(&self) -> Instant {
        self.at + SEEK_HOLD
    }

    /// `reported` yerine gösterilecek ilerleme. Parça ya da oturum değiştiyse ve süre
    /// dolduysa bildirilen aynen döner.
    pub fn apply(&self, key: u64, title: &str, reported: Progress, now: Instant) -> Progress {
        if now >= self.until()
            || key != self.key
            || title != self.title
            || reported.duration != self.duration
        {
            return reported;
        }
        let elapsed = now.saturating_duration_since(self.at);
        let pos = reported.position_at(now);
        // Üst sınır oynatma hızından bağımsız: sarmadan sonra duraklatılmış olabilir.
        let fastest = elapsed.mul_f32(reported.rate.max(1.0));
        if pos + SEEK_SLACK >= self.target && pos <= self.target + fastest + SEEK_SLACK {
            return reported;
        }
        let expected = self.target + elapsed.mul_f32(reported.rate.max(0.0));
        Progress {
            position: expected.min(self.duration),
            at: now,
            ..reported
        }
    }
}

/// `GetCurrentSession`'ın döndürdüğü oturumu listedekilerle eşler. Bu çağrı listedeki
/// nesnenin aynısını döndürmez (ölçüm 2026-11-29: `IUnknown` göstericisi farklı), bu yüzden
/// nesne kimliği tutmazsa uygulama kimliğine (AUMID), o da birden çok oturuma çıkıyorsa
/// (aynı tarayıcının sekmeleri) başlığa bakılır. `candidates`: (anahtar, AUMID, başlık).
pub fn match_current(candidates: &[(u64, &str, &str)], aumid: &str, title: &str) -> Option<u64> {
    let same: Vec<&(u64, &str, &str)> = candidates.iter().filter(|c| c.1 == aumid).collect();
    match same.as_slice() {
        [] => None,
        [only] => Some(only.0),
        many => many.iter().find(|c| c.2 == title).map(|c| c.0),
    }
}

/// Uygulama kimliğinden (AUMID) okunabilir ad; `AppInfo` adı veremediğinde kullanılır.
/// - `Spotify.exe` → `Spotify`; yol ise dosya adı.
/// - Paketli uygulama `Yayıncı.Ad_hash!Uygulama` → `Uygulama`'nın son noktalı parçası.
/// - Yalnızca onaltılık karakterlerden oluşan kimlikler (ör. Firefox'un kısayol özeti) ad
///   değildir → boş (notch "bilinmeyen oynatıcı" yazar).
pub fn app_name_from_aumid(aumid: &str) -> String {
    let s = aumid.trim();
    let s = s.rsplit(['\\', '/']).next().unwrap_or(s);
    let s = match s.split_once('!') {
        Some((_, app)) => app.rsplit('.').next().unwrap_or(app),
        None => s,
    };
    let s = s
        .strip_suffix(".exe")
        .or_else(|| s.strip_suffix(".EXE"))
        .unwrap_or(s);
    if s.len() >= 12 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        return String::new();
    }
    s.to_owned()
}

/// Apple Music (Windows) sanatçı alanına "Sanatçı — Albüm" yazar, albüm alanını boş
/// bırakır. Ayrılır: hem sanatçı satırı doğru görünür hem sözler bulunur.
pub fn split_artist_album(artist: String, album: String) -> (String, String) {
    match artist.split_once(" — ") {
        Some((a, b))
            if !a.trim().is_empty() && (album.trim().is_empty() || b.trim() == album.trim()) =>
        {
            (a.trim().to_owned(), b.trim().to_owned())
        }
        _ => (artist, album),
    }
}

/// Kapak baytlarının özeti: aynıysa yeniden çözülmez, aynı `Arc` gönderilir.
pub fn bytes_hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// "Önceki" tuşunun adımı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrevStep {
    /// Başa sar.
    SeekStart,
    /// Önceki parçaya geç (`TrySkipPreviousAsync`).
    Skip,
}

/// Oynatıcılar (Spotify, tarayıcılar) konum ~3 s'yi geçtiyse "önceki"yi başa sarma olarak
/// uygular; kullanıcı önceki şarkıya geçmek istiyor (kullanıcı denemesi 2026-11-29: "geri
/// gitmiyor, gidip geri geliyor"). Konum eşiği aşmışsa önce başa sarılır ya da sarma
/// desteklenmiyorsa iki kez geçilir.
pub fn previous_plan(position: Option<Duration>, can_seek: bool) -> &'static [PrevStep] {
    const RESTART_WINDOW: Duration = Duration::from_millis(2500);
    match position {
        Some(p) if p > RESTART_WINDOW && can_seek => &[PrevStep::SeekStart, PrevStep::Skip],
        Some(p) if p > RESTART_WINDOW => &[PrevStep::Skip, PrevStep::Skip],
        _ => &[PrevStep::Skip],
    }
}

/// Tarayıcı oturumu mu (uygulama kimliğinden). Tarayıcı satırında site ikonu yerine
/// oturumun kendi kapağı gösterilir.
pub fn is_browser(aumid: &str) -> bool {
    const BROWSERS: [&str; 6] = ["edge", "chrome", "firefox", "opera", "brave", "vivaldi"];
    let a = aumid.to_ascii_lowercase();
    BROWSERS.iter().any(|b| a.contains(b))
}

/// Geri çekme ertelemesi: SMTC oturum değişirken (oynat/duraklat, sonraki parça) bir an
/// "uygun oturum yok" verebiliyor. Hemen `Withdraw` gönderilirse açık panel "çalan bir
/// şey yok" boyuna küçülüp geri büyüyor (kullanıcı denemesi 2026-11-29). Boşluk `GRACE`
/// boyunca sürerse geri çekilir; arada oturum dönerse hiçbir şey gönderilmez.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WithdrawGate {
    at: Option<Instant>,
}

impl WithdrawGate {
    pub const GRACE: Duration = Duration::from_millis(1500);

    /// Sunulacak oturum kalmadı. Ertelemenin yeni başladığını döner (log için).
    pub fn empty(&mut self, now: Instant) -> bool {
        if self.at.is_some() {
            return false;
        }
        self.at = Some(now + Self::GRACE);
        true
    }

    /// Oturum yeniden sunulabilir: erteleme iptal.
    pub fn present(&mut self) {
        self.at = None;
    }

    /// Bekleme sonu (iş parçacığı `recv_timeout` ile bu ana kadar bekler).
    pub fn deadline(&self) -> Option<Instant> {
        self.at
    }

    /// Süre doldu mu; dolduysa erteleme biter, çağıran `Withdraw` gönderir.
    pub fn due(&mut self, now: Instant) -> bool {
        match self.at {
            Some(at) if now >= at => {
                self.at = None;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(key: u64, title: &str, status: PlayStatus) -> Snapshot {
        Snapshot {
            key,
            app: "Oynatıcı".into(),
            title: title.into(),
            status,
            rate: 1.0,
            ..Snapshot::default()
        }
    }

    #[test]
    fn apple_music_artist_is_split_from_album() {
        let f = |a: &str, b: &str| split_artist_album(a.into(), b.into());
        let want = ("Ada Kıyı".to_owned(), "Kıyı".to_owned());
        assert_eq!(f("Ada Kıyı — Kıyı", ""), want);
        assert_eq!(f("Ada Kıyı — Kıyı", "Kıyı"), want);
        assert_eq!(f("Ada Kıyı", "Kıyı"), want);
        assert_eq!(f("A — B", "Kıyı"), ("A — B".into(), "Kıyı".into()));
    }

    #[test]
    fn choose_follows_pick_then_current_then_playing() {
        use PlayStatus::*;
        let list = [s(1, "a", Paused), s(2, "b", Playing), s(3, "c", Paused)];
        assert_eq!(choose(&list, Some(3), Some(1)), Some(0), "kullanıcı seçimi");
        assert_eq!(choose(&list, Some(3), None), Some(2), "geçerli oturum");
        assert_eq!(choose(&list, None, None), Some(1), "ilk çalan");
        // Seçilen oturum kapandı: geçerliye döner.
        assert_eq!(choose(&list, Some(3), Some(9)), Some(2));
        let idle = [s(1, "", Stopped), s(2, "x", Paused)];
        assert_eq!(
            choose(&idle, Some(1), None),
            Some(1),
            "boş oturum gösterilmez"
        );
        assert_eq!(choose(&[s(1, "", Stopped)], None, None), None);
        assert_eq!(choose(&[], None, None), None);
    }

    #[test]
    fn progress_is_extrapolated_only_while_playing() {
        let now = Instant::now();
        let t = Timeline {
            position: Duration::from_secs(60),
            duration: Duration::from_secs(200),
            updated_ago: Duration::from_secs(10),
        };
        let p = progress(&t, PlayStatus::Playing, 1.0, now).unwrap();
        assert_eq!(p.position, Duration::from_secs(70));
        assert_eq!((p.rate, p.at), (1.0, now));
        let fast = progress(&t, PlayStatus::Playing, 2.0, now).unwrap();
        assert_eq!(fast.position, Duration::from_secs(80));
        let paused = progress(&t, PlayStatus::Paused, 1.0, now).unwrap();
        assert_eq!(
            (paused.position, paused.rate),
            (Duration::from_secs(60), 0.0)
        );
        // Hız bilinmiyorsa (0/NaN) çalarken 1 kabul edilir.
        let nan = progress(&t, PlayStatus::Playing, f64::NAN, now).unwrap();
        assert_eq!(nan.position, Duration::from_secs(70));
        // Süreyi aşmaz.
        let late = Timeline {
            updated_ago: Duration::from_secs(1000),
            ..t
        };
        let p = progress(&late, PlayStatus::Playing, 1.0, now).unwrap();
        assert_eq!(p.position, Duration::from_secs(200));
        let unknown = Timeline {
            duration: Duration::ZERO,
            ..t
        };
        assert_eq!(progress(&unknown, PlayStatus::Playing, 1.0, now), None);
    }

    #[test]
    fn view_carries_detail_and_marks_active_session() {
        use PlayStatus::*;
        let mut list = vec![s(1, "a", Paused), s(2, "b", Playing), s(3, "", Stopped)];
        list[1].artist = "sanatçı".into();
        list[1].caps = Caps {
            prev: true,
            next: true,
            toggle: true,
            seek: true,
        };
        let v = view(&list, 1, None, Some([1.0, 0.0, 0.0, 1.0]), Instant::now());
        assert_eq!((v.icon, v.primary.as_str(), v.live), (ICON, "b", true));
        assert_eq!(v.secondary, "sanatçı");
        let m = v.media().unwrap();
        assert_eq!(m.status, Playing);
        assert!(m.can_next && m.can_toggle);
        assert!(!m.can_seek, "süre yoksa sarma yok");
        assert_eq!(m.sessions.len(), 2, "boş oturum listede yok");
        assert!(m.sessions[1].active && !m.sessions[0].active);
        assert_eq!(v.accent, Some([1.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn current_session_matches_by_app_then_title() {
        let list = [
            (1, "Spotify.exe", "a"),
            (2, "MSEdge", "video 1"),
            (3, "MSEdge", "video 2"),
        ];
        assert_eq!(
            match_current(&list, "Spotify.exe", "x"),
            Some(1),
            "tek oturumlu uygulama"
        );
        assert_eq!(
            match_current(&list, "MSEdge", "video 2"),
            Some(3),
            "sekmeler başlıkla"
        );
        assert_eq!(
            match_current(&list, "MSEdge", "başka"),
            None,
            "belirsiz: tahmin yok"
        );
        assert_eq!(match_current(&list, "Chrome", "a"), None);
    }

    #[test]
    fn app_names() {
        assert_eq!(app_name_from_aumid("Spotify.exe"), "Spotify");
        assert_eq!(app_name_from_aumid(r"C:\Program Files\Foo\bar.EXE"), "bar");
        assert_eq!(
            app_name_from_aumid("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "ZuneMusic"
        );
        assert_eq!(app_name_from_aumid("MSEdge"), "MSEdge");
        assert_eq!(app_name_from_aumid("308046B0AF4A39CB"), "");
        assert_eq!(app_name_from_aumid(""), "");
    }

    #[test]
    fn meta_key_tracks_track_identity() {
        let a = s(1, "a", PlayStatus::Playing);
        let mut b = a.clone();
        b.status = PlayStatus::Paused;
        assert_eq!(a.meta_key(), b.meta_key(), "durum kapağı değiştirmez");
        b.title = "b".into();
        assert_ne!(a.meta_key(), b.meta_key());
        assert_eq!(bytes_hash(b"x"), bytes_hash(b"x"));
        assert_ne!(bytes_hash(b"x"), bytes_hash(b"y"));
    }

    #[test]
    fn withdraw_waits_for_grace_and_cancels_on_return() {
        let t0 = Instant::now();
        let mut g = WithdrawGate::default();
        assert!(g.empty(t0), "erteleme başladı");
        assert!(!g.empty(t0 + Duration::from_millis(100)), "zaten bekliyor");
        assert_eq!(g.deadline(), Some(t0 + WithdrawGate::GRACE));
        assert!(!g.due(t0 + Duration::from_millis(1000)));
        // Geçici boşluk: oturum döndü, geri çekme yok.
        g.present();
        assert_eq!(g.deadline(), None);
        assert!(!g.due(t0 + Duration::from_secs(5)));
        // Kalıcı boşluk: süre dolunca bir kez.
        assert!(g.empty(t0));
        assert!(g.due(t0 + WithdrawGate::GRACE));
        assert!(!g.due(t0 + WithdrawGate::GRACE * 2), "yalnızca bir kez");
    }

    #[test]
    fn browsers_are_recognised_from_aumid() {
        assert!(is_browser("MSEdge"));
        assert!(is_browser("Chrome"));
        assert!(!is_browser("Spotify.exe"));
        assert!(is_browser("Opera.exe"));
    }

    #[test]
    fn previous_goes_to_previous_track_not_restart() {
        use PrevStep::*;
        let s = Duration::from_secs;
        assert_eq!(
            previous_plan(Some(s(1)), true),
            &[Skip],
            "başta: doğrudan önceki"
        );
        assert_eq!(previous_plan(None, true), &[Skip]);
        assert_eq!(previous_plan(Some(s(42)), true), &[SeekStart, Skip]);
        assert_eq!(previous_plan(Some(s(42)), false), &[Skip, Skip]);
    }

    #[test]
    fn seek_hold_hides_stale_positions() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let report = |pos: u64, at: Instant, rate: f32| Progress {
            position: s(pos),
            at,
            duration: s(200),
            rate,
        };
        let hold = SeekHold {
            key: 1,
            title: "a".into(),
            duration: s(200),
            target: s(120),
            at: t0,
        };
        let now = t0 + Duration::from_millis(300);
        // İleri ve geri sarmada eski konum gizlenir.
        for old in [30, 180] {
            let shown = hold.apply(1, "a", report(old, now, 1.0), now);
            assert_eq!(shown.position, Duration::from_millis(120_300));
        }
        let paused = hold.apply(1, "a", report(30, now, 0.0), now);
        assert_eq!(paused.position, s(120));
        // Hedefi doğrulayan bildirim aynen geçer; sonra gelen eski bildirim yine gizlenir.
        let fresh = report(120, now, 1.0);
        assert_eq!(hold.apply(1, "a", fresh, now), fresh);
        assert_ne!(
            hold.apply(1, "a", report(30, now, 1.0), now).position,
            s(30)
        );
        // Parça ya da oturum değişince ve süre dolunca oynatıcıya uyulur.
        let old = report(30, now, 1.0);
        assert_eq!(hold.apply(1, "b", old, now), old);
        assert_eq!(hold.apply(2, "a", old, now), old);
        assert_eq!(hold.apply(1, "a", old, hold.until()), old);
    }
}

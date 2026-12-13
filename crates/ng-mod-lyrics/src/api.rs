// SPDX-License-Identifier: LicenseRef-NotchGlow
//! LRCLIB istek adresi ve yanıt sınıflama (ADR 0013, SRS 8.1 #13).
//!
//! Önce `GET /api/get`; bulunamazsa bir kez `GET /api/search` (ADR 0013 eki).
//! JSON `Windows.Data.Json` ile okunur (ürün kodunda `serde_json` yok).

use std::time::Duration;

use ng_platform::http::Response;
use windows::Data::Json::{JsonArray, JsonObject, JsonValueType};
use windows::core::HSTRING;

use crate::{lrc, query};

/// Ürün adresi. Testlerde yerel sahte sunucunun adresi verilir.
pub const BASE_URL: &str = "https://lrclib.net";

/// LRCLIB her istemcinin kendini tanıtmasını istiyor (SRS 8.1 #13).
pub fn user_agent() -> String {
    format!(
        "NotchGlow/{} (https://github.com/Mustafayildiiz/notchglow)",
        env!("CARGO_PKG_VERSION")
    )
}

/// İstek için şarkı bilgisi. Veridir; log'a yazılmaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Saniye; LRCLIB 1–3600 aralığını kabul ediyor, dışındaysa gönderilmez.
    pub duration: Option<Duration>,
}

impl Track {
    /// İstenebilir mi: LRCLIB başlık ve sanatçıyı zorunlu tutuyor.
    pub fn requestable(&self) -> bool {
        !self.title.trim().is_empty() && !self.artist.trim().is_empty()
    }

    /// Önbellek anahtarı: oturumdan bağımsız, büyük/küçük harf ve boşluk duyarsız.
    pub fn cache_key(&self) -> u64 {
        let norm = |s: &str| s.trim().to_lowercase();
        ng_core::TrackKey::of(
            0,
            &norm(&self.title),
            &norm(&self.artist),
            &norm(&self.album),
        )
        .0
    }

    /// `base` + `/api/get?...`. Değerler yüzde kodlanır; albüm boşsa gönderilmez.
    pub fn url(&self, base: &str) -> String {
        let mut u = format!(
            "{base}/api/get?track_name={}&artist_name={}",
            encode(self.title.trim()),
            encode(self.artist.trim())
        );
        if !self.album.trim().is_empty() {
            u.push_str("&album_name=");
            u.push_str(&encode(self.album.trim()));
        }
        if let Some(d) = self.duration {
            let secs = d.as_secs_f64().round() as u64;
            if (1..=3600).contains(&secs) {
                u.push_str(&format!("&duration={secs}"));
            }
        }
        u
    }

    /// `base` + `/api/search?...`: çekirdek başlık ve ilk sanatçıyla.
    pub fn search_url(&self, base: &str) -> String {
        format!(
            "{base}/api/search?track_name={}&artist_name={}",
            encode(&query::core_title(&self.title)),
            encode(query::lead_artist(&self.artist))
        )
    }
}

/// RFC 3986 yüzde kodlama: ayrılmamış karakterler (`A-Z a-z 0-9 - _ . ~`) dışındaki
/// her UTF-8 baytı `%XX` olur.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Bir yanıtın anlamı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// Zaman damgalı LRC metni (ham; önbelleğe böyle yazılır).
    Synced(String),
    Plain(String),
    Instrumental,
    NotFound,
    /// 429 / 503: servis yavaşlamamızı istiyor (`Retry-After`, varsa).
    Busy(Option<Duration>),
    /// Beklenmeyen durum kodu ya da okunamayan gövde.
    Failed,
}

pub fn classify(resp: &Response) -> Fetched {
    match resp.status {
        200 => parse_record(resp),
        404 => Fetched::NotFound,
        429 | 503 => Fetched::Busy(resp.retry_after),
        _ => Fetched::Failed,
    }
}

/// JSON gövdesi. Bozuk parametrede LRCLIB düz metin döner; JSON olmayan gövde okunmaz.
fn json_text(resp: &Response) -> Option<HSTRING> {
    if !resp.content_type.to_ascii_lowercase().contains("json") {
        return None;
    }
    std::str::from_utf8(&resp.body).ok().map(HSTRING::from)
}

/// Bir LRCLIB kaydı.
#[derive(Debug, Clone, Default, PartialEq)]
struct Record {
    title: String,
    artist: String,
    duration: f64,
    instrumental: bool,
    synced: Option<String>,
    plain: Option<String>,
}

impl Record {
    fn read(obj: &JsonObject) -> Self {
        let value = |name: &str, kind: JsonValueType| {
            obj.GetNamedValue(&HSTRING::from(name))
                .ok()
                .filter(|v| v.ValueType().ok() == Some(kind))
        };
        let string = |name: &str| -> Option<String> {
            let s = value(name, JsonValueType::String)?
                .GetString()
                .ok()?
                .to_string_lossy();
            (!s.trim().is_empty()).then_some(s)
        };
        Self {
            title: string("trackName").unwrap_or_default(),
            artist: string("artistName").unwrap_or_default(),
            duration: value("duration", JsonValueType::Number)
                .and_then(|v| v.GetNumber().ok())
                .unwrap_or(0.0),
            instrumental: value("instrumental", JsonValueType::Boolean)
                .and_then(|v| v.GetBoolean().ok())
                .unwrap_or(false),
            synced: string("syncedLyrics").filter(|s| !lrc::parse(s).is_empty()),
            plain: string("plainLyrics").filter(|p| !lrc::plain_lines(p).is_empty()),
        }
    }

    fn is_song(&self, t: &Track) -> bool {
        let want = query::fold(&query::core_title(&t.title));
        // Bazı kayıtların başlığında sanatçı da var ("Sanatçı - Şarkı"): aynı temizlik.
        let own = query::clean(&Track {
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: String::new(),
            duration: None,
        });
        !want.is_empty()
            && [&self.title, &own.title]
                .iter()
                .any(|s| query::fold(&query::core_title(s)) == want)
            && query::same_artist(&self.artist, &t.artist)
    }
}

fn parse_record(resp: &Response) -> Fetched {
    let Some(obj) = json_text(resp).and_then(|t| JsonObject::Parse(&t).ok()) else {
        return Fetched::Failed;
    };
    let rec = Record::read(&obj);
    match (rec.synced, rec.plain) {
        (Some(s), _) => Fetched::Synced(s),
        (None, Some(p)) => Fetched::Plain(p),
        _ if rec.instrumental => Fetched::Instrumental,
        _ => Fetched::NotFound,
    }
}

/// Süre farkı bunu aşarsa zaman damgaları kaymış olur (klip girişi, farklı kurgu).
const SYNC_TOLERANCE: f64 = 5.0;

/// `/api/search` yanıtı: aynı şarkının süresi en yakın senkron kaydı; süresi tutan senkron
/// kayıt yoksa düz metin.
pub fn classify_search(resp: &Response, track: &Track) -> Fetched {
    if resp.status != 200 {
        return classify(resp);
    }
    let Some(list) = json_text(resp).and_then(|t| JsonArray::Parse(&t).ok()) else {
        return Fetched::Failed;
    };
    let records = (0..list.Size().unwrap_or(0))
        .filter_map(|i| list.GetObjectAt(i).ok())
        .map(|o| Record::read(&o))
        .filter(|r| r.is_song(track))
        .collect();
    pick(records, track)
}

fn pick(mut records: Vec<Record>, track: &Track) -> Fetched {
    let off = |r: &Record| {
        track
            .duration
            .map_or(0.0, |d| (r.duration - d.as_secs_f64()).abs())
    };
    // Kararlı sıralama: eşitlikte LRCLIB'in sırası korunur.
    records.sort_by(|a, b| off(a).total_cmp(&off(b)));
    if let Some(s) = records
        .iter()
        .filter(|r| off(r) <= SYNC_TOLERANCE)
        .find_map(|r| r.synced.clone())
    {
        return Fetched::Synced(s);
    }
    if let Some(p) = records.iter().find_map(|r| r.plain.clone()) {
        return Fetched::Plain(p);
    }
    if records.first().is_some_and(|r| r.instrumental) {
        Fetched::Instrumental
    } else {
        Fetched::NotFound
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ng_platform::com::MtaGuard;

    fn track(album: &str, secs: Option<u64>) -> Track {
        Track {
            title: "Gece Treni".into(),
            artist: "Ada Kıyı & Dostlar".into(),
            album: album.into(),
            duration: secs.map(Duration::from_secs),
        }
    }

    #[test]
    fn encodes_reserved_and_turkish_characters() {
        assert_eq!(encode("a-z_0.9~"), "a-z_0.9~");
        assert_eq!(encode("a b+c&d=e/f?"), "a%20b%2Bc%26d%3De%2Ff%3F");
        assert_eq!(encode("ışık"), "%C4%B1%C5%9F%C4%B1k");
    }

    #[test]
    fn builds_get_url() {
        assert_eq!(
            track("", Some(225)).url("https://lrclib.net"),
            "https://lrclib.net/api/get?track_name=Gece%20Treni\
             &artist_name=Ada%20K%C4%B1y%C4%B1%20%26%20Dostlar&duration=225"
        );
        let u = track("Kıyı", Some(0)).url("http://x");
        assert!(u.ends_with("&album_name=K%C4%B1y%C4%B1"), "{u}");
        assert!(!track("", Some(4000)).url("http://x").contains("duration"));
        assert!(!track("", None).url("http://x").contains("duration"));
    }

    #[test]
    fn requestable_needs_title_and_artist() {
        assert!(track("", None).requestable());
        let mut t = track("", None);
        t.artist = "  ".into();
        assert!(!t.requestable());
    }

    #[test]
    fn cache_key_ignores_case_and_outer_spaces() {
        let mut b = track("", None);
        b.title = " gece treni ".into();
        b.duration = Some(Duration::from_secs(9));
        assert_eq!(track("", None).cache_key(), b.cache_key());
        assert_ne!(
            track("", None).cache_key(),
            track("Albüm", None).cache_key()
        );
    }

    fn json(status: u16, body: &str) -> Response {
        Response {
            status,
            content_type: "application/json; charset=utf-8".into(),
            retry_after: None,
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn classifies_records() {
        let _mta = MtaGuard::enter();
        let synced = r#"{"id":1,"instrumental":false,"plainLyrics":"a\nb","syncedLyrics":"[00:01.00] a\n[00:02.00] b"}"#;
        assert_eq!(
            classify(&json(200, synced)),
            Fetched::Synced("[00:01.00] a\n[00:02.00] b".into())
        );
        let plain = r#"{"instrumental":false,"plainLyrics":"a\nb","syncedLyrics":null}"#;
        assert_eq!(classify(&json(200, plain)), Fetched::Plain("a\nb".into()));
        // Zaman damgası çözülemeyen senkron metin düz metne düşer.
        let broken = r#"{"plainLyrics":"a","syncedLyrics":"zaman yok"}"#;
        assert_eq!(classify(&json(200, broken)), Fetched::Plain("a".into()));
        let instr = r#"{"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#;
        assert_eq!(classify(&json(200, instr)), Fetched::Instrumental);
        let empty = r#"{"instrumental":false,"plainLyrics":"","syncedLyrics":null}"#;
        assert_eq!(classify(&json(200, empty)), Fetched::NotFound);
    }

    #[test]
    fn classifies_errors() {
        let _mta = MtaGuard::enter();
        assert_eq!(classify(&json(404, "{}")), Fetched::NotFound);
        let mut busy = json(429, "{}");
        busy.retry_after = Some(Duration::from_secs(12));
        assert_eq!(
            classify(&busy),
            Fetched::Busy(Some(Duration::from_secs(12)))
        );
        assert_eq!(classify(&json(503, "")), Fetched::Busy(None));
        assert_eq!(classify(&json(500, "{}")), Fetched::Failed);
        assert_eq!(classify(&json(200, "{bozuk")), Fetched::Failed);
        let text = Response {
            content_type: "text/plain".into(),
            ..json(200, "Failed to deserialize query string")
        };
        assert_eq!(classify(&text), Fetched::Failed);
    }

    #[test]
    fn search_prefers_matching_duration() {
        let _mta = MtaGuard::enter();
        let body = r#"[
            {"trackName":"Başka Şarkı","artistName":"Ada Kıyı","duration":225,"syncedLyrics":"[00:01.00] yanlış"},
            {"trackName":"Gece Treni","artistName":"Deniz","duration":225,"syncedLyrics":"[00:01.00] yanlış"},
            {"trackName":"Ada Kıyı - Gece Treni","artistName":"Ada Kıyı","duration":290,"syncedLyrics":"[00:09.00] klip","plainLyrics":"düz"},
            {"trackName":"Gece Treni (Remastered)","artistName":"Ada Kıyı","duration":226.4,"syncedLyrics":"[00:01.00] albüm","plainLyrics":"düz"}
        ]"#;
        let resp = json(200, body);
        let at = |s: Option<u64>| classify_search(&resp, &track("", s));
        assert_eq!(at(Some(225)), Fetched::Synced("[00:01.00] albüm".into()));
        assert_eq!(at(Some(291)), Fetched::Synced("[00:09.00] klip".into()));
        // Süresi tutan senkron kayıt yok: yanlış zamanla akmasın, düz metin.
        assert_eq!(at(Some(250)), Fetched::Plain("düz".into()));
        assert_eq!(at(None), Fetched::Synced("[00:09.00] klip".into()));
        assert_eq!(
            classify_search(&json(200, "[]"), &track("", None)),
            Fetched::NotFound
        );
        assert_eq!(
            classify_search(&json(200, "{}"), &track("", None)),
            Fetched::Failed
        );
        assert_eq!(
            classify_search(&json(429, ""), &track("", None)),
            Fetched::Busy(None)
        );
    }
}

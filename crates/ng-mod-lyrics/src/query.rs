// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Oynatıcıların verdiği şarkı bilgisini LRCLIB'in beklediği biçime çevirir (ADR 0013 eki).
//!
//! Spotify başlık, sanatçı ve albümü ayrı ve temiz verir. Tarayıcılar ise video başlığını
//! ve kanal adını verir: "Ada Kıyı - Gece Treni (Official Video)" / "AdaKiyiVEVO". Bunlar
//! olduğu gibi sorulunca LRCLIB 404 döner.
//!
//! Saf fonksiyonlar; ağ yok.

use crate::api::Track;

/// Parantez içinde geçerse parçanın tamamı atılan ekler (yalnızca yayın biçimi; "live",
/// "remix" gibi farklı kayıt anlatanlar burada yok).
const NOISE: &[&str] = &[
    "official",
    "video",
    "videoclip",
    "audio",
    "lyric",
    "lyrics",
    "visualizer",
    "visualiser",
    "mv",
    "hd",
    "hq",
    "4k",
    "klip",
    "klibi",
    "resmi",
    "sozleri",
];
/// Arama için ayrıca atılan ekler: aynı kaydın başka baskısı ya da konuk sanatçı.
const EDITION: &[&str] = &[
    "feat",
    "ft",
    "featuring",
    "with",
    "remaster",
    "remastered",
    "deluxe",
    "explicit",
    "bonus",
    "mono",
    "stereo",
];
/// " - " sonrasında geçerse orası şarkı adı değil sürüm bilgisidir.
const VERSION: &[&str] = &[
    "remaster",
    "remastered",
    "live",
    "remix",
    "mix",
    "version",
    "edit",
    "acoustic",
    "akustik",
    "canli",
    "demo",
    "instrumental",
    "bonus",
    "mono",
    "stereo",
];

/// Karşılaştırma biçimi: küçük harf, aksansız, yalnızca harf ve rakam.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .map(|c| match c {
            'ı' | 'í' | 'ì' | 'î' | 'ï' => 'i',
            'ş' | 'ś' | 'š' => 's',
            'ğ' => 'g',
            'ç' | 'ć' | 'č' => 'c',
            'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' => 'o',
            'ü' | 'ú' | 'ù' | 'û' => 'u',
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ñ' | 'ń' => 'n',
            'ý' => 'y',
            'ž' | 'ź' | 'ż' => 'z',
            c => c,
        })
        .collect()
}

fn has_word(s: &str, words: &[&str]) -> bool {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|w| words.contains(&fold(w).as_str()))
}

/// `words`'ten birini içeren parantez ve köşeli parantezleri atar.
fn drop_brackets(s: &str, words: &[&str]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(len) = rest[open..].find(close) else {
            break;
        };
        let end = open + len + 1;
        out.push_str(&rest[..open]);
        if !has_word(&rest[open..end], words) {
            out.push_str(&rest[open..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.is_empty() {
        s.trim().to_owned()
    } else {
        joined
    }
}

/// Kanal adından sanatçı: "Ada Kıyı - Topic" ve "AdaKiyiVEVO" ekleri atılır.
fn artist_name(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_suffix(" - Topic").unwrap_or(s);
    let s = s
        .strip_suffix("VEVO")
        .or_else(|| s.strip_suffix("Vevo"))
        .unwrap_or(s);
    s.trim().to_owned()
}

fn split_dash(s: &str) -> Option<(&str, &str)> {
    [" - ", " – ", " — "]
        .iter()
        .filter_map(|d| s.find(d).map(|i| (i, d.len())))
        .min()
        .map(|(i, n)| (s[..i].trim(), s[i + n..].trim()))
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
}

/// İki sanatçı adı aynı kişiyi mi anlatıyor (biri ötekini içerebilir: "A & B", "AVEVO").
pub fn same_artist(a: &str, b: &str) -> bool {
    let (a, b) = (fold(a), fold(b));
    let short = a.chars().count().min(b.chars().count());
    a == b && !a.is_empty() || short >= 3 && (a.contains(&b) || b.contains(&a))
}

/// `/api/get` için temiz bilgi.
pub fn clean(t: &Track) -> Track {
    let mut title = drop_brackets(&t.title, NOISE);
    let mut artist = artist_name(&t.artist);
    // Albüm veren oynatıcılar başlığı da temiz verir: "Şarkı - Live" bölünmez.
    if t.album.trim().is_empty() {
        if let Some(i) = title.find(" | ") {
            title.truncate(i);
        }
        let parts = split_dash(&title).map(|(a, b)| (a.to_owned(), b.to_owned()));
        if let Some((left, right)) = parts {
            if same_artist(&left, &artist) {
                // Kanal adı bitişik yazılmış olabilir; başlıktaki yazım daha doğru.
                (artist, title) = (left, right);
            } else if same_artist(&right, &artist) {
                (artist, title) = (right, left);
            } else if !has_word(&right, VERSION) {
                // Kanal bir plak şirketi ya da kullanıcı: sanatçı başlıkta yazıyor.
                (artist, title) = (left, right);
            }
        }
    }
    Track {
        title: title.trim().trim_matches('"').trim().to_owned(),
        artist,
        album: album_name(&t.album),
        duration: t.duration,
    }
}

/// Apple Music tekli ve EP albümlerine ek koyar ("… - Single"); LRCLIB kaydında yoktur.
fn album_name(s: &str) -> String {
    let s = s.trim();
    s.strip_suffix(" - Single")
        .or_else(|| s.strip_suffix(" - EP"))
        .unwrap_or(s)
        .to_owned()
}

/// Arama ve eşleştirme için çekirdek başlık: konuk sanatçı ve baskı bilgisi de atılır.
pub fn core_title(title: &str) -> String {
    let t = drop_brackets(title, EDITION);
    let t = match split_dash(&t) {
        Some((a, b)) if has_word(b, EDITION) => a.to_owned(),
        _ => t,
    };
    // Parantezsiz "feat. X" / "ft. X".
    let low = t.to_lowercase();
    let cut = [" feat. ", " ft. ", " featuring "]
        .iter()
        .filter_map(|m| low.find(m))
        .min()
        .filter(|&i| t.is_char_boundary(i));
    match cut {
        Some(i) => t[..i].trim().to_owned(),
        None => t,
    }
}

/// Birden çok sanatçıdan ilki ("A, B & C" → "A").
pub fn lead_artist(artist: &str) -> &str {
    let end = [", ", " & ", " feat. ", " ft. ", " x "]
        .iter()
        .filter_map(|d| artist.find(d))
        .min()
        .unwrap_or(artist.len());
    artist[..end].trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str, album: &str) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            duration: None,
        }
    }

    fn cleaned(title: &str, artist: &str, album: &str) -> (String, String) {
        let t = clean(&track(title, artist, album));
        (t.title, t.artist)
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn video_titles_become_songs() {
        let want = pair("Gece Treni", "Ada Kıyı");
        for (title, channel) in [
            ("Ada Kıyı - Gece Treni (Official Video)", "AdaKiyiVEVO"),
            ("Ada Kıyı - Gece Treni [Official Music Video]", "Ada Kıyı"),
            ("Ada Kıyı – Gece Treni (Lyrics) [4K]", "Söz Kanalı"),
            ("Gece Treni - Ada Kıyı", "Ada Kıyı"),
            ("Gece Treni", "Ada Kıyı - Topic"),
            ("Ada Kıyı - Gece Treni | Resmi Klip", "Plak Şirketi"),
            ("Ada Kıyı - Gece Treni", ""),
        ] {
            assert_eq!(cleaned(title, channel, ""), want, "{title} / {channel}");
        }
    }

    #[test]
    fn clean_players_are_left_alone() {
        for title in [
            "Gece Treni - Live at Kıyı",
            "Gece Treni - Yol - Dönüş",
            "Gece Treni (feat. Deniz)",
            "(Sabaha Kadar) Gece Treni",
        ] {
            assert_eq!(cleaned(title, "Ada Kıyı", "Kıyı"), pair(title, "Ada Kıyı"));
        }
        // Albümsüz de olsa sürüm bilgisi şarkı adı sanılmaz.
        assert_eq!(
            cleaned("Gece Treni - Akustik", "Ada Kıyı", ""),
            pair("Gece Treni - Akustik", "Ada Kıyı")
        );
        // Başlığın tamamı parantez içindeyse boşaltılmaz.
        assert_eq!(cleaned("(Audio)", "A", "B").0, "(Audio)");
        assert_eq!(clean(&track("a", "b", "Kıyı - Single")).album, "Kıyı");
    }

    #[test]
    fn core_title_drops_guests_and_editions() {
        for t in [
            "Gece Treni (feat. Deniz)",
            "Gece Treni - 2011 Remaster",
            "Gece Treni (Remastered 2011)",
            "Gece Treni ft. Deniz",
            "Gece Treni",
        ] {
            assert_eq!(core_title(t), "Gece Treni", "{t}");
        }
        assert_eq!(core_title("Gece Treni (Live)"), "Gece Treni (Live)");
    }

    #[test]
    fn artists_match_across_spellings() {
        assert!(same_artist("AdaKiyiVEVO", "Ada Kıyı"));
        assert!(same_artist("Ada Kıyı & Deniz", "ada kiyi"));
        assert!(!same_artist("Ada Kıyı", "Deniz"));
        assert!(!same_artist("", "Deniz"));
        assert!(!same_artist("", ""));
        assert_eq!(lead_artist("Ada Kıyı, Deniz & Can"), "Ada Kıyı");
        assert_eq!(lead_artist("Ada Kıyı"), "Ada Kıyı");
    }
}

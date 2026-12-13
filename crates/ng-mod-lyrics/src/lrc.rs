// SPDX-License-Identifier: LicenseRef-NotchGlow
//! LRC ayrıştırma (LRCLIB `syncedLyrics`, ADR 0013).
//!
//! Desteklenenler:
//! - satır başında bir ya da daha fazla zaman damgası: `[mm:ss.xx]`, `[mm:ss.xxx]`,
//!   `[mm:ss]`, `[mm:ss:xx]`
//! - `[offset:±ms]`: pozitif değer sözleri öne alır
//! - üst veri etiketleri (`[ar:]`, `[ti:]` …) yok sayılır
//! - boş metinli satırlar (ara) korunur
//!
//! Sonuç zamana göre sıralıdır; aynı zamandaki satırlar dosyadaki sırasını korur.

use std::time::Duration;

use ng_core::LyricLine;

/// LRC metnini satırlara çevirir. Zaman damgası olmayan satırlar atılır.
pub fn parse(text: &str) -> Vec<LyricLine> {
    let mut offset_ms: i64 = 0;
    let mut stamped: Vec<(i64, String)> = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim_start_matches('\u{feff}').trim();
        let mut times: Vec<i64> = Vec::new();
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(end) = inner.find(']') else { break };
            let tag = &inner[..end];
            rest = &inner[end + 1..];
            if let Some(ms) = timestamp_ms(tag) {
                times.push(ms);
            } else if let Some(v) = tag.strip_prefix("offset:") {
                offset_ms = v.trim().parse().unwrap_or(0);
            }
        }
        let text = rest.trim();
        for t in times {
            stamped.push((t, text.to_owned()));
        }
    }
    let mut lines: Vec<LyricLine> = stamped
        .into_iter()
        .map(|(t, text)| LyricLine {
            at: Duration::from_millis(u64::try_from(t - offset_ms).unwrap_or(0)),
            text,
        })
        .collect();
    lines.sort_by_key(|l| l.at);
    lines
}

/// `mm:ss`, `mm:ss.f…` ya da `mm:ss:ff` → milisaniye.
fn timestamp_ms(tag: &str) -> Option<i64> {
    let (min, rest) = tag.split_once(':')?;
    let min: i64 = digits(min)?;
    let (sec, frac) = match rest.find(['.', ':']) {
        Some(i) => (&rest[..i], Some(&rest[i + 1..])),
        None => (rest, None),
    };
    let sec: i64 = digits(sec)?;
    if sec >= 60 {
        return None;
    }
    let frac_ms = match frac {
        None => 0,
        Some(f) => {
            let v = digits(f)?;
            match f.len() {
                1 => v * 100,
                2 => v * 10,
                3 => v,
                _ => return None,
            }
        }
    };
    Some((min * 60 + sec) * 1000 + frac_ms)
}

fn digits(s: &str) -> Option<i64> {
    if s.is_empty() || s.len() > 4 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// Düz metni satırlara böler; baştaki ve sondaki boş satırlar atılır.
pub fn plain_lines(text: &str) -> Vec<String> {
    let lines: Vec<String> = text.lines().map(|l| l.trim().to_owned()).collect();
    let start = lines
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(start, |i| i + 1);
    lines[start..end].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn parses_common_forms() {
        let l = parse(
            "[ar:Ada Kıyı]\n[ti:Gece Treni]\n\
             [00:12.30] Sokak lambaları tek tek söner\n\
             [00:15.5]Rayların sesi yavaşça gelir\n\
             [00:18.250] Son vagonda bir şarkı kaldı\n\
             [00:21]\n\
             [00:24:10] Pencereden sabah düşer\n\
             metin ama zaman yok\n",
        );
        let got: Vec<(Duration, &str)> = l.iter().map(|x| (x.at, x.text.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (ms(12_300), "Sokak lambaları tek tek söner"),
                (ms(15_500), "Rayların sesi yavaşça gelir"),
                (ms(18_250), "Son vagonda bir şarkı kaldı"),
                (ms(21_000), ""),
                (ms(24_100), "Pencereden sabah düşer"),
            ]
        );
    }

    #[test]
    fn repeated_stamps_and_sorting() {
        let l = parse("[00:30.00][00:10.00] Nakarat\n[00:20.00] Ara\n");
        let got: Vec<(Duration, &str)> = l.iter().map(|x| (x.at, x.text.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (ms(10_000), "Nakarat"),
                (ms(20_000), "Ara"),
                (ms(30_000), "Nakarat")
            ]
        );
    }

    #[test]
    fn offset_shifts_and_clamps() {
        let l = parse("[offset:+500]\n[00:01.00] a\n[00:00.20] b\n");
        assert_eq!(l[0].at, ms(0), "öne alınan satır 0'da kısılır");
        assert_eq!(l[1].at, ms(500));
        let l = parse("[offset:-250]\n[00:01.00] a\n");
        assert_eq!(l[0].at, ms(1250));
    }

    #[test]
    fn rejects_malformed_stamps() {
        for bad in [
            "[0a:10.00] x",
            "[00:75.00] x",
            "[00:10.12345] x",
            "[:10] x",
            "[00:] x",
        ] {
            assert!(parse(bad).is_empty(), "{bad}");
        }
        assert!(parse("").is_empty());
        assert!(parse("\u{feff}[00:01.00] a").len() == 1, "BOM");
    }

    #[test]
    fn plain_trims_outer_blank_lines() {
        assert_eq!(
            plain_lines("\n\n a \n\n b\n\n"),
            vec!["a".to_owned(), String::new(), "b".to_owned()]
        );
        assert!(plain_lines("\n \n").is_empty());
    }
}

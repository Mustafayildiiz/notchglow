// SPDX-License-Identifier: LicenseRef-NotchGlow
//! GitHub sürüm listesi (NF-08: yalnızca `api.github.com` ve `github.com` adresleri; GitHub
//! dosyaları `release-assets.githubusercontent.com` adresine yönlendirir).
//!
//! `releases/latest` kullanılmaz: ön sürümleri vermez (ADR 0016).

use ng_platform::http::Url;
use serde::Deserialize;

use crate::manifest::exe_name;
use crate::version::Version;

/// Sürüm listesi adresi. `per_page` yanıtı sınırlar.
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/Mustafayildiiz/notchglow/releases?per_page=10";
/// Dosya adreslerinin zorunlu başlangıcı.
pub const DOWNLOAD_PREFIX: &str = "https://github.com/Mustafayildiiz/notchglow/releases/download/";

/// Denetlenecek kaynak. Üründe sabittir; `dev` derlemesi yerel sınama sunucusu verebilir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub list_url: String,
    pub download_prefix: String,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            list_url: RELEASES_URL.to_owned(),
            download_prefix: DOWNLOAD_PREFIX.to_owned(),
        }
    }
}

/// İndirilebilecek bir sürüm. `version` etiketten okunur ve imzalı bildirimle doğrulanana
/// kadar yalnızca aday seçmeye yarar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub version: Version,
    pub exe: Url,
    pub signature: Url,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// `current`'tan yeni, exe'si ve imzası olan en yüksek sürüm. Ön sürümler yalnızca çalışan
/// sürüm de ön sürümse ya da `beta` açıksa alınır. İmzasız sürüm yok sayılır: yayın
/// imzalanana kadar güncelleme yoktur, hata da yoktur.
pub fn newest(
    json: &[u8],
    current: &Version,
    beta: bool,
    source: &Source,
) -> Result<Option<Candidate>, &'static str> {
    let releases: Vec<Release> = serde_json::from_slice(json).map_err(|_| "feed_format")?;
    let pre_ok = beta || current.is_prerelease();
    Ok(releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = Version::parse(r.tag_name.strip_prefix('v')?)?;
            if version <= *current || ((r.prerelease || version.is_prerelease()) && !pre_ok) {
                return None;
            }
            let url = |name: &str| {
                r.assets
                    .iter()
                    .find(|a| a.name == name)
                    .map(|a| a.browser_download_url.as_str())
                    .filter(|u| u.starts_with(&source.download_prefix))
                    .and_then(|u| Url::parse(u).ok())
            };
            let exe = url(&exe_name(&version))?;
            let signature = url(&format!("{}.sig", exe_name(&version)))?;
            Some(Candidate {
                version,
                exe,
                signature,
            })
        })
        .max_by(|a, b| a.version.cmp(&b.version)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(v: &str, pre: bool, draft: bool, signed: bool, prefix: &str) -> String {
        let asset =
            |n: String| format!(r#"{{"name":"{n}","browser_download_url":"{prefix}v{v}/{n}"}}"#);
        let name = format!("NotchGlow-{v}-x64.exe");
        let mut assets = vec![asset(name.clone())];
        if signed {
            assets.push(asset(format!("{name}.sig")));
        }
        format!(
            r#"{{"tag_name":"v{v}","draft":{draft},"prerelease":{pre},"assets":[{}]}}"#,
            assets.join(",")
        )
    }

    fn pick(list: &[String], current: &str, beta: bool) -> Option<String> {
        let json = format!("[{}]", list.join(","));
        newest(
            json.as_bytes(),
            &Version::parse(current).unwrap(),
            beta,
            &Source::default(),
        )
        .unwrap()
        .map(|c| c.version.to_string())
    }

    #[test]
    fn picks_the_newest_signed_release_of_the_channel() {
        let p = DOWNLOAD_PREFIX;
        let list = [
            release("0.1.0-alpha.2", true, false, true, p),
            release("0.1.0-alpha.10", true, false, true, p),
            release("0.1.0-alpha.11", true, false, false, p), // imzasız
            release("0.1.0-alpha.12", true, true, true, p),   // taslak
            release("0.1.0-alpha.13", true, false, true, "https://example.com/"),
        ];
        assert_eq!(
            pick(&list, "0.1.0-alpha.1", false).as_deref(),
            Some("0.1.0-alpha.10")
        );
        assert_eq!(pick(&list, "0.1.0-alpha.10", false), None, "aynısı");
        assert_eq!(pick(&list, "0.1.0", false), None, "geriye gidilmez");
        let next = [release("0.2.0-alpha.1", true, false, true, p)];
        assert_eq!(pick(&next, "0.1.0", false), None, "kararlıda beta kapalı");
        assert_eq!(pick(&next, "0.1.0", true).as_deref(), Some("0.2.0-alpha.1"));
        let stable = [release("0.1.0", false, false, true, p)];
        assert_eq!(
            pick(&stable, "0.1.0-alpha.10", false).as_deref(),
            Some("0.1.0")
        );
    }

    #[test]
    fn bad_json_is_an_error() {
        let v = Version::parse("0.1.0").unwrap();
        assert!(newest(b"{\"message\":\"x\"}", &v, false, &Source::default()).is_err());
    }
}

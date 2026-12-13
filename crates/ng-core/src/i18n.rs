// SPDX-License-Identifier: LicenseRef-NotchGlow
//! Arayüz metinleri (NF-10, S-03). Bütün metinler `i18n/tr.ftl` ve `i18n/en.ftl`
//! dosyalarından gelir; kodda arayüz metni yazılmaz.
//!
//! Eksik bir anahtar önce İngilizceye, o da yoksa anahtarın kendisine düşer.

use std::collections::BTreeSet;

pub use fluent_bundle::FluentArgs;
use fluent_bundle::{FluentBundle, FluentResource};
use serde::{Deserialize, Serialize};
use unic_langid::{LanguageIdentifier, langid};

const TR_FTL: &str = include_str!("../../../i18n/tr.ftl");
const EN_FTL: &str = include_str!("../../../i18n/en.ftl");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Tr,
    En,
}

impl Language {
    fn langid(self) -> LanguageIdentifier {
        match self {
            Language::Tr => langid!("tr"),
            Language::En => langid!("en"),
        }
    }

    fn source(self) -> &'static str {
        match self {
            Language::Tr => TR_FTL,
            Language::En => EN_FTL,
        }
    }
}

pub struct I18n {
    primary: FluentBundle<FluentResource>,
    fallback: FluentBundle<FluentResource>,
}

fn bundle(lang: Language) -> FluentBundle<FluentResource> {
    let res =
        FluentResource::try_new(lang.source().to_owned()).unwrap_or_else(|(res, _errors)| res);
    let mut b = FluentBundle::new(vec![lang.langid()]);
    // DirectWrite ile çizerken Unicode yalıtım işaretleri gereksiz.
    b.set_use_isolating(false);
    // Yinelenen anahtar hatası olursa ilk tanım kalır; test bunu ayrıca yakalar.
    let _ = b.add_resource(res);
    b
}

impl I18n {
    pub fn new(lang: Language) -> Self {
        Self {
            primary: bundle(lang),
            fallback: bundle(Language::En),
        }
    }

    pub fn t(&self, key: &str) -> String {
        self.t_args(key, None)
    }

    pub fn t_args(&self, key: &str, args: Option<&FluentArgs<'_>>) -> String {
        for b in [&self.primary, &self.fallback] {
            if let Some(pattern) = b.get_message(key).and_then(|m| m.value()) {
                let mut errors = Vec::new();
                return b.format_pattern(pattern, args, &mut errors).into_owned();
            }
        }
        key.to_owned()
    }
}

/// Bir FTL kaynağındaki mesaj ve terim anahtarları (test ve araçlar için).
pub fn keys_of(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_alphabetic() || c == '-'))
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.trim().to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tr_and_en_have_same_keys() {
        let tr = keys_of(TR_FTL);
        let en = keys_of(EN_FTL);
        assert!(!tr.is_empty());
        let only_tr: Vec<_> = tr.difference(&en).collect();
        let only_en: Vec<_> = en.difference(&tr).collect();
        assert!(
            only_tr.is_empty() && only_en.is_empty(),
            "yalnızca tr: {only_tr:?}, yalnızca en: {only_en:?}"
        );
    }

    #[test]
    fn both_files_parse_without_errors() {
        for src in [TR_FTL, EN_FTL] {
            assert!(FluentResource::try_new(src.to_owned()).is_ok());
        }
    }

    #[test]
    fn translates_and_falls_back() {
        let tr = I18n::new(Language::Tr);
        let en = I18n::new(Language::En);
        assert_eq!(tr.t("app-name"), "NotchGlow");
        assert_ne!(tr.t("module-failed"), en.t("module-failed"));
        assert_eq!(tr.t("olmayan-anahtar"), "olmayan-anahtar");

        let mut args = FluentArgs::new();
        args.set("module", "media");
        assert!(en.t_args("module-failed", Some(&args)).contains("media"));
    }
}

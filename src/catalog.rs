//! The tinyasr model catalogue, mirrored from the upstream web demo
//! (web/index.html, MODELS / MODEL_OF / NAMES). Keep this list in sync when
//! updating the vendored tinyasr source.

use anyhow::{Result, bail};

#[derive(Clone, Copy, Debug)]
pub struct ModelInfo {
    /// File name on disk (uncompressed `.tzf`).
    pub file: &'static str,
    /// Human-readable list of the languages in this package.
    pub name: &'static str,
    /// Language codes exactly as the tinyasr model names them.
    pub langs: &'static [&'static str],
    /// Approximate gzip download size in MB (the upstream demo's number).
    pub download_mb: f32,
}

/// One tzf package per entry. English lives in `en-ru-uk.tzf`; Hindi in
/// `hi-mr-ur.tzf` (the `hi` code keeps inline English and uses ".").
pub static MODELS: &[ModelInfo] = &[
    ModelInfo {
        file: "en-ru-uk.tzf",
        name: "English, Russian, Ukrainian",
        langs: &["en", "ru", "uk"],
        download_mb: 33.4,
    },
    ModelInfo {
        file: "en-es-it-pt.tzf",
        name: "Spanish, Italian, Portuguese",
        langs: &["es", "it", "pt"],
        download_mb: 32.2,
    },
    ModelInfo {
        file: "uz.tzf",
        name: "Uzbek",
        langs: &["uz-Latn", "uz-Latin-Russian", "uz-Cyrl"],
        download_mb: 34.2,
    },
    ModelInfo {
        file: "fa.tzf",
        name: "Persian",
        langs: &["fa"],
        download_mb: 35.8,
    },
    ModelInfo {
        file: "en-km.tzf",
        name: "Khmer",
        langs: &["km"],
        download_mb: 30.1,
    },
    ModelInfo {
        file: "ar.tzf",
        name: "Arabic (standard + 11 dialects)",
        langs: &[
            "ar",
            "ar-EG",
            "ar-Levantine",
            "ar-Gulf",
            "ar-IQ",
            "ar-MA",
            "ar-DZ",
            "ar-TN",
            "ar-LY",
            "ar-SD",
            "ar-YE",
            "ar-MR",
        ],
        download_mb: 31.3,
    },
    ModelInfo {
        file: "id-ms.tzf",
        name: "Indonesian, Malay",
        langs: &["id", "ms"],
        download_mb: 31.3,
    },
    ModelInfo {
        file: "fr-de.tzf",
        name: "French, German",
        langs: &["fr", "de"],
        download_mb: 32.3,
    },
    ModelInfo {
        file: "zh.tzf",
        name: "Chinese (Simplified, Traditional)",
        langs: &["zh-Hans", "zh-Hant"],
        download_mb: 37.2,
    },
    ModelInfo {
        file: "tr-az.tzf",
        name: "Turkish, Azerbaijani",
        langs: &["tr", "az"],
        download_mb: 31.3,
    },
    ModelInfo {
        file: "hi-mr-ur.tzf",
        name: "Hindi, Marathi, Urdu",
        langs: &["hi", "hi-Deva", "mr", "mr-Deva", "ur"],
        download_mb: 31.8,
    },
    ModelInfo {
        file: "pl-cs-sk.tzf",
        name: "Polish, Czech, Slovak",
        langs: &["pl", "cs", "sk"],
        download_mb: 31.8,
    },
    ModelInfo {
        file: "bg-sr-hr-bs-sl-mk.tzf",
        name: "Bulgarian, Serbian, Croatian, Bosnian, Slovenian, Macedonian",
        langs: &["bg", "sr", "sr_latn", "hr", "bs", "sl", "mk"],
        download_mb: 35.8,
    },
    ModelInfo {
        file: "ko.tzf",
        name: "Korean",
        langs: &["ko"],
        download_mb: 36.0,
    },
    ModelInfo {
        file: "vi.tzf",
        name: "Vietnamese",
        langs: &["vi"],
        download_mb: 35.1,
    },
    ModelInfo {
        file: "nl-sv-no-da-is-af.tzf",
        name: "Dutch, Swedish, Norwegian, Danish, Icelandic, Afrikaans",
        langs: &["nl", "sv", "no-Bokmål", "no-Nynorsk", "da", "is", "af"],
        download_mb: 36.5,
    },
    ModelInfo {
        file: "ja.tzf",
        name: "Japanese (Standard, Hiragana, Katakana)",
        langs: &["ja", "ja-Hira", "ja-Kana"],
        download_mb: 37.0,
    },
    ModelInfo {
        file: "he.tzf",
        name: "Hebrew",
        langs: &["he"],
        download_mb: 36.1,
    },
    ModelInfo {
        file: "kk-ky.tzf",
        name: "Kazakh, Kyrgyz",
        langs: &["kk", "ky"],
        download_mb: 36.0,
    },
    ModelInfo {
        file: "th-lo.tzf",
        name: "Thai, Lao",
        langs: &["th", "lo"],
        download_mb: 35.1,
    },
    ModelInfo {
        file: "my.tzf",
        name: "Burmese",
        langs: &["my"],
        download_mb: 34.2,
    },
    ModelInfo {
        file: "gu-bn-pa-si-or-as.tzf",
        name: "Gujarati, Bengali, Punjabi, Sinhala, Odia, Assamese",
        langs: &["gu", "bn", "pa", "si", "or", "as"],
        download_mb: 36.5,
    },
    ModelInfo {
        file: "ta-te-kn-ml.tzf",
        name: "Tamil, Telugu, Kannada, Malayalam",
        langs: &["ta", "te", "kn", "ml"],
        download_mb: 37.0,
    },
    ModelInfo {
        file: "hu-fi-et.tzf",
        name: "Hungarian, Finnish, Estonian",
        langs: &["hu", "fi", "et"],
        download_mb: 36.2,
    },
    ModelInfo {
        file: "ro-sq.tzf",
        name: "Romanian, Albanian",
        langs: &["ro", "sq"],
        download_mb: 35.1,
    },
    ModelInfo {
        file: "el.tzf",
        name: "Greek",
        langs: &["el"],
        download_mb: 34.2,
    },
    ModelInfo {
        file: "ka-hy.tzf",
        name: "Georgian, Armenian",
        langs: &["ka", "hy"],
        download_mb: 35.1,
    },
    ModelInfo {
        file: "yue.tzf",
        name: "Cantonese",
        langs: &["yue"],
        download_mb: 37.9,
    },
    ModelInfo {
        file: "lt-lv.tzf",
        name: "Lithuanian, Latvian",
        langs: &["lt", "lv"],
        download_mb: 35.1,
    },
    ModelInfo {
        file: "ku.tzf",
        name: "Kurdish (Kurmanji, Sorani)",
        langs: &["ku-Kurmanji", "ku-Sorani"],
        download_mb: 35.1,
    },
    ModelInfo {
        file: "tt-ba.tzf",
        name: "Tatar, Bashkir",
        langs: &["tt", "ba"],
        download_mb: 36.0,
    },
    ModelInfo {
        file: "mn.tzf",
        name: "Mongolian",
        langs: &["mn"],
        download_mb: 35.0,
    },
    ModelInfo {
        file: "tg.tzf",
        name: "Tajik",
        langs: &["tg"],
        download_mb: 35.0,
    },
    ModelInfo {
        file: "tk.tzf",
        name: "Turkmen",
        langs: &["tk"],
        download_mb: 35.0,
    },
    ModelInfo {
        file: "am.tzf",
        name: "Amharic",
        langs: &["am"],
        download_mb: 35.0,
    },
    ModelInfo {
        file: "be.tzf",
        name: "Belarusian",
        langs: &["be"],
        download_mb: 35.1,
    },
    ModelInfo {
        file: "bn.tzf",
        name: "Bengali",
        langs: &["bn"],
        download_mb: 34.2,
    },
];

/// Native-script display names, keyed by base language code.
static LANG_NAMES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("uz", "Oʻzbekcha"),
    ("fa", "فارسی"),
    ("km", "ខ្មែរ"),
    ("ar", "العربية"),
    ("id", "Bahasa Indonesia"),
    ("ms", "Bahasa Melayu"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("zh", "中文"),
    ("tr", "Türkçe"),
    ("az", "Azərbaycan dili"),
    ("hi", "हिन्दी"),
    ("mr", "मराठी"),
    ("ur", "اردو"),
    ("pl", "Polski"),
    ("cs", "Čeština"),
    ("sk", "Slovenčina"),
    ("bg", "Български"),
    ("sr", "Српски"),
    ("hr", "Hrvatski"),
    ("bs", "Bosanski"),
    ("sl", "Slovenščina"),
    ("mk", "Македонски"),
    ("gu", "ગુજરાતી"),
    ("bn", "বাংলা"),
    ("pa", "ਪੰਜਾਬੀ"),
    ("si", "සිංහල"),
    ("or", "ଓଡ଼ିଆ"),
    ("as", "অসমীয়া"),
    ("ta", "தமிழ்"),
    ("te", "తెలుగు"),
    ("kn", "ಕನ್ನಡ"),
    ("ml", "മലയാളം"),
    ("hu", "Magyar"),
    ("fi", "Suomi"),
    ("et", "Eesti"),
    ("ro", "Română"),
    ("sq", "Shqip"),
    ("el", "Ελληνικά"),
    ("ka", "ქართული"),
    ("hy", "Հայերեն"),
    ("yue", "廣東話"),
    ("lt", "Lietuvių"),
    ("lv", "Latviešu"),
    ("ku", "Kurdî"),
    ("tt", "Татарча"),
    ("ba", "Башҡортса"),
    ("mn", "Монгол"),
    ("tg", "Тоҷикӣ"),
    ("tk", "Türkmençe"),
    ("am", "አማርኛ"),
    ("be", "Беларуская"),
];

#[derive(Clone, Debug)]
pub struct ResolvedLang {
    /// Canonical code passed to tinyasr (e.g. "en", "hi", "zh-Hans").
    pub code: String,
    /// The package containing it.
    pub model: &'static ModelInfo,
}

pub fn base(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || (a.eq_ignore_ascii_case(b.replace('_', "-").as_str()))
}

/// Extra short codes from the upstream web demo's CODES table.
fn alias(code: &str) -> Option<&'static str> {
    if code.eq_ignore_ascii_case("nn") {
        Some("no-Nynorsk")
    } else if code.eq_ignore_ascii_case("kmr") {
        Some("ku-Kurmanji")
    } else if code.eq_ignore_ascii_case("ckb") {
        Some("ku-Sorani")
    } else {
        None
    }
}

/// Resolve a user language code or a base alias ("zh" -> "zh-Hans",
/// "no" -> "no-Bokmål", "nn" -> "no-Nynorsk"). Exact model codes win over
/// base aliases.
pub fn resolve_lang(input: &str) -> Result<ResolvedLang> {
    let raw = input.trim();
    if raw.is_empty() {
        bail!("empty language code");
    }
    let wanted = alias(raw).unwrap_or(raw);
    for model in MODELS {
        for &code in model.langs {
            if same(code, wanted) {
                return Ok(ResolvedLang {
                    code: code.to_string(),
                    model,
                });
            }
        }
    }
    if !wanted.contains('-') && !wanted.contains('_') {
        for model in MODELS {
            for &code in model.langs {
                if same(base(code), wanted) {
                    return Ok(ResolvedLang {
                        code: code.to_string(),
                        model,
                    });
                }
            }
        }
    }
    bail!(
        "unsupported language `{wanted}`; run `tinytype models list` to see the {} language codes tinyasr supports",
        MODELS.iter().map(|m| m.langs.len()).sum::<usize>()
    )
}

pub fn language_display(code: &str) -> String {
    let b = base(code);
    let name = LANG_NAMES
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(b))
        .map(|(_, v)| *v);
    match name {
        Some(n) => format!("{n} ({code})"),
        None => code.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_primary_languages() {
        let en = resolve_lang("en").unwrap();
        assert_eq!(en.code, "en");
        assert_eq!(en.model.file, "en-ru-uk.tzf");
        let hi = resolve_lang("HI").unwrap();
        assert_eq!(hi.code, "hi");
        assert_eq!(hi.model.file, "hi-mr-ur.tzf");
    }

    #[test]
    fn resolves_variants_and_aliases() {
        assert_eq!(resolve_lang("zh").unwrap().code, "zh-Hans");
        assert_eq!(resolve_lang("zh-Hant").unwrap().code, "zh-Hant");
        assert_eq!(resolve_lang("no").unwrap().code, "no-Bokmål");
        assert_eq!(resolve_lang("uz-Cyrl").unwrap().code, "uz-Cyrl");
        assert_eq!(resolve_lang("sr_latn").unwrap().code, "sr_latn");
        assert_eq!(resolve_lang("kmr").unwrap().code, "ku-Kurmanji");
        assert_eq!(resolve_lang("ckb").unwrap().code, "ku-Sorani");
        assert_eq!(resolve_lang("nn").unwrap().code, "no-Nynorsk");
        assert!(resolve_lang("xx").is_err());
    }
}

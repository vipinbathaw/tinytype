use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::catalog::{self, ResolvedLang};
use crate::hotkeys::{self, Shortcut};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Language codes in the order the language shortcut cycles them.
    pub languages: Vec<String>,
    /// Starting language; defaults to the first configured language.
    pub language: Option<String>,
    /// Global shortcut to start/stop recording.
    pub hotkey: String,
    /// Global shortcut to cycle through `languages`. Empty/"none" disables it.
    pub language_hotkey: String,
    /// Put the previous text/image clipboard back after pasting.
    pub restore_clipboard: bool,
    /// How long the target app has to read the clipboard before it is restored.
    pub restore_clipboard_delay_ms: u64,
    /// Append one space after inserted text (handy when dictating sentences in a row).
    pub append_space: bool,
    /// tinyasr beam width for the full-context pass (1 = greedy, 4 = default).
    pub beam: usize,
    /// Worker threads for inference; 0 = auto (performance cores on macOS, capped at 4 elsewhere).
    pub threads: usize,
    /// Short start/stop/error sounds.
    pub sounds: bool,
    /// Floating on-screen recording indicator (and language-switch notices).
    pub indicator: bool,
    /// Safety stop for a forgotten recording.
    pub max_recording_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        let (hotkey, language_hotkey) = ("alt+space".to_string(), "alt+shift+space".to_string());
        #[cfg(not(target_os = "macos"))]
        let (hotkey, language_hotkey) = (
            "ctrl+alt+space".to_string(),
            "ctrl+alt+shift+space".to_string(),
        );

        Self {
            languages: vec!["en".into()],
            language: None,
            hotkey,
            language_hotkey,
            restore_clipboard: true,
            restore_clipboard_delay_ms: 250,
            append_space: false,
            beam: 4,
            threads: 0,
            sounds: true,
            indicator: true,
            max_recording_secs: 300,
        }
    }
}

impl Config {
    /// Parse TOML text. Missing fields fall back to the platform defaults.
    pub fn from_toml(text: &str) -> Result<Self> {
        toml::from_str(text).context("invalid config")
    }

    pub fn to_toml(&self) -> String {
        format!(
            r#"# tinytype — tiny, local dictation powered by tinyasr
# Any tinyasr language can go here; run `tinytype models list` for codes and packages.
# The language shortcut cycles this list in order.
languages = [{languages}]

# Starting language. Defaults to the first entry above. Runtime switches are not persisted.
# Example for English + Hindi: languages = ["en", "hi"] and language = "hi"
# language = "en"

# Global shortcuts. Modifiers: ctrl, alt (option), shift, cmd/super, or "mod" (Cmd on macOS, Ctrl elsewhere).
# Keys: a-z, 0-9, space, enter, tab, escape, f1-f24, arrows, punctuation names.
# Set language_hotkey to "none" to disable cycling.
hotkey = "{hotkey}"
language_hotkey = "{language_hotkey}"

# Paste behavior: clipboard + paste, then restore the previous text/image clipboard.
restore_clipboard = {restore}
restore_clipboard_delay_ms = {delay}
append_space = {append_space}

# Recognition. threads = 0 uses the performance cores (macOS) or up to 4 threads.
beam = {beam}
threads = {threads}

# Small system sounds for start / stop / error.
sounds = {sounds}

# Floating recording wave (macOS) and language-switch notices.
indicator = {indicator}

# A forgotten recording stops and transcribes automatically after this many seconds.
max_recording_secs = {max_recording}
"#,
            languages = self
                .languages
                .iter()
                .map(|l| format!("{l:?}"))
                .collect::<Vec<_>>()
                .join(", "),
            hotkey = self.hotkey,
            language_hotkey = self.language_hotkey,
            restore = self.restore_clipboard,
            delay = self.restore_clipboard_delay_ms,
            append_space = self.append_space,
            beam = self.beam,
            threads = self.threads,
            sounds = self.sounds,
            indicator = self.indicator,
            max_recording = self.max_recording_secs,
        )
    }

    pub fn resolve(&self) -> Result<Resolved> {
        if self.languages.is_empty() {
            bail!("config: `languages` must contain at least one language code");
        }
        let mut languages: Vec<ResolvedLang> = Vec::new();
        for raw in &self.languages {
            let lang = catalog::resolve_lang(raw)
                .with_context(|| format!("config: languages entry `{raw}`"))?;
            if !languages.iter().any(|l| l.code == lang.code) {
                languages.push(lang);
            }
        }
        if languages.is_empty() {
            bail!("config: no usable languages");
        }

        let language = match self
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => {
                let lang = catalog::resolve_lang(raw)
                    .with_context(|| format!("config: language `{raw}`"))?;
                if !languages.iter().any(|l| l.code == lang.code) {
                    bail!(
                        "config: language `{}` is not listed in `languages` ([{}])",
                        lang.code,
                        languages
                            .iter()
                            .map(|l| l.code.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                lang
            }
            None => languages[0].clone(),
        };

        if self.beam == 0 || self.beam > 8 {
            bail!("config: `beam` must be between 1 and 8 (got {})", self.beam);
        }
        if self.threads > 64 {
            bail!(
                "config: `threads` must be 0 (auto) or at most 64 (got {})",
                self.threads
            );
        }
        if self.restore_clipboard_delay_ms > 5_000 {
            bail!("config: `restore_clipboard_delay_ms` must be at most 5000");
        }
        if !(5..=3_600).contains(&self.max_recording_secs) {
            bail!("config: `max_recording_secs` must be between 5 and 3600");
        }

        let toggle = hotkeys::parse_shortcut(&self.hotkey).context("config: `hotkey`")?;
        let cycle = if hotkeys::is_disabled(&self.language_hotkey) {
            None
        } else {
            Some(
                hotkeys::parse_shortcut(&self.language_hotkey)
                    .context("config: `language_hotkey`")?,
            )
        };
        if let Some(ref cycle) = cycle {
            if cycle.hotkey.id() == toggle.hotkey.id() {
                bail!("config: `hotkey` and `language_hotkey` resolve to the same shortcut");
            }
        }

        Ok(Resolved {
            languages,
            language,
            toggle,
            cycle,
            restore_clipboard: self.restore_clipboard,
            restore_clipboard_delay_ms: self.restore_clipboard_delay_ms,
            append_space: self.append_space,
            beam: self.beam,
            threads: self.threads,
            sounds: self.sounds,
            indicator: self.indicator,
            max_recording_secs: self.max_recording_secs,
        })
    }
}

/// Config after resolving aliases and validating shortcuts.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub languages: Vec<ResolvedLang>,
    pub language: ResolvedLang,
    pub toggle: Shortcut,
    pub cycle: Option<Shortcut>,
    pub restore_clipboard: bool,
    pub restore_clipboard_delay_ms: u64,
    pub append_space: bool,
    pub beam: usize,
    pub threads: usize,
    pub sounds: bool,
    pub indicator: bool,
    pub max_recording_secs: u64,
}

/// Create a fresh default-style config whose `languages` list is exactly `codes`.
pub fn create_with_languages(path: &Path, codes: &[String]) -> Result<()> {
    let cfg = Config {
        languages: codes.to_vec(),
        ..Config::default()
    };
    cfg.resolve().context("validate new config")?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("create config dir {}", parent.display()))?;
    }
    fs::write(path, cfg.to_toml()).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

/// Append canonical language `codes` to the `languages` array in an existing
/// config file, preserving comments and formatting. Returns the codes that were
/// actually added (codes already enabled via any alias are skipped).
pub fn add_languages(path: &Path, codes: &[String]) -> Result<Vec<String>> {
    let text =
        fs::read_to_string(path).with_context(|| format!("read config {}", path.display()))?;
    let cfg = Config::from_toml(&text)?;
    let mut doc = text
        .parse::<toml_edit::DocumentMut>()
        .context("invalid config TOML")?;

    let existing_raw: Vec<String> = match doc.get("languages") {
        Some(item) => {
            let array = item
                .as_array()
                .context("config: `languages` must be an array")?;
            array
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .context("config: `languages` entries must be strings")
                })
                .collect::<Result<Vec<_>>>()?
        }
        // Missing key falls back to the platform default (`["en"]`).
        None => cfg.languages.clone(),
    };

    let mut enabled: Vec<String> = Vec::new();
    for raw in &existing_raw {
        let code = catalog::resolve_lang(raw)
            .with_context(|| format!("config: languages entry `{raw}`"))?
            .code;
        if !enabled.contains(&code) {
            enabled.push(code);
        }
    }

    let mut added = Vec::new();
    for raw in codes {
        let code = catalog::resolve_lang(raw)?.code;
        if !enabled.contains(&code) {
            enabled.push(code.clone());
            added.push(code);
        }
    }
    if added.is_empty() {
        return Ok(added);
    }

    if let Some(item) = doc.get_mut("languages") {
        let array = item
            .as_array_mut()
            .context("config: `languages` must be an array")?;
        for code in &added {
            array.push(code.as_str());
        }
    } else {
        let mut array = toml_edit::Array::new();
        for raw in existing_raw.iter().chain(added.iter()) {
            array.push(raw.as_str());
        }
        doc["languages"] = toml_edit::value(array);
    }

    let new_text = doc.to_string();
    // Validate before replacing the file on disk.
    Config::from_toml(&new_text)
        .and_then(|c| c.resolve())
        .context("updated config is invalid")?;
    fs::write(path, new_text).with_context(|| format!("write {}", path.display()))?;
    Ok(added)
}

/// Read the config, creating the default file (with comments) on first run.
pub fn load_or_create(path: &Path) -> Result<Config> {
    if !path.exists() {
        let cfg = Config::default();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create config dir {}", parent.display()))?;
        }
        fs::write(path, cfg.to_toml())
            .with_context(|| format!("write default config {}", path.display()))?;
        eprintln!("created default config: {}", path.display());
        return Ok(cfg);
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("read config {}", path.display()))?;
    Config::from_toml(&text).with_context(|| format!("parse config {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_resolves() {
        let cfg = Config::default();
        assert_eq!(cfg.languages, vec!["en".to_string()]);
        let r = cfg.resolve().unwrap();
        assert_eq!(r.languages.len(), 1);
        assert_eq!(r.language.code, "en");
        assert_eq!(r.language.model.file, "en-ru-uk.tzf");
        assert!(r.cycle.is_some());
        assert!(r.indicator);
    }

    #[test]
    fn template_roundtrips_and_accepts_partial_configs() {
        let cfg = Config::default();
        let text = cfg.to_toml();
        let parsed = Config::from_toml(&text).unwrap();
        assert_eq!(parsed.languages, cfg.languages);
        assert_eq!(parsed.hotkey, cfg.hotkey);

        let partial = Config::from_toml("languages = [\"hi\"]\n").unwrap();
        let r = partial.resolve().unwrap();
        assert_eq!(r.language.code, "hi");
        assert_eq!(r.toggle.spec, cfg.hotkey);
    }

    #[test]
    fn rejects_bad_configs() {
        assert!(Config::from_toml("hotkey = \"alt+space\"\nunknown = 1\n").is_err());
        assert!(
            Config::from_toml("languages = []\n")
                .unwrap()
                .resolve()
                .is_err()
        );
        assert!(
            Config::from_toml("languages = [\"xx\"]\n")
                .unwrap()
                .resolve()
                .is_err()
        );
        assert!(
            Config::from_toml("languages = [\"en\"]\nlanguage = \"hi\"\n")
                .unwrap()
                .resolve()
                .is_err()
        );
        assert!(Config::from_toml("beam = 0\n").unwrap().resolve().is_err());
        assert!(
            Config::from_toml("languages = [\"hi\"]\nlanguage = \"en\"\n")
                .unwrap()
                .resolve()
                .is_err()
        );
        assert!(
            Config::from_toml("hotkey = \"alt+space\"\nlanguage_hotkey = \"alt+space\"\n")
                .unwrap()
                .resolve()
                .is_err()
        );
    }

    #[test]
    fn add_languages_preserves_comments_and_skips_aliases() {
        let dir = std::env::temp_dir().join(format!("tinytype-config-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "# my comment\nlanguages = [\"en\"] # inline comment\nindicator = false\n",
        )
        .unwrap();

        assert_eq!(
            add_languages(&path, &["hi".into(), "hi".into()]).unwrap(),
            vec!["hi".to_string()]
        );
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# my comment"));
        assert!(text.contains("# inline comment"));
        assert_eq!(
            Config::from_toml(&text)
                .unwrap()
                .resolve()
                .unwrap()
                .languages
                .len(),
            2
        );
        // Already enabled (including via an alias) -> nothing added.
        assert!(add_languages(&path, &["hi".into()]).unwrap().is_empty());
        assert!(
            add_languages(&path, &["zh".into()])
                .unwrap()
                .contains(&"zh-Hans".into())
        );
        assert!(
            add_languages(&path, &["zh-Hans".into()])
                .unwrap()
                .is_empty()
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_alias_in_config_is_canonicalized() {
        let cfg =
            Config::from_toml("languages = [\"zh\", \"hi\"]\nlanguage = \"zh-Hans\"\n").unwrap();
        let r = cfg.resolve().unwrap();
        assert_eq!(r.languages[0].code, "zh-Hans");
        assert_eq!(r.language.code, "zh-Hans");
        assert_eq!(r.languages[0].model.file, "zh.tzf");
    }
}

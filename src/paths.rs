use std::env;
use std::path::{Path, PathBuf};

/// Where tinytype keeps its config, models and runtime files.
#[derive(Clone, Debug)]
pub struct Paths {
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
    pub socket_file: PathBuf,
}

impl Paths {
    /// `config_override` comes from `--config`; `TINYTYPE_CONFIG` is the env fallback.
    pub fn discover(config_override: Option<&Path>) -> Self {
        let home = env::var_os("HOME").map(PathBuf::from);

        let config_file = if let Some(path) = config_override {
            path.to_path_buf()
        } else if let Some(path) = env::var_os("TINYTYPE_CONFIG").filter(|v| !v.is_empty()) {
            PathBuf::from(path)
        } else if cfg!(windows) {
            env::var_os("APPDATA")
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join("AppData/Roaming")))
                .unwrap_or_else(|| PathBuf::from("."))
                .join("tinytype")
                .join("config.toml")
        } else {
            env::var_os("XDG_CONFIG_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join(".config")))
                .unwrap_or_else(|| PathBuf::from("."))
                .join("tinytype")
                .join("config.toml")
        };

        let data_dir = if cfg!(windows) {
            env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join("AppData/Local")))
                .unwrap_or_else(|| PathBuf::from("."))
                .join("tinytype")
        } else {
            env::var_os("XDG_DATA_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join(".local/share")))
                .unwrap_or_else(|| PathBuf::from("."))
                .join("tinytype")
        };

        let models_dir = data_dir.join("models");
        // UNIX sockets have a short path limit (~104 bytes on macOS). Prefer the
        // runtime dir when it is available, and keep a short name.
        let socket_dir = env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.clone());
        let socket_file = socket_dir.join("tinytype.sock");

        Self {
            config_file,
            data_dir,
            models_dir,
            socket_file,
        }
    }
}

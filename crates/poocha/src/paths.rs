//! File paths for the config and the crash reports.

use std::env;
use std::path::PathBuf;

/// The default config file path.
/// Linux/macOS: `$XDG_CONFIG_HOME/poocha/config` or
/// `~/.config/poocha/config`. Windows: `%APPDATA%\poocha\config`.
pub fn config_path() -> PathBuf {
    #[cfg(windows)]
    {
        let base = env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_default();
        return base.join("poocha").join("config");
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("poocha").join("config");
        }
        let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        home.join(".config").join("poocha").join("config")
    }
}

/// The directory for crash report files (feature 21). The reports
/// stay on the machine; poocha never uploads them.
/// Linux/macOS: `$XDG_STATE_HOME/poocha/crashes` or
/// `~/.local/state/poocha/crashes`. Windows: `%LOCALAPPDATA%\poocha\crashes`.
pub fn crash_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let base = env::var_os("LOCALAPPDATA")
            .or_else(|| env::var_os("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_default();
        return base.join("poocha").join("crashes");
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = env::var_os("XDG_STATE_HOME") {
            return PathBuf::from(xdg).join("poocha").join("crashes");
        }
        let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        home.join(".local")
            .join("state")
            .join("poocha")
            .join("crashes")
    }
}

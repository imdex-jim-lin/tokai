//! Where other tools keep their files, per OS.
//!
//! | | Linux | macOS | Windows |
//! |---|---|---|---|
//! | home | `$HOME` | `$HOME` | `%USERPROFILE%` |
//! | config | `~/.config` | `~/Library/Application Support` | `%APPDATA%` |
//! | cache | `~/.cache` | `~/Library/Caches` | `%LOCALAPPDATA%` |

use std::path::PathBuf;

use crate::providers::ProviderError;

/// The user's home folder. Windows has no `HOME`; this uses the real profile folder.
pub(crate) fn home() -> Result<PathBuf, ProviderError> {
    dirs::home_dir().ok_or_else(|| ProviderError::Missing("home folder not found".into()))
}

/// Per-user application config folder (where Cursor keeps `User/globalStorage`).
pub(crate) fn config() -> Option<PathBuf> {
    dirs::config_dir()
}

/// Tokai's own cache folder.
pub(crate) fn tokai_cache() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("tokai"))
}

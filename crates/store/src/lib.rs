//! Persistent settings (JSON) and reading history (SQLite in M2) storage.

use reader_core::Settings;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("입출력 오류: {0}")]
    Io(#[from] std::io::Error),
    #[error("설정 JSON 직렬화/파싱 오류: {0}")]
    Json(#[from] serde_json::Error),
}

/// Resolve the settings directory: portable (`exe_dir/data`) if `portable.flag` exists,
/// otherwise `%LOCALAPPDATA%/k-viewer`.
pub fn resolve_data_dir(exe_dir: Option<&Path>, local_app_data: Option<&Path>) -> PathBuf {
    if let Some(dir) = exe_dir
        && dir.join("portable.flag").exists()
    {
        return dir.join("data");
    }
    if let Some(local) = local_app_data {
        return local.join("k-viewer");
    }
    PathBuf::from("data")
}

/// Load `settings.json`, returning defaults when missing.
pub fn load_settings(path: &Path) -> Result<Settings, StoreError> {
    if !path.exists() {
        return Ok(Settings::default());
    }
    let content = fs::read_to_string(path)?;
    let parsed = serde_json::from_str(&content)?;
    Ok(parsed)
}

/// Atomically write `settings.json` using a sibling temporary file.
pub fn save_settings_atomic(path: &Path, settings: &Settings) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(settings)?;
    let tmp_path = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
    }
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_settings_save_and_reload() {
        let dir = std::env::temp_dir().join(format!("k-viewer-store-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");

        let mut settings = Settings::default();
        settings.font.size_px = 24.0;
        save_settings_atomic(&path, &settings).expect("save settings");
        let loaded = load_settings(&path).expect("load settings");
        assert_eq!(loaded.font.size_px, 24.0);

        let _ = fs::remove_dir_all(&dir);
    }
}

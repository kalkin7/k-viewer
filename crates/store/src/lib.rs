//! Persistent settings (JSON), window state (JSON), folder listing, and reading history (SQLite).

pub mod folder;
pub mod history;
pub mod settings;
pub mod state;

pub use folder::{FolderEntry, list_folder_entries};
pub use history::{
    BookProgress, BookmarkRecord, HistoryStore, RecentFile, RecentFolder, compute_blake3,
    current_unix_secs, file_meta,
};
pub use settings::{
    SettingsLoadResult, load_settings, load_settings_detailed, reset_settings_only,
    save_settings_atomic, save_settings_checked,
};
pub use state::{load_window_state, save_window_state};

use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("입출력 오류: {0}")]
    Io(#[from] std::io::Error),
    #[error("설정 JSON 직렬화/파싱 오류: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SQLite 오류: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("설정 파일이 외부에서 변경되었습니다.")]
    ExternalConflict,
}

/// Resolve the settings/data directory: portable (`exe_dir/data`) if `portable.flag` exists,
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

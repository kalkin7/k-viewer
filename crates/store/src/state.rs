//! Separate window/session state (`state.json`) decoupled from `settings.json`.

use crate::StoreError;
use reader_core::WindowState;
use std::fs;
use std::io::Write;
use std::path::Path;

pub fn load_window_state(path: &Path) -> WindowState {
    let Ok(content) = fs::read_to_string(path) else {
        return WindowState::default();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

pub fn save_window_state(path: &Path, state: &WindowState) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(state)?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
    }
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

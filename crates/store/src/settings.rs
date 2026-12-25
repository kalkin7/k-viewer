//! Settings JSON load/merge/atomic-save preserving unknown fields and recovering bad entries (R07).

use crate::StoreError;
use reader_core::Settings;
use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct SettingsLoadResult {
    pub settings: Settings,
    pub raw_root: Value,
    pub warnings: Vec<String>,
    pub mtime: Option<SystemTime>,
    pub parse_error: Option<String>,
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// Load `settings.json`, returning defaults when missing.
pub fn load_settings(path: &Path) -> Result<Settings, StoreError> {
    Ok(load_settings_detailed(path).settings)
}

/// Load `settings.json` with unknown-field preservation, per-field fallback, and never
/// overwriting a syntactically corrupted file (R07 / T09 / T15).
pub fn load_settings_detailed(path: &Path) -> SettingsLoadResult {
    if !path.exists() {
        let settings = Settings::default();
        let raw_root = serde_json::to_value(&settings).unwrap_or(Value::Object(Map::new()));
        return SettingsLoadResult {
            settings,
            raw_root,
            warnings: Vec::new(),
            mtime: None,
            parse_error: None,
        };
    }

    let mtime = file_mtime(path);
    let content = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => {
            let settings = Settings::default();
            return SettingsLoadResult {
                settings: settings.clone(),
                raw_root: serde_json::to_value(&settings).unwrap_or(Value::Object(Map::new())),
                warnings: Vec::new(),
                mtime,
                parse_error: Some(format!("설정 파일 읽기 실패: {err}")),
            };
        }
    };

    let raw_root: Value = match serde_json::from_str::<Value>(&content) {
        Ok(v) if v.is_object() => v,
        Ok(_) => {
            let settings = Settings::default();
            return SettingsLoadResult {
                settings: settings.clone(),
                raw_root: serde_json::to_value(&settings).unwrap_or(Value::Object(Map::new())),
                warnings: Vec::new(),
                mtime,
                parse_error: Some("settings.json 최상위 값은 JSON 객체여야 합니다.".into()),
            };
        }
        Err(err) => {
            let settings = Settings::default();
            return SettingsLoadResult {
                settings: settings.clone(),
                raw_root: serde_json::to_value(&settings).unwrap_or(Value::Object(Map::new())),
                warnings: Vec::new(),
                mtime,
                parse_error: Some(format!("settings.json 문법 오류 (원본 보존됨): {err}")),
            };
        }
    };

    let mut warnings = Vec::new();
    let settings = match serde_json::from_value::<Settings>(raw_root.clone()) {
        Ok(mut s) => {
            clamp_settings(&mut s, &mut warnings);
            s
        }
        Err(err) => {
            warnings.push(format!(
                "일부 설정 값이 잘못되어 기본값을 사용합니다: {err}"
            ));
            let mut s = Settings::default();
            if let Some(obj) = raw_root.as_object() {
                if let Some(v) = obj.get("view")
                    && let Ok(view) = serde_json::from_value(v.clone())
                {
                    s.view = view;
                }
                if let Some(v) = obj.get("font")
                    && let Ok(font) = serde_json::from_value(v.clone())
                {
                    s.font = font;
                }
                if let Some(v) = obj.get("theme")
                    && let Ok(theme) = serde_json::from_value(v.clone())
                {
                    s.theme = theme;
                }
                if let Some(v) = obj.get("text")
                    && let Ok(text) = serde_json::from_value(v.clone())
                {
                    s.text = text;
                }
                if let Some(v) = obj.get("mouse")
                    && let Ok(mouse) = serde_json::from_value(v.clone())
                {
                    s.mouse = mouse;
                }
                if let Some(v) = obj.get("keys")
                    && let Ok(keys) = serde_json::from_value(v.clone())
                {
                    s.keys = keys;
                }
            }
            clamp_settings(&mut s, &mut warnings);
            s
        }
    };

    SettingsLoadResult {
        settings,
        raw_root,
        warnings,
        mtime,
        parse_error: None,
    }
}

fn clamp_settings(s: &mut Settings, warnings: &mut Vec<String>) {
    if !(12.0..=60.0).contains(&s.font.size_px) {
        s.font.size_px = s.font.size_px.clamp(12.0, 60.0);
        warnings.push("font.size_px 범위를 12–60px로 보정했습니다.".into());
    }
    if !(1.1..=2.5).contains(&s.font.line_height) {
        s.font.line_height = s.font.line_height.clamp(1.1, 2.5);
        warnings.push("font.line_height 범위를 1.1–2.5배로 보정했습니다.".into());
    }
    if !(-1.0..=5.0).contains(&s.font.letter_px) {
        s.font.letter_px = s.font.letter_px.clamp(-1.0, 5.0);
        warnings.push("font.letter_px 범위를 -1–5px로 보정했습니다.".into());
    }
    if !(0.0..=2.0).contains(&s.font.paragraph_em) {
        s.font.paragraph_em = s.font.paragraph_em.clamp(0.0, 2.0);
    }
    if !(0.0..=3.0).contains(&s.font.indent_em) {
        s.font.indent_em = s.font.indent_em.clamp(0.0, 3.0);
    }
    for m in &mut s.view.margin_px {
        *m = m.clamp(0.0, 120.0);
    }
    s.view.max_column_px = s.view.max_column_px.clamp(320.0, 1600.0);
}

fn merge_json(base: &mut Value, overlay: Value) {
    match (base, overlay) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        merge_json(existing, v);
                    }
                    _ => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

/// Atomically write `settings.json` merging updated values into `raw_root` so unknown fields survive.
pub fn save_settings_checked(
    path: &Path,
    settings: &Settings,
    raw_root: &mut Value,
    expected_mtime: Option<SystemTime>,
    force_overwrite: bool,
) -> Result<Option<SystemTime>, StoreError> {
    if !force_overwrite
        && let (Some(expected), Some(current)) = (expected_mtime, file_mtime(path))
        && current != expected
    {
        return Err(StoreError::ExternalConflict);
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let updated = serde_json::to_value(settings)?;
    merge_json(raw_root, updated);
    let json = serde_json::to_string_pretty(raw_root)?;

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
    Ok(file_mtime(path))
}

/// Convenience helper for saving `settings.json` atomically without conflict checks.
pub fn save_settings_atomic(path: &Path, settings: &Settings) -> Result<(), StoreError> {
    let mut raw = if path.exists() {
        load_settings_detailed(path).raw_root
    } else {
        Value::Object(Map::new())
    };
    let _ = save_settings_checked(path, settings, &mut raw, None, true)?;
    Ok(())
}

/// Reset only `settings.json` to defaults (never touches `history.sqlite3`, T19).
pub fn reset_settings_only(path: &Path) -> Result<SettingsLoadResult, StoreError> {
    let defaults = Settings::default();
    let mut raw = serde_json::to_value(&defaults)?;
    let mtime = save_settings_checked(path, &defaults, &mut raw, None, true)?;
    Ok(SettingsLoadResult {
        settings: defaults,
        raw_root: raw,
        warnings: Vec::new(),
        mtime,
        parse_error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t15_preserves_unknown_fields_and_does_not_overwrite_corrupt_file() {
        let dir =
            std::env::temp_dir().join(format!("k-viewer-settings-t15-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("settings.json");

        // Unknown field preserved on save
        let initial = r#"{
  "schema_version": 1,
  "font": { "size_px": 24 },
  "ai_note": "keep me"
}"#;
        fs::write(&path, initial).expect("write");
        let mut res = load_settings_detailed(&path);
        assert!(res.parse_error.is_none());
        assert_eq!(res.settings.font.size_px, 24.0);
        res.settings.font.size_px = 26.0;
        let _ = save_settings_checked(&path, &res.settings, &mut res.raw_root, res.mtime, false)
            .expect("save");
        let saved_text = fs::read_to_string(&path).expect("read");
        assert!(saved_text.contains("\"ai_note\": \"keep me\""));

        // Corrupt JSON is preserved untouched
        let broken = "{ not valid json !!!";
        fs::write(&path, broken).expect("write broken");
        let bad = load_settings_detailed(&path);
        assert!(bad.parse_error.is_some());
        assert_eq!(fs::read_to_string(&path).expect("read broken"), broken);

        let _ = fs::remove_dir_all(&dir);
    }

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

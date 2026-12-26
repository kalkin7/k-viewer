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
                if let Some(v) = obj.get("startup")
                    && let Ok(startup) = serde_json::from_value(v.clone())
                {
                    s.startup = startup;
                }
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
                if let Some(v) = obj.get("slots")
                    && let Ok(slots) = serde_json::from_value(v.clone())
                {
                    s.slots = slots;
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
    if !(100..=900).contains(&s.font.weight) {
        s.font.weight = s.font.weight.clamp(100, 900);
        warnings.push("font.weight 범위를 100–900으로 보정했습니다.".into());
    }
    if !(0.0..=200.0).contains(&s.view.gap_px) {
        s.view.gap_px = s.view.gap_px.clamp(0.0, 200.0);
        warnings.push("view.gap_px 범위를 0–200px로 보정했습니다.".into());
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

/// Atomically replace `dst` with `src` without removing `dst` beforehand.
#[cfg(windows)]
pub(crate) fn atomic_replace_file(src: &Path, dst: &Path) -> Result<(), StoreError> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing_name: *const u16, new_name: *const u16, flags: u32) -> i32;
    }

    let src_w: Vec<u16> = src
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = dst
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err(StoreError::Io(std::io::Error::last_os_error()));
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn atomic_replace_file(src: &Path, dst: &Path) -> Result<(), StoreError> {
    fs::rename(src, dst)?;
    Ok(())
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
    // Replace `slots` and `keys` wholesale so deleted entries are removed from settings.json.
    if let Value::Object(root_map) = raw_root {
        root_map.insert("slots".to_string(), serde_json::to_value(&settings.slots)?);
        root_map.insert("keys".to_string(), serde_json::to_value(&settings.keys)?);
    }
    let json = serde_json::to_string_pretty(raw_root)?;

    let tmp_path = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
    }
    atomic_replace_file(&tmp_path, path)?;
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

    #[test]
    fn slot_deletion_clamping_and_partial_recovery() {
        let dir = std::env::temp_dir().join(format!("k-viewer-store-slots-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");

        let mut loaded = load_settings_detailed(&path);
        loaded.settings.slots.insert(
            "1".into(),
            reader_core::SettingsSlot {
                name: "테스트".into(),
                view: loaded.settings.view.clone(),
                font: loaded.settings.font.clone(),
                theme: loaded.settings.theme.clone(),
            },
        );
        let mt = save_settings_checked(&path, &loaded.settings, &mut loaded.raw_root, None, true)
            .expect("save slot");

        // Deleting slot must actually remove it from settings.json on disk.
        loaded.settings.slots.remove("1");
        let _ = save_settings_checked(&path, &loaded.settings, &mut loaded.raw_root, mt, false)
            .expect("delete slot");
        let reloaded = load_settings_detailed(&path);
        assert!(
            !reloaded.settings.slots.contains_key("1"),
            "deleted slot must not reappear"
        );

        // Partial fallback preserves slots and clamps weight / gap_px.
        let partial = r##"{
  "schema_version": 1,
  "view": { "mode": "INVALID_MODE" },
  "font": { "weight": 9999 },
  "slots": {
    "2": {
      "name": "야간",
      "view": { "mode": "single", "chrome": "normal", "alignment": "left", "max_column_px": 760, "gap_px": 999, "margin_px": [32, 36, 32, 36] },
      "font": { "family": "바탕", "weight": 400, "size_px": 20, "line_height": 1.7, "letter_px": 0, "paragraph_em": 0.4, "indent_em": 0, "wrap": "word" },
      "theme": { "preset": "dark", "custom": { "background": "#202225", "text": "#CDD0D3", "heading": "#ECEFF2", "muted": "#949BA4", "link": "#7CB8E8", "match_bg": "#5B4D25", "active_match": "#8E6A1C", "match_text": "#F5F6F8" } }
    }
  }
}"##;
        fs::write(&path, partial).expect("write partial");
        let rec = load_settings_detailed(&path);
        assert!(rec.parse_error.is_none());
        assert_eq!(rec.settings.font.weight, 900);
        assert!(rec.settings.slots.contains_key("2"));

        let clamp_only = r#"{"schema_version":1,"view":{"gap_px":500},"font":{"weight":50}}"#;
        fs::write(&path, clamp_only).expect("write clamp");
        let clamped = load_settings_detailed(&path);
        assert_eq!(clamped.settings.view.gap_px, 200.0);
        assert_eq!(clamped.settings.font.weight, 100);

        let _ = fs::remove_dir_all(&dir);
    }
}

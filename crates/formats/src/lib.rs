//! Format loaders for k-viewer (M0: minimal UTF-8 TXT loader).

use reader_core::{LoadedSection, SectionId};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("파일을 읽을 수 없습니다: {0}")]
    Io(#[from] std::io::Error),
    #[error("UTF-8 텍스트로 해석할 수 없습니다 (M1에서 다중 인코딩 판별 추가 예정): {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}

/// Normalize UTF-8 BOM and CRLF/CR line endings to LF without modifying the source file.
pub fn normalize_text(raw: &str) -> String {
    let stripped = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    stripped.replace("\r\n", "\n").replace('\r', "\n")
}

/// Load a UTF-8 TXT file into a single normalized section (M0 scope).
pub fn load_utf8_txt(path: &Path) -> Result<LoadedSection, FormatError> {
    let bytes = std::fs::read(path)?;
    let raw = String::from_utf8(bytes)?;
    let title = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "문서.txt".to_string());
    Ok(LoadedSection {
        id: SectionId::txt_main(),
        title,
        text: normalize_text(&raw),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_bom_and_unifies_newlines() {
        let input = "\u{FEFF}첫줄\r\n둘째줄\r셋째줄\n";
        assert_eq!(normalize_text(input), "첫줄\n둘째줄\n셋째줄\n");
    }
}

//! R06 safe in-memory reader for TXT novels stored inside ZIP archives.
//! Reuses `SafeZipArchive` limits (T06) and never extracts files to disk.

use crate::zip_safe::{SafeZipArchive, ZipError, ZipLimits};
use crate::{FormatError, TextEncoding, TxtDocument, decode_txt_bytes};
use reader_core::{ArchiveKind, natural_cmp};
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ZipTxtError {
    #[error("{0}")]
    Zip(#[from] ZipError),
    #[error("{0}")]
    Format(#[from] FormatError),
    #[error("7z 오류: {0}")]
    SevenZ(String),
    #[error("암호화된 압축 파일은 열 수 없습니다.")]
    EncryptedArchive,
    #[error("중첩된 압축 파일(.zip/.7z/.rar)은 열 수 없습니다.")]
    NestedArchiveNotSupported,
    #[error("압축 파일 안에 읽을 수 있는 TXT 파일이 없습니다.")]
    NoTxtEntries,
    #[error("지원하지 않는 압축 내부 항목입니다: {0}")]
    UnsupportedEntry(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipTxtEntry {
    pub entry_index: usize,
    pub internal_path: String,
    pub display_name: String,
    pub cp949_candidate: Option<String>,
    pub utf8_flag: bool,
    pub uncompressed_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipTxtCatalog {
    pub kind: ArchiveKind,
    pub zip_path: Option<PathBuf>,
    pub zip_name: String,
    pub entries: Vec<ZipTxtEntry>,
    pub has_nested_zip: bool,
}

impl ZipTxtCatalog {
    pub fn single_entry(&self) -> Option<&ZipTxtEntry> {
        if self.entries.len() == 1 {
            self.entries.first()
        } else {
            None
        }
    }

    pub fn has_cp949_candidates(&self) -> bool {
        self.entries.iter().any(|e| e.cp949_candidate.is_some())
    }
}

pub(crate) fn is_nested_archive_path(path: &str) -> bool {
    has_ext_ignore_case(path, "zip")
        || has_ext_ignore_case(path, "7z")
        || has_ext_ignore_case(path, "rar")
}

pub(crate) fn has_ext_ignore_case(path: &str, ext: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, e)| e.eq_ignore_ascii_case(ext))
}

pub(crate) fn file_basename(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

pub fn inspect_zip_txt_reader<R: Read + Seek>(
    reader: R,
    zip_path: Option<PathBuf>,
    zip_name: String,
    limits: ZipLimits,
) -> Result<ZipTxtCatalog, ZipTxtError> {
    let archive = SafeZipArchive::open(reader, limits)?;
    let mut entries = Vec::new();
    let mut has_nested_zip = false;

    for info in archive.entry_infos() {
        if info.normalized_path.starts_with("__MACOSX/") {
            continue;
        }
        if is_nested_archive_path(&info.normalized_path) {
            has_nested_zip = true;
            continue;
        }
        if !has_ext_ignore_case(&info.normalized_path, "txt") {
            continue;
        }
        let display_name = file_basename(&info.normalized_path);
        entries.push(ZipTxtEntry {
            entry_index: info.entry_index,
            internal_path: info.normalized_path,
            display_name,
            cp949_candidate: info.cp949_path,
            utf8_flag: info.utf8_flag,
            uncompressed_size: info.uncompressed_size,
        });
    }

    entries.sort_by(|a, b| {
        natural_cmp(&a.internal_path, &b.internal_path)
            .then_with(|| a.entry_index.cmp(&b.entry_index))
    });

    if entries.is_empty() {
        if has_nested_zip {
            return Err(ZipTxtError::NestedArchiveNotSupported);
        }
        return Err(ZipTxtError::NoTxtEntries);
    }

    Ok(ZipTxtCatalog {
        kind: ArchiveKind::Zip,
        zip_path,
        zip_name,
        entries,
        has_nested_zip,
    })
}

pub fn inspect_zip_txt_file(path: &Path) -> Result<ZipTxtCatalog, ZipTxtError> {
    let file = File::open(path).map_err(ZipError::Io)?;
    let zip_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    inspect_zip_txt_reader(
        file,
        Some(path.to_path_buf()),
        zip_name,
        ZipLimits::default(),
    )
}

pub fn inspect_zip_txt_bytes(
    bytes: &[u8],
    zip_name: &str,
    limits: ZipLimits,
) -> Result<ZipTxtCatalog, ZipTxtError> {
    let cursor = Cursor::new(bytes);
    inspect_zip_txt_reader(cursor, None, zip_name.to_string(), limits)
}

pub(crate) fn validate_txt_entry_kind(entry: &ZipTxtEntry) -> Result<(), ZipTxtError> {
    if is_nested_archive_path(&entry.internal_path) {
        return Err(ZipTxtError::NestedArchiveNotSupported);
    }
    if !has_ext_ignore_case(&entry.internal_path, "txt") {
        return Err(ZipTxtError::UnsupportedEntry(entry.internal_path.clone()));
    }
    Ok(())
}

pub fn load_zip_txt_entry_from_file(
    zip_path: &Path,
    entry: &ZipTxtEntry,
    override_encoding: Option<TextEncoding>,
) -> Result<TxtDocument, ZipTxtError> {
    validate_txt_entry_kind(entry)?;
    let file = File::open(zip_path).map_err(ZipError::Io)?;
    let mut archive = SafeZipArchive::open(file, ZipLimits::default())?;
    let bytes = archive.read_entry_by_index(entry.entry_index)?;
    let mut doc = decode_txt_bytes(&bytes, &entry.display_name, override_encoding)?;
    doc.path = Some(zip_path.to_path_buf());
    Ok(doc)
}

pub fn load_zip_txt_entry_from_bytes(
    zip_bytes: &[u8],
    entry: &ZipTxtEntry,
    override_encoding: Option<TextEncoding>,
    limits: ZipLimits,
) -> Result<TxtDocument, ZipTxtError> {
    validate_txt_entry_kind(entry)?;
    let cursor = Cursor::new(zip_bytes);
    let mut archive = SafeZipArchive::open(cursor, limits)?;
    let bytes = archive.read_entry_by_index(entry.entry_index)?;
    Ok(decode_txt_bytes(
        &bytes,
        &entry.display_name,
        override_encoding,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip_safe::ZipBuilder;
    use encoding_rs::EUC_KR;

    #[test]
    fn t13_zip_txt_natural_sort_filters_non_txt_and_blocks_nested_zip() {
        let mut zb = ZipBuilder::new();
        zb.add_deflated("10화.txt", "제10화 끝자락".as_bytes());
        zb.add_deflated("note.md", b"# memo");
        zb.add_deflated("inner.zip", b"PK\x03\x04dummy");
        zb.add_deflated("2화.txt", "제2화 시작".as_bytes());
        let bytes = zb.build();

        let catalog =
            inspect_zip_txt_bytes(&bytes, "소설.zip", ZipLimits::default()).expect("catalog");
        assert!(catalog.has_nested_zip);
        let names: Vec<_> = catalog
            .entries
            .iter()
            .map(|e| e.internal_path.as_str())
            .collect();
        assert_eq!(names, vec!["2화.txt", "10화.txt"]);
        assert!(catalog.single_entry().is_none());

        let doc2 =
            load_zip_txt_entry_from_bytes(&bytes, &catalog.entries[0], None, ZipLimits::default())
                .expect("read 2");
        assert_eq!(&*doc2.text, "제2화 시작");

        // Explicitly rejecting a nested zip entry.
        let fake_nested = ZipTxtEntry {
            entry_index: 2,
            internal_path: "inner.zip".into(),
            display_name: "inner.zip".into(),
            cp949_candidate: None,
            utf8_flag: true,
            uncompressed_size: 8,
        };
        assert!(matches!(
            load_zip_txt_entry_from_bytes(&bytes, &fake_nested, None, ZipLimits::default()),
            Err(ZipTxtError::NestedArchiveNotSupported)
        ));

        // Archive containing only nested zip returns NestedArchiveNotSupported.
        let mut nested_only = ZipBuilder::new();
        nested_only.add_stored("nested.zip", b"PK\x03\x04");
        let nested_bytes = nested_only.build();
        assert!(matches!(
            inspect_zip_txt_bytes(&nested_bytes, "nested_only.zip", ZipLimits::default()),
            Err(ZipTxtError::NestedArchiveNotSupported)
        ));
    }

    #[test]
    fn t13_single_txt_zip_auto_selects_and_reads_without_extracting() {
        let mut zb = ZipBuilder::new();
        zb.add_deflated("단편.txt", "한 편의 짧은 이야기입니다.".as_bytes());
        zb.add_stored("cover.jpg", b"not-a-txt");
        let bytes = zb.build();

        let catalog =
            inspect_zip_txt_bytes(&bytes, "단편.zip", ZipLimits::default()).expect("single");
        let single = catalog.single_entry().expect("single_entry");
        assert_eq!(single.display_name, "단편.txt");
        let doc = load_zip_txt_entry_from_bytes(&bytes, single, None, ZipLimits::default())
            .expect("decode single");
        assert_eq!(&*doc.text, "한 편의 짧은 이야기입니다.");
    }

    #[test]
    fn t13_cp949_filename_without_utf8_flag_decodes_cleanly() {
        let (encoded_name, _, had_err) = EUC_KR.encode("2화_귀환.txt");
        assert!(!had_err);
        let (encoded_body, _, had_body_err) = EUC_KR.encode("돌아온 밤이었다.");
        assert!(!had_body_err);

        let mut zb = ZipBuilder::new();
        zb.add_raw_bytes_entry(&encoded_name, &encoded_body, true, 0);
        let bytes = zb.build();

        let catalog =
            inspect_zip_txt_bytes(&bytes, "cp949.zip", ZipLimits::default()).expect("catalog");
        assert_eq!(catalog.entries.len(), 1);
        assert!(!catalog.entries[0].utf8_flag);
        assert_eq!(catalog.entries[0].display_name, "2화_귀환.txt");

        let doc =
            load_zip_txt_entry_from_bytes(&bytes, &catalog.entries[0], None, ZipLimits::default())
                .expect("read cp949 body");
        assert_eq!(&*doc.text, "돌아온 밤이었다.");
    }

    #[test]
    fn t06_zip_txt_enforces_traversal_and_size_limits() {
        for bad_name in ["../escape.txt", "/abs.txt", "C:\\evil.txt"] {
            let mut zb = ZipBuilder::new();
            zb.add_stored(bad_name, b"evil");
            let bytes = zb.build();
            let err = inspect_zip_txt_bytes(&bytes, "bad.zip", ZipLimits::default())
                .expect_err("must reject traversal");
            assert!(
                matches!(err, ZipTxtError::Zip(ZipError::PathTraversal { .. })),
                "expected PathTraversal for {bad_name}, got {err:?}"
            );
        }

        // Single-entry limit
        let mut big = ZipBuilder::new();
        big.add_deflated("big.txt", &vec![b'a'; 1024]);
        let big_bytes = big.build();
        let tight_entry = ZipLimits {
            max_entries: 10,
            max_entry_bytes: 512,
            max_total_bytes: 4096,
        };
        assert!(matches!(
            inspect_zip_txt_bytes(&big_bytes, "big.zip", tight_entry),
            Err(ZipTxtError::Zip(ZipError::EntryTooLarge { .. }))
        ));

        // Total-size limit
        let mut total = ZipBuilder::new();
        total.add_deflated("1.txt", &vec![b'a'; 400]);
        total.add_deflated("2.txt", &vec![b'b'; 400]);
        let total_bytes = total.build();
        let tight_total = ZipLimits {
            max_entries: 10,
            max_entry_bytes: 512,
            max_total_bytes: 600,
        };
        assert!(matches!(
            inspect_zip_txt_bytes(&total_bytes, "total.zip", tight_total),
            Err(ZipTxtError::Zip(ZipError::TotalTooLarge { .. }))
        ));

        // Entry-count limit
        let mut many = ZipBuilder::new();
        for i in 0..5 {
            many.add_stored(&format!("{i}.txt"), b"x");
        }
        let many_bytes = many.build();
        let tight_count = ZipLimits {
            max_entries: 3,
            max_entry_bytes: 1024,
            max_total_bytes: 4096,
        };
        assert!(matches!(
            inspect_zip_txt_bytes(&many_bytes, "many.zip", tight_count),
            Err(ZipTxtError::Zip(ZipError::TooManyEntries { .. }))
        ));
    }
}

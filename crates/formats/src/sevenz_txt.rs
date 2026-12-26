//! Safe in-memory reader for TXT novels stored inside `.7z` archives.
//! Uses pure-Rust `sevenz-rust2` (Apache-2.0), never extracts to disk, and enforces `T06` limits.

use crate::zip_safe::{ZipError, ZipLimits, validate_zip_entry_path};
use crate::zip_txt::{
    ZipTxtCatalog, ZipTxtEntry, ZipTxtError, file_basename, has_ext_ignore_case,
    is_nested_archive_path, validate_txt_entry_kind,
};
use crate::{TextEncoding, TxtDocument, decode_txt_bytes};
use reader_core::{ArchiveKind, natural_cmp};
use sevenz_rust2::{
    Archive, ArchiveReader, BlockDecoder, EncoderMethod, Error as SevenZError, Password,
};
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

fn map_7z_error(err: SevenZError) -> ZipTxtError {
    match err {
        SevenZError::PasswordRequired | SevenZError::MaybeBadPassword(_) => {
            ZipTxtError::EncryptedArchive
        }
        SevenZError::Unsupported(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("aes") || lower.contains("encrypt") || lower.contains("password") {
                ZipTxtError::EncryptedArchive
            } else {
                ZipTxtError::SevenZ(msg.into_owned())
            }
        }
        SevenZError::UnsupportedCompressionMethod(m) => {
            let lower = m.to_ascii_lowercase();
            if lower.contains("aes") || lower.contains("encrypt") {
                ZipTxtError::EncryptedArchive
            } else {
                ZipTxtError::SevenZ(format!("지원하지 않는 압축 방식: {m}"))
            }
        }
        SevenZError::BadSignature(_) => {
            ZipTxtError::SevenZ("유효한 7z 파일 시그니처가 아닙니다.".into())
        }
        SevenZError::ChecksumVerificationFailed | SevenZError::NextHeaderCrcMismatch => {
            ZipTxtError::SevenZ("7z 체크섬(CRC) 검증에 실패했습니다.".into())
        }
        other => ZipTxtError::SevenZ(format!("{other}")),
    }
}

fn validate_7z_archive_limits(archive: &Archive, limits: ZipLimits) -> Result<(), ZipTxtError> {
    for block in &archive.blocks {
        if block
            .coders
            .iter()
            .any(|c| c.encoder_method_id() == EncoderMethod::ID_AES256_SHA256)
        {
            return Err(ZipTxtError::EncryptedArchive);
        }
    }
    if archive.files.len() > limits.max_entries {
        return Err(ZipTxtError::Zip(ZipError::TooManyEntries {
            count: archive.files.len(),
            limit: limits.max_entries,
        }));
    }
    let mut total_bytes: u64 = 0;
    for f in &archive.files {
        if f.is_directory || f.is_anti_item {
            continue;
        }
        let norm = validate_zip_entry_path(&f.name)?;
        if f.size > limits.max_entry_bytes {
            return Err(ZipTxtError::Zip(ZipError::EntryTooLarge {
                entry: norm,
                limit: limits.max_entry_bytes,
            }));
        }
        total_bytes = total_bytes.checked_add(f.size).ok_or_else(|| {
            ZipTxtError::Zip(ZipError::TotalTooLarge {
                entry: norm.clone(),
                limit: limits.max_total_bytes,
            })
        })?;
        if total_bytes > limits.max_total_bytes {
            return Err(ZipTxtError::Zip(ZipError::TotalTooLarge {
                entry: norm,
                limit: limits.max_total_bytes,
            }));
        }
    }
    Ok(())
}

pub fn inspect_7z_txt_reader<R: Read + Seek>(
    mut reader: R,
    archive_path: Option<PathBuf>,
    archive_name: String,
    limits: ZipLimits,
) -> Result<ZipTxtCatalog, ZipTxtError> {
    let archive = Archive::read(&mut reader, &Password::empty()).map_err(map_7z_error)?;
    validate_7z_archive_limits(&archive, limits)?;

    let mut entries = Vec::new();
    let mut has_nested_zip = false;

    for (entry_index, f) in archive.files.iter().enumerate() {
        if f.is_directory || f.is_anti_item {
            continue;
        }
        let norm = validate_zip_entry_path(&f.name)?;
        if norm.starts_with("__MACOSX/") {
            continue;
        }
        if is_nested_archive_path(&norm) {
            has_nested_zip = true;
            continue;
        }
        if !has_ext_ignore_case(&norm, "txt") {
            continue;
        }
        entries.push(ZipTxtEntry {
            entry_index,
            display_name: file_basename(&norm),
            internal_path: norm,
            cp949_candidate: None,
            utf8_flag: true,
            uncompressed_size: f.size,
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
        kind: ArchiveKind::SevenZ,
        zip_path: archive_path,
        zip_name: archive_name,
        entries,
        has_nested_zip,
    })
}

pub fn inspect_7z_txt_file(path: &Path) -> Result<ZipTxtCatalog, ZipTxtError> {
    let file = File::open(path).map_err(ZipError::Io)?;
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    inspect_7z_txt_reader(file, Some(path.to_path_buf()), name, ZipLimits::default())
}

pub fn inspect_7z_txt_bytes(
    bytes: &[u8],
    name: &str,
    limits: ZipLimits,
) -> Result<ZipTxtCatalog, ZipTxtError> {
    let cursor = Cursor::new(bytes);
    inspect_7z_txt_reader(cursor, None, name.to_string(), limits)
}

fn read_7z_entry_bytes<R: Read + Seek>(
    mut reader: R,
    entry: &ZipTxtEntry,
    limits: ZipLimits,
) -> Result<Vec<u8>, ZipTxtError> {
    validate_txt_entry_kind(entry)?;
    let archive_reader =
        ArchiveReader::new(&mut reader, Password::empty()).map_err(map_7z_error)?;
    let archive = archive_reader.archive();
    validate_7z_archive_limits(archive, limits)?;

    let Some(file) = archive.files.get(entry.entry_index) else {
        return Err(ZipTxtError::Zip(ZipError::NotFound(
            entry.internal_path.clone(),
        )));
    };
    let norm = validate_zip_entry_path(&file.name)?;
    if is_nested_archive_path(&norm) {
        return Err(ZipTxtError::NestedArchiveNotSupported);
    }
    if !has_ext_ignore_case(&norm, "txt") {
        return Err(ZipTxtError::UnsupportedEntry(norm));
    }
    if !file.has_stream || file.size == 0 {
        return Ok(Vec::new());
    }
    if file.size > limits.max_entry_bytes {
        return Err(ZipTxtError::Zip(ZipError::EntryTooLarge {
            entry: norm,
            limit: limits.max_entry_bytes,
        }));
    }

    let Some(block_index) = archive
        .stream_map
        .file_block_index
        .get(entry.entry_index)
        .copied()
        .flatten()
    else {
        return Ok(Vec::new());
    };

    let archive_owned = archive.clone();
    drop(archive_reader);

    let target_ptr = &archive_owned.files[entry.entry_index] as *const _;
    let mut decoded_in_block: u64 = 0;
    let mut result: Option<Vec<u8>> = None;
    let mut limit_err: Option<ZipTxtError> = None;

    let decode_res = BlockDecoder::new(
        1,
        block_index,
        &archive_owned,
        &Password::empty(),
        &mut reader,
    )
    .for_each_entries(&mut |ae, r| {
        let is_target = std::ptr::eq(ae, target_ptr);
        let mut scratch = [0u8; 16 * 1024];
        let mut buf = if is_target {
            Vec::with_capacity((ae.size as usize).min(1024 * 1024))
        } else {
            Vec::new()
        };
        loop {
            let n = r.read(&mut scratch)?;
            if n == 0 {
                break;
            }
            decoded_in_block = decoded_in_block.saturating_add(n as u64);
            if decoded_in_block > limits.max_total_bytes {
                limit_err = Some(ZipTxtError::Zip(ZipError::TotalTooLarge {
                    entry: ae.name.clone(),
                    limit: limits.max_total_bytes,
                }));
                return Ok(false);
            }
            if is_target {
                let next_len = (buf.len() as u64).saturating_add(n as u64);
                if next_len > limits.max_entry_bytes {
                    limit_err = Some(ZipTxtError::Zip(ZipError::EntryTooLarge {
                        entry: ae.name.clone(),
                        limit: limits.max_entry_bytes,
                    }));
                    return Ok(false);
                }
                buf.extend_from_slice(&scratch[..n]);
            }
        }
        if is_target {
            result = Some(buf);
            Ok(false)
        } else {
            Ok(true)
        }
    });

    if let Some(err) = limit_err {
        return Err(err);
    }
    decode_res.map_err(map_7z_error)?;
    result.ok_or_else(|| ZipTxtError::Zip(ZipError::NotFound(entry.internal_path.clone())))
}

pub fn load_7z_txt_entry_from_file(
    archive_path: &Path,
    entry: &ZipTxtEntry,
    override_encoding: Option<TextEncoding>,
) -> Result<TxtDocument, ZipTxtError> {
    let file = File::open(archive_path).map_err(ZipError::Io)?;
    let bytes = read_7z_entry_bytes(file, entry, ZipLimits::default())?;
    let mut doc = decode_txt_bytes(&bytes, &entry.display_name, override_encoding)?;
    doc.path = Some(archive_path.to_path_buf());
    Ok(doc)
}

pub fn load_7z_txt_entry_from_bytes(
    archive_bytes: &[u8],
    entry: &ZipTxtEntry,
    override_encoding: Option<TextEncoding>,
    limits: ZipLimits,
) -> Result<TxtDocument, ZipTxtError> {
    let cursor = Cursor::new(archive_bytes);
    let bytes = read_7z_entry_bytes(cursor, entry, limits)?;
    Ok(decode_txt_bytes(
        &bytes,
        &entry.display_name,
        override_encoding,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter};

    fn build_7z(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        let mut writer = ArchiveWriter::new(&mut cursor).expect("7z writer");
        for (name, data) in entries {
            let entry = ArchiveEntry::new_file(name);
            writer
                .push_archive_entry(entry, Some(Cursor::new(*data)))
                .expect("push entry");
        }
        writer.finish().expect("finish 7z");
        cursor.into_inner()
    }

    #[test]
    fn t13_7z_txt_natural_sort_filters_non_txt_and_blocks_nested_archive() {
        let bytes = build_7z(&[
            ("10화.txt", "제10화 끝자락".as_bytes()),
            ("memo.md", b"# ignore"),
            ("nested.7z", b"7z\xBC\xAF\x27\x1C"),
            ("2화.txt", "제2화 시작".as_bytes()),
        ]);

        let catalog = inspect_7z_txt_bytes(&bytes, "소설.7z", ZipLimits::default()).expect("cat");
        assert_eq!(catalog.kind, ArchiveKind::SevenZ);
        assert!(catalog.has_nested_zip);
        let names: Vec<_> = catalog
            .entries
            .iter()
            .map(|e| e.internal_path.as_str())
            .collect();
        assert_eq!(names, vec!["2화.txt", "10화.txt"]);

        let doc2 =
            load_7z_txt_entry_from_bytes(&bytes, &catalog.entries[0], None, ZipLimits::default())
                .expect("read 2");
        assert_eq!(&*doc2.text, "제2화 시작");

        let fake_nested = ZipTxtEntry {
            entry_index: 2,
            internal_path: "nested.7z".into(),
            display_name: "nested.7z".into(),
            cp949_candidate: None,
            utf8_flag: true,
            uncompressed_size: 6,
        };
        assert!(matches!(
            load_7z_txt_entry_from_bytes(&bytes, &fake_nested, None, ZipLimits::default()),
            Err(ZipTxtError::NestedArchiveNotSupported)
        ));
    }

    #[test]
    fn t13_single_txt_7z_auto_selects_and_reads_in_memory() {
        let bytes = build_7z(&[
            ("단편.txt", "한 편의 짧은 7z 이야기입니다.".as_bytes()),
            ("cover.png", b"not-a-txt"),
        ]);
        let catalog =
            inspect_7z_txt_bytes(&bytes, "단편.7z", ZipLimits::default()).expect("single");
        let single = catalog.single_entry().expect("single_entry");
        assert_eq!(single.display_name, "단편.txt");
        let doc = load_7z_txt_entry_from_bytes(&bytes, single, None, ZipLimits::default())
            .expect("decode single");
        assert_eq!(&*doc.text, "한 편의 짧은 7z 이야기입니다.");
    }

    #[test]
    fn t06_7z_txt_enforces_traversal_and_size_limits() {
        for bad_name in ["../escape.txt", "/abs.txt", "C:\\evil.txt"] {
            let bytes = build_7z(&[(bad_name, b"evil")]);
            let err = inspect_7z_txt_bytes(&bytes, "bad.7z", ZipLimits::default())
                .expect_err("must reject traversal");
            assert!(
                matches!(err, ZipTxtError::Zip(ZipError::PathTraversal { .. })),
                "expected PathTraversal for {bad_name}, got {err:?}"
            );
        }

        let big_bytes = build_7z(&[("big.txt", &vec![b'a'; 1024])]);
        let tight_entry = ZipLimits {
            max_entries: 10,
            max_entry_bytes: 512,
            max_total_bytes: 4096,
        };
        assert!(matches!(
            inspect_7z_txt_bytes(&big_bytes, "big.7z", tight_entry),
            Err(ZipTxtError::Zip(ZipError::EntryTooLarge { .. }))
        ));

        let total_bytes = build_7z(&[("1.txt", &vec![b'a'; 400]), ("2.txt", &vec![b'b'; 400])]);
        let tight_total = ZipLimits {
            max_entries: 10,
            max_entry_bytes: 512,
            max_total_bytes: 600,
        };
        assert!(matches!(
            inspect_7z_txt_bytes(&total_bytes, "total.7z", tight_total),
            Err(ZipTxtError::Zip(ZipError::TotalTooLarge { .. }))
        ));

        let many_bytes = build_7z(&[
            ("1.txt", b"a"),
            ("2.txt", b"b"),
            ("3.txt", b"c"),
            ("4.txt", b"d"),
        ]);
        let tight_count = ZipLimits {
            max_entries: 3,
            max_entry_bytes: 1024,
            max_total_bytes: 4096,
        };
        assert!(matches!(
            inspect_7z_txt_bytes(&many_bytes, "many.7z", tight_count),
            Err(ZipTxtError::Zip(ZipError::TooManyEntries { .. }))
        ));
    }
}

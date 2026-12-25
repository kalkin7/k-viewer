//! Safe, in-memory ZIP reader enforcing R04 security limits without extracting to disk.

use crc32fast::Hasher as Crc32Hasher;
use encoding_rs::EUC_KR;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use percent_encoding::percent_decode_str;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use thiserror::Error;

pub const MAX_ZIP_ENTRIES: usize = 10_000;
pub const MAX_ZIP_ENTRY_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_ZIP_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_CENTRAL_DIR_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 20_000_000;

const SIG_LOCAL_FILE_HEADER: u32 = 0x0403_4B50;
const SIG_CENTRAL_DIR_HEADER: u32 = 0x0201_4B50;
const SIG_EOCD: u32 = 0x0605_4B50;
const SIG_ZIP64_LOCATOR: u32 = 0x0706_4B50;
const SIG_ZIP64_EOCD: u32 = 0x0606_4B50;
const FLAG_ENCRYPTED: u16 = 0x0001;
const FLAG_UTF8: u16 = 0x0800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZipLimits {
    pub max_entries: usize,
    pub max_entry_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for ZipLimits {
    fn default() -> Self {
        Self {
            max_entries: MAX_ZIP_ENTRIES,
            max_entry_bytes: MAX_ZIP_ENTRY_BYTES,
            max_total_bytes: MAX_ZIP_TOTAL_BYTES,
        }
    }
}

#[derive(Debug, Error)]
pub enum ZipError {
    #[error("파일을 읽을 수 없습니다: {0}")]
    Io(#[from] std::io::Error),
    #[error("손상된 ZIP 컨테이너입니다: {0}")]
    Corrupt(String),
    #[error("암호화된 항목이 포함되어 있습니다: {entry}")]
    Encrypted { entry: String },
    #[error("허용되지 않은 경로입니다: {entry}")]
    PathTraversal { entry: String },
    #[error("압축 항목 수가 한도({limit}개)를 초과했습니다: {count}개")]
    TooManyEntries { count: usize, limit: usize },
    #[error("단일 항목({entry}) 해제 크기가 한도({limit}바이트)를 초과했습니다")]
    EntryTooLarge { entry: String, limit: u64 },
    #[error("전체 해제 크기가 한도({limit}바이트)를 초과했습니다 ({entry})")]
    TotalTooLarge { entry: String, limit: u64 },
    #[error("지원하지 않는 압축 방식({method})입니다: {entry}")]
    UnsupportedCompression { entry: String, method: u16 },
    #[error("압축 항목을 찾을 수 없습니다: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone)]
pub enum ZipSource {
    File(PathBuf),
    Bytes(Arc<[u8]>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntryInfo {
    pub entry_index: usize,
    pub normalized_path: String,
    pub cp949_path: Option<String>,
    pub utf8_flag: bool,
    pub uncompressed_size: u64,
    pub is_encrypted: bool,
}

#[derive(Debug, Clone)]
struct ZipEntryMeta {
    entry_index: usize,
    name: String,
    cp949_path: Option<String>,
    flags: u16,
    method: u16,
    crc32: u32,
    compressed_size: u64,
    uncompressed_size: u64,
    local_header_offset: u64,
}

/// Validate and normalize a raw ZIP entry path.
/// Rejects empty names, NUL bytes, absolute paths, drive letters, and any `..` segment.
pub fn validate_zip_entry_path(raw: &str) -> Result<String, ZipError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(ZipError::PathTraversal {
            entry: raw.to_string(),
        });
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(ZipError::PathTraversal {
            entry: raw.to_string(),
        });
    }
    let normalized = raw.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    if let Some(first) = parts.first()
        && first.contains(':')
    {
        return Err(ZipError::PathTraversal {
            entry: raw.to_string(),
        });
    }
    let mut clean = Vec::new();
    for part in parts {
        match part {
            "" | "." => continue,
            ".." => {
                return Err(ZipError::PathTraversal {
                    entry: raw.to_string(),
                });
            }
            seg => clean.push(seg),
        }
    }
    if clean.is_empty() {
        return Err(ZipError::PathTraversal {
            entry: raw.to_string(),
        });
    }
    Ok(clean.join("/"))
}

/// Returns true if an `href` / `src` points to a remote or non-archive URI scheme.
pub fn is_external_uri(href: &str) -> bool {
    let trimmed = href.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return false;
    }
    if trimmed.starts_with("//") {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    for scheme in [
        "http:",
        "https:",
        "file:",
        "data:",
        "javascript:",
        "mailto:",
        "ftp:",
    ] {
        if lower.starts_with(scheme) {
            return true;
        }
    }
    // Generic RFC3986 scheme check (letters before ':'), avoiding Windows drive letters handled separately.
    if let Some(colon) = trimmed.find(':') {
        let slash = trimmed.find('/').unwrap_or(trimmed.len());
        if colon > 1
            && colon < slash
            && trimmed[..colon]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        {
            return true;
        }
    }
    false
}

/// Split an `href` into `(path_part, optional_fragment)` with percent-decoding on both.
pub fn split_href_and_fragment(raw_href: &str) -> (String, Option<String>) {
    let trimmed = raw_href.trim();
    match trimmed.split_once('#') {
        Some((path, frag)) => {
            let decoded_path = percent_decode_str(path).decode_utf8_lossy().into_owned();
            let decoded_frag = percent_decode_str(frag).decode_utf8_lossy().into_owned();
            let frag_opt = if decoded_frag.is_empty() {
                None
            } else {
                Some(decoded_frag)
            };
            (decoded_path, frag_opt)
        }
        None => (
            percent_decode_str(trimmed).decode_utf8_lossy().into_owned(),
            None,
        ),
    }
}

/// Resolve a relative EPUB resource path against `base_file` (normalized archive path).
/// Rejects external URIs, absolute paths, drive letters, and root escapes (`..`).
pub fn resolve_relative_epub_path(base_file: &str, href: &str) -> Result<String, ZipError> {
    let trimmed = href.trim();
    if is_external_uri(trimmed) {
        return Err(ZipError::PathTraversal {
            entry: trimmed.to_string(),
        });
    }
    let decoded = percent_decode_str(trimmed).decode_utf8_lossy().into_owned();
    if decoded.is_empty() || decoded.contains('\0') {
        return Err(ZipError::PathTraversal { entry: decoded });
    }
    if decoded.starts_with('/') || decoded.starts_with('\\') {
        return Err(ZipError::PathTraversal { entry: decoded });
    }
    let norm = decoded.replace('\\', "/");
    if let Some(first) = norm.split('/').next()
        && first.contains(':')
    {
        return Err(ZipError::PathTraversal { entry: decoded });
    }

    let mut stack: Vec<&str> = Vec::new();
    let base_norm = base_file.replace('\\', "/");
    if let Some((parent, _)) = base_norm.rsplit_once('/') {
        for seg in parent.split('/') {
            if !seg.is_empty() && seg != "." {
                stack.push(seg);
            }
        }
    }

    for seg in norm.split('/') {
        match seg {
            "" | "." => continue,
            ".." => {
                if stack.pop().is_none() {
                    return Err(ZipError::PathTraversal { entry: decoded });
                }
            }
            s => stack.push(s),
        }
    }

    if stack.is_empty() {
        return Err(ZipError::PathTraversal { entry: decoded });
    }
    Ok(stack.join("/"))
}

fn read_u16_le(buf: &[u8], off: usize) -> Result<u16, ZipError> {
    let slice = buf
        .get(off..off + 2)
        .ok_or_else(|| ZipError::Corrupt("예기치 않은 헤더 끝(u16)".into()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32, ZipError> {
    let slice = buf
        .get(off..off + 4)
        .ok_or_else(|| ZipError::Corrupt("예기치 않은 헤더 끝(u32)".into()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(buf: &[u8], off: usize) -> Result<u64, ZipError> {
    let slice = buf
        .get(off..off + 8)
        .ok_or_else(|| ZipError::Corrupt("예기치 않은 헤더 끝(u64)".into()))?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn decode_entry_name(raw: &[u8], flags: u16) -> String {
    if flags & FLAG_UTF8 != 0 {
        return String::from_utf8_lossy(raw).into_owned();
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    let (decoded, _, _) = EUC_KR.decode(raw);
    decoded.into_owned()
}

pub struct SafeZipArchive<R: Read + Seek> {
    reader: R,
    limits: ZipLimits,
    entry_list: Vec<ZipEntryMeta>,
    entries_by_name: HashMap<String, usize>,
    ordered_names: Vec<String>,
    total_decompressed: u64,
}

impl<R: Read + Seek> SafeZipArchive<R> {
    pub fn open(mut reader: R, limits: ZipLimits) -> Result<Self, ZipError> {
        let file_len = reader.seek(SeekFrom::End(0))?;
        if file_len < 22 {
            return Err(ZipError::Corrupt("ZIP 파일이 너무 짧습니다.".into()));
        }
        let scan_len = file_len.min(65_536 + 22);
        let scan_start = file_len - scan_len;
        reader.seek(SeekFrom::Start(scan_start))?;
        let mut tail = vec![0u8; scan_len as usize];
        reader.read_exact(&mut tail)?;

        let mut eocd_pos = None;
        if tail.len() >= 22 {
            let mut i = tail.len() - 22;
            loop {
                if read_u32_le(&tail, i)? == SIG_EOCD {
                    let comment_len = read_u16_le(&tail, i + 20)? as usize;
                    if i + 22 + comment_len == tail.len() {
                        eocd_pos = Some(i);
                        break;
                    }
                }
                if i == 0 {
                    break;
                }
                i -= 1;
            }
        }
        let eocd_rel = eocd_pos
            .ok_or_else(|| ZipError::Corrupt("ZIP EOCD 레코드를 찾을 수 없습니다.".into()))?;
        let eocd_abs = scan_start + eocd_rel as u64;

        let mut entry_count = read_u16_le(&tail, eocd_rel + 10)? as u64;
        let mut cd_size = read_u32_le(&tail, eocd_rel + 12)? as u64;
        let mut cd_offset = read_u32_le(&tail, eocd_rel + 16)? as u64;

        // Handle ZIP64 EOCD Locator if standard fields indicate overflow.
        if (entry_count == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF)
            && eocd_abs >= 20
        {
            reader.seek(SeekFrom::Start(eocd_abs - 20))?;
            let mut loc = [0u8; 20];
            reader.read_exact(&mut loc)?;
            if read_u32_le(&loc, 0)? == SIG_ZIP64_LOCATOR {
                let zip64_eocd_off = read_u64_le(&loc, 8)?;
                if zip64_eocd_off
                    .checked_add(56)
                    .is_none_or(|end| end > file_len)
                {
                    return Err(ZipError::Corrupt("ZIP64 EOCD 오프셋 오류".into()));
                }
                reader.seek(SeekFrom::Start(zip64_eocd_off))?;
                let mut z64 = [0u8; 56];
                reader.read_exact(&mut z64)?;
                if read_u32_le(&z64, 0)? != SIG_ZIP64_EOCD {
                    return Err(ZipError::Corrupt("ZIP64 EOCD 시그니처 오류".into()));
                }
                entry_count = read_u64_le(&z64, 32)?;
                cd_size = read_u64_le(&z64, 40)?;
                cd_offset = read_u64_le(&z64, 48)?;
            }
        }

        if entry_count > limits.max_entries as u64 {
            return Err(ZipError::TooManyEntries {
                count: entry_count.min(usize::MAX as u64) as usize,
                limit: limits.max_entries,
            });
        }
        if cd_offset.saturating_add(cd_size) > file_len {
            return Err(ZipError::Corrupt(
                "Central Directory 범위가 파일 크기를 벗어납니다.".into(),
            ));
        }
        if cd_size > MAX_CENTRAL_DIR_BYTES {
            return Err(ZipError::Corrupt(format!(
                "Central Directory 크기({cd_size}바이트)가 한도를 초과했습니다."
            )));
        }

        reader.seek(SeekFrom::Start(cd_offset))?;
        let mut cd_buf = vec![0u8; cd_size as usize];
        reader.read_exact(&mut cd_buf)?;

        let mut entry_list = Vec::with_capacity(entry_count as usize);
        let mut entries_by_name = HashMap::with_capacity(entry_count as usize);
        let mut ordered_names = Vec::with_capacity(entry_count as usize);
        let mut cursor = 0usize;
        let mut declared_total: u64 = 0;

        for cd_index in 0..(entry_count as usize) {
            if cursor + 46 > cd_buf.len() {
                return Err(ZipError::Corrupt(
                    "Central Directory 항목이 잘렸습니다.".into(),
                ));
            }
            if read_u32_le(&cd_buf, cursor)? != SIG_CENTRAL_DIR_HEADER {
                return Err(ZipError::Corrupt(
                    "Central Directory 항목 시그니처 오류".into(),
                ));
            }
            let flags = read_u16_le(&cd_buf, cursor + 8)?;
            let method = read_u16_le(&cd_buf, cursor + 10)?;
            let crc32 = read_u32_le(&cd_buf, cursor + 16)?;
            let mut compressed_size = read_u32_le(&cd_buf, cursor + 20)? as u64;
            let mut uncompressed_size = read_u32_le(&cd_buf, cursor + 24)? as u64;
            let name_len = read_u16_le(&cd_buf, cursor + 28)? as usize;
            let extra_len = read_u16_le(&cd_buf, cursor + 30)? as usize;
            let comment_len = read_u16_le(&cd_buf, cursor + 32)? as usize;
            let mut local_header_offset = read_u32_le(&cd_buf, cursor + 42)? as u64;

            let name_start = cursor + 46;
            let extra_start = name_start + name_len;
            let next_cursor = extra_start + extra_len + comment_len;
            if next_cursor > cd_buf.len() {
                return Err(ZipError::Corrupt("Central Directory 가변 필드 오류".into()));
            }

            // Parse ZIP64 extra field (0x0001) when fields are overflow sentinels.
            if uncompressed_size == 0xFFFF_FFFF
                || compressed_size == 0xFFFF_FFFF
                || local_header_offset == 0xFFFF_FFFF
            {
                let mut ex = extra_start;
                let ex_end = extra_start + extra_len;
                while ex + 4 <= ex_end {
                    let id = read_u16_le(&cd_buf, ex)?;
                    let sz = read_u16_le(&cd_buf, ex + 2)? as usize;
                    let data_start = ex + 4;
                    let data_end = data_start + sz;
                    if data_end > ex_end {
                        break;
                    }
                    if id == 0x0001 {
                        let mut p = data_start;
                        if uncompressed_size == 0xFFFF_FFFF && p + 8 <= data_end {
                            uncompressed_size = read_u64_le(&cd_buf, p)?;
                            p += 8;
                        }
                        if compressed_size == 0xFFFF_FFFF && p + 8 <= data_end {
                            compressed_size = read_u64_le(&cd_buf, p)?;
                            p += 8;
                        }
                        if local_header_offset == 0xFFFF_FFFF && p + 8 <= data_end {
                            local_header_offset = read_u64_le(&cd_buf, p)?;
                        }
                    }
                    ex = data_end;
                }
            }

            let raw_name_bytes = &cd_buf[name_start..extra_start];
            let raw_name = decode_entry_name(raw_name_bytes, flags);
            let cp949_raw = if flags & FLAG_UTF8 == 0 && !raw_name_bytes.is_ascii() {
                let (decoded, _, _) = EUC_KR.decode(raw_name_bytes);
                let cand = decoded.into_owned();
                if cand != raw_name { Some(cand) } else { None }
            } else {
                None
            };
            cursor = next_cursor;

            // Directory entries ending with `/` or `\` are validated then skipped.
            let is_dir = raw_name.ends_with('/') || raw_name.ends_with('\\');
            let trimmed_for_check = raw_name.trim_end_matches(['/', '\\']);
            if is_dir && trimmed_for_check.is_empty() {
                continue;
            }
            let normalized =
                validate_zip_entry_path(if is_dir { trimmed_for_check } else { &raw_name })?;
            if is_dir {
                continue;
            }
            let cp949_path = cp949_raw
                .and_then(|c| validate_zip_entry_path(&c).ok())
                .filter(|c| c != &normalized);

            if uncompressed_size > limits.max_entry_bytes {
                return Err(ZipError::EntryTooLarge {
                    entry: normalized,
                    limit: limits.max_entry_bytes,
                });
            }
            declared_total = declared_total.saturating_add(uncompressed_size);
            if declared_total > limits.max_total_bytes {
                return Err(ZipError::TotalTooLarge {
                    entry: normalized,
                    limit: limits.max_total_bytes,
                });
            }

            let list_idx = entry_list.len();
            if !entries_by_name.contains_key(&normalized) {
                ordered_names.push(normalized.clone());
            }
            entries_by_name.insert(normalized.clone(), list_idx);
            entry_list.push(ZipEntryMeta {
                entry_index: cd_index,
                name: normalized,
                cp949_path,
                flags,
                method,
                crc32,
                compressed_size,
                uncompressed_size,
                local_header_offset,
            });
        }

        Ok(Self {
            reader,
            limits,
            entry_list,
            entries_by_name,
            ordered_names,
            total_decompressed: 0,
        })
    }

    pub fn has_entry(&self, normalized_path: &str) -> bool {
        self.entries_by_name.contains_key(normalized_path)
    }

    pub fn entry_names(&self) -> Vec<&str> {
        self.ordered_names.iter().map(String::as_str).collect()
    }

    pub fn total_decompressed(&self) -> u64 {
        self.total_decompressed
    }

    pub fn entry_infos(&self) -> Vec<ZipEntryInfo> {
        self.entry_list
            .iter()
            .map(|m| ZipEntryInfo {
                entry_index: m.entry_index,
                normalized_path: m.name.clone(),
                cp949_path: m.cp949_path.clone(),
                utf8_flag: m.flags & FLAG_UTF8 != 0,
                uncompressed_size: m.uncompressed_size,
                is_encrypted: m.flags & FLAG_ENCRYPTED != 0,
            })
            .collect()
    }

    pub fn has_encrypted_entry(&self) -> Option<&str> {
        self.entry_list
            .iter()
            .find(|m| m.flags & FLAG_ENCRYPTED != 0)
            .map(|m| m.name.as_str())
    }

    pub fn read_entry(&mut self, normalized_path: &str) -> Result<Vec<u8>, ZipError> {
        let meta = self
            .entries_by_name
            .get(normalized_path)
            .and_then(|&idx| self.entry_list.get(idx))
            .cloned()
            .ok_or_else(|| ZipError::NotFound(normalized_path.to_string()))?;
        self.read_entry_meta(&meta)
    }

    pub fn read_entry_by_index(&mut self, entry_index: usize) -> Result<Vec<u8>, ZipError> {
        let meta = self
            .entry_list
            .iter()
            .find(|m| m.entry_index == entry_index)
            .cloned()
            .ok_or_else(|| ZipError::NotFound(format!("entry#{entry_index}")))?;
        self.read_entry_meta(&meta)
    }

    fn read_entry_meta(&mut self, meta: &ZipEntryMeta) -> Result<Vec<u8>, ZipError> {
        if meta.flags & FLAG_ENCRYPTED != 0 {
            return Err(ZipError::Encrypted {
                entry: meta.name.clone(),
            });
        }

        self.reader
            .seek(SeekFrom::Start(meta.local_header_offset))?;
        let mut lfh = [0u8; 30];
        self.reader.read_exact(&mut lfh)?;
        if read_u32_le(&lfh, 0)? != SIG_LOCAL_FILE_HEADER {
            return Err(ZipError::Corrupt(format!(
                "로컬 파일 헤더 오류: {}",
                meta.name
            )));
        }
        let lfh_name_len = read_u16_le(&lfh, 26)? as i64;
        let lfh_extra_len = read_u16_le(&lfh, 28)? as i64;
        self.reader
            .seek(SeekFrom::Current(lfh_name_len + lfh_extra_len))?;

        let cap =
            (meta.uncompressed_size.min(self.limits.max_entry_bytes) as usize).min(4 * 1024 * 1024);
        let mut out = Vec::with_capacity(cap);
        let mut hasher = Crc32Hasher::new();
        let mut buf = [0u8; 32 * 1024];
        let mut entry_bytes: u64 = 0;

        let limited_src = (&mut self.reader).take(meta.compressed_size);
        match meta.method {
            0 => {
                let mut src = limited_src;
                loop {
                    let n = src.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    entry_bytes = entry_bytes.saturating_add(n as u64);
                    if entry_bytes > self.limits.max_entry_bytes {
                        return Err(ZipError::EntryTooLarge {
                            entry: meta.name.clone(),
                            limit: self.limits.max_entry_bytes,
                        });
                    }
                    if self.total_decompressed.saturating_add(entry_bytes)
                        > self.limits.max_total_bytes
                    {
                        return Err(ZipError::TotalTooLarge {
                            entry: meta.name.clone(),
                            limit: self.limits.max_total_bytes,
                        });
                    }
                    hasher.update(&buf[..n]);
                    out.extend_from_slice(&buf[..n]);
                }
            }
            8 => {
                let mut decoder = DeflateDecoder::new(limited_src);
                loop {
                    let n = decoder.read(&mut buf).map_err(|e| {
                        ZipError::Corrupt(format!("Deflate 해제 실패 ({}): {e}", meta.name))
                    })?;
                    if n == 0 {
                        break;
                    }
                    entry_bytes = entry_bytes.saturating_add(n as u64);
                    if entry_bytes > self.limits.max_entry_bytes {
                        return Err(ZipError::EntryTooLarge {
                            entry: meta.name.clone(),
                            limit: self.limits.max_entry_bytes,
                        });
                    }
                    if self.total_decompressed.saturating_add(entry_bytes)
                        > self.limits.max_total_bytes
                    {
                        return Err(ZipError::TotalTooLarge {
                            entry: meta.name.clone(),
                            limit: self.limits.max_total_bytes,
                        });
                    }
                    hasher.update(&buf[..n]);
                    out.extend_from_slice(&buf[..n]);
                }
            }
            method => {
                return Err(ZipError::UnsupportedCompression {
                    entry: meta.name.clone(),
                    method,
                });
            }
        }

        let actual_crc = hasher.finalize();
        if actual_crc != meta.crc32 {
            return Err(ZipError::Corrupt(format!(
                "CRC32 불일치: {} (기대 {:08x}, 실제 {:08x})",
                meta.name, meta.crc32, actual_crc
            )));
        }
        self.total_decompressed = self.total_decompressed.saturating_add(entry_bytes);
        Ok(out)
    }
}

pub fn read_entry_by_source(
    source: &ZipSource,
    normalized_path: &str,
    limits: ZipLimits,
) -> Result<Vec<u8>, ZipError> {
    match source {
        ZipSource::File(p) => {
            let file = File::open(p)?;
            let mut archive = SafeZipArchive::open(file, limits)?;
            archive.read_entry(normalized_path)
        }
        ZipSource::Bytes(bytes) => {
            let cursor = Cursor::new(bytes.as_ref());
            let mut archive = SafeZipArchive::open(cursor, limits)?;
            archive.read_entry(normalized_path)
        }
    }
}

/// Pure-Rust ZIP builder used by synthetic EPUB/ZIP tests (supports path traversal & flag injection).
#[derive(Default)]
pub struct ZipBuilder {
    entries: Vec<BuiltEntry>,
}

struct BuiltEntry {
    raw_name: Vec<u8>,
    flags: u16,
    method: u16,
    crc32: u32,
    compressed: Vec<u8>,
    uncompressed_len: u32,
}

impl ZipBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_stored(&mut self, raw_name: &str, data: &[u8]) {
        self.add_raw_entry(raw_name, data, false, 0);
    }

    pub fn add_deflated(&mut self, raw_name: &str, data: &[u8]) {
        self.add_raw_entry(raw_name, data, true, 0);
    }

    pub fn add_raw_entry(&mut self, raw_name: &str, data: &[u8], deflate: bool, extra_flags: u16) {
        let mut hasher = Crc32Hasher::new();
        hasher.update(data);
        let crc32 = hasher.finalize();

        let (method, compressed) = if deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            let _ = enc.write_all(data);
            (8u16, enc.finish().unwrap_or_default())
        } else {
            (0u16, data.to_vec())
        };

        let mut flags = extra_flags;
        if !raw_name.is_ascii() {
            flags |= FLAG_UTF8;
        }
        self.entries.push(BuiltEntry {
            raw_name: raw_name.as_bytes().to_vec(),
            flags,
            method,
            crc32,
            compressed,
            uncompressed_len: data.len() as u32,
        });
    }

    pub fn add_raw_bytes_entry(&mut self, raw_name: &[u8], data: &[u8], deflate: bool, flags: u16) {
        let mut hasher = Crc32Hasher::new();
        hasher.update(data);
        let crc32 = hasher.finalize();

        let (method, compressed) = if deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            let _ = enc.write_all(data);
            (8u16, enc.finish().unwrap_or_default())
        } else {
            (0u16, data.to_vec())
        };

        self.entries.push(BuiltEntry {
            raw_name: raw_name.to_vec(),
            flags,
            method,
            crc32,
            compressed,
            uncompressed_len: data.len() as u32,
        });
    }

    pub fn build(self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();

        for e in &self.entries {
            let lfh_offset = out.len() as u32;
            out.extend_from_slice(&SIG_LOCAL_FILE_HEADER.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&e.flags.to_le_bytes());
            out.extend_from_slice(&e.method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&e.crc32.to_le_bytes());
            out.extend_from_slice(&(e.compressed.len() as u32).to_le_bytes());
            out.extend_from_slice(&e.uncompressed_len.to_le_bytes());
            out.extend_from_slice(&(e.raw_name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(&e.raw_name);
            out.extend_from_slice(&e.compressed);

            cd.extend_from_slice(&SIG_CENTRAL_DIR_HEADER.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes()); // version made by
            cd.extend_from_slice(&20u16.to_le_bytes()); // version needed
            cd.extend_from_slice(&e.flags.to_le_bytes());
            cd.extend_from_slice(&e.method.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&e.crc32.to_le_bytes());
            cd.extend_from_slice(&(e.compressed.len() as u32).to_le_bytes());
            cd.extend_from_slice(&e.uncompressed_len.to_le_bytes());
            cd.extend_from_slice(&(e.raw_name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes()); // extra len
            cd.extend_from_slice(&0u16.to_le_bytes()); // comment len
            cd.extend_from_slice(&0u16.to_le_bytes()); // disk start
            cd.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            cd.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            cd.extend_from_slice(&lfh_offset.to_le_bytes());
            cd.extend_from_slice(&e.raw_name);
        }

        let cd_offset = out.len() as u32;
        let cd_size = cd.len() as u32;
        out.extend_from_slice(&cd);

        out.extend_from_slice(&SIG_EOCD.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // disk
        out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip64_eocd_offset_overflow_rejected_safely() {
        // Craft a minimal ZIP with entry_count = 0xFFFF and a ZIP64 locator pointing to u64::MAX - 10.
        let mut buf = Vec::new();
        // ZIP64 EOCD locator (20 bytes)
        buf.extend_from_slice(&SIG_ZIP64_LOCATOR.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // disk with zip64 eocd
        buf.extend_from_slice(&(u64::MAX - 10).to_le_bytes()); // overflowing offset
        buf.extend_from_slice(&1u32.to_le_bytes()); // total disks
        // EOCD (22 bytes)
        buf.extend_from_slice(&SIG_EOCD.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
        buf.extend_from_slice(&0xFFFFu16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());

        let err = match SafeZipArchive::open(Cursor::new(buf), ZipLimits::default()) {
            Ok(_) => panic!("must reject overflowing zip64 offset"),
            Err(e) => e,
        };
        assert!(matches!(err, ZipError::Corrupt(_)), "got {err:?}");
    }
}

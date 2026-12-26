//! Format loaders for k-viewer (M1: multi-encoding TXT, M3: safe ZIP & EPUB 2/3).

pub mod epub;
pub mod sevenz_txt;
pub mod zip_safe;
pub mod zip_txt;

pub use epub::{
    EpubBook, EpubError, EpubSource, epub_fixtures, load_epub, load_epub_bytes,
    load_epub_bytes_with_limits,
};
pub use sevenz_txt::{
    inspect_7z_txt_bytes, inspect_7z_txt_file, inspect_7z_txt_reader, load_7z_txt_entry_from_bytes,
    load_7z_txt_entry_from_file,
};
pub use zip_safe::{
    MAX_IMAGE_PIXELS, MAX_ZIP_ENTRIES, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_TOTAL_BYTES, SafeZipArchive,
    ZipBuilder, ZipEntryInfo, ZipError, ZipLimits, ZipSource,
};
pub use zip_txt::{
    ZipTxtCatalog, ZipTxtEntry, ZipTxtError, inspect_zip_txt_bytes, inspect_zip_txt_file,
    inspect_zip_txt_reader, load_zip_txt_entry_from_bytes, load_zip_txt_entry_from_file,
};

pub fn inspect_archive_txt_file(path: &Path) -> Result<ZipTxtCatalog, ZipTxtError> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("7z"))
    {
        inspect_7z_txt_file(path)
    } else {
        inspect_zip_txt_file(path)
    }
}

pub fn inspect_archive_txt_file_with_kind(
    kind: reader_core::ArchiveKind,
    path: &Path,
) -> Result<ZipTxtCatalog, ZipTxtError> {
    match kind {
        reader_core::ArchiveKind::Zip => inspect_zip_txt_file(path),
        reader_core::ArchiveKind::SevenZ => inspect_7z_txt_file(path),
    }
}

pub fn load_archive_txt_entry_from_file(
    kind: reader_core::ArchiveKind,
    archive_path: &Path,
    entry: &ZipTxtEntry,
    override_encoding: Option<TextEncoding>,
) -> Result<TxtDocument, ZipTxtError> {
    match kind {
        reader_core::ArchiveKind::Zip => {
            load_zip_txt_entry_from_file(archive_path, entry, override_encoding)
        }
        reader_core::ArchiveKind::SevenZ => {
            load_7z_txt_entry_from_file(archive_path, entry, override_encoding)
        }
    }
}

use encoding_rs::{EUC_KR, UTF_8, UTF_16BE, UTF_16LE};
use reader_core::{LoadedSection, SectionId};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const DETECT_SAMPLE_BYTES: usize = 64 * 1024;
const LINE_INDEX_STRIDE: usize = 64;

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("파일을 읽을 수 없습니다: {0}")]
    Io(#[from] std::io::Error),
    #[error("UTF-8 텍스트로 해석할 수 없습니다: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}

/// Supported TXT encodings in priority order (R03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// Korean Windows-949 / CP949 (handled by `encoding_rs::EUC_KR`).
    Cp949,
}

impl TextEncoding {
    pub const ALL: [TextEncoding; 4] = [
        TextEncoding::Utf8,
        TextEncoding::Cp949,
        TextEncoding::Utf16Le,
        TextEncoding::Utf16Be,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf8Bom => "UTF-8 (BOM)",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
            TextEncoding::Cp949 => "CP949",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 | TextEncoding::Utf8Bom => "UTF-8",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
            TextEncoding::Cp949 => "CP949",
        }
    }

    fn bom_len(self, bytes: &[u8]) -> usize {
        match self {
            TextEncoding::Utf8 | TextEncoding::Utf8Bom
                if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) =>
            {
                3
            }
            TextEncoding::Utf16Le if bytes.starts_with(&[0xFF, 0xFE]) => 2,
            TextEncoding::Utf16Be if bytes.starts_with(&[0xFE, 0xFF]) => 2,
            _ => 0,
        }
    }

    fn encoder(self) -> &'static encoding_rs::Encoding {
        match self {
            TextEncoding::Utf8 | TextEncoding::Utf8Bom => UTF_8,
            TextEncoding::Utf16Le => UTF_16LE,
            TextEncoding::Utf16Be => UTF_16BE,
            TextEncoding::Cp949 => EUC_KR,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectionResult {
    pub encoding: TextEncoding,
    pub confident: bool,
    pub had_replacement: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineIndexEntry {
    pub line_no: usize,
    pub raw_byte_offset: u64,
    pub utf8_byte_offset: usize,
}

#[derive(Debug, Clone)]
pub struct TxtDocument {
    pub title: String,
    pub path: Option<PathBuf>,
    pub encoding: TextEncoding,
    pub detection: DetectionResult,
    pub text: Arc<str>,
    pub line_index: Vec<LineIndexEntry>,
    pub raw_len: u64,
}

/// Normalize UTF-8 BOM and CRLF/CR line endings to LF without modifying the source file.
pub fn normalize_text(raw: &str) -> String {
    let stripped = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    stripped.replace("\r\n", "\n").replace('\r', "\n")
}

/// Decode a probe slice with `last = false` so an incomplete multibyte character
/// split at the 64 KiB sample boundary is not treated as an encoding error.
fn decode_probe_non_eof(enc: &'static encoding_rs::Encoding, bytes: &[u8]) -> (String, bool) {
    let mut decoder = enc.new_decoder_without_bom_handling();
    let max_len = decoder
        .max_utf8_buffer_length(bytes.len())
        .unwrap_or(bytes.len() * 3 + 16)
        .max(16);
    let mut out = String::with_capacity(max_len);
    let mut src = bytes;
    let mut had_err = false;
    loop {
        let (res, read, err) = decoder.decode_to_string(src, &mut out, false);
        had_err |= err;
        src = &src[read..];
        match res {
            encoding_rs::CoderResult::InputEmpty => break,
            encoding_rs::CoderResult::OutputFull => {
                out.reserve(out.capacity().max(1024));
            }
        }
    }
    (out, had_err)
}

/// Detect TXT encoding using BOM -> strict UTF-8 -> BOM-less UTF-16 heuristic -> CP949 (R03).
pub fn detect_encoding(sample: &[u8]) -> DetectionResult {
    if sample.is_empty() {
        return DetectionResult {
            encoding: TextEncoding::Utf8,
            confident: true,
            had_replacement: false,
        };
    }

    // 1. BOM check
    if sample.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let (_, had_err) = decode_probe_non_eof(UTF_8, &sample[3..]);
        return DetectionResult {
            encoding: TextEncoding::Utf8Bom,
            confident: !had_err,
            had_replacement: had_err,
        };
    }
    if sample.starts_with(&[0xFF, 0xFE]) {
        return DetectionResult {
            encoding: TextEncoding::Utf16Le,
            confident: true,
            had_replacement: false,
        };
    }
    if sample.starts_with(&[0xFE, 0xFF]) {
        return DetectionResult {
            encoding: TextEncoding::Utf16Be,
            confident: true,
            had_replacement: false,
        };
    }

    // 2. Strict UTF-8 check (tolerate an incomplete trailing multi-byte sequence at sample end).
    match std::str::from_utf8(sample) {
        Ok(_) => {
            return DetectionResult {
                encoding: TextEncoding::Utf8,
                confident: true,
                had_replacement: false,
            };
        }
        Err(err) => {
            let valid_up_to = err.valid_up_to();
            if err.error_len().is_none() && sample.len() - valid_up_to <= 3 {
                return DetectionResult {
                    encoding: TextEncoding::Utf8,
                    confident: true,
                    had_replacement: false,
                };
            }
        }
    }

    // 3. BOM-less UTF-16 heuristic via even/odd NUL byte distribution.
    let even_sample = &sample[..sample.len() & !1];
    if even_sample.len() >= 4 {
        let (mut even_nul, mut odd_nul) = (0usize, 0usize);
        for (i, &b) in even_sample.iter().enumerate() {
            if b == 0 {
                if i % 2 == 0 {
                    even_nul += 1;
                } else {
                    odd_nul += 1;
                }
            }
        }
        let pairs = even_sample.len() / 2;
        if odd_nul > pairs / 4 && even_nul == 0 {
            let (_, had_err) = decode_probe_non_eof(UTF_16LE, even_sample);
            if !had_err {
                return DetectionResult {
                    encoding: TextEncoding::Utf16Le,
                    confident: false,
                    had_replacement: false,
                };
            }
        } else if even_nul > pairs / 4 && odd_nul == 0 {
            let (_, had_err) = decode_probe_non_eof(UTF_16BE, even_sample);
            if !had_err {
                return DetectionResult {
                    encoding: TextEncoding::Utf16Be,
                    confident: false,
                    had_replacement: false,
                };
            }
        }
    }

    // 4. Korean-priority CP949 (encoding_rs::EUC_KR).
    let (decoded, had_err) = decode_probe_non_eof(EUC_KR, sample);
    let has_cjk_or_hangul = decoded.chars().any(|c| {
        ('\u{AC00}'..='\u{D7A3}').contains(&c)
            || ('\u{3130}'..='\u{318F}').contains(&c)
            || ('\u{4E00}'..='\u{9FFF}').contains(&c)
    });
    let confident = !had_err && has_cjk_or_hangul;
    DetectionResult {
        encoding: TextEncoding::Cp949,
        confident,
        had_replacement: had_err,
    }
}

struct StreamNormalizer {
    out: String,
    pending_cr: bool,
    line_no: usize,
    line_index: Vec<LineIndexEntry>,
}

impl StreamNormalizer {
    fn new(estimated_bytes: usize) -> Self {
        let line_index = vec![LineIndexEntry {
            line_no: 0,
            raw_byte_offset: 0,
            utf8_byte_offset: 0,
        }];
        Self {
            out: String::with_capacity(estimated_bytes),
            pending_cr: false,
            line_no: 0,
            line_index,
        }
    }

    fn push_str(&mut self, piece: &str, chunk_raw_offset: u64) {
        for ch in piece.chars() {
            if self.pending_cr {
                self.pending_cr = false;
                if ch == '\n' {
                    // Already emitted '\n' for the preceding '\r'.
                    continue;
                }
            }
            if ch == '\r' {
                self.pending_cr = true;
                self.out.push('\n');
                self.record_newline(chunk_raw_offset);
            } else if ch == '\n' {
                self.out.push('\n');
                self.record_newline(chunk_raw_offset);
            } else {
                self.out.push(ch);
            }
        }
    }

    fn record_newline(&mut self, chunk_raw_offset: u64) {
        self.line_no += 1;
        if self.line_no % LINE_INDEX_STRIDE == 0 {
            self.line_index.push(LineIndexEntry {
                line_no: self.line_no,
                raw_byte_offset: chunk_raw_offset,
                utf8_byte_offset: self.out.len(),
            });
        }
    }

    fn finish(mut self) -> (String, Vec<LineIndexEntry>) {
        // Strip accidental leading U+FEFF if present after manual encoding override.
        if self.out.starts_with('\u{FEFF}') {
            let bom_bytes = '\u{FEFF}'.len_utf8();
            self.out.drain(..bom_bytes);
            for entry in self.line_index.iter_mut().skip(1) {
                entry.utf8_byte_offset = entry.utf8_byte_offset.saturating_sub(bom_bytes);
            }
        }
        (self.out, self.line_index)
    }
}

/// Stream-decode any `Read` source with optional encoding override.
fn stream_decode<R: Read>(
    reader: &mut R,
    raw_len: u64,
    override_encoding: Option<TextEncoding>,
    chunk_size: usize,
) -> Result<(TextEncoding, DetectionResult, Arc<str>, Vec<LineIndexEntry>), FormatError> {
    let chunk_size = chunk_size.max(16);
    let mut initial = Vec::with_capacity(DETECT_SAMPLE_BYTES.min(raw_len as usize + 64));
    let mut probe_buf = vec![0u8; chunk_size];

    // Read initial sample for encoding detection (never loads the entire huge file twice).
    while initial.len() < DETECT_SAMPLE_BYTES {
        let to_read = (DETECT_SAMPLE_BYTES - initial.len()).min(probe_buf.len());
        let n = reader.read(&mut probe_buf[..to_read])?;
        if n == 0 {
            break;
        }
        initial.extend_from_slice(&probe_buf[..n]);
    }

    let mut detection = match override_encoding {
        Some(enc) => DetectionResult {
            encoding: enc,
            confident: true,
            had_replacement: false,
        },
        None => detect_encoding(&initial),
    };
    let encoding = detection.encoding;
    let mut decoder = encoding.encoder().new_decoder_without_bom_handling();

    let bom_skip = encoding.bom_len(&initial);
    let mut raw_offset = bom_skip as u64;
    let mut normalizer = StreamNormalizer::new(initial.len().max(raw_len as usize));
    let mut decoded_buf = String::with_capacity(chunk_size * 2);
    let mut had_replacement = false;

    let mut feed_chunk = |bytes: &[u8], last: bool, chunk_start_raw: u64| {
        let mut src = bytes;
        loop {
            decoded_buf.clear();
            let max_len = decoder
                .max_utf8_buffer_length(src.len())
                .unwrap_or(src.len() * 3 + 16)
                .max(16);
            if decoded_buf.capacity() < max_len {
                decoded_buf.reserve(max_len - decoded_buf.capacity());
            }
            let (res, read, err) = decoder.decode_to_string(src, &mut decoded_buf, last);
            had_replacement |= err;
            if !decoded_buf.is_empty() {
                normalizer.push_str(&decoded_buf, chunk_start_raw);
            }
            src = &src[read..];
            match res {
                encoding_rs::CoderResult::InputEmpty => break,
                encoding_rs::CoderResult::OutputFull => continue,
            }
        }
    };

    // Process the already-read initial sample in chunk_size slices to exercise boundary handling.
    let first_slice = &initial[bom_skip..];
    let mut eof = initial.len() < DETECT_SAMPLE_BYTES;
    if eof {
        for slice in first_slice.chunks(chunk_size) {
            let is_last = raw_offset + slice.len() as u64 >= initial.len() as u64;
            feed_chunk(slice, is_last, raw_offset);
            raw_offset += slice.len() as u64;
        }
        if first_slice.is_empty() {
            feed_chunk(&[], true, raw_offset);
        }
    } else {
        for slice in first_slice.chunks(chunk_size) {
            feed_chunk(slice, false, raw_offset);
            raw_offset += slice.len() as u64;
        }
    }

    while !eof {
        let n = reader.read(&mut probe_buf)?;
        if n == 0 {
            eof = true;
            feed_chunk(&[], true, raw_offset);
        } else {
            feed_chunk(&probe_buf[..n], false, raw_offset);
            raw_offset += n as u64;
        }
    }

    detection.had_replacement = had_replacement;
    if had_replacement {
        detection.confident = false;
    }

    let (text, line_index) = normalizer.finish();
    Ok((encoding, detection, Arc::from(text), line_index))
}

/// Decode in-memory bytes (used by tests and diagnostics).
pub fn decode_txt_bytes(
    bytes: &[u8],
    title: &str,
    override_encoding: Option<TextEncoding>,
) -> Result<TxtDocument, FormatError> {
    decode_txt_bytes_with_chunk(bytes, title, override_encoding, STREAM_CHUNK_BYTES)
}

#[doc(hidden)]
pub fn decode_txt_bytes_with_chunk(
    bytes: &[u8],
    title: &str,
    override_encoding: Option<TextEncoding>,
    chunk_size: usize,
) -> Result<TxtDocument, FormatError> {
    let mut cursor = std::io::Cursor::new(bytes);
    let (encoding, detection, text, line_index) = stream_decode(
        &mut cursor,
        bytes.len() as u64,
        override_encoding,
        chunk_size,
    )?;
    Ok(TxtDocument {
        title: title.to_string(),
        path: None,
        encoding,
        detection,
        text,
        line_index,
        raw_len: bytes.len() as u64,
    })
}

/// Load a TXT file read-only with encoding auto-detection (or manual override) and sparse line index.
pub fn load_txt(
    path: &Path,
    override_encoding: Option<TextEncoding>,
) -> Result<TxtDocument, FormatError> {
    let mut file = File::open(path)?;
    let raw_len = file.metadata()?.len();
    let title = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "문서.txt".to_string());
    let (encoding, detection, text, line_index) =
        stream_decode(&mut file, raw_len, override_encoding, STREAM_CHUNK_BYTES)?;
    Ok(TxtDocument {
        title,
        path: Some(path.to_path_buf()),
        encoding,
        detection,
        text,
        line_index,
        raw_len,
    })
}

/// Legacy M0 helper kept compatible for UTF-8 callers.
pub fn load_utf8_txt(path: &Path) -> Result<LoadedSection, FormatError> {
    let doc = load_txt(path, Some(TextEncoding::Utf8))?;
    Ok(LoadedSection {
        id: SectionId::txt_main(),
        title: doc.title,
        text: doc.text.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_utf16le_bom(s: &str) -> Vec<u8> {
        let mut out = vec![0xFF, 0xFE];
        for u in s.encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out
    }

    fn to_utf16be_bom(s: &str) -> Vec<u8> {
        let mut out = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            out.extend_from_slice(&u.to_be_bytes());
        }
        out
    }

    #[test]
    fn normalize_strips_bom_and_unifies_newlines() {
        let input = "\u{FEFF}첫줄\r\n둘째줄\r셋째줄\n";
        assert_eq!(normalize_text(input), "첫줄\n둘째줄\n셋째줄\n");
    }

    #[test]
    fn t01_all_encodings_decode_identically_without_bom_or_replacement() {
        let raw_mixed = "제1화 비 오는 날\r\n\n뷁힣\r\n끝.";
        let expected = "제1화 비 오는 날\n\n뷁힣\n끝.";

        let utf8_no_bom = raw_mixed.as_bytes().to_vec();
        let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
        utf8_bom.extend_from_slice(raw_mixed.as_bytes());
        let utf16_le = to_utf16le_bom(raw_mixed);
        let utf16_be = to_utf16be_bom(raw_mixed);
        let (cp949_cow, _, had_err) = EUC_KR.encode(raw_mixed);
        assert!(!had_err, "CP949 encode should succeed for 뷁힣");
        let cp949 = cp949_cow.into_owned();

        let cases = [
            ("utf8", utf8_no_bom, TextEncoding::Utf8),
            ("utf8_bom", utf8_bom, TextEncoding::Utf8Bom),
            ("utf16_le", utf16_le, TextEncoding::Utf16Le),
            ("utf16_be", utf16_be, TextEncoding::Utf16Be),
            ("cp949", cp949.clone(), TextEncoding::Cp949),
        ];

        for (name, bytes, expected_enc) in cases {
            let doc = decode_txt_bytes(&bytes, name, None).expect("decode");
            assert_eq!(doc.encoding, expected_enc, "encoding mismatch for {name}");
            assert!(!doc.detection.had_replacement, "replacement for {name}");
            assert!(!doc.text.contains('\u{FEFF}'), "BOM leaked for {name}");
            assert!(!doc.text.contains('\u{FFFD}'), "U+FFFD leaked for {name}");
            assert_eq!(&*doc.text, expected, "content mismatch for {name}");
        }

        // Manual override recovers when forced to CP949.
        let forced = decode_txt_bytes(&cp949, "cp949", Some(TextEncoding::Cp949)).expect("forced");
        assert_eq!(&*forced.text, expected);
        assert!(forced.detection.confident);
    }

    #[test]
    fn t01_chunk_boundary_splits_multibyte_and_crlf_cleanly() {
        let content = format!("{}\r\n{}", "가".repeat(30), "나".repeat(30));
        let expected = format!("{}\n{}", "가".repeat(30), "나".repeat(30));
        // Small chunk size (17 bytes) forces splits inside 3-byte Hangul and between CR and LF.
        let doc = decode_txt_bytes_with_chunk(content.as_bytes(), "split.txt", None, 17)
            .expect("chunked decode");
        assert_eq!(&*doc.text, &expected);
        assert!(!doc.detection.had_replacement);
    }

    #[test]
    fn t02_edge_inputs_decode_cleanly() {
        let empty = decode_txt_bytes(b"", "empty.txt", None).expect("empty");
        assert!(empty.text.is_empty());

        let single = decode_txt_bytes("가".as_bytes(), "one.txt", None).expect("single");
        assert_eq!(&*single.text, "가");

        let long_100k = "가".repeat(100_000);
        let doc_100k = decode_txt_bytes(long_100k.as_bytes(), "100k.txt", None).expect("100k");
        assert_eq!(doc_100k.text.len(), 300_000);

        let special = "\u{1100}\u{1161}\u{11A8} 👨‍👩‍👧‍👦 https://example.com/a/b/c";
        let doc_sp = decode_txt_bytes(special.as_bytes(), "sp.txt", None).expect("special");
        assert_eq!(&*doc_sp.text, special);
    }

    #[test]
    fn t10_load_txt_is_strictly_read_only_and_builds_sparse_index() {
        let dir =
            std::env::temp_dir().join(format!("k-viewer-formats-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("한글 테스트.txt");

        let mut content = String::new();
        for i in 0..200 {
            content.push_str(&format!("{i:04}번째 줄입니다.\n"));
        }
        std::fs::write(&path, content.as_bytes()).expect("write");
        let before = std::fs::read(&path).expect("read before");

        let doc = load_txt(&path, None).expect("load_txt");
        let _ = load_txt(&path, Some(TextEncoding::Cp949)).expect("re-decode");
        let after = std::fs::read(&path).expect("read after");

        assert_eq!(before, after);
        assert!(doc.line_index.len() >= 3); // 0, 64, 128, 192

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn t01_sample_boundary_split_in_cp949_and_utf8_bom_is_confident() {
        // 1. CP949: include Hangul in the sample and place a 2-byte Hangul character at byte 65535.
        let (hangul_cp949, _, had_err) = EUC_KR.encode("가나다라");
        assert!(!had_err);
        let mut cp949_buf = hangul_cp949.to_vec();
        cp949_buf.resize(DETECT_SAMPLE_BYTES - 1, b'a');
        cp949_buf.extend_from_slice(&hangul_cp949);
        cp949_buf.extend_from_slice(b"\n");
        let doc_cp949 = decode_txt_bytes(&cp949_buf, "split_cp949.txt", None).expect("cp949");
        assert_eq!(doc_cp949.encoding, TextEncoding::Cp949);
        assert!(doc_cp949.detection.confident);
        assert!(!doc_cp949.detection.had_replacement);
        assert!(!doc_cp949.text.contains('\u{FFFD}'));
        assert!(doc_cp949.text.contains("가나다라"));

        // 2. UTF-8 BOM: place a 3-byte Hangul character starting at byte 65535.
        let mut utf8_bom_buf = vec![0xEF, 0xBB, 0xBF];
        utf8_bom_buf.resize(DETECT_SAMPLE_BYTES - 1, b'a');
        utf8_bom_buf.extend_from_slice("가나다라".as_bytes());
        let doc_bom = decode_txt_bytes(&utf8_bom_buf, "split_bom.txt", None).expect("utf8_bom");
        assert_eq!(doc_bom.encoding, TextEncoding::Utf8Bom);
        assert!(doc_bom.detection.confident);
        assert!(!doc_bom.detection.had_replacement);
        assert!(!doc_bom.text.contains('\u{FFFD}'));

        // 3. Genuine truncated CP949 lead byte at EOF must still trigger warning via stream_decode.
        let (truncated_cow, _, _) = EUC_KR.encode("가나다");
        let mut truncated_eof = truncated_cow.into_owned();
        truncated_eof.push(0xBD);
        let doc_bad = decode_txt_bytes(&truncated_eof, "truncated.txt", None).expect("truncated");
        assert_eq!(doc_bad.encoding, TextEncoding::Cp949);
        assert!(!doc_bad.detection.confident);
        assert!(doc_bad.detection.had_replacement);
    }
}

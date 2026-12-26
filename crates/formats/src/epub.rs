//! DRM-free reflowable EPUB 2 & EPUB 3 parser (R04).
//! Strictly blocks scripts, external remote resources, encrypted content, fixed-layout EPUBs,
//! path traversal, decompression bombs, and oversized images.

use crate::zip_safe::{
    MAX_IMAGE_PIXELS, SafeZipArchive, ZipError, ZipLimits, ZipSource, is_external_uri,
    read_entry_by_source, resolve_relative_epub_path, split_href_and_fragment,
};
use image::ImageReader;
use reader_core::{
    BlockAlignHint, BlockAnnotation, BlockKind, InlineSpan, LinkTarget, RichSection, SectionId,
    SectionImage, TocItem,
};
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use thiserror::Error;

const IDPF_FONT_OBFUSCATION: &str = "http://www.idpf.org/2008/embedding";
const ADOBE_FONT_OBFUSCATION: &str = "http://ns.adobe.com/pdf/enc#RC";
const MISSING_IMAGE_FALLBACK: &str = "그림을 불러올 수 없습니다";
const BLOCKED_IMAGE_FALLBACK: &str = "외부 그림이 차단되었습니다";

#[derive(Debug, Error)]
pub enum EpubError {
    #[error("파일을 읽을 수 없습니다: {0}")]
    Io(#[from] std::io::Error),
    #[error("깨진 EPUB 컨테이너입니다: {0}")]
    CorruptContainer(String),
    #[error("암호화된 EPUB 본문은 지원하지 않습니다: {0}")]
    EncryptedContent(String),
    #[error("고정판형 EPUB은 지원하지 않습니다: {0}")]
    FixedLayoutUnsupported(String),
    #[error("보안 한도를 초과했습니다 ({entry}): {reason}")]
    SecurityLimitExceeded { entry: String, reason: String },
    #[error("EPUB 구조 오류: {0}")]
    InvalidStructure(String),
}

impl From<ZipError> for EpubError {
    fn from(err: ZipError) -> Self {
        match err {
            ZipError::Io(io) => Self::Io(io),
            ZipError::Corrupt(msg) | ZipError::NotFound(msg) => Self::CorruptContainer(msg),
            ZipError::Encrypted { entry } => Self::EncryptedContent(entry),
            ZipError::PathTraversal { entry } => Self::SecurityLimitExceeded {
                entry,
                reason: "허용되지 않은 경로(절대 경로 또는 루트 이탈)".into(),
            },
            ZipError::TooManyEntries { count, limit } => Self::SecurityLimitExceeded {
                entry: "<archive>".into(),
                reason: format!("항목 수 {count}개가 한도({limit}개)를 초과"),
            },
            ZipError::EntryTooLarge { entry, limit } => Self::SecurityLimitExceeded {
                entry,
                reason: format!("단일 항목 해제량이 한도({limit}바이트)를 초과"),
            },
            ZipError::TotalTooLarge { entry, limit } => Self::SecurityLimitExceeded {
                entry,
                reason: format!("전체 해제량이 한도({limit}바이트)를 초과"),
            },
            ZipError::UnsupportedCompression { entry, method } => {
                Self::CorruptContainer(format!("지원하지 않는 압축 방식({method}): {entry}"))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum EpubSource {
    File(PathBuf),
    Memory(Arc<[u8]>),
}

impl EpubSource {
    fn as_zip_source(&self) -> ZipSource {
        match self {
            EpubSource::File(p) => ZipSource::File(p.clone()),
            EpubSource::Memory(b) => ZipSource::Bytes(Arc::clone(b)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EpubBook {
    pub title: String,
    pub author: Option<String>,
    pub path: Option<PathBuf>,
    pub source: EpubSource,
    pub limits: ZipLimits,
    /// Spine sections in exact reading order (includes both `linear = true` and `linear = false`).
    pub sections: Vec<RichSection>,
    pub toc: Vec<TocItem>,
    pub total_linear_bytes: usize,
    pub decompressed_bytes: Arc<AtomicU64>,
}

impl EpubBook {
    pub fn first_linear_spine(&self) -> Option<usize> {
        self.sections.iter().position(|s| s.linear)
    }

    pub fn last_linear_spine(&self) -> Option<usize> {
        self.sections.iter().rposition(|s| s.linear)
    }

    pub fn next_linear_spine(&self, after: usize) -> Option<usize> {
        self.sections
            .iter()
            .enumerate()
            .skip(after.saturating_add(1))
            .find(|(_, s)| s.linear)
            .map(|(i, _)| i)
    }

    pub fn prev_linear_spine(&self, before: usize) -> Option<usize> {
        self.sections
            .iter()
            .enumerate()
            .take(before)
            .rev()
            .find(|(_, s)| s.linear)
            .map(|(i, _)| i)
    }

    pub fn find_spine_by_path(&self, normalized_path: &str) -> Option<usize> {
        self.sections
            .iter()
            .position(|s| s.internal_path == normalized_path)
    }

    pub fn find_spine_by_section_id(&self, id: &SectionId) -> Option<usize> {
        self.sections.iter().position(|s| &s.id == id)
    }

    pub fn bytes_before_spine(&self, spine_idx: usize) -> usize {
        self.sections
            .iter()
            .take(spine_idx)
            .filter(|s| s.linear)
            .map(|s| s.text.len())
            .sum()
    }

    pub fn read_resource_bytes(&self, normalized_path: &str) -> Result<Vec<u8>, EpubError> {
        let bytes =
            read_entry_by_source(&self.source.as_zip_source(), normalized_path, self.limits)?;
        let prev = self
            .decompressed_bytes
            .fetch_add(bytes.len() as u64, AtomicOrdering::AcqRel);
        if prev.saturating_add(bytes.len() as u64) > self.limits.max_total_bytes {
            return Err(EpubError::from(ZipError::TotalTooLarge {
                entry: normalized_path.to_string(),
                limit: self.limits.max_total_bytes,
            }));
        }
        Ok(bytes)
    }

    /// Inspect image dimensions strictly before full pixel decoding; rejects >20M pixels (R04).
    pub fn probe_image_dimensions(&self, normalized_path: &str) -> Result<(u32, u32), EpubError> {
        let bytes = self.read_resource_bytes(normalized_path)?;
        let reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| EpubError::InvalidStructure(format!("이미지 형식 인식 실패: {e}")))?;
        let (w, h) = reader
            .into_dimensions()
            .map_err(|e| EpubError::InvalidStructure(format!("이미지 크기 확인 실패: {e}")))?;
        let pixels = (w as u64).saturating_mul(h as u64);
        if pixels > MAX_IMAGE_PIXELS {
            return Err(EpubError::SecurityLimitExceeded {
                entry: normalized_path.to_string(),
                reason: format!(
                    "이미지 픽셀 수({w}x{h} = {pixels})가 한도({MAX_IMAGE_PIXELS}) 초과"
                ),
            });
        }
        Ok((w, h))
    }
}

pub fn load_epub(path: &Path) -> Result<EpubBook, EpubError> {
    let file = File::open(path)?;
    let fallback_title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "EPUB 문서".to_string());
    let limits = ZipLimits::default();
    let mut archive = SafeZipArchive::open(file, limits)?;
    parse_epub_from_archive(
        &mut archive,
        &fallback_title,
        Some(path.to_path_buf()),
        EpubSource::File(path.to_path_buf()),
        limits,
    )
}

pub fn load_epub_bytes(bytes: &[u8], fallback_title: &str) -> Result<EpubBook, EpubError> {
    load_epub_bytes_with_limits(bytes, fallback_title, ZipLimits::default())
}

pub fn load_epub_bytes_with_limits(
    bytes: &[u8],
    fallback_title: &str,
    limits: ZipLimits,
) -> Result<EpubBook, EpubError> {
    let arc: Arc<[u8]> = Arc::from(bytes.to_vec());
    let cursor = Cursor::new(arc.as_ref());
    let mut archive = SafeZipArchive::open(cursor, limits)?;
    parse_epub_from_archive(
        &mut archive,
        fallback_title,
        None,
        EpubSource::Memory(Arc::clone(&arc)),
        limits,
    )
}

/// Replace common HTML named entities with XML numeric character references so EPUB 2 XHTML parses cleanly.
fn sanitize_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    const ENTITIES: &[(&str, &str)] = &[
        ("&nbsp;", "&#160;"),
        ("&mdash;", "&#8212;"),
        ("&ndash;", "&#8211;"),
        ("&hellip;", "&#8230;"),
        ("&lsquo;", "&#8216;"),
        ("&rsquo;", "&#8217;"),
        ("&ldquo;", "&#8220;"),
        ("&rdquo;", "&#8221;"),
        ("&copy;", "&#169;"),
        ("&middot;", "&#183;"),
        ("&times;", "&#215;"),
        ("&ensp;", "&#8194;"),
        ("&emsp;", "&#8195;"),
        ("&thinsp;", "&#8201;"),
        ("&laquo;", "&#171;"),
        ("&raquo;", "&#187;"),
        ("&bull;", "&#8226;"),
        ("&deg;", "&#176;"),
        ("&plusmn;", "&#177;"),
    ];
    let mut s = input.to_string();
    for (name, num) in ENTITIES {
        if s.contains(name) {
            s = s.replace(name, num);
        }
    }
    s
}

fn parse_xml(raw: &[u8]) -> Result<String, EpubError> {
    let text = String::from_utf8_lossy(raw);
    let stripped = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    Ok(sanitize_html_entities(stripped))
}

fn xml_opts<'a>() -> ParsingOptions<'a> {
    ParsingOptions {
        allow_dtd: true,
        nodes_limit: u32::MAX,
        entity_resolver: None,
    }
}

fn local_name<'a>(node: Node<'a, 'a>) -> &'a str {
    node.tag_name().name()
}

fn attr_local<'a>(node: Node<'a, 'a>, target: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == target)
        .map(|a| a.value())
}

fn attr_href<'a>(node: Node<'a, 'a>) -> Option<&'a str> {
    attr_local(node, "href").or_else(|| {
        node.attributes()
            .find(|a| a.name().ends_with(":href"))
            .map(|a| a.value())
    })
}

fn attr_epub_type<'a>(node: Node<'a, 'a>) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == "type" && a.namespace().is_some())
        .or_else(|| node.attributes().find(|a| a.name() == "epub:type"))
        .map(|a| a.value())
}

fn is_font_uri(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    lower.ends_with(".ttf")
        || lower.ends_with(".otf")
        || lower.ends_with(".woff")
        || lower.ends_with(".woff2")
}

fn check_encryption_xml<R: std::io::Read + std::io::Seek>(
    archive: &mut SafeZipArchive<R>,
) -> Result<(), EpubError> {
    if !archive.has_entry("META-INF/encryption.xml") {
        return Ok(());
    }
    let raw = archive.read_entry("META-INF/encryption.xml")?;
    let xml = parse_xml(&raw)?;
    let doc = Document::parse_with_options(&xml, xml_opts())
        .map_err(|e| EpubError::EncryptedContent(format!("encryption.xml 파싱 실패: {e}")))?;

    for node in doc
        .descendants()
        .filter(|n| n.is_element() && local_name(*n) == "EncryptedData")
    {
        let alg = node
            .descendants()
            .find(|n| n.is_element() && local_name(*n) == "EncryptionMethod")
            .and_then(|n| n.attribute("Algorithm"))
            .unwrap_or("");
        let uri = node
            .descendants()
            .find(|n| n.is_element() && local_name(*n) == "CipherReference")
            .and_then(|n| n.attribute("URI"))
            .unwrap_or("");

        let is_font_obf =
            (alg == IDPF_FONT_OBFUSCATION || alg == ADOBE_FONT_OBFUSCATION) && is_font_uri(uri);
        if !is_font_obf {
            return Err(EpubError::EncryptedContent(if uri.is_empty() {
                "DRM 또는 암호화된 콘텐츠 항목 감지".into()
            } else {
                format!("암호화된 항목: {uri}")
            }));
        }
    }
    Ok(())
}

struct ManifestItem {
    href: String,
    media_type: String,
    properties: String,
}

struct SpineItem {
    idref: String,
    linear: bool,
    properties: String,
}

fn parse_epub_from_archive<R: std::io::Read + std::io::Seek>(
    archive: &mut SafeZipArchive<R>,
    fallback_title: &str,
    path: Option<PathBuf>,
    source: EpubSource,
    limits: ZipLimits,
) -> Result<EpubBook, EpubError> {
    if let Some(enc_entry) = archive.has_encrypted_entry() {
        return Err(EpubError::EncryptedContent(enc_entry.to_string()));
    }

    // 1. META-INF/container.xml -> OPF path
    let container_raw = archive
        .read_entry("META-INF/container.xml")
        .map_err(|_| EpubError::CorruptContainer("META-INF/container.xml이 없습니다.".into()))?;
    let container_xml = parse_xml(&container_raw)?;
    let container_doc = Document::parse_with_options(&container_xml, xml_opts())
        .map_err(|e| EpubError::CorruptContainer(format!("container.xml 파싱 실패: {e}")))?;

    let opf_raw_path = container_doc
        .descendants()
        .find(|n| n.is_element() && local_name(*n) == "rootfile")
        .and_then(|n| n.attribute("full-path"))
        .ok_or_else(|| EpubError::CorruptContainer("rootfile full-path가 없습니다.".into()))?;
    let opf_path = resolve_relative_epub_path("", opf_raw_path)?;

    // 2. Check encryption.xml (allow font obfuscation only).
    check_encryption_xml(archive)?;

    // 3. Parse OPF metadata, manifest, and spine.
    let opf_raw = archive
        .read_entry(&opf_path)
        .map_err(|e| EpubError::CorruptContainer(format!("OPF를 읽을 수 없습니다: {e}")))?;
    let opf_xml = parse_xml(&opf_raw)?;
    let opf_doc = Document::parse_with_options(&opf_xml, xml_opts())
        .map_err(|e| EpubError::CorruptContainer(format!("OPF 파싱 실패: {e}")))?;

    // Check fixed-layout indicators (R04).
    for meta in opf_doc
        .descendants()
        .filter(|n| n.is_element() && local_name(*n) == "meta")
    {
        if meta.attribute("property") == Some("rendition:layout")
            && meta
                .text()
                .is_some_and(|t| t.trim().eq_ignore_ascii_case("pre-paginated"))
        {
            return Err(EpubError::FixedLayoutUnsupported(
                "rendition:layout=pre-paginated".into(),
            ));
        }
        if meta
            .attribute("name")
            .is_some_and(|n| n.eq_ignore_ascii_case("fixed-layout"))
            && meta
                .attribute("content")
                .is_some_and(|c| c.trim().eq_ignore_ascii_case("true"))
        {
            return Err(EpubError::FixedLayoutUnsupported(
                "fixed-layout=true".into(),
            ));
        }
    }

    let title = opf_doc
        .descendants()
        .find(|n| n.is_element() && local_name(*n) == "title")
        .and_then(|n| n.text())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_title)
        .to_string();

    let author = opf_doc
        .descendants()
        .find(|n| n.is_element() && local_name(*n) == "creator")
        .and_then(|n| n.text())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
    let mut nav_path: Option<String> = None;
    let mut ncx_path: Option<String> = None;

    for item in opf_doc
        .descendants()
        .filter(|n| n.is_element() && local_name(*n) == "item")
    {
        let (Some(id), Some(href)) = (item.attribute("id"), item.attribute("href")) else {
            continue;
        };
        let resolved = resolve_relative_epub_path(&opf_path, href)?;
        let media_type = item.attribute("media-type").unwrap_or("").to_string();
        let properties = item.attribute("properties").unwrap_or("").to_string();
        if properties
            .split_whitespace()
            .any(|p| p.eq_ignore_ascii_case("nav"))
        {
            nav_path = Some(resolved.clone());
        }
        if media_type.eq_ignore_ascii_case("application/x-dtbncx+xml") {
            ncx_path = Some(resolved.clone());
        }
        manifest.insert(
            id.to_string(),
            ManifestItem {
                href: resolved,
                media_type,
                properties,
            },
        );
    }

    let spine_node = opf_doc
        .descendants()
        .find(|n| n.is_element() && local_name(*n) == "spine")
        .ok_or_else(|| EpubError::CorruptContainer("OPF spine 요소가 없습니다.".into()))?;
    if ncx_path.is_none()
        && let Some(toc_id) = spine_node.attribute("toc")
        && let Some(item) = manifest.get(toc_id)
    {
        ncx_path = Some(item.href.clone());
    }

    let mut spine_items = Vec::new();
    for itemref in spine_node
        .children()
        .filter(|n| n.is_element() && local_name(*n) == "itemref")
    {
        let Some(idref) = itemref.attribute("idref") else {
            continue;
        };
        let linear = !itemref
            .attribute("linear")
            .is_some_and(|l| l.trim().eq_ignore_ascii_case("no"));
        let properties = itemref.attribute("properties").unwrap_or("").to_string();
        if properties
            .split_whitespace()
            .any(|p| p == "rendition:layout-pre-paginated")
        {
            return Err(EpubError::FixedLayoutUnsupported(
                "itemref rendition:layout-pre-paginated".into(),
            ));
        }
        spine_items.push(SpineItem {
            idref: idref.to_string(),
            linear,
            properties,
        });
    }

    if spine_items.is_empty() {
        return Err(EpubError::InvalidStructure(
            "읽을 수 있는 spine 항목이 없습니다.".into(),
        ));
    }

    // 4. Parse TOC (prefer EPUB 3 nav over EPUB 2 NCX).
    let mut toc = Vec::new();
    if let Some(np) = &nav_path
        && let Ok(nav_bytes) = archive.read_entry(np)
        && let Ok(nav_xml) = parse_xml(&nav_bytes)
        && let Ok(nav_doc) = Document::parse_with_options(&nav_xml, xml_opts())
    {
        parse_epub3_nav(&nav_doc, np, &mut toc);
    }
    if toc.is_empty()
        && let Some(ncx) = &ncx_path
        && let Ok(ncx_bytes) = archive.read_entry(ncx)
        && let Ok(ncx_xml) = parse_xml(&ncx_bytes)
        && let Ok(ncx_doc) = Document::parse_with_options(&ncx_xml, xml_opts())
    {
        parse_epub2_ncx(&ncx_doc, ncx, &mut toc);
    }

    // 5. Parse each spine XHTML into RichSection.
    let mut sections = Vec::with_capacity(spine_items.len());
    for (spine_idx, si) in spine_items.iter().enumerate() {
        let Some(mitem) = manifest.get(&si.idref) else {
            continue;
        };
        let _ = (&mitem.media_type, &mitem.properties, &si.properties);
        let raw_bytes = match archive.read_entry(&mitem.href) {
            Ok(b) => b,
            Err(ZipError::NotFound(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        let chapter_num = spine_idx + 1;
        let fallback_chap = format!("제 {chapter_num}장");
        let section = parse_xhtml_section(
            &raw_bytes,
            spine_idx,
            &mitem.href,
            si.linear,
            &fallback_chap,
            archive,
        );
        sections.push(section);
    }

    if sections.is_empty() {
        return Err(EpubError::InvalidStructure(
            "본문 XHTML 파일을 찾을 수 없습니다.".into(),
        ));
    }

    // Fallback TOC from headings / titles when neither nav nor NCX yielded entries.
    if toc.is_empty() {
        for sec in &sections {
            if sec.linear {
                toc.push(TocItem {
                    title: sec.title.clone(),
                    target_path: sec.internal_path.clone(),
                    fragment: None,
                    level: 0,
                });
            }
        }
    }

    let total_linear_bytes = sections
        .iter()
        .filter(|s| s.linear)
        .map(|s| s.text.len())
        .sum();

    Ok(EpubBook {
        title,
        author,
        path,
        source,
        limits,
        sections,
        toc,
        total_linear_bytes,
        decompressed_bytes: Arc::new(AtomicU64::new(archive.total_decompressed())),
    })
}

fn parse_epub3_nav(doc: &Document, nav_path: &str, out: &mut Vec<TocItem>) {
    let nav_node = doc
        .descendants()
        .find(|n| {
            n.is_element()
                && local_name(*n) == "nav"
                && attr_epub_type(*n)
                    .is_some_and(|t| t.split_whitespace().any(|w| w.eq_ignore_ascii_case("toc")))
        })
        .or_else(|| {
            doc.descendants()
                .find(|n| n.is_element() && local_name(*n) == "nav")
        });

    let Some(nav) = nav_node else {
        return;
    };
    if let Some(ol) = nav
        .children()
        .find(|n| n.is_element() && local_name(*n) == "ol")
    {
        walk_nav_list(ol, nav_path, 0, out);
    }
}

fn walk_nav_list(ol: Node<'_, '_>, nav_path: &str, level: u8, out: &mut Vec<TocItem>) {
    for li in ol
        .children()
        .filter(|n| n.is_element() && local_name(*n) == "li")
    {
        if let Some(a) = li
            .children()
            .find(|n| n.is_element() && local_name(*n) == "a")
            && let Some(href) = attr_href(a)
            && !is_external_uri(href)
        {
            let (raw_target, frag) = split_href_and_fragment(href);
            let target = if raw_target.is_empty() {
                Ok(nav_path.to_string())
            } else {
                resolve_relative_epub_path(nav_path, &raw_target)
            };
            if let Ok(resolved) = target {
                let label = collect_plain_text(a).trim().to_string();
                if !label.is_empty() {
                    out.push(TocItem {
                        title: label,
                        target_path: resolved,
                        fragment: frag,
                        level,
                    });
                }
            }
        }
        if let Some(sub_ol) = li
            .children()
            .find(|n| n.is_element() && local_name(*n) == "ol")
        {
            walk_nav_list(sub_ol, nav_path, level.saturating_add(1), out);
        }
    }
}

fn parse_epub2_ncx(doc: &Document, ncx_path: &str, out: &mut Vec<TocItem>) {
    let Some(nav_map) = doc
        .descendants()
        .find(|n| n.is_element() && local_name(*n) == "navMap")
    else {
        return;
    };
    walk_ncx_points(nav_map, ncx_path, 0, out);
}

fn walk_ncx_points(parent: Node<'_, '_>, ncx_path: &str, level: u8, out: &mut Vec<TocItem>) {
    for np in parent
        .children()
        .filter(|n| n.is_element() && local_name(*n) == "navPoint")
    {
        let label = np
            .children()
            .find(|n| n.is_element() && local_name(*n) == "navLabel")
            .and_then(|nl| {
                nl.children()
                    .find(|n| n.is_element() && local_name(*n) == "text")
            })
            .map(collect_plain_text)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let src = np
            .children()
            .find(|n| n.is_element() && local_name(*n) == "content")
            .and_then(|c| c.attribute("src"))
            .unwrap_or("");
        if !label.is_empty() && !src.is_empty() && !is_external_uri(src) {
            let (raw_target, frag) = split_href_and_fragment(src);
            if let Ok(resolved) = resolve_relative_epub_path(ncx_path, &raw_target) {
                out.push(TocItem {
                    title: label,
                    target_path: resolved,
                    fragment: frag,
                    level,
                });
            }
        }
        walk_ncx_points(np, ncx_path, level.saturating_add(1), out);
    }
}

fn collect_plain_text(node: Node<'_, '_>) -> String {
    let mut out = String::new();
    for d in node.descendants() {
        if d.is_text()
            && let Some(t) = d.text()
        {
            out.push_str(t);
        }
    }
    collapse_ws(&out)
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

#[derive(Clone, Copy, Default)]
struct InlineFlags {
    bold: bool,
    italic: bool,
    underline: bool,
    code: bool,
    superscript: bool,
    link_index: Option<usize>,
}

struct StyleHints {
    align: Option<BlockAlignHint>,
    bold: bool,
    italic: bool,
    underline: bool,
}

fn parse_inline_style(style_attr: &str) -> StyleHints {
    let mut hints = StyleHints {
        align: None,
        bold: false,
        italic: false,
        underline: false,
    };
    for decl in style_attr.split(';') {
        let Some((k, v)) = decl.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_ascii_lowercase();
        match key.as_str() {
            "font-weight"
                if val == "bold"
                    || val == "bolder"
                    || matches!(val.as_str(), "600" | "700" | "800" | "900") =>
            {
                hints.bold = true;
            }
            "font-style" if val == "italic" || val == "oblique" => {
                hints.italic = true;
            }
            "text-decoration" if val.contains("underline") => {
                hints.underline = true;
            }
            "text-align" => match val.as_str() {
                "center" => hints.align = Some(BlockAlignHint::Center),
                "right" => hints.align = Some(BlockAlignHint::Right),
                "left" => hints.align = Some(BlockAlignHint::Left),
                _ => {}
            },
            _ => {}
        }
    }
    hints
}

struct SectionBuilder {
    internal_path: String,
    text: String,
    hard_break_offsets: Vec<usize>,
    blocks: Vec<BlockAnnotation>,
    inline_spans: Vec<InlineSpan>,
    links: Vec<LinkTarget>,
    images: Vec<SectionImage>,
    id_offsets: BTreeMap<String, usize>,
    first_heading: Option<String>,
    pending_block_text: String,
    pending_spans: Vec<InlineSpan>,
    pending_ids: Vec<(String, usize)>,
    pending_ws: bool,
}

impl SectionBuilder {
    fn new(internal_path: String) -> Self {
        Self {
            internal_path,
            text: String::new(),
            hard_break_offsets: Vec::new(),
            blocks: Vec::new(),
            inline_spans: Vec::new(),
            links: Vec::new(),
            images: Vec::new(),
            id_offsets: BTreeMap::new(),
            first_heading: None,
            pending_block_text: String::new(),
            pending_spans: Vec::new(),
            pending_ids: Vec::new(),
            pending_ws: false,
        }
    }

    fn current_offset(&self) -> usize {
        self.text.len() + self.pending_block_text.len()
    }

    fn record_id(&mut self, id: &str) {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return;
        }
        // Defer all ids until flush_block so any separator '\n' is accounted for accurately.
        self.pending_ids
            .push((trimmed.to_string(), self.pending_block_text.len()));
    }

    fn push_text(&mut self, raw: &str, flags: InlineFlags, preformatted: bool) {
        if raw.is_empty() {
            return;
        }
        let mut leading_space = false;
        let mut body = String::new();
        if preformatted {
            body.push_str(&raw.replace("\r\n", "\n").replace('\r', "\n"));
        } else {
            for ch in raw.chars() {
                if ch.is_whitespace() {
                    if !self.pending_block_text.is_empty() || !body.is_empty() {
                        self.pending_ws = true;
                    }
                } else {
                    if self.pending_ws {
                        if body.is_empty() {
                            leading_space = true;
                        } else {
                            body.push(' ');
                        }
                        self.pending_ws = false;
                    }
                    body.push(ch);
                }
            }
        }
        if body.is_empty() {
            return;
        }
        if leading_space {
            self.pending_block_text.push(' ');
        }
        let start = self.pending_block_text.len();
        self.pending_block_text.push_str(&body);
        let end = self.pending_block_text.len();
        if flags.bold
            || flags.italic
            || flags.underline
            || flags.code
            || flags.superscript
            || flags.link_index.is_some()
        {
            self.pending_spans.push(InlineSpan {
                byte_range: start..end,
                bold: flags.bold,
                italic: flags.italic,
                underline: flags.underline,
                code: flags.code,
                superscript: flags.superscript,
                link_index: flags.link_index,
            });
        }
    }

    fn push_hard_break(&mut self) {
        if self.pending_block_text.is_empty() {
            return;
        }
        let off = self.current_offset();
        self.hard_break_offsets.push(off);
        self.pending_block_text.push('\n');
        self.pending_ws = false;
    }

    fn flush_block(
        &mut self,
        kind: BlockKind,
        align_hint: BlockAlignHint,
        extra_indent_em: f32,
        font_scale: f32,
        is_bold: bool,
        is_muted: bool,
    ) {
        let trimmed_end = self.pending_block_text.trim_end().len();
        self.pending_block_text.truncate(trimmed_end);
        self.pending_ws = false;
        if self.pending_block_text.is_empty() && kind != BlockKind::HorizontalRule {
            self.pending_spans.clear();
            return;
        }
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        let base = self.text.len();
        if kind == BlockKind::HorizontalRule {
            self.text.push_str("———");
        } else {
            self.text.push_str(&self.pending_block_text);
        }
        let end = self.text.len();
        for (id, rel) in self.pending_ids.drain(..) {
            self.id_offsets.entry(id).or_insert((base + rel).min(end));
        }
        if matches!(kind, BlockKind::Heading(_)) && self.first_heading.is_none() {
            let h = self.text[base..end].trim().to_string();
            if !h.is_empty() {
                self.first_heading = Some(h);
            }
        }
        for mut sp in self.pending_spans.drain(..) {
            let s = (base + sp.byte_range.start).min(end);
            let e = (base + sp.byte_range.end).min(end);
            if s < e {
                sp.byte_range = s..e;
                self.inline_spans.push(sp);
            }
        }
        self.blocks.push(BlockAnnotation {
            byte_range: base..end,
            kind,
            align_hint,
            extra_indent_em,
            font_scale,
            is_bold,
            is_muted,
        });
        self.pending_block_text.clear();
    }

    fn emit_image(&mut self, img: SectionImage) {
        if !self.pending_block_text.is_empty() {
            self.flush_block(
                BlockKind::Paragraph,
                BlockAlignHint::Inherit,
                0.0,
                1.0,
                false,
                false,
            );
        }
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        let base = self.text.len();
        for (id, _rel) in self.pending_ids.drain(..) {
            self.id_offsets.entry(id).or_insert(base);
        }
        self.text.push('\u{FFFC}');
        let end = self.text.len();
        self.images.push(SectionImage {
            utf8_byte_offset: base,
            ..img
        });
        self.blocks.push(BlockAnnotation {
            byte_range: base..end,
            kind: BlockKind::Image,
            align_hint: BlockAlignHint::Center,
            extra_indent_em: 0.0,
            font_scale: 1.0,
            is_bold: false,
            is_muted: false,
        });
    }
}

fn should_skip_tag(tag: &str) -> bool {
    matches!(
        tag,
        "script"
            | "style"
            | "iframe"
            | "object"
            | "embed"
            | "audio"
            | "video"
            | "noscript"
            | "head"
    )
}

fn collect_ruby_text(node: Node<'_, '_>, out: &mut String) {
    if node.is_text() {
        if let Some(t) = node.text() {
            out.push_str(t);
        }
        return;
    }
    if node.is_element() {
        let tag = local_name(node).to_ascii_lowercase();
        if should_skip_tag(&tag) || tag == "rp" {
            return;
        }
        for child in node.children() {
            collect_ruby_text(child, out);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_xhtml_node<R: std::io::Read + std::io::Seek>(
    node: Node<'_, '_>,
    builder: &mut SectionBuilder,
    flags: InlineFlags,
    in_quote: bool,
    in_pre: bool,
    block_align: BlockAlignHint,
    archive: &SafeZipArchive<R>,
) {
    if node.is_text() {
        if let Some(t) = node.text() {
            builder.push_text(t, flags, in_pre);
        }
        return;
    }
    if !node.is_element() {
        return;
    }
    let tag = local_name(node).to_ascii_lowercase();
    if should_skip_tag(&tag) {
        return;
    }

    if let Some(id) = node.attribute("id") {
        builder.record_id(id);
    }

    let style_hints = node
        .attribute("style")
        .map(parse_inline_style)
        .unwrap_or(StyleHints {
            align: None,
            bold: false,
            italic: false,
            underline: false,
        });
    let eff_align = style_hints.align.unwrap_or(block_align);

    let mut next_flags = flags;
    if style_hints.bold {
        next_flags.bold = true;
    }
    if style_hints.italic {
        next_flags.italic = true;
    }
    if style_hints.underline {
        next_flags.underline = true;
    }

    match tag.as_str() {
        "br" => {
            builder.push_hard_break();
        }
        "hr" => {
            builder.flush_block(
                BlockKind::Paragraph,
                eff_align,
                if in_quote { 1.5 } else { 0.0 },
                1.0,
                false,
                false,
            );
            builder.flush_block(
                BlockKind::HorizontalRule,
                BlockAlignHint::Center,
                0.0,
                1.0,
                false,
                true,
            );
        }
        "img" | "image" => {
            let src = node
                .attribute("src")
                .or_else(|| attr_href(node))
                .unwrap_or("")
                .trim();
            let alt = node.attribute("alt").unwrap_or("").trim().to_string();
            if src.is_empty() {
                builder.emit_image(SectionImage {
                    utf8_byte_offset: 0,
                    resource_path: None,
                    alt: if alt.is_empty() {
                        MISSING_IMAGE_FALLBACK.into()
                    } else {
                        alt
                    },
                    blocked_external: false,
                });
            } else if is_external_uri(src) {
                builder.emit_image(SectionImage {
                    utf8_byte_offset: 0,
                    resource_path: None,
                    alt: if alt.is_empty() {
                        BLOCKED_IMAGE_FALLBACK.into()
                    } else {
                        alt
                    },
                    blocked_external: true,
                });
            } else {
                let resolved = resolve_relative_epub_path(&builder.internal_path, src).ok();
                let exists = resolved.as_deref().is_some_and(|p| archive.has_entry(p));
                builder.emit_image(SectionImage {
                    utf8_byte_offset: 0,
                    resource_path: if exists { resolved } else { None },
                    alt: if alt.is_empty() && !exists {
                        MISSING_IMAGE_FALLBACK.into()
                    } else {
                        alt
                    },
                    blocked_external: false,
                });
            }
        }
        "a" => {
            if let Some(name) = node.attribute("name") {
                builder.record_id(name);
            }
            if let Some(href) = attr_href(node) {
                let trimmed = href.trim();
                if !trimmed.is_empty() && !is_external_uri(trimmed) {
                    let (raw_path, frag) = split_href_and_fragment(trimmed);
                    let target_path = if raw_path.is_empty() {
                        Ok(builder.internal_path.clone())
                    } else {
                        resolve_relative_epub_path(&builder.internal_path, &raw_path)
                    };
                    if let Ok(resolved) = target_path {
                        let epub_type = attr_epub_type(node).unwrap_or("").to_ascii_lowercase();
                        let role = node.attribute("role").unwrap_or("").to_ascii_lowercase();
                        let is_footnote = epub_type.contains("noteref")
                            || epub_type.contains("footnote")
                            || epub_type.contains("backlink")
                            || role.contains("doc-noteref")
                            || role.contains("doc-backlink")
                            || flags.superscript;
                        let idx = builder.links.len();
                        builder.links.push(LinkTarget {
                            target_path: resolved,
                            fragment: frag,
                            is_footnote,
                        });
                        next_flags.link_index = Some(idx);
                        next_flags.underline = true;
                    }
                }
            }
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
        "strong" | "b" => {
            next_flags.bold = true;
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
        "em" | "i" | "cite" => {
            next_flags.italic = true;
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
        "u" | "ins" => {
            next_flags.underline = true;
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
        "code" | "tt" | "kbd" => {
            next_flags.code = true;
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
        "sup" => {
            next_flags.superscript = true;
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
        "rp" => {}
        "rt" => {
            let mut rt_text = String::new();
            collect_ruby_text(node, &mut rt_text);
            let trimmed: String = rt_text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !trimmed.is_empty() {
                if !builder.pending_block_text.is_empty() {
                    builder.pending_ws = false;
                }
                let ruby_flags = InlineFlags {
                    superscript: true,
                    ..next_flags
                };
                builder.push_text(&format!("({trimmed})"), ruby_flags, false);
            }
        }
        "ruby" | "rb" => {
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = tag[1..].parse::<u8>().unwrap_or(2);
            let scale = match level {
                1 => 1.45,
                2 => 1.28,
                3 => 1.15,
                _ => 1.05,
            };
            builder.flush_block(
                BlockKind::Paragraph,
                block_align,
                if in_quote { 1.5 } else { 0.0 },
                1.0,
                false,
                false,
            );
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
            builder.flush_block(
                BlockKind::Heading(level),
                eff_align,
                0.0,
                scale,
                true,
                false,
            );
        }
        "blockquote" => {
            builder.flush_block(
                BlockKind::Paragraph,
                block_align,
                if in_quote { 1.5 } else { 0.0 },
                1.0,
                false,
                false,
            );
            for child in node.children() {
                walk_xhtml_node(child, builder, next_flags, true, in_pre, eff_align, archive);
            }
            builder.flush_block(BlockKind::Quote, eff_align, 1.5, 0.96, false, false);
        }
        "li" => {
            builder.flush_block(BlockKind::Paragraph, block_align, 0.0, 1.0, false, false);
            builder.push_text("• ", next_flags, false);
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
            builder.flush_block(BlockKind::ListItem, eff_align, 1.2, 1.0, false, false);
        }
        "pre" => {
            builder.flush_block(BlockKind::Paragraph, block_align, 0.0, 1.0, false, false);
            let mut pre_flags = next_flags;
            pre_flags.code = true;
            for child in node.children() {
                walk_xhtml_node(
                    child,
                    builder,
                    pre_flags,
                    in_quote,
                    true,
                    BlockAlignHint::Left,
                    archive,
                );
            }
            builder.flush_block(
                BlockKind::Preformatted,
                BlockAlignHint::Left,
                1.0,
                0.92,
                false,
                false,
            );
        }
        "figcaption" => {
            builder.flush_block(BlockKind::Paragraph, block_align, 0.0, 1.0, false, false);
            for child in node.children() {
                walk_xhtml_node(
                    child,
                    builder,
                    next_flags,
                    in_quote,
                    in_pre,
                    BlockAlignHint::Center,
                    archive,
                );
            }
            builder.flush_block(
                BlockKind::Caption,
                BlockAlignHint::Center,
                0.0,
                0.88,
                false,
                true,
            );
        }
        "p" | "aside" | "tr" => {
            builder.flush_block(
                if in_quote {
                    BlockKind::Quote
                } else {
                    BlockKind::Paragraph
                },
                block_align,
                if in_quote { 1.5 } else { 0.0 },
                if in_quote { 0.96 } else { 1.0 },
                false,
                false,
            );
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
            builder.flush_block(
                if in_quote {
                    BlockKind::Quote
                } else {
                    BlockKind::Paragraph
                },
                eff_align,
                if in_quote { 1.5 } else { 0.0 },
                if in_quote { 0.96 } else { 1.0 },
                false,
                false,
            );
        }
        "div" | "section" | "article" | "figure" | "ul" | "ol" | "table" | "body" => {
            builder.flush_block(
                if in_quote {
                    BlockKind::Quote
                } else {
                    BlockKind::Paragraph
                },
                block_align,
                if in_quote { 1.5 } else { 0.0 },
                1.0,
                false,
                false,
            );
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
            builder.flush_block(
                if in_quote {
                    BlockKind::Quote
                } else {
                    BlockKind::Paragraph
                },
                eff_align,
                if in_quote { 1.5 } else { 0.0 },
                1.0,
                false,
                false,
            );
        }
        _ => {
            for child in node.children() {
                walk_xhtml_node(
                    child, builder, next_flags, in_quote, in_pre, eff_align, archive,
                );
            }
        }
    }
}

fn strip_tags_fallback(xml: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in xml.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    collapse_ws(&out).trim().to_string()
}

fn parse_xhtml_section<R: std::io::Read + std::io::Seek>(
    raw_bytes: &[u8],
    spine_index: usize,
    internal_path: &str,
    linear: bool,
    fallback_title: &str,
    archive: &SafeZipArchive<R>,
) -> RichSection {
    let xml = parse_xml(raw_bytes).unwrap_or_default();
    let mut builder = SectionBuilder::new(internal_path.to_string());
    let mut doc_title: Option<String> = None;

    match Document::parse_with_options(&xml, xml_opts()) {
        Ok(doc) => {
            doc_title = doc
                .descendants()
                .find(|n| n.is_element() && local_name(*n) == "title")
                .map(collect_plain_text)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let root = doc
                .descendants()
                .find(|n| n.is_element() && local_name(*n) == "body")
                .unwrap_or_else(|| doc.root_element());
            walk_xhtml_node(
                root,
                &mut builder,
                InlineFlags::default(),
                false,
                false,
                BlockAlignHint::Inherit,
                archive,
            );
            builder.flush_block(
                BlockKind::Paragraph,
                BlockAlignHint::Inherit,
                0.0,
                1.0,
                false,
                false,
            );
        }
        Err(_) => {
            // Never silently drop a readable chapter on minor XML quirks.
            let plain = strip_tags_fallback(&xml);
            if !plain.is_empty() {
                builder.push_text(&plain, InlineFlags::default(), false);
                builder.flush_block(
                    BlockKind::Paragraph,
                    BlockAlignHint::Inherit,
                    0.0,
                    1.0,
                    false,
                    false,
                );
            }
        }
    }

    let title = builder
        .first_heading
        .or(doc_title)
        .unwrap_or_else(|| fallback_title.to_string());

    RichSection {
        id: SectionId::epub_spine(spine_index, internal_path),
        spine_index,
        internal_path: internal_path.to_string(),
        title,
        linear,
        text: builder.text,
        hard_break_offsets: builder.hard_break_offsets,
        blocks: builder.blocks,
        inline_spans: builder.inline_spans,
        links: builder.links,
        images: builder.images,
        id_offsets: builder.id_offsets,
    }
}

/// Synthetic EPUB 2 & EPUB 3 fixture builders shared by automated tests and smoke checks.
pub mod epub_fixtures {
    use crate::zip_safe::ZipBuilder;
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    pub fn make_test_png(width: u32, height: u32) -> Vec<u8> {
        let mut img = RgbaImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let r = ((x * 255) / width.max(1)) as u8;
                let g = ((y * 255) / height.max(1)) as u8;
                img.put_pixel(x, y, Rgba([r, g, 160, 255]));
            }
        }
        let mut out = Vec::new();
        let _ = img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png);
        out
    }

    /// Minimal PNG header claiming `width x height` (for testing 20M pixel rejection without huge RAM).
    pub fn make_oversized_png_header(width: u32, height: u32) -> Vec<u8> {
        let mut png = Vec::new();
        png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        png.extend_from_slice(&13u32.to_be_bytes()); // IHDR length
        let mut ihdr = Vec::with_capacity(17);
        ihdr.extend_from_slice(b"IHDR");
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
        let crc = crc32fast::hash(&ihdr);
        png.extend_from_slice(&ihdr);
        png.extend_from_slice(&crc.to_be_bytes());
        // Append empty IDAT + IEND chunks so image decoders accept the PNG header cleanly.
        let idat_crc = crc32fast::hash(b"IDAT");
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(b"IDAT");
        png.extend_from_slice(&idat_crc.to_be_bytes());
        let iend_crc = crc32fast::hash(b"IEND");
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(b"IEND");
        png.extend_from_slice(&iend_crc.to_be_bytes());
        png
    }

    fn container_xml(opf_path: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="{opf_path}" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#
        )
    }

    /// Build a synthetic EPUB 2 with NCX, reversed filename vs spine order, Korean paths,
    /// 80x40 (2:1) PNG illustration, emphasis, and `linear="no"` endnote round-trip.
    pub fn build_epub2_fixture() -> Vec<u8> {
        let mut z = ZipBuilder::new();
        z.add_stored("mimetype", b"application/epub+zip");
        z.add_deflated(
            "META-INF/container.xml",
            container_xml("OEBPS/content.opf").as_bytes(),
        );
        let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="bookid">urn:uuid:epub2-test</dc:identifier>
    <dc:title>합성 EPUB2 소설</dc:title>
    <dc:creator>테스터</dc:creator>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="c1" href="본문/99_첫장.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="본문/01_둘째장.xhtml" media-type="application/xhtml+xml"/>
    <item id="notes" href="본문/각주.xhtml" media-type="application/xhtml+xml"/>
    <item id="img1" href="그림/삽화.png" media-type="image/png"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="c1"/>
    <itemref idref="c2"/>
    <itemref idref="notes" linear="no"/>
  </spine>
</package>"#;
        z.add_deflated("OEBPS/content.opf", opf.as_bytes());

        let ncx = r#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <navMap>
    <navPoint id="np1" playOrder="1">
      <navLabel><text>첫 번째 장</text></navLabel>
      <content src="본문/99_첫장.xhtml"/>
    </navPoint>
    <navPoint id="np2" playOrder="2">
      <navLabel><text>두 번째 장</text></navLabel>
      <content src="본문/01_둘째장.xhtml"/>
    </navPoint>
  </navMap>
</ncx>"#;
        z.add_deflated("OEBPS/toc.ncx", ncx.as_bytes());

        let ch1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>첫장</title></head><body>
  <h1>제1화 비 오는 날</h1>
  <p>그녀는 <strong>조용히</strong> 창밖을 보며 <em>한숨</em>을 내쉬었다.&nbsp;비 냄새가 짙었다.<sup><a id="fnref1" href="%EA%B0%81%EC%A3%BC.xhtml#fn1">[1]</a></sup></p>
  <p><img src="../그림/삽화.png" alt="빗속 창가"/></p>
</body></html>"#;
        z.add_deflated("OEBPS/본문/99_첫장.xhtml", ch1.as_bytes());

        let ch2 = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>둘째장</title></head><body>
  <h2>제2화 귀환</h2>
  <blockquote>“오래 기다렸어요.”</blockquote>
</body></html>"#;
        z.add_deflated("OEBPS/본문/01_둘째장.xhtml", ch2.as_bytes());

        let notes = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>각주</title></head><body>
  <h2>각주 모음</h2>
  <p id="fn1">[1] 비 냄새에 대한 보충 설명입니다. <a href="99_첫장.xhtml#fnref1">본문으로 돌아가기</a></p>
</body></html>"#;
        z.add_deflated("OEBPS/본문/각주.xhtml", notes.as_bytes());
        z.add_stored("OEBPS/그림/삽화.png", &make_test_png(80, 40));
        z.build()
    }

    /// Build a synthetic EPUB 3 with nested `nav` TOC, reversed spine order,
    /// same-chapter `#id` link, cross-chapter link, illustration, and `linear="no"` appendix.
    pub fn build_epub3_fixture() -> Vec<u8> {
        let mut z = ZipBuilder::new();
        z.add_stored("mimetype", b"application/epub+zip");
        z.add_deflated(
            "META-INF/container.xml",
            container_xml("EPUB/package.opf").as_bytes(),
        );
        let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:epub3-test</dc:identifier>
    <dc:title>합성 EPUB3 소설</dc:title>
    <dc:creator>작가</dc:creator>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c_a" href="text/02_first.xhtml" media-type="application/xhtml+xml"/>
    <item id="c_b" href="text/01_second.xhtml" media-type="application/xhtml+xml"/>
    <item id="app" href="text/appendix.xhtml" media-type="application/xhtml+xml"/>
    <item id="pic" href="images/scene.png" media-type="image/png"/>
  </manifest>
  <spine>
    <itemref idref="c_a"/>
    <itemref idref="c_b"/>
    <itemref idref="app" linear="no"/>
  </spine>
</package>"#;
        z.add_deflated("EPUB/package.opf", opf.as_bytes());

        let nav = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
  <nav epub:type="toc">
    <ol>
      <li><a href="text/02_first.xhtml">프롤로그</a>
        <ol><li><a href="text/02_first.xhtml#sec2">장면 2</a></li></ol>
      </li>
      <li><a href="text/01_second.xhtml">1장 시작</a></li>
    </ol>
  </nav>
</body></html>"#;
        z.add_deflated("EPUB/nav.xhtml", nav.as_bytes());

        let c_a = r##"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
  <h1>프롤로그</h1>
  <p>긴 여정이 시작되기 전, 그는 <a href="#sec2">다음 장면</a>과 <a epub:type="noteref" href="appendix.xhtml#note1">각주 1</a>을 떠올렸다.</p>
  <p><img src="../images/scene.png" alt="새벽 풍경"/></p>
  <p id="sec2"><strong>새벽 안개</strong>가 걷히자 <em>붉은 태양</em>이 떠올랐다. 그는 천천히 숨을 들이쉬며 발걸음을 옮겼다.</p>
</body></html>"##;
        z.add_deflated("EPUB/text/02_first.xhtml", c_a.as_bytes());

        let c_b = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <h1>1장 시작</h1>
  <p>도시의 아침은 언제나 분주했다. 사람들은 각자의 방향으로 흩어졌고, 작은 서점 앞에는 오래된 종이 냄새가 머물렀다.</p>
</body></html>"#;
        z.add_deflated("EPUB/text/01_second.xhtml", c_b.as_bytes());

        let app = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <h2>부록 · 각주</h2>
  <p id="note1">부록에 수록된 각주 설명입니다.</p>
</body></html>"#;
        z.add_deflated("EPUB/text/appendix.xhtml", app.as_bytes());
        z.add_stored("EPUB/images/scene.png", &make_test_png(120, 60));
        z.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip_safe::{MAX_ZIP_ENTRIES, ZipBuilder};
    use reader_core::{NavHistory, resolve_anchor_in_text};

    #[test]
    fn t05_epub2_ncx_spine_order_korean_paths_images_emphasis_and_footnotes() {
        let bytes = epub_fixtures::build_epub2_fixture();
        let book = load_epub_bytes(&bytes, "fallback").expect("load epub2");
        assert_eq!(book.title, "합성 EPUB2 소설");
        assert_eq!(book.author.as_deref(), Some("테스터"));

        // Spine order reverses filename order (99_첫장 before 01_둘째장), plus linear=no endnotes.
        assert_eq!(book.sections.len(), 3);
        assert_eq!(book.sections[0].internal_path, "OEBPS/본문/99_첫장.xhtml");
        assert!(book.sections[0].linear);
        assert_eq!(book.sections[1].internal_path, "OEBPS/본문/01_둘째장.xhtml");
        assert!(book.sections[1].linear);
        assert_eq!(book.sections[2].internal_path, "OEBPS/본문/각주.xhtml");
        assert!(!book.sections[2].linear);

        // Linear navigation skips linear="no", but direct link lookup finds it.
        assert_eq!(book.next_linear_spine(0), Some(1));
        assert_eq!(book.next_linear_spine(1), None);
        assert_eq!(book.find_spine_by_path("OEBPS/본문/각주.xhtml"), Some(2));

        // NCX TOC matches exact resolved Korean paths.
        assert_eq!(book.toc.len(), 2);
        assert_eq!(book.toc[0].title, "첫 번째 장");
        assert_eq!(book.toc[0].target_path, "OEBPS/본문/99_첫장.xhtml");
        assert_eq!(book.toc[1].target_path, "OEBPS/본문/01_둘째장.xhtml");

        // Emphasis and image preserved with exact 2:1 aspect ratio.
        let ch1 = &book.sections[0];
        assert!(ch1.text.contains("조용히"));
        assert!(ch1.text.contains("한숨"));
        assert!(ch1.text.contains('\u{FFFC}'));
        assert!(
            ch1.inline_spans
                .iter()
                .any(|s| s.bold && &ch1.text[s.byte_range.clone()] == "조용히")
        );
        assert!(
            ch1.inline_spans
                .iter()
                .any(|s| s.italic && &ch1.text[s.byte_range.clone()] == "한숨")
        );
        assert_eq!(ch1.images.len(), 1);
        let img_path = ch1.images[0].resource_path.as_deref().expect("image path");
        assert_eq!(img_path, "OEBPS/그림/삽화.png");
        assert_eq!(
            book.probe_image_dimensions(img_path).expect("dims"),
            (80, 40)
        );

        // Footnote link round-trip via NavHistory (percent-encoded Korean target).
        let fn_link = ch1
            .links
            .iter()
            .find(|l| l.is_footnote)
            .expect("footnote link");
        assert_eq!(fn_link.target_path, "OEBPS/본문/각주.xhtml");
        assert_eq!(fn_link.fragment.as_deref(), Some("fn1"));

        let mut nav = NavHistory::new();
        let start_off = ch1.id_offsets.get("fnref1").copied().expect("fnref1");
        assert!(
            ch1.text[start_off..].starts_with("[1]"),
            "expected '[1]' at fnref1 offset {start_off}, got {:?}",
            &ch1.text[start_off..]
        );
        let start_anchor = reader_core::Anchor::from_text(ch1.id.clone(), &ch1.text, start_off);
        nav.push(start_anchor.clone());

        let notes_sec = &book.sections[book.find_spine_by_path(&fn_link.target_path).unwrap()];
        let fn_off = notes_sec
            .id_offsets
            .get("fn1")
            .copied()
            .expect("fn1 offset");
        assert!(notes_sec.text[fn_off..].contains("보충 설명"));
        assert!(
            notes_sec
                .links
                .iter()
                .any(|l| l.target_path == "OEBPS/본문/99_첫장.xhtml"
                    && l.fragment.as_deref() == Some("fnref1"))
        );

        let back = nav.pop().expect("back anchor");
        let (restored, _) = resolve_anchor_in_text(&ch1.text, &back);
        assert_eq!(restored, start_off);
    }

    #[test]
    fn t05_epub3_nav_spine_order_toc_same_chapter_id_and_round_trip() {
        let bytes = epub_fixtures::build_epub3_fixture();
        let book = load_epub_bytes(&bytes, "fallback").expect("load epub3");
        assert_eq!(book.title, "합성 EPUB3 소설");
        assert_eq!(book.sections[0].internal_path, "EPUB/text/02_first.xhtml");
        assert_eq!(book.sections[1].internal_path, "EPUB/text/01_second.xhtml");
        assert!(!book.sections[2].linear);

        // Nested EPUB 3 nav hierarchy preserved.
        assert_eq!(book.toc.len(), 3);
        assert_eq!(book.toc[0].level, 0);
        assert_eq!(book.toc[1].level, 1);
        assert_eq!(book.toc[1].fragment.as_deref(), Some("sec2"));
        assert_eq!(book.toc[2].level, 0);

        // Same-chapter #id and cross-chapter footnote link both resolve.
        let sec0 = &book.sections[0];
        let same_link = sec0
            .links
            .iter()
            .find(|l| l.fragment.as_deref() == Some("sec2"))
            .expect("same-chapter link");
        assert_eq!(same_link.target_path, sec0.internal_path);
        let sec2_off = sec0.id_offsets.get("sec2").copied().expect("sec2 offset");
        assert!(sec0.text[sec2_off..].starts_with("새벽 안개"));

        let note_link = sec0.links.iter().find(|l| l.is_footnote).expect("noteref");
        assert_eq!(note_link.target_path, "EPUB/text/appendix.xhtml");
        assert_eq!(book.next_linear_spine(1), None);
        assert_eq!(book.find_spine_by_path(&note_link.target_path), Some(2));
    }

    #[test]
    fn t06_missing_image_and_external_resources_blocked() {
        let mut z = ZipBuilder::new();
        z.add_stored("mimetype", b"application/epub+zip");
        z.add_deflated(
            "META-INF/container.xml",
            br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        );
        z.add_deflated(
            "OEBPS/content.opf",
            r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>보안 테스트</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#.as_bytes(),
        );
        z.add_deflated(
            "OEBPS/ch1.xhtml",
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>
                <script>alert('xss')</script>
                <p>안전한 본문 <a href="https://example.com/evil">외부링크</a></p>
                <p><img src="missing_with_alt.png" alt="대체 설명"/></p>
                <p><img src="missing_no_alt.png"/></p>
                <p><img src="https://example.com/tracker.png"/></p>
            </body></html>"#
                .as_bytes(),
        );
        let book = load_epub_bytes(&z.build(), "sec").expect("load");
        let sec = &book.sections[0];
        assert!(!sec.text.contains("alert("));
        assert!(sec.links.is_empty(), "external link must not be added");
        assert_eq!(sec.images.len(), 3);
        assert_eq!(sec.images[0].resource_path, None);
        assert_eq!(sec.images[0].alt, "대체 설명");
        assert_eq!(sec.images[1].resource_path, None);
        assert_eq!(sec.images[1].alt, "그림을 불러올 수 없습니다");
        assert!(sec.images[2].blocked_external);
        assert_eq!(sec.images[2].resource_path, None);
    }

    #[test]
    fn t05_epub_ruby_renders_clean_parenthesized_annotations() {
        let mut zb = ZipBuilder::new();
        zb.add_stored(
            "META-INF/container.xml",
            br#"<container version="1.0"><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#,
        );
        zb.add_stored(
            "content.opf",
            r#"<package version="3.0"><metadata><dc:title xmlns:dc="http://purl.org/dc/elements/1.1/">루비 테스트</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#.as_bytes(),
        );
        zb.add_stored(
            "ch1.xhtml",
            "<html><body><p><ruby>漢字<rp>(</rp><rt>かんじ</rt><rp>)</rp></ruby>와 <ruby>無林<rt>무림</rt></ruby></p></body></html>".as_bytes(),
        );
        let book = load_epub_bytes(&zb.build(), "ruby").expect("ruby epub");
        let sec = &book.sections[0];
        assert_eq!(sec.text, "漢字(かんじ)와 無林(무림)");
        let sup_texts: Vec<&str> = sec
            .inline_spans
            .iter()
            .filter(|s| s.superscript)
            .map(|s| &sec.text[s.byte_range.clone()])
            .collect();
        assert_eq!(sup_texts, vec!["(かんじ)", "(무림)"]);
    }

    #[test]
    fn t06_corrupt_zip_encrypted_and_fixed_layout_distinct_errors() {
        // 1. Corrupt / truncated ZIP
        let err = load_epub_bytes(b"not a zip file at all", "bad").expect_err("corrupt");
        assert!(matches!(err, EpubError::CorruptContainer(_)), "got {err:?}");

        // 2. ZIP flag bit 0 encrypted entry
        let mut z_enc = ZipBuilder::new();
        z_enc.add_raw_entry("META-INF/container.xml", b"enc", false, 0x0001);
        let err = load_epub_bytes(&z_enc.build(), "enc").expect_err("encrypted zip");
        assert!(matches!(err, EpubError::EncryptedContent(_)), "got {err:?}");

        // 3. encryption.xml encrypting content (non-font)
        let mut z_drm = ZipBuilder::new();
        z_drm.add_stored("META-INF/container.xml", br#"<container version="1.0"><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#);
        z_drm.add_stored(
            "META-INF/encryption.xml",
            br#"<encryption><EncryptedData><EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes128-cbc"/><CipherData><CipherReference URI="ch1.xhtml"/></CipherData></EncryptedData></encryption>"#,
        );
        z_drm.add_stored("content.opf", br#"<package><metadata/><manifest><item id="c1" href="ch1.xhtml"/></manifest><spine><itemref idref="c1"/></spine></package>"#);
        let err = load_epub_bytes(&z_drm.build(), "drm").expect_err("drm");
        assert!(matches!(err, EpubError::EncryptedContent(_)), "got {err:?}");

        // 4. encryption.xml with IDPF font obfuscation ONLY on .ttf succeeds
        let mut z_font = ZipBuilder::new();
        z_font.add_stored("META-INF/container.xml", br#"<container version="1.0"><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#);
        z_font.add_stored(
            "META-INF/encryption.xml",
            br#"<encryption><EncryptedData><EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/><CipherData><CipherReference URI="fonts/test.ttf"/></CipherData></EncryptedData></encryption>"#,
        );
        z_font.add_stored(
            "content.opf",
            r#"<package><metadata><dc:title xmlns:dc="http://purl.org/dc/elements/1.1/">폰트 난독화 허용</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml"/></manifest><spine><itemref idref="c1"/></spine></package>"#.as_bytes(),
        );
        z_font.add_stored(
            "ch1.xhtml",
            "<html><body><p>읽기 가능</p></body></html>".as_bytes(),
        );
        assert!(load_epub_bytes(&z_font.build(), "font").is_ok());

        // 5. Fixed-layout EPUB 3 (`rendition:layout=pre-paginated`)
        let mut z_fx = ZipBuilder::new();
        z_fx.add_stored("META-INF/container.xml", br#"<container version="1.0"><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#);
        z_fx.add_stored(
            "content.opf",
            br#"<package version="3.0"><metadata><meta property="rendition:layout">pre-paginated</meta></metadata><manifest><item id="c1" href="ch1.xhtml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
        );
        let err = load_epub_bytes(&z_fx.build(), "fx").expect_err("fixed");
        assert!(
            matches!(err, EpubError::FixedLayoutUnsupported(_)),
            "got {err:?}"
        );
    }

    #[test]
    fn t06_zip_security_limits_traversal_count_size_total_and_pixels() {
        // 1. Path traversal / absolute paths rejected
        for bad_path in [
            "../outside.txt",
            "OEBPS/../../evil.xhtml",
            "/abs.txt",
            "C:\\evil.txt",
        ] {
            let mut z = ZipBuilder::new();
            z.add_stored(bad_path, b"evil");
            let err = load_epub_bytes(&z.build(), "trav").expect_err("traversal");
            assert!(
                matches!(err, EpubError::SecurityLimitExceeded { .. }),
                "expected limit error for {bad_path}, got {err:?}"
            );
        }

        // 2. Entry count exceeding 10,000 rejected
        let mut z_many = ZipBuilder::new();
        for i in 0..=MAX_ZIP_ENTRIES {
            z_many.add_stored(&format!("f{i}.txt"), b"");
        }
        let err = load_epub_bytes(&z_many.build(), "many").expect_err("too many");
        assert!(
            matches!(err, EpubError::SecurityLimitExceeded { .. }),
            "got {err:?}"
        );

        // 3. Single entry expanding past 128 MiB rejected (compressed zeros are tiny)
        let big = vec![0u8; (128 * 1024 * 1024) + 1024];
        let mut z_big = ZipBuilder::new();
        z_big.add_deflated("bomb.txt", &big);
        let err = load_epub_bytes(&z_big.build(), "bomb").expect_err("entry too large");
        assert!(
            matches!(err, EpubError::SecurityLimitExceeded { .. }),
            "got {err:?}"
        );

        // 4. Total decompressed cap enforced via custom ZipLimits
        let mut z_tot = ZipBuilder::new();
        z_tot.add_stored("a.txt", &vec![b'a'; 600]);
        z_tot.add_stored("b.txt", &vec![b'b'; 600]);
        let err = load_epub_bytes_with_limits(
            &z_tot.build(),
            "tot",
            ZipLimits {
                max_entries: 100,
                max_entry_bytes: 1000,
                max_total_bytes: 1000,
            },
        )
        .expect_err("total too large");
        assert!(
            matches!(err, EpubError::SecurityLimitExceeded { .. }),
            "got {err:?}"
        );

        // 5. Image pixel cap (> 20M pixels) rejected before full decode
        let mut z_px = ZipBuilder::new();
        z_px.add_stored("META-INF/container.xml", br#"<container version="1.0"><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#);
        z_px.add_stored("content.opf", br#"<package><metadata/><manifest><item id="c1" href="ch1.xhtml"/><item id="im" href="huge.png"/></manifest><spine><itemref idref="c1"/></spine></package>"#);
        z_px.add_stored(
            "ch1.xhtml",
            br#"<html><body><p><img src="huge.png"/></p></body></html>"#,
        );
        z_px.add_stored(
            "huge.png",
            &epub_fixtures::make_oversized_png_header(5000, 5000),
        );
        let book = load_epub_bytes(&z_px.build(), "px").expect("load");
        let err = book
            .probe_image_dimensions("huge.png")
            .expect_err("25M pixels must fail");
        assert!(
            matches!(err, EpubError::SecurityLimitExceeded { .. }),
            "got {err:?}"
        );

        // 6. Cumulative read_resource_bytes() enforces max_total_bytes across repeated calls.
        let mut z_cum = ZipBuilder::new();
        z_cum.add_stored("META-INF/container.xml", br#"<container version="1.0"><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#);
        z_cum.add_stored("content.opf", br#"<package><metadata/><manifest><item id="c1" href="ch1.xhtml"/><item id="im" href="blob.bin"/></manifest><spine><itemref idref="c1"/></spine></package>"#);
        z_cum.add_stored("ch1.xhtml", br#"<html><body><p>ok</p></body></html>"#);
        z_cum.add_stored("blob.bin", &vec![b'z'; 600]);
        let cum_book = load_epub_bytes_with_limits(
            &z_cum.build(),
            "cum",
            ZipLimits {
                max_entries: 100,
                max_entry_bytes: 1000,
                max_total_bytes: 1400,
            },
        )
        .expect("load cum");
        let _ = cum_book
            .read_resource_bytes("blob.bin")
            .expect("first read");
        let err = cum_book
            .read_resource_bytes("blob.bin")
            .expect_err("second read must exceed cumulative max_total_bytes");
        assert!(
            matches!(err, EpubError::SecurityLimitExceeded { .. }),
            "got {err:?}"
        );
    }
}

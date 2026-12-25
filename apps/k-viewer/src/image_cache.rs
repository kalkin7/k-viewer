//! 32 MiB byte-budgeted LRU cache of decoded BGRA `gpui::RenderImage` illustrations (R04).

use formats::{EpubBook, MAX_IMAGE_PIXELS};
use gpui::RenderImage;
use image::{Frame, ImageReader};
use std::collections::{HashMap, VecDeque};
use std::io::Cursor;
use std::sync::Arc;

pub const DEFAULT_IMAGE_CACHE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub enum CachedImageEntry {
    Ready {
        render_image: Arc<RenderImage>,
        width: u32,
        height: u32,
        byte_size: usize,
    },
    Failed {
        reason: String,
    },
}

pub struct ImageLruCache {
    cap_bytes: usize,
    used_bytes: usize,
    entries: HashMap<(u64, String), CachedImageEntry>,
    order: VecDeque<(u64, String)>,
}

impl ImageLruCache {
    pub fn new(cap_bytes: usize) -> Self {
        Self {
            cap_bytes: cap_bytes.max(1024),
            used_bytes: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&mut self, key: &(u64, String)) -> Option<CachedImageEntry> {
        let val = self.entries.get(key)?.clone();
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key.clone());
        Some(val)
    }

    pub fn insert(&mut self, key: (u64, String), entry: CachedImageEntry) {
        let new_bytes = match &entry {
            CachedImageEntry::Ready { byte_size, .. } => *byte_size,
            CachedImageEntry::Failed { .. } => 0,
        };
        if let Some(prev) = self.entries.remove(&key) {
            if let CachedImageEntry::Ready { byte_size, .. } = prev {
                self.used_bytes = self.used_bytes.saturating_sub(byte_size);
            }
            if let Some(pos) = self.order.iter().position(|k| k == &key) {
                self.order.remove(pos);
            }
        }
        while new_bytes > 0
            && self.used_bytes + new_bytes > self.cap_bytes
            && !self.order.is_empty()
        {
            if let Some(oldest) = self.order.pop_front()
                && let Some(removed) = self.entries.remove(&oldest)
                && let CachedImageEntry::Ready { byte_size, .. } = removed
            {
                self.used_bytes = self.used_bytes.saturating_sub(byte_size);
            }
        }
        self.used_bytes = self.used_bytes.saturating_add(new_bytes);
        self.order.push_back(key.clone());
        self.entries.insert(key, entry);
    }

    pub fn evict_doc(&mut self, doc_id: u64) {
        let keys: Vec<(u64, String)> = self
            .entries
            .keys()
            .filter(|(id, _)| *id == doc_id)
            .cloned()
            .collect();
        for k in keys {
            if let Some(CachedImageEntry::Ready { byte_size, .. }) = self.entries.remove(&k) {
                self.used_bytes = self.used_bytes.saturating_sub(byte_size);
            }
            self.order.retain(|item| item != &k);
        }
    }
}

/// Read, probe pixel bounds (`<= 20M`), decode to BGRA, and wrap in `gpui::RenderImage`.
pub fn decode_epub_image(book: &EpubBook, resource_path: &str) -> CachedImageEntry {
    let bytes = match book.read_resource_bytes(resource_path) {
        Ok(b) => b,
        Err(err) => {
            return CachedImageEntry::Failed {
                reason: err.to_string(),
            };
        }
    };
    let reader = match ImageReader::new(Cursor::new(&bytes)).with_guessed_format() {
        Ok(r) => r,
        Err(e) => {
            return CachedImageEntry::Failed {
                reason: format!("이미지 형식 오류: {e}"),
            };
        }
    };
    let (w, h) = match reader.into_dimensions() {
        Ok(dims) => dims,
        Err(e) => {
            return CachedImageEntry::Failed {
                reason: format!("이미지 크기 확인 실패: {e}"),
            };
        }
    };
    let pixels = (w as u64).saturating_mul(h as u64);
    if pixels > MAX_IMAGE_PIXELS {
        return CachedImageEntry::Failed {
            reason: format!("이미지 픽셀 한도 초과 ({w}x{h})"),
        };
    }

    let reader2 = match ImageReader::new(Cursor::new(&bytes)).with_guessed_format() {
        Ok(r) => r,
        Err(e) => {
            return CachedImageEntry::Failed {
                reason: format!("이미지 디코딩 준비 실패: {e}"),
            };
        }
    };
    let decoded = match reader2.decode() {
        Ok(img) => img,
        Err(e) => {
            return CachedImageEntry::Failed {
                reason: format!("이미지 디코딩 실패: {e}"),
            };
        }
    };
    let mut rgba = decoded.into_rgba8();
    // GPUI RenderImage expects BGRA channel order.
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    let byte_size = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    let render_image = Arc::new(RenderImage::new([Frame::new(rgba)]));
    CachedImageEntry::Ready {
        render_image,
        width: w,
        height: h,
        byte_size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    fn dummy_ready(w: u32, h: u32) -> CachedImageEntry {
        let img = RgbaImage::new(w, h);
        let byte_size = (w * h * 4) as usize;
        CachedImageEntry::Ready {
            render_image: Arc::new(RenderImage::new([Frame::new(img)])),
            width: w,
            height: h,
            byte_size,
        }
    }

    #[test]
    fn image_lru_cache_enforces_byte_cap_and_evicts_doc() {
        let mut cache = ImageLruCache::new(4096);
        // Each 16x16 RGBA image = 1024 bytes.
        for i in 0..6 {
            cache.insert((1, format!("img{i}.png")), dummy_ready(16, 16));
        }
        assert!(cache.used_bytes() <= 4096);
        assert_eq!(cache.len(), 4);
        assert!(cache.get(&(1, "img0.png".into())).is_none());
        assert!(cache.get(&(1, "img5.png".into())).is_some());

        cache.insert((2, "other.png".into()), dummy_ready(16, 16));
        cache.evict_doc(1);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.used_bytes(), 1024);
    }
}

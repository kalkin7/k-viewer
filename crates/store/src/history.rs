//! SQLite reading history (`history.sqlite3`) matching R05 schema + `recent_folders` + `raw_byte_offset_hint`.

use crate::StoreError;
use reader_core::{Anchor, SectionId};
use rusqlite::{Connection, OptionalExtension, params};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA_VERSION: i32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentFile {
    pub book_id: i64,
    pub path: String,
    pub title: String,
    pub encoding: Option<String>,
    pub last_opened: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentFolder {
    pub path: String,
    pub name: String,
    pub last_opened: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookProgress {
    pub anchor: Anchor,
    pub raw_byte_offset_hint: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkRecord {
    pub id: i64,
    pub book_id: i64,
    pub anchor: Anchor,
    pub excerpt: String,
    pub created_at: i64,
}

pub fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn file_meta(path: &Path) -> Option<(i64, i64)> {
    let meta = fs::metadata(path).ok()?;
    let size = meta.len() as i64;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Some((size, mtime))
}

/// Compute BLAKE3 hash of a file read-only in 64 KiB streaming chunks.
pub fn compute_blake3(path: &Path) -> Result<String, StoreError> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub struct HistoryStore {
    conn: Connection,
}

impl HistoryStore {
    pub fn open(db_path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), StoreError> {
        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version < 1 {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS books (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    hash TEXT UNIQUE NOT NULL,
                    title TEXT NOT NULL,
                    encoding TEXT,
                    last_opened INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS paths (
                    path TEXT PRIMARY KEY,
                    book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
                    size INTEGER NOT NULL,
                    mtime INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS recent_folders (
                    path TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    last_opened INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS progress (
                    book_id INTEGER PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,
                    anchor_json TEXT NOT NULL,
                    raw_byte_offset_hint INTEGER NOT NULL DEFAULT 0,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS bookmarks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
                    anchor_json TEXT NOT NULL,
                    excerpt TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS pending (
                    session_id TEXT PRIMARY KEY,
                    path TEXT NOT NULL,
                    size INTEGER NOT NULL,
                    mtime INTEGER NOT NULL,
                    anchor_json TEXT NOT NULL
                );
                PRAGMA user_version = 1;",
            )?;
        }
        if version < SCHEMA_VERSION {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS search_history (
                    query TEXT PRIMARY KEY,
                    last_used INTEGER NOT NULL
                );
                PRAGMA user_version = 2;",
            )?;
        }
        Ok(())
    }

    /// Fast candidate lookup by normalized path + size + mtime before background BLAKE3 finishes.
    pub fn lookup_by_path(&self, path: &str, size: i64, mtime: i64) -> Option<i64> {
        self.conn
            .query_row(
                "SELECT book_id FROM paths WHERE path = ?1 AND size = ?2 AND mtime = ?3",
                params![path, size, mtime],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Bind `(path, size, mtime)` to `hash`.
    /// - Moved/renamed file with same hash keeps its existing `book_id` and progress.
    /// - Different file at an existing path gets a new `book_id` without overwriting the old book (T09).
    pub fn upsert_book_with_hash(
        &mut self,
        hash: &str,
        path: &str,
        size: i64,
        mtime: i64,
        title: &str,
        encoding: Option<&str>,
    ) -> Result<i64, StoreError> {
        let now = current_unix_secs();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO books(hash, title, encoding, last_opened)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(hash) DO UPDATE SET
                 title = excluded.title,
                 encoding = COALESCE(excluded.encoding, books.encoding),
                 last_opened = excluded.last_opened",
            params![hash, title, encoding, now],
        )?;
        let book_id: i64 = tx.query_row(
            "SELECT id FROM books WHERE hash = ?1",
            params![hash],
            |row| row.get(0),
        )?;
        tx.execute(
            "INSERT INTO paths(path, book_id, size, mtime)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET
                 book_id = excluded.book_id,
                 size = excluded.size,
                 mtime = excluded.mtime",
            params![path, book_id, size, mtime],
        )?;
        tx.commit()?;
        Ok(book_id)
    }

    pub fn save_progress(
        &self,
        book_id: i64,
        anchor: &Anchor,
        raw_byte_offset_hint: i64,
    ) -> Result<(), StoreError> {
        let json = anchor.to_json()?;
        let now = current_unix_secs();
        self.conn.execute(
            "INSERT INTO progress(book_id, anchor_json, raw_byte_offset_hint, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(book_id) DO UPDATE SET
                 anchor_json = excluded.anchor_json,
                 raw_byte_offset_hint = excluded.raw_byte_offset_hint,
                 updated_at = excluded.updated_at",
            params![book_id, json, raw_byte_offset_hint, now],
        )?;
        Ok(())
    }

    pub fn load_progress(&self, book_id: i64) -> Result<Option<BookProgress>, StoreError> {
        let row: Option<(String, i64, i64)> = self
            .conn
            .query_row(
                "SELECT anchor_json, raw_byte_offset_hint, updated_at FROM progress WHERE book_id = ?1",
                params![book_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        Ok(match row {
            Some((json, hint, updated_at)) => Some(BookProgress {
                anchor: Anchor::from_json(&json)?,
                raw_byte_offset_hint: hint,
                updated_at,
            }),
            None => None,
        })
    }

    pub fn save_pending(
        &self,
        session_id: &str,
        path: &str,
        size: i64,
        mtime: i64,
        anchor: &Anchor,
    ) -> Result<(), StoreError> {
        let json = anchor.to_json()?;
        self.conn.execute(
            "INSERT INTO pending(session_id, path, size, mtime, anchor_json)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(session_id) DO UPDATE SET
                 path = excluded.path,
                 size = excluded.size,
                 mtime = excluded.mtime,
                 anchor_json = excluded.anchor_json",
            params![session_id, path, size, mtime, json],
        )?;
        Ok(())
    }

    pub fn commit_pending(
        &mut self,
        session_id: &str,
        book_id: i64,
        raw_byte_offset_hint: i64,
    ) -> Result<(), StoreError> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT anchor_json FROM pending WHERE session_id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(j) = json {
            let anchor = Anchor::from_json(&j)?;
            self.save_progress(book_id, &anchor, raw_byte_offset_hint)?;
            self.conn.execute(
                "DELETE FROM pending WHERE session_id = ?1",
                params![session_id],
            )?;
        }
        Ok(())
    }

    pub fn list_recent_files(&self, limit: usize) -> Result<Vec<RecentFile>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT b.id, COALESCE((SELECT p.path FROM paths p WHERE p.book_id = b.id ORDER BY p.mtime DESC LIMIT 1), ''), b.title, b.encoding, b.last_opened
             FROM books b
             ORDER BY b.last_opened DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(RecentFile {
                book_id: r.get(0)?,
                path: r.get(1)?,
                title: r.get(2)?,
                encoding: r.get(3)?,
                last_opened: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            let item = row?;
            if !item.path.is_empty() {
                out.push(item);
            }
        }
        Ok(out)
    }

    /// Remove a recent file entry and its DB record (never touches the original file on disk).
    pub fn remove_recent_file(&self, book_id: i64) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM books WHERE id = ?1", params![book_id])?;
        Ok(())
    }

    pub fn record_recent_folder(&self, path: &Path) -> Result<(), StoreError> {
        let path_str = path.to_string_lossy().into_owned();
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path_str.clone());
        let now = current_unix_secs();
        self.conn.execute(
            "INSERT INTO recent_folders(path, name, last_opened)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET
                 name = excluded.name,
                 last_opened = excluded.last_opened",
            params![path_str, name, now],
        )?;
        Ok(())
    }

    pub fn list_recent_folders(&self, limit: usize) -> Result<Vec<RecentFolder>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT path, name, last_opened FROM recent_folders ORDER BY last_opened DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(RecentFolder {
                path: r.get(0)?,
                name: r.get(1)?,
                last_opened: r.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn remove_recent_folder(&self, path: &str) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM recent_folders WHERE path = ?1", params![path])?;
        Ok(())
    }

    /// Delete all reading history records without touching `settings.json` (T19).
    pub fn clear_history(&self) -> Result<(), StoreError> {
        self.conn.execute_batch(
            "DELETE FROM pending;
             DELETE FROM bookmarks;
             DELETE FROM progress;
             DELETE FROM paths;
             DELETE FROM books;
             DELETE FROM recent_folders;
             DELETE FROM search_history;",
        )?;
        Ok(())
    }

    /// Record a non-empty search query in MRU history (capped at 50 entries).
    pub fn record_search_query(&self, query: &str) -> Result<(), StoreError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let now = current_unix_secs();
        self.conn.execute(
            "INSERT INTO search_history(query, last_used)
             VALUES (?1, ?2)
             ON CONFLICT(query) DO UPDATE SET last_used = excluded.last_used",
            params![trimmed, now],
        )?;
        self.conn.execute(
            "DELETE FROM search_history WHERE query NOT IN (
                SELECT query FROM search_history ORDER BY last_used DESC, rowid DESC LIMIT 50
            )",
            [],
        )?;
        Ok(())
    }

    pub fn list_search_history(&self, limit: usize) -> Result<Vec<String>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT query FROM search_history ORDER BY last_used DESC, rowid DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| r.get(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn remove_search_query(&self, query: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM search_history WHERE query = ?1",
            params![query],
        )?;
        Ok(())
    }

    pub fn clear_search_history(&self) -> Result<(), StoreError> {
        self.conn.execute("DELETE FROM search_history", [])?;
        Ok(())
    }

    /// List all bookmarks for `book_id` ordered newest first (R05).
    pub fn list_bookmarks(&self, book_id: i64) -> Result<Vec<BookmarkRecord>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, book_id, anchor_json, excerpt, created_at
             FROM bookmarks
             WHERE book_id = ?1
             ORDER BY created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![book_id], |r| {
            let json: String = r.get(2)?;
            Ok((r.get(0)?, r.get(1)?, json, r.get(3)?, r.get(4)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, bid, json, excerpt, created_at): (i64, i64, String, String, i64) = row?;
            if let Ok(anchor) = Anchor::from_json(&json) {
                out.push(BookmarkRecord {
                    id,
                    book_id: bid,
                    anchor,
                    excerpt,
                    created_at,
                });
            }
        }
        Ok(out)
    }

    pub fn find_bookmark_at(
        &self,
        book_id: i64,
        section_id: &SectionId,
        offset: usize,
    ) -> Result<Option<BookmarkRecord>, StoreError> {
        let all = self.list_bookmarks(book_id)?;
        Ok(all
            .into_iter()
            .find(|b| &b.anchor.section_id == section_id && b.anchor.utf8_byte_offset == offset))
    }

    /// Add a bookmark unless an identical `(section_id, utf8_byte_offset)` already exists for `book_id`.
    pub fn add_bookmark(
        &self,
        book_id: i64,
        anchor: &Anchor,
        excerpt: &str,
    ) -> Result<Option<BookmarkRecord>, StoreError> {
        if self
            .find_bookmark_at(book_id, &anchor.section_id, anchor.utf8_byte_offset)?
            .is_some()
        {
            return Ok(None);
        }
        let json = anchor.to_json()?;
        let now = current_unix_secs();
        self.conn.execute(
            "INSERT INTO bookmarks(book_id, anchor_json, excerpt, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![book_id, json, excerpt, now],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(Some(BookmarkRecord {
            id,
            book_id,
            anchor: anchor.clone(),
            excerpt: excerpt.to_string(),
            created_at: now,
        }))
    }

    /// Delete a bookmark and return its record so UI can offer immediate Undo.
    pub fn delete_bookmark(&self, bookmark_id: i64) -> Result<Option<BookmarkRecord>, StoreError> {
        let row: Option<(i64, i64, String, String, i64)> = self
            .conn
            .query_row(
                "SELECT id, book_id, anchor_json, excerpt, created_at FROM bookmarks WHERE id = ?1",
                params![bookmark_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((id, bid, json, excerpt, created_at)) = row else {
            return Ok(None);
        };
        self.conn
            .execute("DELETE FROM bookmarks WHERE id = ?1", params![bookmark_id])?;
        Ok(Some(BookmarkRecord {
            id,
            book_id: bid,
            anchor: Anchor::from_json(&json)?,
            excerpt,
            created_at,
        }))
    }

    /// Re-insert a previously deleted bookmark (immediate Undo).
    pub fn restore_bookmark(&self, record: &BookmarkRecord) -> Result<BookmarkRecord, StoreError> {
        let json = record.anchor.to_json()?;
        self.conn.execute(
            "INSERT INTO bookmarks(book_id, anchor_json, excerpt, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![record.book_id, json, record.excerpt, record.created_at],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(BookmarkRecord {
            id,
            ..record.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reader_core::SectionId;

    #[test]
    fn t04_bookmarks_deduplicate_persist_and_undo_delete() {
        let dir = std::env::temp_dir().join(format!("k-viewer-bm-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let db_path = dir.join("history.sqlite3");

        let mut store = HistoryStore::open(&db_path).expect("open db");
        let bid = store
            .upsert_book_with_hash("h_bm", "D:\\b.txt", 100, 1, "b.txt", Some("UTF-8"))
            .expect("book");
        let a1 = Anchor::from_text(SectionId::txt_main(), "가나다라마바사", 6);
        let created = store
            .add_bookmark(bid, &a1, "다라마바사")
            .expect("add")
            .expect("new");
        // Duplicate at exact same Anchor is ignored.
        assert!(
            store
                .add_bookmark(bid, &a1, "다라마바사")
                .expect("dup")
                .is_none()
        );
        drop(store);

        // Reopen DB and verify bookmark persisted.
        let store2 = HistoryStore::open(&db_path).expect("reopen");
        let list = store2.list_bookmarks(bid).expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].anchor, a1);

        let deleted = store2
            .delete_bookmark(created.id)
            .expect("del")
            .expect("deleted");
        assert!(store2.list_bookmarks(bid).expect("empty").is_empty());

        store2.restore_bookmark(&deleted).expect("undo");
        assert_eq!(store2.list_bookmarks(bid).expect("restored").len(), 1);

        drop(store2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn t09_moved_file_keeps_progress_and_replaced_file_is_isolated() {
        let mut store = HistoryStore::open_in_memory().expect("open memory db");
        let a1 = Anchor::from_text(SectionId::txt_main(), "가나다라마바사", 6);
        let id_a = store
            .upsert_book_with_hash(
                "hash_a",
                "D:\\novels\\a.txt",
                100,
                10,
                "a.txt",
                Some("UTF-8"),
            )
            .expect("insert a");
        store.save_progress(id_a, &a1, 6).expect("save a");

        // Moved/renamed file with same BLAKE3 hash keeps same book_id & progress.
        let id_a_moved = store
            .upsert_book_with_hash(
                "hash_a",
                "D:\\archive\\a_renamed.txt",
                100,
                10,
                "a_renamed.txt",
                Some("UTF-8"),
            )
            .expect("move a");
        assert_eq!(id_a, id_a_moved);
        let prog_a = store
            .load_progress(id_a_moved)
            .expect("load")
            .expect("some");
        assert_eq!(prog_a.anchor.utf8_byte_offset, 6);

        // Different content placed at old path creates a distinct book without touching old progress.
        let id_b = store
            .upsert_book_with_hash(
                "hash_b",
                "D:\\novels\\a.txt",
                200,
                20,
                "a.txt",
                Some("CP949"),
            )
            .expect("insert b");
        assert_ne!(id_a, id_b);
        assert_eq!(
            store
                .load_progress(id_a)
                .expect("load a")
                .expect("some")
                .anchor
                .utf8_byte_offset,
            6
        );
        assert!(store.load_progress(id_b).expect("load b").is_none());
    }

    #[test]
    fn t19_t23_recent_files_folders_and_clear_history() {
        let mut store = HistoryStore::open_in_memory().expect("open");
        for i in 1..=25 {
            store
                .upsert_book_with_hash(
                    &format!("h{i}"),
                    &format!("D:\\books\\b{i}.txt"),
                    i as i64,
                    i as i64,
                    &format!("b{i}.txt"),
                    Some("UTF-8"),
                )
                .expect("book");
            store
                .record_recent_folder(Path::new(&format!("D:\\dir{i}")))
                .expect("folder");
        }
        assert_eq!(store.list_recent_files(20).expect("rf").len(), 20);
        assert_eq!(store.list_recent_folders(20).expect("rd").len(), 20);

        let first_file = store.list_recent_files(1).expect("rf1")[0].book_id;
        store.remove_recent_file(first_file).expect("del rf");
        assert_eq!(store.list_recent_files(20).expect("rf").len(), 20);

        store.clear_history().expect("clear");
        assert!(store.list_recent_files(20).expect("empty rf").is_empty());
        assert!(store.list_recent_folders(20).expect("empty rd").is_empty());
    }

    #[test]
    fn search_history_mru_delete_and_clear() {
        let store = HistoryStore::open_in_memory().expect("open");
        store.record_search_query("   ").expect("skip blank");
        assert!(store.list_search_history(10).expect("empty").is_empty());

        store.record_search_query("묵향").expect("q1");
        store.record_search_query("무림").expect("q2");
        store.record_search_query("묵향").expect("q1 refresh");
        let list = store.list_search_history(10).expect("list");
        assert_eq!(list.len(), 2);
        assert!(list.contains(&"묵향".to_string()));
        assert!(list.contains(&"무림".to_string()));

        store.remove_search_query("무림").expect("remove");
        assert_eq!(
            store.list_search_history(10).expect("after del"),
            vec!["묵향"]
        );

        store.clear_search_history().expect("clear");
        assert!(
            store
                .list_search_history(10)
                .expect("after clear")
                .is_empty()
        );

        // Cap at 50 entries.
        for i in 0..60 {
            store
                .record_search_query(&format!("검색어{i}"))
                .expect("cap");
        }
        assert_eq!(store.list_search_history(100).expect("capped").len(), 50);
    }
}

//! SQLite persistence for downloads and application settings.
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
};
use thiserror::Error;

const SCHEMA_VERSION: i64 = 4;
#[derive(Debug, Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("database schema version {0} is newer than this application supports")]
    UnsupportedSchema(i64),
    #[error("invalid download status: {0}")]
    InvalidStatus(String),
    #[error("{field} exceeds SQLite's supported integer range")]
    IntegerOutOfRange { field: &'static str },
    #[error("database integrity check failed: {0}")]
    Integrity(String),
    #[error("database lock poisoned")]
    LockPoisoned,
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
}
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadRecord {
    pub id: Option<i64>,
    pub name: String,
    pub url: String,
    pub category: String,
    pub destination: String,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub status: String,
    pub checksum_sha256: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_error: Option<String>,
    pub queue_id: i64,
    pub queue_position: i64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadSegment {
    pub download_id: i64,
    pub segment_index: i64,
    pub start_byte: u64,
    pub end_byte: u64,
    pub downloaded_bytes: u64,
    pub completed: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub extensions: String,
    pub directory: String,
    pub item_count: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queue {
    pub id: i64,
    pub name: String,
    pub priority: i64,
    pub state: String,
    pub max_concurrent: u64,
    pub speed_limit_bps: Option<u64>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DownloadMetadata {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub sha256: Option<String>,
}
#[derive(Clone)]
pub struct Database {
    connection: Arc<Mutex<Connection>>,
}
impl Database {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DbError> {
        Self::from_connection(Connection::open(path)?)
    }
    pub fn open_default() -> Result<Self, DbError> {
        if let Some(dir) = std::env::var_os("AUREX_DATA_DIR").filter(|value| !value.is_empty()) {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir)?;
            return Self::open(dir.join("aurex.db"));
        }
        let dirs = directories::ProjectDirs::from("com", "aurex", "AUREX").ok_or_else(|| {
            std::io::Error::other("unable to determine application data directory")
        })?;
        std::fs::create_dir_all(dirs.data_dir())?;
        Self::open(dirs.data_dir().join("aurex.db"))
    }
    pub fn in_memory() -> Result<Self, DbError> {
        Self::from_connection(Connection::open_in_memory()?)
    }
    fn lock(&self) -> Result<MutexGuard<'_, Connection>, DbError> {
        self.connection.lock().map_err(|_| DbError::LockPoisoned)
    }
    fn from_connection(connection: Connection) -> Result<Self, DbError> {
        connection.busy_timeout(std::time::Duration::from_millis(5000))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(DbError::UnsupportedSchema(version));
        }
        connection.execute_batch("BEGIN IMMEDIATE;
          CREATE TABLE IF NOT EXISTS downloads(id INTEGER PRIMARY KEY,name TEXT NOT NULL,url TEXT NOT NULL,category TEXT NOT NULL DEFAULT '',destination TEXT NOT NULL,total_bytes INTEGER,downloaded_bytes INTEGER NOT NULL DEFAULT 0 CHECK(downloaded_bytes>=0),status TEXT NOT NULL CHECK(status IN ('Downloading','Queued','Paused','Completed','Failed','downloading','paused')),checksum_sha256 TEXT,created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')));
          CREATE INDEX IF NOT EXISTS downloads_status_idx ON downloads(status);
          CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value_json TEXT NOT NULL,updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')));
          CREATE TABLE IF NOT EXISTS download_segments(download_id INTEGER NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,segment_index INTEGER NOT NULL,start_byte INTEGER NOT NULL,end_byte INTEGER NOT NULL,downloaded_bytes INTEGER NOT NULL DEFAULT 0,completed INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(download_id,segment_index));
          CREATE TABLE IF NOT EXISTS categories(id INTEGER PRIMARY KEY,name TEXT NOT NULL UNIQUE,extensions TEXT NOT NULL,directory TEXT NOT NULL,item_count INTEGER NOT NULL DEFAULT 0);
          CREATE TABLE IF NOT EXISTS queues(id INTEGER PRIMARY KEY,name TEXT NOT NULL UNIQUE,priority INTEGER NOT NULL,state TEXT NOT NULL,max_concurrent INTEGER NOT NULL,speed_limit_bps INTEGER);
          CREATE TABLE IF NOT EXISTS download_metadata(download_id INTEGER PRIMARY KEY REFERENCES downloads(id) ON DELETE CASCADE,etag TEXT,last_modified TEXT,sha256 TEXT);
          COMMIT;")?;
        if version < 3 {
            connection.execute_batch("BEGIN IMMEDIATE; ALTER TABLE downloads ADD COLUMN last_error TEXT; PRAGMA user_version=3; COMMIT;")?;
        }
        let mut columns = std::collections::HashSet::new();
        {
            let mut stmt = connection.prepare("PRAGMA table_info(downloads)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            for row in rows {
                columns.insert(row?);
            }
        }
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        if !columns.contains("queue_id") {
            connection.execute_batch(
                "ALTER TABLE downloads ADD COLUMN queue_id INTEGER NOT NULL DEFAULT 1;",
            )?;
        }
        if !columns.contains("queue_position") {
            connection.execute_batch(
                "ALTER TABLE downloads ADD COLUMN queue_position INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
        connection.execute_batch("PRAGMA user_version=4; COMMIT;")?;
        let check: String = connection.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(DbError::Integrity(check));
        }
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }
    pub fn insert_download(&self, r: &DownloadRecord) -> Result<i64, DbError> {
        validate_status(&r.status)?;
        let total = to_i64(r.total_bytes, "total_bytes")?;
        let downloaded = to_i64(Some(r.downloaded_bytes), "downloaded_bytes")?.unwrap_or(0);
        let c = self.lock()?;
        c.execute("INSERT INTO downloads(name,url,category,destination,total_bytes,downloaded_bytes,status,checksum_sha256,queue_id,queue_position) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![r.name,r.url,r.category,r.destination,total,downloaded,r.status,r.checksum_sha256,r.queue_id,r.queue_position])?;
        Ok(c.last_insert_rowid())
    }
    pub fn get_download(&self, id: i64) -> Result<Option<DownloadRecord>, DbError> {
        self.lock()?.query_row("SELECT id,name,url,category,destination,total_bytes,downloaded_bytes,status,checksum_sha256,created_at,updated_at,last_error,queue_id,queue_position FROM downloads WHERE id=?1",[id],row_to_download).optional().map_err(Into::into)
    }
    pub fn list_downloads(&self) -> Result<Vec<DownloadRecord>, DbError> {
        let c = self.lock()?;
        let mut s=c.prepare("SELECT id,name,url,category,destination,total_bytes,downloaded_bytes,status,checksum_sha256,created_at,updated_at,last_error,queue_id,queue_position FROM downloads ORDER BY updated_at DESC,id DESC")?;
        s.query_map([], row_to_download)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
    pub fn update_download_queue(
        &self,
        id: i64,
        queue_id: i64,
        queue_position: i64,
    ) -> Result<bool, DbError> {
        Ok(self.lock()?.execute("UPDATE downloads SET queue_id=?1,queue_position=?2,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?3", params![queue_id, queue_position, id])? > 0)
    }
    pub fn list_downloads_by_queue(&self, queue_id: i64) -> Result<Vec<DownloadRecord>, DbError> {
        let c = self.lock()?;
        let mut s=c.prepare("SELECT id,name,url,category,destination,total_bytes,downloaded_bytes,status,checksum_sha256,created_at,updated_at,last_error,queue_id,queue_position FROM downloads WHERE queue_id=?1 ORDER BY queue_position ASC,id ASC")?;
        s.query_map([queue_id], row_to_download)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
    pub fn reorder_download_in_queue(&self, id: i64, move_up: bool) -> Result<bool, DbError> {
        let mut c = self.lock()?;
        let tx = c.transaction()?;
        let (queue_id, position): (i64, i64) = match tx
            .query_row(
                "SELECT queue_id,queue_position FROM downloads WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        {
            Some(v) => v,
            None => return Ok(false),
        };
        let neighbor: Option<i64>=tx.query_row(if move_up {"SELECT id FROM downloads WHERE queue_id=?1 AND (queue_position<?2 OR (queue_position=?2 AND id<?3)) ORDER BY queue_position DESC,id DESC LIMIT 1"} else {"SELECT id FROM downloads WHERE queue_id=?1 AND (queue_position>?2 OR (queue_position=?2 AND id>?3)) ORDER BY queue_position,id LIMIT 1"},params![queue_id,position,id],|r|r.get(0)).optional()?;
        if let Some(other) = neighbor {
            let other_pos: i64 = tx.query_row(
                "SELECT queue_position FROM downloads WHERE id=?1",
                [other],
                |r| r.get(0),
            )?;
            tx.execute(
                "UPDATE downloads SET queue_position=?1 WHERE id=?2",
                params![other_pos, id],
            )?;
            tx.execute(
                "UPDATE downloads SET queue_position=?1 WHERE id=?2",
                params![position, other],
            )?;
            tx.commit()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn update_error(&self, id: i64, error: Option<&str>) -> Result<bool, DbError> {
        Ok(self.lock()?.execute("UPDATE downloads SET last_error=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2", params![error, id])? > 0)
    }
    pub fn update_resolved_filename(&self, id: i64, name: &str) -> Result<bool, DbError> {
        let Some(current) = self.get_download(id)? else {
            return Ok(false);
        };
        let destination = std::path::Path::new(&current.destination)
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join(name)
            .to_string_lossy()
            .into_owned();
        let category = if current.category.trim().is_empty() {
            match std::path::Path::new(name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "zip" | "7z" | "rar" | "gz" | "tar" => "Archives",
                "mp3" | "mp4" | "mkv" | "wav" | "avi" => "Media",
                "jpg" | "jpeg" | "png" | "gif" | "webp" => "Images",
                "pdf" | "doc" | "docx" | "txt" => "Documents",
                "exe" | "msi" | "dmg" | "pkg" => "Software",
                _ => "",
            }
        } else {
            &current.category
        };
        Ok(self.lock()?.execute("UPDATE downloads SET name=?1,destination=?2,category=?3,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?4", params![name,destination,category,id])? > 0)
    }
    pub fn update_download_url(&self, id: i64, url: &str) -> Result<bool, DbError> {
        Ok(self.lock()?.execute("UPDATE downloads SET url=?1,last_error=NULL,status='Paused',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2", params![url,id])? > 0)
    }
    pub fn list_local_test_downloads(&self) -> Result<Vec<DownloadRecord>, DbError> {
        let c = self.lock()?;
        let mut s = c.prepare("SELECT id,name,url,category,destination,total_bytes,downloaded_bytes,status,checksum_sha256,created_at,updated_at,last_error,queue_id,queue_position FROM downloads WHERE url LIKE 'http://127.0.0.1:%' ORDER BY updated_at DESC,id DESC")?;
        s.query_map([], row_to_download)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
    pub fn delete_local_test_downloads(&self) -> Result<usize, DbError> {
        Ok(self.lock()?.execute(
            "DELETE FROM downloads WHERE url LIKE 'http://127.0.0.1:%'",
            [],
        )?)
    }
    pub fn update_progress(&self, id: i64, n: u64, status: &str) -> Result<bool, DbError> {
        validate_status(status)?;
        Ok(self.lock()?.execute("UPDATE downloads SET downloaded_bytes=?1,status=?2,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?3",params![to_i64(Some(n),"downloaded_bytes")?,status,id])?>0)
    }

    pub fn update_total_bytes(&self, id: i64, total: u64) -> Result<bool, DbError> {
        let total = to_i64(Some(total), "total_bytes")?.unwrap_or(0);
        Ok(self.lock()?.execute("UPDATE downloads SET total_bytes=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2", params![total, id])? > 0)
    }
    pub fn update_checksum_sha256(&self, id: i64, checksum: &str) -> Result<bool, DbError> {
        Ok(self.lock()?.execute("UPDATE downloads SET checksum_sha256=?1,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?2", params![checksum, id])? > 0)
    }
    pub fn delete_download(&self, id: i64) -> Result<bool, DbError> {
        Ok(self
            .lock()?
            .execute("DELETE FROM downloads WHERE id=?1", [id])?
            > 0)
    }
    pub fn recover_interrupted_downloads(&self) -> Result<usize, DbError> {
        Ok(self.lock()?.execute("UPDATE downloads SET status='Paused',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE status IN ('downloading','Downloading')",[])?)
    }
    pub fn update_download_metadata(&self, id: i64, m: &DownloadMetadata) -> Result<(), DbError> {
        self.lock()?.execute("INSERT INTO download_metadata VALUES(?1,?2,?3,?4) ON CONFLICT(download_id) DO UPDATE SET etag=excluded.etag,last_modified=excluded.last_modified,sha256=excluded.sha256",params![id,m.etag,m.last_modified,m.sha256])?;
        Ok(())
    }
    pub fn get_download_metadata(&self, id: i64) -> Result<Option<DownloadMetadata>, DbError> {
        self.lock()?
            .query_row(
                "SELECT etag,last_modified,sha256 FROM download_metadata WHERE download_id=?1",
                [id],
                |r| {
                    Ok(DownloadMetadata {
                        etag: r.get(0)?,
                        last_modified: r.get(1)?,
                        sha256: r.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }
    pub fn replace_segments(&self, id: i64, segments: &[DownloadSegment]) -> Result<(), DbError> {
        let mut c = self.lock()?;
        let tx = c.transaction()?;
        tx.execute("DELETE FROM download_segments WHERE download_id=?1", [id])?;
        for x in segments {
            tx.execute(
                "INSERT INTO download_segments VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    id,
                    x.segment_index,
                    to_i64(Some(x.start_byte), "start_byte")?,
                    to_i64(Some(x.end_byte), "end_byte")?,
                    to_i64(Some(x.downloaded_bytes), "downloaded_bytes")?,
                    x.completed
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn list_segments(&self, id: i64) -> Result<Vec<DownloadSegment>, DbError> {
        let c = self.lock()?;
        let mut s=c.prepare("SELECT download_id,segment_index,start_byte,end_byte,downloaded_bytes,completed FROM download_segments WHERE download_id=?1 ORDER BY segment_index")?;
        s.query_map([id], |r| {
            Ok(DownloadSegment {
                download_id: r.get(0)?,
                segment_index: r.get(1)?,
                start_byte: r.get::<_, i64>(2)? as u64,
                end_byte: r.get::<_, i64>(3)? as u64,
                downloaded_bytes: r.get::<_, i64>(4)? as u64,
                completed: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
    }
    pub fn upsert_category(&self, x: &Category) -> Result<(), DbError> {
        self.lock()?.execute("INSERT INTO categories VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET name=excluded.name,extensions=excluded.extensions,directory=excluded.directory,item_count=excluded.item_count",params![x.id,x.name,x.extensions,x.directory,to_i64(Some(x.item_count),"item_count")?])?;
        Ok(())
    }
    pub fn list_categories(&self) -> Result<Vec<Category>, DbError> {
        let c = self.lock()?;
        let mut s = c.prepare(
            "SELECT id,name,extensions,directory,item_count FROM categories ORDER BY id",
        )?;
        s.query_map([], |r| {
            Ok(Category {
                id: r.get(0)?,
                name: r.get(1)?,
                extensions: r.get(2)?,
                directory: r.get(3)?,
                item_count: r.get::<_, i64>(4)? as u64,
            })
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
    }
    pub fn delete_category(&self, id: i64) -> Result<bool, DbError> {
        Ok(self
            .lock()?
            .execute("DELETE FROM categories WHERE id=?1", [id])?
            > 0)
    }
    pub fn upsert_queue(&self, x: &Queue) -> Result<(), DbError> {
        self.lock()?.execute("INSERT INTO queues VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET name=excluded.name,priority=excluded.priority,state=excluded.state,max_concurrent=excluded.max_concurrent,speed_limit_bps=excluded.speed_limit_bps",params![x.id,x.name,x.priority,x.state,to_i64(Some(x.max_concurrent),"max_concurrent")?,to_i64(x.speed_limit_bps,"speed_limit_bps")?])?;
        Ok(())
    }
    pub fn list_queues(&self) -> Result<Vec<Queue>, DbError> {
        let c = self.lock()?;
        let mut s = c.prepare(
            "SELECT id,name,priority,state,max_concurrent,speed_limit_bps FROM queues ORDER BY id",
        )?;
        s.query_map([], |r| {
            Ok(Queue {
                id: r.get(0)?,
                name: r.get(1)?,
                priority: r.get(2)?,
                state: r.get(3)?,
                max_concurrent: r.get::<_, i64>(4)? as u64,
                speed_limit_bps: r.get::<_, Option<i64>>(5)?.map(|v| v as u64),
            })
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
    }
    pub fn delete_queue(&self, id: i64) -> Result<bool, DbError> {
        Ok(self
            .lock()?
            .execute("DELETE FROM queues WHERE id=?1", [id])?
            > 0)
    }
    pub fn backup_to(&self, dest: impl AsRef<Path>) -> Result<(), DbError> {
        let source = self.lock()?;
        let mut target = Connection::open(dest)?;
        target.busy_timeout(std::time::Duration::from_millis(5000))?;
        rusqlite::backup::Backup::new(&source, &mut target)?.run_to_completion(
            64,
            std::time::Duration::from_millis(10),
            None,
        )?;
        Ok(())
    }
    pub fn set_setting<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<(), DbError> {
        let json = serde_json::to_string(value)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        self.lock()?.execute("INSERT INTO settings(key,value_json) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json,updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",params![key,json])?;
        Ok(())
    }
    pub fn get_setting<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
    ) -> Result<Option<T>, DbError> {
        let value: Option<String> = self
            .lock()?
            .query_row("SELECT value_json FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        value
            .map(|v| {
                serde_json::from_str(&v).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        v.len(),
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })
            })
            .transpose()
            .map_err(Into::into)
    }
}
fn to_i64(v: Option<u64>, field: &'static str) -> Result<Option<i64>, DbError> {
    v.map(|n| i64::try_from(n).map_err(|_| DbError::IntegerOutOfRange { field }))
        .transpose()
}
fn validate_status(s: &str) -> Result<(), DbError> {
    if matches!(
        s,
        "Downloading" | "Queued" | "Paused" | "Completed" | "Failed" | "downloading" | "paused"
    ) {
        Ok(())
    } else {
        Err(DbError::InvalidStatus(s.into()))
    }
}
fn row_to_download(r: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadRecord> {
    let total: Option<i64> = r.get(5)?;
    Ok(DownloadRecord {
        id: Some(r.get(0)?),
        name: r.get(1)?,
        url: r.get(2)?,
        category: r.get(3)?,
        destination: r.get(4)?,
        total_bytes: total.map(|v| v as u64),
        downloaded_bytes: r.get::<_, i64>(6)? as u64,
        status: r.get(7)?,
        checksum_sha256: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
        last_error: r.get(11)?,
        queue_id: r.get(12)?,
        queue_position: r.get(13)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(status: &str) -> DownloadRecord {
        DownloadRecord {
            id: None,
            name: "x.bin".into(),
            url: "http://localhost/x".into(),
            category: "misc".into(),
            destination: "x.bin".into(),
            total_bytes: Some(4),
            downloaded_bytes: 2,
            status: status.into(),
            checksum_sha256: None,
            created_at: String::new(),
            updated_at: String::new(),
            last_error: None,
            queue_id: 1,
            queue_position: 0,
        }
    }
    #[test]
    fn recovery_and_auxiliary_crud_and_backup() {
        let db = Database::in_memory().expect("db");
        let id = db.insert_download(&sample("Downloading")).expect("insert");
        assert_eq!(db.recover_interrupted_downloads().expect("recover"), 1);
        assert_eq!(
            db.get_download(id).expect("read").expect("row").status,
            "Paused"
        );
        let seg = DownloadSegment {
            download_id: id,
            segment_index: 0,
            start_byte: 0,
            end_byte: 3,
            downloaded_bytes: 2,
            completed: false,
        };
        db.replace_segments(id, std::slice::from_ref(&seg))
            .expect("segments");
        assert_eq!(db.list_segments(id).expect("list"), vec![seg]);
        let cat = Category {
            id: 1,
            name: "Misc".into(),
            extensions: "bin".into(),
            directory: "files".into(),
            item_count: 1,
        };
        db.upsert_category(&cat).expect("category");
        assert_eq!(db.list_categories().expect("categories"), vec![cat]);
        assert!(db.delete_category(1).expect("delete"));
        let q = Queue {
            id: 1,
            name: "Default".into(),
            priority: 1,
            state: "idle".into(),
            max_concurrent: 3,
            speed_limit_bps: None,
        };
        db.upsert_queue(&q).expect("queue");
        assert_eq!(db.list_queues().expect("queues"), vec![q]);
        assert!(db.delete_queue(1).expect("delete"));
        let file = tempfile::NamedTempFile::new().expect("temp");
        db.backup_to(file.path()).expect("backup");
        let copy = Database::open(file.path()).expect("open backup");
        assert!(copy.get_download(id).expect("read").is_some());
    }
    #[test]
    fn writes_are_safe_across_threads() {
        let db = Database::in_memory().expect("db");
        let mut threads = Vec::new();
        for _ in 0..8 {
            let clone = db.clone();
            threads.push(std::thread::spawn(move || {
                clone.insert_download(&sample("Queued")).expect("insert")
            }));
        }
        for t in threads {
            t.join().expect("join");
        }
        assert_eq!(db.list_downloads().expect("list").len(), 8);
    }

    #[test]
    fn v2_migration_preserves_records_and_adds_error_column() {
        let file = tempfile::NamedTempFile::new().expect("temp db");
        let connection = Connection::open(file.path()).expect("connection");
        connection.execute_batch("CREATE TABLE downloads(id INTEGER PRIMARY KEY,name TEXT NOT NULL,url TEXT NOT NULL,category TEXT NOT NULL DEFAULT '',destination TEXT NOT NULL,total_bytes INTEGER,downloaded_bytes INTEGER NOT NULL DEFAULT 0,status TEXT NOT NULL,checksum_sha256 TEXT,created_at TEXT NOT NULL DEFAULT 'created',updated_at TEXT NOT NULL DEFAULT 'updated'); INSERT INTO downloads(name,url,destination,status) VALUES('keep','https://example.org/file','file','Paused'); PRAGMA user_version=2;").expect("v2 schema");
        drop(connection);
        let db = Database::open(file.path()).expect("migration");
        let row = db.get_download(1).expect("read").expect("preserved row");
        assert_eq!(row.name, "keep");
        assert_eq!(row.url, "https://example.org/file");
        assert_eq!(row.last_error, None);
    }

    #[test]
    fn v3_migration_preserves_records_and_adds_queue_columns() {
        let file = tempfile::NamedTempFile::new().expect("temp db");
        let connection = Connection::open(file.path()).expect("connection");
        connection.execute_batch("CREATE TABLE downloads(id INTEGER PRIMARY KEY,name TEXT NOT NULL,url TEXT NOT NULL,category TEXT NOT NULL DEFAULT '',destination TEXT NOT NULL,total_bytes INTEGER,downloaded_bytes INTEGER NOT NULL DEFAULT 0,status TEXT NOT NULL,checksum_sha256 TEXT,created_at TEXT NOT NULL DEFAULT 'created',updated_at TEXT NOT NULL DEFAULT 'updated',last_error TEXT); INSERT INTO downloads(name,url,destination,status,last_error) VALUES('keep','https://example.org/file','file','Paused','saved'); PRAGMA user_version=3;").expect("v3 schema");
        drop(connection);
        let db = Database::open(file.path()).expect("migration");
        let row = db.get_download(1).expect("read").expect("row");
        assert_eq!(row.name, "keep");
        assert_eq!(row.last_error.as_deref(), Some("saved"));
        assert_eq!((row.queue_id, row.queue_position), (1, 0));
        drop(db);
        let reopened = Database::open(file.path()).expect("repeat open");
        assert_eq!(reopened.get_download(1).unwrap().unwrap().name, "keep");
    }

    #[test]
    fn local_test_cleanup_is_selective() {
        let db = Database::in_memory().expect("db");
        let mut local = sample("Queued");
        local.url = "http://127.0.0.1:4567/test".into();
        let local_id = db.insert_download(&local).expect("local");
        let mut external = sample("Queued");
        external.url = "https://example.org/private".into();
        db.insert_download(&external).expect("external");
        assert_eq!(db.list_local_test_downloads().expect("list").len(), 1);
        assert_eq!(db.delete_local_test_downloads().expect("delete"), 1);
        assert!(db.get_download(local_id).expect("read").is_none());
        let remaining = db.list_downloads().expect("remaining");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].url, external.url);
    }
}

use crate::error::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheStats {
    pub cached_jars: usize,
    pub total_bytes: u64,
    pub db_path: String,
}

/// Local SQLite index backing the global content-addressed `.jar` cache.
pub struct CacheIndex {
    conn: Connection,
    db_path: PathBuf,
}

impl CacheIndex {
    pub fn open_default() -> Option<Self> {
        let dir = dirs::cache_dir()?.join("modpack-studio");
        Self::open_in(&dir).ok()
    }

    pub fn open_in(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let db_path = dir.join("cache_index.sqlite");
        let conn = Connection::open(&db_path)
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite open error: {e}")))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS cached_jars (
                sha1 TEXT PRIMARY KEY,
                filename TEXT NOT NULL,
                project_id TEXT NOT NULL,
                platform TEXT NOT NULL,
                size INTEGER NOT NULL,
                last_used_epoch INTEGER NOT NULL
            );",
        )
        .map_err(|e| crate::error::CoreError::Other(format!("SQLite init error: {e}")))?;
        Ok(Self { conn, db_path })
    }

    pub fn record_jar(
        &self,
        sha1: &str,
        filename: &str,
        project_id: &str,
        platform: &str,
        size: u64,
    ) -> Result<()> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.conn
            .execute(
                "INSERT INTO cached_jars (sha1, filename, project_id, platform, size, last_used_epoch)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(sha1) DO UPDATE SET last_used_epoch = excluded.last_used_epoch",
                params![sha1, filename, project_id, platform, size as i64, now],
            )
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite write error: {e}")))?;
        Ok(())
    }

    pub fn stats(&self) -> Result<CacheStats> {
        let (count, total): (i64, i64) = self
            .conn
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM cached_jars",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite query error: {e}")))?;

        Ok(CacheStats {
            cached_jars: count.max(0) as usize,
            total_bytes: total.max(0) as u64,
            db_path: self.db_path.display().to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn sqlite_cache_index_records_and_reports_stats() {
        let dir = tempdir().unwrap();
        let idx = CacheIndex::open_in(dir.path()).unwrap();
        idx.record_jar("abc123", "sodium.jar", "AANobbMI", "modrinth", 1024)
            .unwrap();
        let stats = idx.stats().unwrap();
        assert_eq!(stats.cached_jars, 1);
        assert_eq!(stats.total_bytes, 1024);
    }
}

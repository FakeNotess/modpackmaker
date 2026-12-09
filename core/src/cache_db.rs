use crate::error::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheStats {
    pub cached_jars: usize,
    pub total_bytes: u64,
    pub db_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedArtifact {
    pub sha1: String,
    pub sha256: String,
    pub filename: String,
    pub project_id: String,
    pub platform: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageModMatch {
    pub package_prefix: String,
    pub mod_slug: String,
    pub mod_name: String,
    pub pw_toml_path: String,
}

/// Local SQLite index backing the global content-addressed `.jar` cache,
/// dual-indexed by both `sha1` (Modrinth/CurseForge adoption) and `sha256` (`packwiz`),
/// plus a `mod_packages` reverse index for sub-5ms Java stack-frame attribution.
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
            "CREATE TABLE IF NOT EXISTS artifacts (
                sha256 TEXT PRIMARY KEY,
                sha1 TEXT NOT NULL,
                filename TEXT NOT NULL,
                project_id TEXT NOT NULL,
                platform TEXT NOT NULL,
                size INTEGER NOT NULL,
                last_used_epoch INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_artifacts_sha1 ON artifacts(sha1);
            CREATE TABLE IF NOT EXISTS mod_packages (
                package_prefix TEXT PRIMARY KEY,
                mod_slug TEXT NOT NULL,
                mod_name TEXT NOT NULL,
                pw_toml_path TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS mod_licenses (
                project_id TEXT PRIMARY KEY,
                platform TEXT NOT NULL,
                license_id TEXT,
                allow_mod_distribution INTEGER
            );
            CREATE TABLE IF NOT EXISTS jar_index_meta (
                sha256 TEXT PRIMARY KEY,
                mc_format TEXT NOT NULL,
                indexed_epoch INTEGER NOT NULL,
                is_mcreator INTEGER NOT NULL DEFAULT 0,
                mod_id TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS jar_data_entries (
                sha256 TEXT NOT NULL,
                category TEXT NOT NULL,
                resource_id TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                summary_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_jar_data_sha_cat ON jar_data_entries(sha256, category);
            CREATE INDEX IF NOT EXISTS idx_jar_data_cat_res ON jar_data_entries(category, resource_id);",
        )
        .map_err(|e| crate::error::CoreError::Other(format!("SQLite init error: {e}")))?;
        Ok(Self { conn, db_path })
    }

    /// Cache license SPDX ID and CurseForge distribution permission for a project.
    pub fn record_license_meta(
        &self,
        project_id: &str,
        platform: &str,
        license_id: Option<&str>,
        allow_mod_distribution: Option<bool>,
    ) -> Result<()> {
        let allow_int = allow_mod_distribution.map(|b| if b { 1i64 } else { 0i64 });
        self.conn
            .execute(
                "INSERT INTO mod_licenses (project_id, platform, license_id, allow_mod_distribution)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(project_id) DO UPDATE SET
                   platform = excluded.platform,
                   license_id = COALESCE(excluded.license_id, mod_licenses.license_id),
                   allow_mod_distribution = COALESCE(excluded.allow_mod_distribution, mod_licenses.allow_mod_distribution)",
                params![project_id, platform, license_id, allow_int],
            )
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite license write error: {e}")))?;
        Ok(())
    }

    /// Look up cached `(license_id, allow_mod_distribution)` for `project_id`.
    pub fn get_license_meta(&self, project_id: &str) -> Option<(Option<String>, Option<bool>)> {
        self.conn
            .query_row(
                "SELECT license_id, allow_mod_distribution FROM mod_licenses WHERE project_id = ?1",
                params![project_id],
                |row| {
                    let lic: Option<String> = row.get(0)?;
                    let allow: Option<i64> = row.get(1)?;
                    Ok((lic, allow.map(|v| v != 0)))
                },
            )
            .optional()
            .ok()
            .flatten()
    }

    /// True when `sha256` already has a completed entry in `jar_index_meta`.
    pub fn is_jar_indexed(&self, sha256: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM jar_index_meta WHERE sha256 = ?1",
                params![sha256],
                |_| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
    }

    /// Store JAR index metadata and all extracted data entries for `sha256` atomically.
    pub fn save_jar_index(
        &self,
        sha256: &str,
        mc_format: &str,
        is_mcreator: bool,
        mod_id: &str,
        entries: &[(String, String, String, String)], // (category, resource_id, rel_path, summary_json)
    ) -> Result<()> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite tx error: {e}")))?;
        tx.execute(
            "DELETE FROM jar_data_entries WHERE sha256 = ?1",
            params![sha256],
        )
        .map_err(|e| crate::error::CoreError::Other(format!("SQLite delete error: {e}")))?;
        tx.execute(
            "INSERT INTO jar_index_meta (sha256, mc_format, indexed_epoch, is_mcreator, mod_id)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(sha256) DO UPDATE SET
               mc_format = excluded.mc_format,
               indexed_epoch = excluded.indexed_epoch,
               is_mcreator = excluded.is_mcreator,
               mod_id = excluded.mod_id",
            params![
                sha256,
                mc_format,
                now,
                if is_mcreator { 1i64 } else { 0i64 },
                mod_id
            ],
        )
        .map_err(|e| crate::error::CoreError::Other(format!("SQLite meta insert error: {e}")))?;

        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO jar_data_entries (sha256, category, resource_id, rel_path, summary_json)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| crate::error::CoreError::Other(format!("SQLite prep error: {e}")))?;
            for (cat, res_id, rel_path, summary) in entries {
                stmt.execute(params![sha256, cat, res_id, rel_path, summary])
                    .map_err(|e| crate::error::CoreError::Other(format!("SQLite row error: {e}")))?;
            }
        }
        tx.commit()
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite commit error: {e}")))?;
        Ok(())
    }

    /// Load indexed `(category, resource_id, rel_path, summary_json)` rows for a cached JAR `sha256`.
    pub fn load_jar_entries(
        &self,
        sha256: &str,
        category_filter: Option<&str>,
    ) -> Result<Vec<(String, String, String, String)>> {
        let mut out = Vec::new();
        if let Some(cat) = category_filter {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT category, resource_id, rel_path, summary_json
                     FROM jar_data_entries
                     WHERE sha256 = ?1 AND category = ?2",
                )
                .map_err(|e| crate::error::CoreError::Other(format!("SQLite query error: {e}")))?;
            let rows = stmt
                .query_map(params![sha256, cat], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })
                .map_err(|e| crate::error::CoreError::Other(format!("SQLite map error: {e}")))?;
            for r in rows.flatten() {
                out.push(r);
            }
        } else {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT category, resource_id, rel_path, summary_json
                     FROM jar_data_entries
                     WHERE sha256 = ?1",
                )
                .map_err(|e| crate::error::CoreError::Other(format!("SQLite query error: {e}")))?;
            let rows = stmt
                .query_map(params![sha256], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })
                .map_err(|e| crate::error::CoreError::Other(format!("SQLite map error: {e}")))?;
            for r in rows.flatten() {
                out.push(r);
            }
        }
        Ok(out)
    }

    /// Load cached `mod_id` from `jar_index_meta`.
    pub fn get_jar_mod_id(&self, sha256: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT mod_id FROM jar_index_meta WHERE sha256 = ?1",
                params![sha256],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn record_artifact(
        &self,
        sha1: &str,
        sha256: &str,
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
                "INSERT INTO artifacts (sha256, sha1, filename, project_id, platform, size, last_used_epoch)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(sha256) DO UPDATE SET
                   sha1 = excluded.sha1,
                   filename = excluded.filename,
                   last_used_epoch = excluded.last_used_epoch",
                params![sha256, sha1, filename, project_id, platform, size as i64, now],
            )
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite write error: {e}")))?;
        Ok(())
    }

    /// Scan `.class` entries in `jar_path` and populate `mod_packages` (`package_prefix -> mod_slug, mod_name, pw_toml_path`).
    pub fn index_jar_packages(
        &self,
        jar_path: &Path,
        mod_slug: &str,
        mod_name: &str,
        pw_toml_path: &str,
    ) -> Result<usize> {
        let prefixes = extract_jar_package_prefixes(jar_path);
        if prefixes.is_empty() {
            return Ok(0);
        }
        let mut stmt = self
            .conn
            .prepare(
                "INSERT INTO mod_packages (package_prefix, mod_slug, mod_name, pw_toml_path)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(package_prefix) DO UPDATE SET
                   mod_slug = excluded.mod_slug,
                   mod_name = excluded.mod_name,
                   pw_toml_path = excluded.pw_toml_path",
            )
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite prepare error: {e}")))?;

        let mut count = 0usize;
        for prefix in &prefixes {
            if stmt
                .execute(params![prefix, mod_slug, mod_name, pw_toml_path])
                .is_ok()
            {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Resolve a fully-qualified Java class name (e.g. `com.simibubi.create.content.kinetics.Block`)
    /// to its owning mod in `mod_packages` via longest-prefix lookup (< 5ms).
    pub fn resolve_class_to_mod(&self, class_name: &str) -> Option<PackageModMatch> {
        let normalized = class_name.trim().replace('/', ".");
        let parts: Vec<&str> = normalized.split('.').collect();
        if parts.len() < 2 {
            return None;
        }
        for depth in (2..=parts.len().min(4)).rev() {
            let candidate = parts[..depth].join(".");
            if let Ok(Some(found)) = self
                .conn
                .query_row(
                    "SELECT package_prefix, mod_slug, mod_name, pw_toml_path FROM mod_packages WHERE package_prefix = ?1 LIMIT 1",
                    params![candidate],
                    |row| {
                        Ok(PackageModMatch {
                            package_prefix: row.get(0)?,
                            mod_slug: row.get(1)?,
                            mod_name: row.get(2)?,
                            pw_toml_path: row.get(3)?,
                        })
                    },
                )
                .optional()
            {
                return Some(found);
            }
        }
        None
    }

    pub fn find_by_sha1(&self, sha1: &str) -> Result<Option<CachedArtifact>> {
        self.conn
            .query_row(
                "SELECT sha1, sha256, filename, project_id, platform, size FROM artifacts WHERE sha1 = ?1 LIMIT 1",
                params![sha1],
                |row| {
                    Ok(CachedArtifact {
                        sha1: row.get(0)?,
                        sha256: row.get(1)?,
                        filename: row.get(2)?,
                        project_id: row.get(3)?,
                        platform: row.get(4)?,
                        size: row.get::<_, i64>(5)?.max(0) as u64,
                    })
                },
            )
            .optional()
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite query error: {e}")))
    }

    pub fn find_by_sha256(&self, sha256: &str) -> Result<Option<CachedArtifact>> {
        self.conn
            .query_row(
                "SELECT sha1, sha256, filename, project_id, platform, size FROM artifacts WHERE sha256 = ?1 LIMIT 1",
                params![sha256],
                |row| {
                    Ok(CachedArtifact {
                        sha1: row.get(0)?,
                        sha256: row.get(1)?,
                        filename: row.get(2)?,
                        project_id: row.get(3)?,
                        platform: row.get(4)?,
                        size: row.get::<_, i64>(5)?.max(0) as u64,
                    })
                },
            )
            .optional()
            .map_err(|e| crate::error::CoreError::Other(format!("SQLite query error: {e}")))
    }

    pub fn stats(&self) -> Result<CacheStats> {
        let (count, total): (i64, i64) = self
            .conn
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM artifacts",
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

/// Extract unique 2-to-3 segment Java package prefixes from `.class` entries in a `.jar`,
/// excluding JVM, Mojang, Minecraft, and common shaded library namespaces.
pub fn extract_jar_package_prefixes(jar_path: &Path) -> BTreeSet<String> {
    let mut prefixes = BTreeSet::new();
    let Ok(file) = std::fs::File::open(jar_path) else {
        return prefixes;
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return prefixes;
    };

    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else {
            continue;
        };
        let name = entry.name();
        if !name.ends_with(".class") || name.starts_with("META-INF/") {
            continue;
        }
        let segments: Vec<&str> = name.split('/').collect();
        if segments.len() < 3 {
            continue;
        }
        let pkg_segs = &segments[..segments.len() - 1];
        let depth = pkg_segs.len().min(3);
        let prefix = pkg_segs[..depth].join(".");
        if is_ignored_package_prefix(&prefix) {
            continue;
        }
        prefixes.insert(prefix);
    }
    prefixes
}

fn is_ignored_package_prefix(prefix: &str) -> bool {
    const IGNORED: &[&str] = &[
        "java.",
        "javax.",
        "sun.",
        "jdk.",
        "net.minecraft",
        "com.mojang",
        "org.slf4j",
        "org.apache",
        "org.objectweb",
        "com.google",
        "io.netty",
        "it.unimi",
        "org.lwjgl",
        "org.spongepowered",
    ];
    IGNORED.iter().any(|p| prefix.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn sqlite_cache_index_dual_indexes_sha1_sha256_and_mod_packages() {
        let dir = tempdir().unwrap();
        let idx = CacheIndex::open_in(dir.path()).unwrap();
        idx.record_artifact(
            "abc123sha1",
            "def456sha256",
            "sodium.jar",
            "AANobbMI",
            "modrinth",
            1024,
        )
        .unwrap();

        let by_sha1 = idx.find_by_sha1("abc123sha1").unwrap().unwrap();
        assert_eq!(by_sha1.sha256, "def456sha256");

        let by_sha256 = idx.find_by_sha256("def456sha256").unwrap().unwrap();
        assert_eq!(by_sha256.sha1, "abc123sha1");

        // Build a tiny jar with a Create-like class entry
        let jar_path = dir.path().join("create.jar");
        {
            let f = std::fs::File::create(&jar_path).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("com/simibubi/create/CreateMod.class", opts)
                .unwrap();
            z.write_all(b"class").unwrap();
            z.finish().unwrap();
        }

        let indexed = idx
            .index_jar_packages(&jar_path, "create", "Create", "mods/create.pw.toml")
            .unwrap();
        assert_eq!(indexed, 1);

        let matched = idx
            .resolve_class_to_mod("com.simibubi.create.content.kinetics.TorqueEngine")
            .unwrap();
        assert_eq!(matched.mod_slug, "create");
        assert_eq!(matched.pw_toml_path, "mods/create.pw.toml");

        let stats = idx.stats().unwrap();
        assert_eq!(stats.cached_jars, 1);
        assert_eq!(stats.total_bytes, 1024);
    }
}

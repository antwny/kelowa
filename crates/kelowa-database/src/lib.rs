//! SQLite persistence for the catalog, installed packages and download queue.
//!
//! A single connection is guarded by a mutex. Every operation is short and
//! runs on a worker thread, never on the UI thread. WAL mode keeps reads from
//! blocking the catalog refresh.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use kelowa_core::Result;
use kelowa_core::model::{AppEntry, Backend, IconRef, InstalledApp, Update};
use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA_VERSION: i64 = 7;

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| kelowa_core::Error::io(parent, e))?;
        }
        let conn = Connection::open(path)
            .map_err(|e| kelowa_core::Error::Database(format!("open {}: {e}", path.display())))?;
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.pragma_update(None, "synchronous", "NORMAL").ok();
        conn.busy_timeout(std::time::Duration::from_secs(5)).ok();
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    /// In-memory database, used by tests.
    pub fn open_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.lock();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(db_err)?;
        if version > SCHEMA_VERSION {
            return Err(kelowa_core::Error::Database(format!(
                "database version {version} is newer than this version of Kelowa"
            )));
        }
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS meta (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS catalog (
                key           TEXT PRIMARY KEY,
                backend       TEXT NOT NULL,
                app_id        TEXT NOT NULL,
                name          TEXT NOT NULL,
                name_lower    TEXT NOT NULL,
                summary_lower TEXT NOT NULL,
                categories    TEXT NOT NULL,
                updated_at    INTEGER,
                data          TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_catalog_backend ON catalog(backend);
            CREATE INDEX IF NOT EXISTS idx_catalog_name ON catalog(name_lower);
            CREATE INDEX IF NOT EXISTS idx_catalog_updated ON catalog(updated_at DESC);
            CREATE TABLE IF NOT EXISTS installed (
                key     TEXT PRIMARY KEY,
                backend TEXT NOT NULL,
                app_id  TEXT NOT NULL,
                data    TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS updates (
                key     TEXT PRIMARY KEY,
                backend TEXT NOT NULL,
                data    TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS downloads (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                name       TEXT NOT NULL,
                path       TEXT NOT NULL,
                url        TEXT NOT NULL,
                app_id     TEXT NOT NULL,
                status     TEXT NOT NULL,
                size       INTEGER,
                sha256     TEXT,
                created_at INTEGER NOT NULL,
                error      TEXT
            );
            CREATE TABLE IF NOT EXISTS operations (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                label      TEXT NOT NULL,
                status     TEXT NOT NULL,
                message    TEXT NOT NULL DEFAULT '',
                fraction   REAL,
                error      TEXT,
                owner_pid  INTEGER NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_operations_status ON operations(status);
            "#,
        )
        .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        if version < 2 {
            conn.execute_batch(
                "BEGIN;
                 CREATE INDEX IF NOT EXISTS idx_downloads_app_id ON downloads(app_id);
                 CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads(status);
                 PRAGMA user_version = 2;
                 COMMIT;",
            )
            .map_err(db_err)?;
        }
        if version < 3 {
            conn.execute_batch(
                "BEGIN;
                 CREATE VIRTUAL TABLE catalog_search USING fts5(
                     key UNINDEXED, name, summary, tokenize = 'trigram'
                 );
                 INSERT INTO catalog_search(key, name, summary)
                     SELECT key, name_lower, summary_lower FROM catalog;
                 CREATE TRIGGER catalog_search_insert AFTER INSERT ON catalog BEGIN
                     INSERT INTO catalog_search(key, name, summary)
                     VALUES (new.key, new.name_lower, new.summary_lower);
                 END;
                 CREATE TRIGGER catalog_search_delete AFTER DELETE ON catalog BEGIN
                     DELETE FROM catalog_search WHERE key = old.key;
                 END;
                 CREATE TRIGGER catalog_search_update AFTER UPDATE ON catalog BEGIN
                     DELETE FROM catalog_search WHERE key = old.key;
                     INSERT INTO catalog_search(key, name, summary)
                     VALUES (new.key, new.name_lower, new.summary_lower);
                 END;
                 PRAGMA user_version = 3;
                 COMMIT;",
            )
            .map_err(db_err)?;
        }
        if version < 4 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE downloads ADD COLUMN owner_pid INTEGER;
                 PRAGMA user_version = 4;
                 COMMIT;",
            )
            .map_err(db_err)?;
        }
        if version < 5 {
            conn.pragma_update(None, "user_version", 5)
                .map_err(db_err)?;
        }
        if version < 6 {
            conn.execute_batch(
                "BEGIN;
                 CREATE INDEX IF NOT EXISTS idx_downloads_path_id ON downloads(path, id DESC);
                 PRAGMA user_version = 6;
                 COMMIT;",
            )
            .map_err(db_err)?;
        }
        if version < 7 {
            let tx = conn.transaction().map_err(db_err)?;
            tx.execute_batch("CREATE TABLE IF NOT EXISTS catalog_categories (
                category TEXT NOT NULL, key TEXT NOT NULL, backend TEXT NOT NULL,
                PRIMARY KEY(category, key)
            );
            CREATE INDEX IF NOT EXISTS idx_catalog_categories_backend ON catalog_categories(backend);")
                .map_err(db_err)?;
            let existing = {
                let mut stmt = tx
                    .prepare("SELECT key, backend, categories FROM catalog")
                    .map_err(db_err)?;
                stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(db_err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(db_err)?
            };
            for (key, backend, categories) in existing {
                for category in categories.split(',').filter(|value| !value.is_empty()) {
                    tx.execute("INSERT OR IGNORE INTO catalog_categories(category, key, backend) VALUES (?1, ?2, ?3)", params![category, key, backend]).map_err(db_err)?;
                }
            }
            tx.pragma_update(None, "user_version", 7).map_err(db_err)?;
            tx.commit().map_err(db_err)?;
        }
        let interrupted = {
            let mut stmt = conn.prepare(
                "SELECT id, owner_pid FROM downloads WHERE status IN ('downloading', 'installing')",
            ).map_err(db_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, Option<u32>>(1)?))
                })
                .map_err(db_err)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()
                .map_err(db_err)?
        };
        for (id, owner_pid) in interrupted {
            if !owner_pid.is_some_and(kelowa_owner_process_is_alive) {
                conn.execute(
                    "UPDATE downloads SET status = 'failed', error = 'Interrupted when Kelowa closed'
                     WHERE id = ?1",
                    params![id],
                ).map_err(db_err)?;
            }
        }
        Ok(())
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.lock()
            .execute(
                "INSERT INTO meta(key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        self.lock()
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))
    }

    /// Replaces every catalog row belonging to `backend` inside one
    /// transaction. A failed refresh never leaves a half-written catalog.
    pub fn replace_backend_catalog(&self, backend: Backend, entries: &[AppEntry]) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn
            .transaction()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        tx.execute(
            "DELETE FROM catalog WHERE backend = ?1",
            params![backend.id()],
        )
        .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        tx.execute(
            "DELETE FROM catalog_categories WHERE backend = ?1",
            params![backend.id()],
        )
        .map_err(db_err)?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT OR REPLACE INTO catalog
                     (key, backend, app_id, name, name_lower, summary_lower, categories, updated_at, data)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            for entry in entries {
                let data = serde_json::to_string(entry)
                    .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
                stmt.execute(params![
                    entry.key,
                    backend.id(),
                    entry.app_id,
                    entry.name,
                    entry.name.to_lowercase(),
                    entry.summary.to_lowercase(),
                    entry.categories.join(","),
                    entry.updated_at,
                    data,
                ])
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
                for category in &entry.categories {
                    tx.execute("INSERT OR IGNORE INTO catalog_categories(category, key, backend) VALUES (?1, ?2, ?3)", params![category, entry.key, backend.id()]).map_err(db_err)?;
                }
            }
        }
        tx.commit()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(())
    }

    pub fn catalog_count(&self) -> Result<usize> {
        let count: i64 = self
            .lock()
            .query_row("SELECT COUNT(*) FROM catalog", [], |row| row.get(0))
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(count as usize)
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<AppEntry>> {
        let query = query.trim().to_lowercase();
        let conn = self.lock();
        let mut entries = Vec::new();
        if query.is_empty() {
            let mut stmt = conn
                .prepare("SELECT data FROM catalog ORDER BY name_lower LIMIT ?1")
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![limit as i64], |row| row.get::<_, String>(0))
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            for row in rows {
                if let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) {
                    entries.push(entry);
                }
            }
        } else {
            let like = format!("%{}%", escape_like(&query));
            let prefix = format!("{}%", escape_like(&query));
            let indexed = query.chars().count() >= 3
                && query
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || ch.is_whitespace());
            let sql = if indexed {
                "SELECT data FROM catalog WHERE key IN
                 (SELECT key FROM catalog_search WHERE catalog_search MATCH ?1)
                 AND (name_lower LIKE ?4 ESCAPE '\\' OR summary_lower LIKE ?4 ESCAPE '\\')
                 ORDER BY CASE WHEN name_lower LIKE ?2 ESCAPE '\\' THEN 0 ELSE 1 END,
                          name_lower LIMIT ?3"
            } else {
                "SELECT data FROM catalog
                 WHERE (name_lower LIKE ?1 ESCAPE '\\' OR summary_lower LIKE ?1 ESCAPE '\\')
                   AND ?4 IS NOT NULL
                 ORDER BY CASE WHEN name_lower LIKE ?2 ESCAPE '\\' THEN 0 ELSE 1 END,
                          name_lower LIMIT ?3"
            };
            let mut stmt = conn
                .prepare(sql)
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            let search_term = if indexed {
                format!("\"{}\"", query)
            } else {
                like.clone()
            };
            let rows = stmt
                .query_map(params![search_term, prefix, limit as i64, like], |row| {
                    row.get::<_, String>(0)
                })
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            for row in rows {
                if let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) {
                    entries.push(entry);
                }
            }
        }
        Ok(entries)
    }

    /// Reads a bounded source catalog for local editorial ranking. The caller
    /// chooses the source and limit; the UI need not hydrate the full catalog.
    pub fn backend_catalog(&self, backend: Backend, limit: usize) -> Result<Vec<AppEntry>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM catalog WHERE backend = ?1 ORDER BY updated_at DESC, name_lower LIMIT ?2")
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![backend.id(), limit as i64], |row| {
                row.get::<_, String>(0)
            })
            .map_err(db_err)?;
        let mut entries = Vec::new();
        for row in rows {
            if let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    pub fn by_category(&self, category: &str, limit: usize) -> Result<Vec<AppEntry>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT catalog.data FROM catalog JOIN catalog_categories cc ON cc.key = catalog.key WHERE cc.category = ?1 ORDER BY catalog.name_lower LIMIT ?2",
            )
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![category, limit as i64], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let mut entries = Vec::new();
        for row in rows {
            if let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    /// Read candidates through the category index, then apply the shared
    /// taxonomy to handle entries with multiple or unknown tags correctly.
    pub fn by_category_group(&self, group: &str) -> Result<Vec<AppEntry>> {
        let conn = self.lock();
        let mut categories_stmt = conn
            .prepare("SELECT DISTINCT category FROM catalog_categories WHERE backend = 'flatpak'")
            .map_err(db_err)?;
        let categories = categories_stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(db_err)?;
        let mut ids = Vec::new();
        for category in categories {
            let category = category.map_err(db_err)?;
            if kelowa_core::category::parent(&category) == Some(group)
                || (group == "Other" && kelowa_core::category::parent(&category).is_none())
            {
                ids.push(category);
            }
        }
        if ids.is_empty() && group != "Other" {
            return Ok(Vec::new());
        }
        let placeholders = if ids.is_empty() {
            "NULL".to_owned()
        } else {
            vec!["?"; ids.len()].join(",")
        };
        let sql = if group == "Other" {
            format!(
                "SELECT DISTINCT catalog.data FROM catalog LEFT JOIN catalog_categories cc ON cc.key = catalog.key WHERE catalog.backend = 'flatpak' AND (cc.category IN ({placeholders}) OR cc.key IS NULL)"
            )
        } else {
            format!(
                "SELECT DISTINCT catalog.data FROM catalog JOIN catalog_categories cc ON cc.key = catalog.key WHERE catalog.backend = 'flatpak' AND cc.category IN ({placeholders})"
            )
        };
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(ids.iter()), |row| {
                row.get::<_, String>(0)
            })
            .map_err(db_err)?;
        let mut entries = Vec::new();
        for row in rows {
            if let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?)
                && kelowa_core::category::groups(entry.categories.iter().map(String::as_str))
                    .contains(&group)
            {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    pub fn recently_updated(&self, limit: usize) -> Result<Vec<AppEntry>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT data FROM catalog WHERE updated_at IS NOT NULL
                 ORDER BY updated_at DESC LIMIT ?1",
            )
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| row.get::<_, String>(0))
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let mut entries = Vec::new();
        for row in rows {
            if let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    pub fn categories(&self) -> Result<Vec<(String, usize)>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM catalog WHERE backend = 'flatpak'")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(db_err)?;
        let mut groups: std::collections::BTreeMap<String, std::collections::HashSet<String>> =
            std::collections::BTreeMap::new();
        for row in rows {
            let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) else {
                continue;
            };
            let identity = entry
                .canonical_app_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
                .unwrap_or(&entry.app_id)
                .trim()
                .to_lowercase();
            for parent in kelowa_core::category::groups(entry.categories.iter().map(String::as_str))
            {
                groups
                    .entry(parent.to_owned())
                    .or_default()
                    .insert(identity.clone());
            }
        }
        let mut result: Vec<_> = groups
            .into_iter()
            .map(|(group, apps)| (group, apps.len()))
            .collect();
        let mut categories = conn
            .prepare(
                "SELECT category, COUNT(DISTINCT key) FROM catalog_categories GROUP BY category",
            )
            .map_err(db_err)?;
        let rows = categories
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, usize>(1)?))
            })
            .map_err(db_err)?;
        for row in rows {
            let (category, count) = row.map_err(db_err)?;
            if kelowa_core::category::parent(&category).is_some_and(|parent| parent != category)
                || kelowa_core::category::parent(&category).is_none()
            {
                result.push((category, count));
            }
        }
        result.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok(result)
    }

    /// Per-parent stable application identities used to combine source counts
    /// without summing overlapping subcategories or installation variants.
    pub fn category_identity_index(&self) -> Result<Vec<(String, Vec<String>)>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM catalog WHERE backend = 'flatpak'")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(db_err)?;
        let mut groups: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
            std::collections::BTreeMap::new();
        for row in rows {
            let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) else {
                continue;
            };
            let identity = entry
                .canonical_app_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .unwrap_or(&entry.app_id)
                .trim()
                .to_lowercase();
            if identity.is_empty() {
                continue;
            }
            for parent in kelowa_core::category::groups(entry.categories.iter().map(String::as_str))
            {
                groups
                    .entry(parent.to_owned())
                    .or_default()
                    .insert(identity.clone());
            }
        }
        Ok(groups
            .into_iter()
            .map(|(group, identities)| (group, identities.into_iter().collect()))
            .collect())
    }

    /// All identities in the active Flatpak catalog, including apps without
    /// category metadata, for the catalog-wide total.
    pub fn catalog_identities(&self) -> Result<Vec<String>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM catalog WHERE backend = 'flatpak'")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(db_err)?;
        let mut identities = std::collections::BTreeSet::new();
        for row in rows {
            let Ok(entry) = serde_json::from_str::<AppEntry>(&row.map_err(db_err)?) else {
                continue;
            };
            let identity = entry
                .canonical_app_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .unwrap_or(&entry.app_id)
                .trim()
                .to_lowercase();
            if !identity.is_empty() {
                identities.insert(identity);
            }
        }
        Ok(identities.into_iter().collect())
    }

    pub fn category_count(&self, category: &str) -> Result<usize> {
        self.lock()
            .query_row(
                "SELECT COUNT(*) FROM catalog_categories WHERE category = ?1",
                params![category],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count.max(0) as usize)
            .map_err(db_err)
    }

    pub fn entry(&self, key: &str) -> Result<Option<AppEntry>> {
        let data: Option<String> = self
            .lock()
            .query_row(
                "SELECT data FROM catalog WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(data.and_then(|d| serde_json::from_str(&d).ok()))
    }

    pub fn replace_installed(&self, installed: &[InstalledApp]) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn
            .transaction()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        tx.execute("DELETE FROM installed", [])
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT OR REPLACE INTO installed(key, backend, app_id, data)
                     VALUES (?1, ?2, ?3, ?4)",
                )
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            for app in installed {
                let data = serde_json::to_string(app)
                    .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
                stmt.execute(params![app.key, app.backend.id(), app.app_id, data])
                    .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            }
        }
        tx.commit()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(())
    }

    pub fn installed(&self) -> Result<Vec<InstalledApp>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM installed ORDER BY app_id")
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            if let Ok(app) = serde_json::from_str::<InstalledApp>(&row.map_err(db_err)?) {
                out.push(app);
            }
        }
        Ok(out)
    }

    pub fn replace_updates(&self, updates: &[Update]) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn
            .transaction()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        tx.execute("DELETE FROM updates", [])
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        {
            let mut stmt = tx
                .prepare("INSERT OR REPLACE INTO updates(key, backend, data) VALUES (?1, ?2, ?3)")
                .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            for update in updates {
                let data = serde_json::to_string(update)
                    .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
                stmt.execute(params![update.key, update.backend.id(), data])
                    .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
            }
        }
        tx.commit()
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(())
    }

    pub fn updates(&self) -> Result<Vec<Update>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM updates ORDER BY key")
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            if let Ok(update) = serde_json::from_str::<Update>(&row.map_err(db_err)?) {
                out.push(update);
            }
        }
        Ok(out)
    }

    pub fn record_download(&self, record: DownloadRecord<'_>) -> Result<i64> {
        let DownloadRecord {
            name,
            path,
            url,
            app_id,
            status,
            size,
            sha256,
            error,
            owner_pid,
        } = record;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let conn = self.lock();
        conn.execute(
            "INSERT INTO downloads(name, path, url, app_id, status, size, sha256, created_at, error, owner_pid)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![name, path, url, app_id, status, size, sha256, now, error, owner_pid],
        )
        .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update_download(
        &self,
        id: i64,
        status: &str,
        path: Option<&str>,
        size: Option<u64>,
        sha256: Option<&str>,
        error: Option<&str>,
    ) -> Result<()> {
        let changed = self
            .lock()
            .execute(
                "UPDATE downloads SET status = ?2, path = COALESCE(?3, path),
             size = COALESCE(?4, size), sha256 = COALESCE(?5, sha256), error = ?6
             WHERE id = ?1",
                params![id, status, path, size, sha256, error],
            )
            .map_err(db_err)?;
        if changed != 1 {
            return Err(kelowa_core::Error::Database(format!(
                "download {id} was not found"
            )));
        }
        Ok(())
    }

    pub fn download_history(&self, limit: usize) -> Result<Vec<DownloadRow>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, name, path, url, app_id, status, size, sha256, created_at, error
                 FROM downloads ORDER BY created_at DESC, id DESC LIMIT ?1",
            )
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(DownloadRow {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    path: row.get(2)?,
                    url: row.get(3)?,
                    app_id: row.get(4)?,
                    status: row.get(5)?,
                    size: row.get(6)?,
                    sha256: row.get(7)?,
                    created_at: row.get(8)?,
                    error: row.get(9)?,
                })
            })
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn completed_download_by_path(&self, path: &str) -> Result<Option<DownloadRow>> {
        self.lock()
            .query_row(
                "SELECT id, name, path, url, app_id, status, size, sha256, created_at, error
                 FROM downloads WHERE path = ?1 AND status NOT IN ('installing', 'downloading')
                 ORDER BY id DESC LIMIT 1",
                params![path],
                |row| {
                    Ok(DownloadRow {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        path: row.get(2)?,
                        url: row.get(3)?,
                        app_id: row.get(4)?,
                        status: row.get(5)?,
                        size: row.get(6)?,
                        sha256: row.get(7)?,
                        created_at: row.get(8)?,
                        error: row.get(9)?,
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }

    pub fn clear_downloads(&self) -> Result<()> {
        self.lock()
            .execute("DELETE FROM downloads", [])
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(())
    }

    pub fn delete_download(&self, id: i64) -> Result<()> {
        self.lock()
            .execute("DELETE FROM downloads WHERE id = ?1", params![id])
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(())
    }

    pub fn set_download_app_id(&self, id: i64, app_id: &str) -> Result<()> {
        self.lock()
            .execute(
                "UPDATE downloads SET app_id = ?2 WHERE id = ?1",
                params![id, app_id],
            )
            .map_err(|e| kelowa_core::Error::Database(e.to_string()))?;
        Ok(())
    }

    pub fn record_operation(&self, label: &str, status: &str, owner_pid: u32) -> Result<i64> {
        let now = unix_now();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO operations(label, status, owner_pid, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
            params![label, status, owner_pid, now],
        )
        .map_err(db_err)?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update_operation(
        &self,
        id: i64,
        status: &str,
        message: &str,
        fraction: Option<f32>,
        error: Option<&str>,
    ) -> Result<()> {
        self.lock()
            .execute(
                "UPDATE operations SET status = ?2, message = ?3, fraction = ?4,
                 error = ?5, updated_at = ?6 WHERE id = ?1",
                params![id, status, message, fraction, error, unix_now()],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// Converts abandoned jobs from an earlier process into recoverable history.
    pub fn recover_operations(&self, current_pid: u32) -> Result<()> {
        self.lock()
            .execute(
                "UPDATE operations SET status = 'interrupted',
                 message = 'Kelowa closed before this operation finished', updated_at = ?1
                 WHERE status IN ('queued', 'running') AND owner_pid != ?2",
                params![unix_now(), current_pid],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn operation_history(&self, limit: usize) -> Result<Vec<OperationRow>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, label, status, message, fraction, error, created_at
                 FROM operations ORDER BY id DESC LIMIT ?1",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(OperationRow {
                    id: row.get(0)?,
                    label: row.get(1)?,
                    status: row.get(2)?,
                    message: row.get(3)?,
                    fraction: row.get(4)?,
                    error: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })
            .map_err(db_err)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db_err)
    }

    pub fn operation_status_counts(&self) -> Result<std::collections::HashMap<String, usize>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT status, COUNT(*) FROM operations GROUP BY status")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, usize>(1)?))
            })
            .map_err(db_err)?;
        rows.collect::<std::result::Result<std::collections::HashMap<_, _>, _>>()
            .map_err(db_err)
    }

    pub fn clear_finished_operations(&self) -> Result<usize> {
        self.lock().execute(
            "DELETE FROM operations WHERE status IN ('completed', 'failed', 'cancelled', 'interrupted')",
            [],
        ).map_err(db_err)
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadRow {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub url: String,
    pub app_id: String,
    pub status: String,
    pub size: Option<u64>,
    pub sha256: Option<String>,
    pub created_at: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OperationRow {
    pub id: i64,
    pub label: String,
    pub status: String,
    pub message: String,
    pub fraction: Option<f32>,
    pub error: Option<String>,
    pub created_at: i64,
}

fn db_err(error: rusqlite::Error) -> kelowa_core::Error {
    kelowa_core::Error::Database(error.to_string())
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Applies a cached icon path to an entry. Kept here so callers do not need to
/// know the cache layout.
pub fn with_cached_icon(entry: &mut AppEntry, icon: Option<std::path::PathBuf>) {
    if let Some(path) = icon {
        entry.icon = IconRef::Local(path.to_string_lossy().into_owned());
    }
}

pub struct DownloadRecord<'a> {
    pub name: &'a str,
    pub path: &'a str,
    pub url: &'a str,
    pub app_id: &'a str,
    pub status: &'a str,
    pub size: Option<u64>,
    pub sha256: Option<&'a str>,
    pub error: Option<&'a str>,
    pub owner_pid: u32,
}

fn kelowa_owner_process_is_alive(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_link(format!("/proc/{pid}/exe"))
            .ok()
            .and_then(|path| path.file_name().map(|name| name == "kelowa"))
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AppEntry {
        let mut entry = AppEntry::new(
            Backend::Flatpak,
            "org.mozilla.firefox",
            "org.mozilla.firefox",
            "Firefox",
        );
        entry.summary = "Fast browser".into();
        entry.categories = vec!["Network".into()];
        entry
    }

    #[test]
    fn roundtrip_catalog() {
        let db = Database::open_memory().unwrap();
        db.replace_backend_catalog(Backend::Flatpak, &[sample()])
            .unwrap();
        assert_eq!(db.catalog_count().unwrap(), 1);
        let found = db.search("fire", 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Firefox");
        assert_eq!(db.categories().unwrap(), vec![("Network".to_string(), 1)]);
    }

    #[test]
    fn category_lookup_is_exact_and_replacement_removes_old_memberships() {
        let db = Database::open_memory().unwrap();
        let mut game = sample();
        game.categories = vec!["Game".into()];
        let mut games = AppEntry::new(Backend::Flatpak, "example.games", "example.games", "Games");
        games.categories = vec!["Games".into()];
        db.replace_backend_catalog(Backend::Flatpak, &[game, games])
            .unwrap();
        assert_eq!(db.by_category("Game", 10).unwrap().len(), 1);
        assert_eq!(db.by_category("Games", 10).unwrap().len(), 1);
        db.replace_backend_catalog(Backend::Flatpak, &[]).unwrap();
        assert!(db.categories().unwrap().is_empty());
    }

    #[test]
    fn category_group_counts_deduplicate_apps_across_subcategories() {
        let db = Database::open_memory().unwrap();
        let mut first = sample();
        first.categories = vec!["Utility".into(), "Calculator".into()];
        let mut second = AppEntry::new(
            Backend::Flatpak,
            "org.example.archive",
            "org.example.archive",
            "Archive",
        );
        second.categories = vec!["Utility".into(), "Archiving".into()];
        db.replace_backend_catalog(Backend::Flatpak, &[first, second])
            .unwrap();
        let categories = db.categories().unwrap();
        assert_eq!(
            categories
                .iter()
                .find(|(name, _)| name == "Utility")
                .map(|(_, count)| *count),
            Some(2)
        );
    }

    #[test]
    fn unknown_tags_do_not_move_categorized_apps_into_other() {
        let db = Database::open_memory().unwrap();
        let mut known = sample();
        known.categories = vec!["Utility".into(), "Calculator".into(), "Qt".into()];
        let mut unknown = AppEntry::new(
            Backend::Flatpak,
            "org.example.odd",
            "org.example.odd",
            "Odd",
        );
        unknown.categories = vec!["Qt".into(), "GTK".into()];
        db.replace_backend_catalog(Backend::Flatpak, &[known.clone(), unknown])
            .unwrap();
        let counts = db.categories().unwrap();
        assert_eq!(
            counts
                .iter()
                .find(|(group, _)| group == "Utility")
                .map(|(_, count)| *count),
            Some(1)
        );
        assert_eq!(
            counts
                .iter()
                .find(|(group, _)| group == "Other")
                .map(|(_, count)| *count),
            Some(1)
        );
        assert_eq!(
            db.category_identity_index()
                .unwrap()
                .into_iter()
                .find(|(group, _)| group == "Other")
                .unwrap()
                .1,
            vec!["org.example.odd"]
        );
        assert_eq!(db.by_category_group("Other").unwrap().len(), 1);
        assert_eq!(db.by_category_group("Utility").unwrap().len(), 1);
    }

    #[test]
    fn category_group_query_returns_all_members_once() {
        let db = Database::open_memory().unwrap();
        let mut app = sample();
        app.categories = vec!["Utility".into(), "Calculator".into()];
        let mut uncategorized = AppEntry::new(
            Backend::Flatpak,
            "org.example.uncategorized",
            "org.example.uncategorized",
            "Uncategorized",
        );
        uncategorized.categories.clear();
        db.replace_backend_catalog(Backend::Flatpak, &[app, uncategorized])
            .unwrap();
        assert_eq!(db.by_category_group("Utility").unwrap().len(), 1);
        assert_eq!(db.by_category_group("Other").unwrap().len(), 1);
    }

    #[test]
    fn migrates_existing_category_memberships() {
        let file = tempfile::NamedTempFile::new().unwrap();
        {
            let db = Database::open(file.path()).unwrap();
            let mut entry = sample();
            entry.categories = vec!["Game".into(), "Graphics".into()];
            db.replace_backend_catalog(Backend::Flatpak, &[entry])
                .unwrap();
            db.lock()
                .execute_batch("DROP TABLE catalog_categories; PRAGMA user_version = 6;")
                .unwrap();
        }
        let db = Database::open(file.path()).unwrap();
        let categories = db.categories().unwrap();
        assert_eq!(categories, vec![("Game".into(), 1), ("Graphics".into(), 1)]);
    }

    #[test]
    fn search_escapes_like_wildcards() {
        let db = Database::open_memory().unwrap();
        db.replace_backend_catalog(Backend::Flatpak, &[sample()])
            .unwrap();
        assert!(db.search("%", 10).unwrap().is_empty());
    }

    #[test]
    fn indexed_search_tracks_catalog_replacement_and_substrings() {
        let db = Database::open_memory().unwrap();
        db.replace_backend_catalog(Backend::Flatpak, &[sample()])
            .unwrap();
        assert_eq!(db.search("iref", 10).unwrap().len(), 1);
        assert_eq!(db.search("browser", 10).unwrap().len(), 1);
        db.replace_backend_catalog(Backend::Flatpak, &[]).unwrap();
        assert!(db.search("iref", 10).unwrap().is_empty());
    }

    #[test]
    fn migrates_download_history_and_recovers_interrupted_work() {
        let file = tempfile::NamedTempFile::new().unwrap();
        {
            let conn = Connection::open(file.path()).unwrap();
            conn.execute_batch(
                "CREATE TABLE downloads (id INTEGER PRIMARY KEY, name TEXT NOT NULL,
                 path TEXT NOT NULL, url TEXT NOT NULL, app_id TEXT NOT NULL,
                 status TEXT NOT NULL, size INTEGER, sha256 TEXT,
                 created_at INTEGER NOT NULL, error TEXT);
                 INSERT INTO downloads(name, path, url, app_id, status, created_at)
                 VALUES ('App', '/tmp/app.deb', 'https://example.com/app.deb', 'app', 'installing', 1);
                 PRAGMA user_version = 1;",
            ).unwrap();
        }
        let db = Database::open(file.path()).unwrap();
        let history = db.download_history(10).unwrap();
        assert_eq!(history[0].status, "failed");
        assert!(history[0].error.as_deref().unwrap().contains("Interrupted"));
        db.update_download(history[0].id, "installed", None, None, None, None)
            .unwrap();
        assert_eq!(db.download_history(10).unwrap()[0].status, "installed");
    }

    #[test]
    fn clearing_finished_operations_preserves_active_work() {
        let db = Database::open_memory().unwrap();
        db.record_operation("Finished", "completed", 1).unwrap();
        db.record_operation("Running", "running", 1).unwrap();
        db.record_operation("Queued", "queued", 1).unwrap();
        assert_eq!(
            db.operation_status_counts().unwrap().get("completed"),
            Some(&1)
        );
        assert_eq!(db.clear_finished_operations().unwrap(), 1);
        let history = db.operation_history(10).unwrap();
        assert_eq!(history.len(), 2);
        assert!(history.iter().all(|row| row.status != "completed"));
    }
}

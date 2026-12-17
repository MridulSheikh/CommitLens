use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::core::errors::AppError;

#[derive(Debug, Clone)]
pub struct RegisteredRepository {
    pub id: i64,
    pub name: String,
    pub absolute_path: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub is_active: bool,
}

/// Stores CommitLens metadata in SQLite without copying repository source files.
pub struct RepositoryRegistry {
    connection: Connection,
}

impl RepositoryRegistry {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS repositories (
                 id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 absolute_path TEXT NOT NULL UNIQUE,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL,
                 is_active INTEGER NOT NULL DEFAULT 1
             );
             CREATE TABLE IF NOT EXISTS reviews (
                 id INTEGER PRIMARY KEY,
                 repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
                 commit_hash TEXT,
                 review_status TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS findings (
                 id INTEGER PRIMARY KEY,
                 review_id INTEGER NOT NULL REFERENCES reviews(id) ON DELETE CASCADE,
                 file_path TEXT NOT NULL,
                 line_number INTEGER NOT NULL,
                 severity TEXT NOT NULL,
                 category TEXT NOT NULL,
                 title TEXT NOT NULL,
                 description TEXT NOT NULL,
                 suggestion TEXT NOT NULL,
                 status TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS repository_config (
                 repository_id INTEGER NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
                 setting_key TEXT NOT NULL,
                 setting_value TEXT NOT NULL,
                 PRIMARY KEY (repository_id, setting_key)
             );",
        )?;
        Ok(Self { connection })
    }

    pub fn register(
        &self,
        name: &str,
        absolute_path: &str,
    ) -> Result<RegisteredRepository, AppError> {
        let transaction = self.connection.unchecked_transaction()?;
        let now = unix_timestamp();
        transaction.execute(
            "INSERT INTO repositories (name, absolute_path, created_at, updated_at, is_active)
             VALUES (?1, ?2, ?3, ?3, 1)
             ON CONFLICT(absolute_path) DO UPDATE SET
                 name = excluded.name,
                 updated_at = excluded.updated_at,
                 is_active = 1",
            params![name, absolute_path, now],
        )?;
        let repository = transaction.query_row(
            "SELECT id, name, absolute_path, created_at, updated_at, is_active
             FROM repositories WHERE absolute_path = ?1",
            [absolute_path],
            row_to_repository,
        )?;
        transaction.execute(
            "INSERT OR IGNORE INTO repository_config
             (repository_id, setting_key, setting_value) VALUES (?1, 'ai.provider', 'openai-compatible')",
            [repository.id],
        )?;
        transaction.execute(
            "INSERT OR IGNORE INTO repository_config
             (repository_id, setting_key, setting_value) VALUES (?1, 'review.max_diff_bytes', '50000')",
            [repository.id],
        )?;
        transaction.commit()?;
        Ok(repository)
    }

    pub fn list(&self) -> Result<Vec<RegisteredRepository>, AppError> {
        let mut statement = self.connection.prepare(
            "SELECT id, name, absolute_path, created_at, updated_at, is_active
             FROM repositories WHERE is_active = 1 ORDER BY name, absolute_path",
        )?;
        let rows = statement.query_map([], row_to_repository)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn find_by_path(
        &self,
        absolute_path: &str,
    ) -> Result<Option<RegisteredRepository>, AppError> {
        Ok(self
            .connection
            .query_row(
                "SELECT id, name, absolute_path, created_at, updated_at, is_active
                 FROM repositories WHERE absolute_path = ?1 AND is_active = 1",
                [absolute_path],
                row_to_repository,
            )
            .optional()?)
    }

    pub fn remove(&self, absolute_path: &str) -> Result<Option<RegisteredRepository>, AppError> {
        let transaction = self.connection.unchecked_transaction()?;
        let repository = transaction
            .query_row(
                "SELECT id, name, absolute_path, created_at, updated_at, is_active
                 FROM repositories WHERE absolute_path = ?1 AND is_active = 1",
                [absolute_path],
                row_to_repository,
            )
            .optional()?;
        if repository.is_some() {
            transaction.execute(
                "UPDATE repositories SET is_active = 0, updated_at = ?1 WHERE absolute_path = ?2",
                params![unix_timestamp(), absolute_path],
            )?;
        }
        transaction.commit()?;
        Ok(repository)
    }

    pub fn config_list(&self, repository_id: i64) -> Result<Vec<(String, String)>, AppError> {
        let mut statement = self.connection.prepare(
            "SELECT setting_key, setting_value FROM repository_config
             WHERE repository_id = ?1 ORDER BY setting_key",
        )?;
        let rows = statement.query_map([repository_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn config_get(&self, repository_id: i64, key: &str) -> Result<Option<String>, AppError> {
        Ok(self
            .connection
            .query_row(
                "SELECT setting_value FROM repository_config
                 WHERE repository_id = ?1 AND setting_key = ?2",
                params![repository_id, key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn config_set(&self, repository_id: i64, key: &str, value: &str) -> Result<(), AppError> {
        self.connection.execute(
            "INSERT INTO repository_config (repository_id, setting_key, setting_value)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(repository_id, setting_key) DO UPDATE SET setting_value = excluded.setting_value",
            params![repository_id, key, value],
        )?;
        Ok(())
    }
}

fn row_to_repository(row: &rusqlite::Row<'_>) -> rusqlite::Result<RegisteredRepository> {
    Ok(RegisteredRepository {
        id: row.get(0)?,
        name: row.get(1)?,
        absolute_path: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
        is_active: row.get::<_, i64>(5)? != 0,
    })
}

fn unix_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

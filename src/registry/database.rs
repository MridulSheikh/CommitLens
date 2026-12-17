use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::core::errors::AppError;
use crate::review::findings::Finding;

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
#[derive(Debug, Clone)]
pub struct StoredReview {
    pub id: i64,
    pub commit_hash: Option<String>,
    pub review_status: String,
    pub created_at: i64,
}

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
                 evidence TEXT NOT NULL DEFAULT '',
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
        ensure_evidence_column(&connection)?;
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
        transaction.execute(
            "INSERT OR IGNORE INTO repository_config
             (repository_id, setting_key, setting_value) VALUES (?1, 'ai.base_url', 'https://api.openai.com/v1')",
            [repository.id],
        )?;
        transaction.execute(
            "INSERT OR IGNORE INTO repository_config
             (repository_id, setting_key, setting_value) VALUES (?1, 'ai.model', 'gpt-4o-mini')",
            [repository.id],
        )?;
        transaction.execute(
            "INSERT OR IGNORE INTO repository_config
             (repository_id, setting_key, setting_value) VALUES (?1, 'ai.api_key_env', 'OPENAI_API_KEY')",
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

    pub fn save_review(
        &self,
        repository_id: i64,
        commit_hash: Option<&str>,
        findings: &[Finding],
    ) -> Result<StoredReview, AppError> {
        let transaction = self.connection.unchecked_transaction()?;
        let created_at = unix_timestamp();
        transaction.execute(
            "INSERT INTO reviews (repository_id, commit_hash, review_status, created_at)
             VALUES (?1, ?2, 'completed', ?3)",
            params![repository_id, commit_hash, created_at],
        )?;
        let review_id = transaction.last_insert_rowid();

        for finding in findings {
            transaction.execute(
                "INSERT INTO findings
                 (review_id, file_path, line_number, severity, category, title, description, evidence, suggestion, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'open')",
                params![
                    review_id,
                    finding.file_path,
                    finding.line_number as i64,
                    finding.severity,
                    finding.category,
                    finding.title,
                    finding.description,
                    finding.evidence,
                    finding.suggestion,
                ],
            )?;
        }

        transaction.commit()?;
        Ok(StoredReview {
            id: review_id,
            commit_hash: commit_hash.map(str::to_owned),
            review_status: "completed".to_owned(),
            created_at,
        })
    }

    pub fn latest_review(&self, repository_id: i64) -> Result<Option<StoredReview>, AppError> {
        Ok(self
            .connection
            .query_row(
                "SELECT id, commit_hash, review_status, created_at FROM reviews
                 WHERE repository_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
                [repository_id],
                |row| {
                    Ok(StoredReview {
                        id: row.get(0)?,
                        commit_hash: row.get(1)?,
                        review_status: row.get(2)?,
                        created_at: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn findings_for_review(&self, review_id: i64) -> Result<Vec<Finding>, AppError> {
        let mut statement = self.connection.prepare(
            "SELECT file_path, line_number, severity, category, title, description, evidence, suggestion
             FROM findings WHERE review_id = ?1 ORDER BY
             CASE severity WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'medium' THEN 2 WHEN 'low' THEN 3 ELSE 4 END,
             file_path, line_number",
        )?;
        let rows = statement.query_map([review_id], |row| {
            Ok(Finding {
                file_path: row.get(0)?,
                line_number: row.get::<_, i64>(1)? as usize,
                severity: row.get(2)?,
                category: row.get(3)?,
                title: row.get(4)?,
                description: row.get(5)?,
                evidence: row.get(6)?,
                suggestion: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

fn ensure_evidence_column(connection: &Connection) -> Result<(), AppError> {
    let columns = {
        let mut statement = connection.prepare("PRAGMA table_info(findings)")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    if !columns.iter().any(|column| column == "evidence") {
        connection.execute(
            "ALTER TABLE findings ADD COLUMN evidence TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    Ok(())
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

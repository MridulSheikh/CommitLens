use commit_lens::{registry::database::RepositoryRegistry, review::findings::Finding};
use rusqlite::Connection;
use tempfile::tempdir;

#[test]
fn saves_and_loads_review_findings_with_source_evidence() {
    let directory = tempdir().unwrap();
    let database_path = directory.path().join("commit-lens.sqlite3");
    let registry = RepositoryRegistry::open(&database_path).unwrap();
    let repository = registry
        .register("sample", &directory.path().to_string_lossy())
        .unwrap();
    let finding = Finding {
        file_path: "src/main.rs".to_owned(),
        line_number: 4,
        severity: "high".to_owned(),
        category: "error_handling".to_owned(),
        title: "Unchecked result".to_owned(),
        description: "This can terminate the program on an expected error.".to_owned(),
        evidence: "unwrap()".to_owned(),
        suggestion: "Handle the error explicitly.".to_owned(),
    };

    let review = registry
        .save_review(
            repository.id,
            Some("abc123"),
            std::slice::from_ref(&finding),
        )
        .unwrap();
    let latest = registry.latest_review(repository.id).unwrap().unwrap();
    let findings = registry.findings_for_review(review.id).unwrap();

    assert_eq!(latest.id, review.id);
    assert_eq!(latest.commit_hash.as_deref(), Some("abc123"));
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].evidence, finding.evidence);
    let saved_status: String = Connection::open(&database_path)
        .unwrap()
        .query_row(
            "SELECT status FROM findings WHERE review_id = ?1",
            [review.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(saved_status, "open");
}

#[test]
fn migrates_existing_findings_table_to_store_evidence() {
    let directory = tempdir().unwrap();
    let database_path = directory.path().join("legacy.sqlite3");
    let legacy = Connection::open(&database_path).unwrap();
    legacy
        .execute_batch(
            "CREATE TABLE repositories (
                 id INTEGER PRIMARY KEY, name TEXT NOT NULL, absolute_path TEXT NOT NULL UNIQUE,
                 created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, is_active INTEGER NOT NULL DEFAULT 1
             );
             CREATE TABLE reviews (
                 id INTEGER PRIMARY KEY, repository_id INTEGER NOT NULL, commit_hash TEXT,
                 review_status TEXT NOT NULL, created_at INTEGER NOT NULL
             );
             CREATE TABLE findings (
                 id INTEGER PRIMARY KEY, review_id INTEGER NOT NULL, file_path TEXT NOT NULL,
                 line_number INTEGER NOT NULL, severity TEXT NOT NULL, category TEXT NOT NULL,
                 title TEXT NOT NULL, description TEXT NOT NULL, suggestion TEXT NOT NULL, status TEXT NOT NULL
             );
             CREATE TABLE repository_config (
                 repository_id INTEGER NOT NULL, setting_key TEXT NOT NULL,
                 setting_value TEXT NOT NULL, PRIMARY KEY (repository_id, setting_key)
             );",
        )
        .unwrap();
    drop(legacy);

    RepositoryRegistry::open(&database_path).unwrap();

    let migrated = Connection::open(database_path).unwrap();
    let evidence_columns: i64 = migrated
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('findings') WHERE name = 'evidence'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(evidence_columns, 1);
}

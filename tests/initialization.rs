use std::path::Path;

use commit_lens::core::{application, errors::AppError};
use commit_lens::registry::database::RepositoryRegistry;
use git2::{IndexAddOption, Repository, Signature};
use tempfile::tempdir;

#[test]
fn rejects_non_git_directory_without_creating_registry() {
    let directory = tempdir().unwrap();
    let registry_path = directory.path().join("data/local-review.sqlite3");

    let error = application::initialize(directory.path(), &registry_path).unwrap_err();

    assert!(matches!(error, AppError::GitNotInitialized));
    assert!(!registry_path.exists());
}

#[test]
fn rejects_unstaged_repository_without_registering_it() {
    let directory = tempdir().unwrap();
    Repository::init(directory.path()).unwrap();
    std::fs::write(directory.path().join("file.txt"), "not staged\n").unwrap();
    let registry_path = directory.path().join("data/local-review.sqlite3");

    let error = application::initialize(directory.path(), &registry_path).unwrap_err();

    assert!(matches!(error, AppError::NoStagedFiles));
    assert!(!registry_path.exists());
}

#[test]
fn registers_only_after_a_change_is_staged_and_initializes_config() {
    let directory = tempdir().unwrap();
    let repository = Repository::init(directory.path()).unwrap();
    std::fs::write(directory.path().join("file.txt"), "staged content\n").unwrap();
    stage_all(&repository);
    let data_directory = tempdir().unwrap();
    let registry_path = data_directory.path().join("local-review.sqlite3");

    let registered = application::initialize(directory.path(), &registry_path).unwrap();

    assert_eq!(
        registered.absolute_path,
        directory.path().canonicalize().unwrap().to_string_lossy()
    );
    let registry = RepositoryRegistry::open(&registry_path).unwrap();
    assert_eq!(registry.list().unwrap().len(), 1);
    assert_eq!(
        registry
            .config_get(registered.id, "ai.provider")
            .unwrap()
            .as_deref(),
        Some("openai-compatible")
    );
}

#[test]
fn supports_staged_changes_before_the_first_commit() {
    let directory = tempdir().unwrap();
    let repository = Repository::init(directory.path()).unwrap();
    std::fs::write(directory.path().join("first.txt"), "initial staged file\n").unwrap();
    stage_all(&repository);
    let registry_path = directory.path().join("data/local-review.sqlite3");

    assert!(application::initialize(directory.path(), &registry_path).is_ok());
}

#[test]
fn reports_staged_unstaged_and_untracked_paths_separately() {
    let directory = tempdir().unwrap();
    let repository = Repository::init(directory.path()).unwrap();
    std::fs::write(directory.path().join(".gitignore"), "ignored.txt\n").unwrap();
    std::fs::write(directory.path().join("tracked.txt"), "initial\n").unwrap();
    let mut index = repository.index().unwrap();
    index.add_path(Path::new(".gitignore")).unwrap();
    index.add_path(Path::new("tracked.txt")).unwrap();
    index.write().unwrap();
    let signature = Signature::now("CommitLens test", "test@example.invalid").unwrap();
    let tree_id = repository.index().unwrap().write_tree().unwrap();
    let tree = repository.find_tree(tree_id).unwrap();
    repository
        .commit(Some("HEAD"), &signature, &signature, "initial", &tree, &[])
        .unwrap();
    std::fs::write(directory.path().join("tracked.txt"), "staged version\n").unwrap();
    stage_all(&repository);
    std::fs::write(
        directory.path().join("tracked.txt"),
        "working tree version\n",
    )
    .unwrap();
    std::fs::write(directory.path().join("new.txt"), "untracked\n").unwrap();
    std::fs::write(directory.path().join("ignored.txt"), "ignored\n").unwrap();
    let data_directory = tempdir().unwrap();
    let registry_path = data_directory.path().join("local-review.sqlite3");
    application::initialize(directory.path(), &registry_path).unwrap();

    let status = application::repository_status(directory.path(), &registry_path).unwrap();

    assert_eq!(status.staged, ["tracked.txt"]);
    assert_eq!(status.unstaged, ["tracked.txt"]);
    assert_eq!(status.untracked, ["new.txt"]);
}

fn stage_all(repository: &Repository) {
    let mut index = repository.index().unwrap();
    index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
    index.write().unwrap();
}

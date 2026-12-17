use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::{
    core::errors::AppError,
    git::{repository, staging},
    registry::database::{RegisteredRepository, RepositoryRegistry},
};

/// Git status grouped by index, working-tree, and untracked state.
pub struct RepositoryStatus {
    pub repository: RegisteredRepository,
    pub staged: Vec<String>,
    pub unstaged: Vec<String>,
    pub untracked: Vec<String>,
}

// Keep the original application ID so existing local registries remain discoverable.
/// Returns the platform-local SQLite registry path without changing its legacy location.
pub fn default_registry_path() -> Result<PathBuf, AppError> {
    let project_dirs =
        ProjectDirs::from("dev", "LocalReview", "lra").ok_or(AppError::DataDirectoryUnavailable)?;
    Ok(project_dirs.data_local_dir().join("local-review.sqlite3"))
}

/// Registers the enclosing working tree only after Git discovery and staged-index validation.
pub fn initialize(
    current_dir: &Path,
    registry_path: &Path,
) -> Result<RegisteredRepository, AppError> {
    let git_repo = repository::discover_working_repository(current_dir)?;
    if !staging::has_staged_changes(&git_repo)? {
        return Err(AppError::NoStagedFiles);
    }

    let root = repository::canonical_workdir(&git_repo)?;
    let name = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("repository")
        .to_owned();
    let registry = RepositoryRegistry::open(registry_path)?;
    registry.register(&name, &root.to_string_lossy())
}

/// Resolves the canonical working-tree path to an active registry entry.
pub fn registered_repository(
    current_dir: &Path,
    registry: &RepositoryRegistry,
) -> Result<RegisteredRepository, AppError> {
    let git_repo = repository::discover_working_repository(current_dir)?;
    let root = repository::canonical_workdir(&git_repo)?;
    registry
        .find_by_path(&root.to_string_lossy())?
        .ok_or(AppError::NotRegistered(root))
}

/// Combines Git's status flags with the matching active repository registration.
pub fn repository_status(
    current_dir: &Path,
    registry_path: &Path,
) -> Result<RepositoryStatus, AppError> {
    let git_repo = repository::discover_working_repository(current_dir)?;
    let root = repository::canonical_workdir(&git_repo)?;
    let registry = RepositoryRegistry::open(registry_path)?;
    let registered = registry
        .find_by_path(&root.to_string_lossy())?
        .ok_or_else(|| AppError::NotRegistered(root.clone()))?;
    let changes = staging::collect_status(&git_repo)?;
    Ok(RepositoryStatus {
        repository: registered,
        staged: changes.staged,
        unstaged: changes.unstaged,
        untracked: changes.untracked,
    })
}

/// Deactivates the current registration while preserving repository files and history.
pub fn remove_current(
    current_dir: &Path,
    registry_path: &Path,
) -> Result<RegisteredRepository, AppError> {
    let git_repo = repository::discover_working_repository(current_dir)?;
    let root = repository::canonical_workdir(&git_repo)?;
    let registry = RepositoryRegistry::open(registry_path)?;
    registry
        .remove(&root.to_string_lossy())?
        .ok_or(AppError::NotRegistered(root))
}

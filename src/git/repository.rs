use std::path::{Path, PathBuf};

use git2::Repository;

use crate::core::errors::AppError;

/// Finds the enclosing non-bare Git repository, mapping discovery failures to the init hint.
pub fn discover_working_repository(current_dir: &Path) -> Result<Repository, AppError> {
    let repository = Repository::discover(current_dir).map_err(|_| AppError::GitNotInitialized)?;
    if repository.workdir().is_none() {
        return Err(AppError::NoWorkingTree);
    }
    Ok(repository)
}

/// Returns the physical absolute worktree root used as the registry's stable lookup key.
pub fn canonical_workdir(repository: &Repository) -> Result<PathBuf, AppError> {
    let workdir = repository.workdir().ok_or(AppError::NoWorkingTree)?;
    Ok(workdir.canonicalize()?)
}

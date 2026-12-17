use std::path::{Path, PathBuf};

use git2::Repository;

use crate::core::errors::AppError;

pub fn discover_working_repository(current_dir: &Path) -> Result<Repository, AppError> {
    let repository = Repository::discover(current_dir).map_err(|_| AppError::GitNotInitialized)?;
    if repository.workdir().is_none() {
        return Err(AppError::NoWorkingTree);
    }
    Ok(repository)
}

pub fn canonical_workdir(repository: &Repository) -> Result<PathBuf, AppError> {
    let workdir = repository.workdir().ok_or(AppError::NoWorkingTree)?;
    Ok(workdir.canonicalize()?)
}

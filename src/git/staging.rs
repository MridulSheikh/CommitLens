//! Classify Git status without invoking the Git executable or running repository hooks.

use git2::{Repository, Status, StatusOptions};

use crate::core::errors::AppError;

const INDEX_CHANGES: Status = Status::INDEX_NEW
    .union(Status::INDEX_MODIFIED)
    .union(Status::INDEX_DELETED)
    .union(Status::INDEX_RENAMED)
    .union(Status::INDEX_TYPECHANGE);

const WORKTREE_CHANGES: Status = Status::WT_MODIFIED
    .union(Status::WT_DELETED)
    .union(Status::WT_RENAMED)
    .union(Status::WT_TYPECHANGE);

pub struct StatusChanges {
    pub staged: Vec<String>,
    pub unstaged: Vec<String>,
    pub untracked: Vec<String>,
}

/// Reports whether the index contains a staged change; untracked files do not qualify.
pub fn has_staged_changes(repository: &Repository) -> Result<bool, AppError> {
    let mut options = StatusOptions::new();
    options
        .include_untracked(false)
        .recurse_untracked_dirs(false)
        .renames_head_to_index(true)
        .renames_index_to_workdir(true);
    let statuses = repository.statuses(Some(&mut options))?;
    Ok(statuses
        .iter()
        .any(|entry| entry.status().intersects(INDEX_CHANGES)))
}

/// Collects independent status categories; a path may appear as both staged and unstaged.
pub fn collect_status(repository: &Repository) -> Result<StatusChanges, AppError> {
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .renames_head_to_index(true)
        .renames_index_to_workdir(true);
    let statuses = repository.statuses(Some(&mut options))?;
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();

    for entry in statuses.iter() {
        let Some(path) = entry.path() else {
            continue;
        };
        let status = entry.status();
        if status.intersects(INDEX_CHANGES) {
            staged.push(path.to_owned());
        }
        if status.intersects(WORKTREE_CHANGES) {
            unstaged.push(path.to_owned());
        }
        if status.contains(Status::WT_NEW) {
            untracked.push(path.to_owned());
        }
    }

    Ok(StatusChanges {
        staged,
        unstaged,
        untracked,
    })
}

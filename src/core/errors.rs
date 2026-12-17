//! Errors that the application layer can report to the CLI without losing their meaning.

use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Git repository not initialized.\nRun `git init` before initializing CommitLens.")]
    GitNotInitialized,
    #[error("No staged files detected.\nRun `git add <files>`, then retry `lra init`.")]
    NoStagedFiles,
    #[error("The discovered Git repository has no working tree.")]
    NoWorkingTree,
    #[error("Repository at '{0}' is not registered. Run `lra init` first.")]
    NotRegistered(PathBuf),
    #[error(transparent)]
    Git(#[from] git2::Error),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("Could not determine the operating system data directory.")]
    DataDirectoryUnavailable,
}

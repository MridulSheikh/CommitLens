use std::env;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::{core::application, registry::database::RepositoryRegistry, review::engine};

/// Top-level command-line arguments parsed by Clap.
#[derive(Debug, Parser)]
#[command(
    name = "lra",
    version,
    about = "CommitLens local-first repository management"
)]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Validate and register the repository in the current directory.
    Init,
    /// List locally registered repositories.
    Repos,
    /// Show Git changes in the current registered repository.
    Status,
    /// Unregister the current repository.
    Remove,
    /// Read or set configuration for the current repository.
    Config {
        /// Configuration key. Omit to list all settings.
        key: Option<String>,
        /// New value for the key.
        value: Option<String>,
    },
    /// Review staged changes with the configured AI agent.
    Review,
    /// Display the latest saved review for the current repository.
    Report,
}

/// Runs one CLI command, using the current directory for repository-scoped actions.
pub async fn run(cli: Cli) -> Result<()> {
    let registry_path = application::default_registry_path()?;
    match cli.command {
        Commands::Init => {
            let current_dir = env::current_dir()?;
            let repository = application::initialize(&current_dir, &registry_path)?;
            println!(
                "Initialized CommitLens for '{}' at {}",
                repository.name, repository.absolute_path
            );
        }
        Commands::Repos => {
            let registry = RepositoryRegistry::open(&registry_path)?;
            let repositories = registry.list()?;
            if repositories.is_empty() {
                println!("No repositories registered.");
            } else {
                for repository in repositories {
                    println!("{}  {}", repository.name, repository.absolute_path);
                }
            }
        }
        Commands::Status => {
            let current_dir = env::current_dir()?;
            let status = application::repository_status(&current_dir, &registry_path)?;
            println!("Repository: {}", status.repository.absolute_path);
            print_status("Staged", &status.staged);
            print_status("Unstaged", &status.unstaged);
            print_status("Untracked", &status.untracked);
        }
        Commands::Remove => {
            let current_dir = env::current_dir()?;
            let removed = application::remove_current(&current_dir, &registry_path)?;
            println!("Unregistered '{}'", removed.name);
        }
        Commands::Config { key, value } => {
            let current_dir = env::current_dir()?;
            let registry = RepositoryRegistry::open(&registry_path)?;
            let repository = application::registered_repository(&current_dir, &registry)?;
            match (key, value) {
                (None, None) => {
                    for (key, value) in registry.config_list(repository.id)? {
                        println!("{key} = {value}");
                    }
                }
                (Some(key), None) => match registry.config_get(repository.id, &key)? {
                    Some(value) => println!("{key} = {value}"),
                    None => anyhow::bail!("Configuration key '{key}' is not set."),
                },
                (Some(key), Some(value)) => {
                    registry.config_set(repository.id, &key, &value)?;
                    println!("Set {key} = {value}");
                }
                (None, Some(_)) => anyhow::bail!("A configuration value requires a key."),
            }
        }
        Commands::Review => {
            let current_dir = env::current_dir()?;
            let prepared = engine::prepare_review(&current_dir, &registry_path)?;
            println!(
                "Sending staged diff and requested changed-file context to {} using model '{}'.",
                prepared.endpoint, prepared.model
            );
            let result = prepared.execute().await?;
            println!(
                "Review complete: {} finding(s) saved for '{}'.",
                result.findings.len(),
                result.repository.name
            );
            for finding in &result.findings {
                println!(
                    "[{}] {}:{} {}",
                    finding.severity, finding.file_path, finding.line_number, finding.title
                );
            }
            println!("Run `lra report` to view evidence and suggestions.");
        }
        Commands::Report => {
            let current_dir = env::current_dir()?;
            match engine::latest_report(&current_dir, &registry_path)? {
                Some(report) => {
                    println!(
                        "Latest review #{} ({}) for '{}' at {}",
                        report.review.id,
                        report.review.review_status,
                        report.repository.name,
                        report.review.created_at
                    );
                    if report.findings.is_empty() {
                        println!("No findings.");
                    }
                    for finding in report.findings {
                        println!(
                            "\n[{}] {}:{} {} ({})\n{}\nEvidence: {}\nSuggestion: {}",
                            finding.severity,
                            finding.file_path,
                            finding.line_number,
                            finding.title,
                            finding.category,
                            finding.description,
                            finding.evidence,
                            finding.suggestion
                        );
                    }
                }
                None => println!("No review report found for this repository."),
            }
        }
    }
    Ok(())
}

fn print_status(label: &str, paths: &[String]) {
    println!("{label} ({}):", paths.len());
    if paths.is_empty() {
        println!("  none");
    } else {
        for path in paths {
            println!("  {path}");
        }
    }
}

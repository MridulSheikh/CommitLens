use std::process::ExitCode;

use clap::Parser;
use commit_lens::cli;

/// Runs the async CLI and translates application errors into a failing exit code.
#[tokio::main]
async fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    match cli::run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

# CommitLens

**CommitLens (`lra`) is a local-first Git repository management foundation for code review.** Phase 1 registers existing working trees, reports Git status, and stores repository metadata locally. AI review generation is not implemented yet.

## Current Capabilities

- Register a repository only after Git discovery and staged-change validation pass.
- List registered repositories and report staged, unstaged, and untracked paths.
- Store repository metadata and settings in a local SQLite database.
- Leave repository files unchanged; Phase 1 does not upload source code or execute Git hooks and shell commands.

## Install

The prebuilt installer supports Linux x86_64 and ARM64, and macOS Intel and Apple Silicon. It requires `curl` or `wget`, `tar`, and a SHA-256 utility. Git is required for repository operations.

Install directly from the official GitHub repository:

```sh
curl -fsSL https://raw.githubusercontent.com/MridulSheikh/CommitLens/main/install.sh | sh
```

Or run the installer from a clone:

```sh
./install.sh
lra --help
```

The installer downloads the latest release binary, verifies its SHA-256 checksum, installs it to `$HOME/.local/bin`, and adds that directory to common Bash and Zsh startup files. Open a new terminal after installation. To install a specific published tag, set `LRA_VERSION`, for example `LRA_VERSION=v0.1.0 ./install.sh`. Forks can override the release repository with `LRA_GITHUB_REPOSITORY=owner/repo`.

Prebuilt installation is available only after a GitHub release has been published. The release workflow builds assets when a version tag beginning with `v` is pushed. To build or install from source instead, use Rust and Cargo:

```sh
cargo build --release
cargo test
cargo install --path .
```

## Quick Start

Run initialization inside a Git working tree after staging at least one change:

```sh
git add <files>
lra init
lra status
```

`lra status`, `lra config`, and `lra remove` operate on the registered repository containing the current directory. `lra repos` can be run from any directory.

## Commands

| Command | Behavior |
| --- | --- |
| `lra init` | Validate Git and staged changes, then register the working tree. |
| `lra repos` | List active repository registrations. |
| `lra status` | Show staged, unstaged, and untracked paths for the current registered repository. |
| `lra config` | List settings for the current registered repository. |
| `lra config <key>` | Read one repository setting. |
| `lra config <key> <value>` | Set one repository setting. |
| `lra remove` | Deactivate the current repository registration without deleting files. |

## Data and Scope

The SQLite database is stored in the operating system's local application-data directory. It contains repository metadata and local settings, not repository source files. Git ignore rules are honored for untracked paths reported by `lra status`. The project is distributed under the [MIT License](LICENSE).

AI reviews, diff analysis, findings, reports, suggestion approval, and watch mode are not available in Phase 1. See the [user manual](docs/user-manual.md) for installation and command details and the [architecture note](docs/architecture.md) for implementation boundaries and the data model.
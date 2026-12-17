# Architecture

This document describes the implemented Phase 1 architecture of CommitLens. The `lra` CLI coordinates local repository management; Git operations use `git2`, and persistent metadata uses SQLite. No review provider or source-editing pipeline is implemented in this phase.

## Design Boundaries

| Area | Module | Responsibility |
| --- | --- | --- |
| CLI | `src/cli.rs` | Parse commands and render user-facing output. |
| Application | `src/core/application.rs` | Coordinate validation, registration, status, and removal. |
| Git | `src/git/` | Discover working trees and classify Git status. |
| Registry | `src/registry/database.rs` | Create the schema and persist repository records and settings. |
| Errors | `src/core/errors.rs` | Define application-level validation and I/O errors. |

The binary entry point returns a failing process exit code when a command returns an error. Application operations are exposed through the library crate so they can be exercised by integration tests.

## Registration Invariant

`lra init` must not register an invalid repository. The application executes these steps in order:

1. Discover the Git repository enclosing the current directory.
2. Require a non-bare repository with a working tree.
3. Check the Git index for staged additions, modifications, deletions, renames, or type changes.
4. Canonicalize the working-tree path and derive the display name.
5. Open the registry and transactionally upsert the repository and default settings.

The registry connection is opened only after the Git and index checks pass. This also supports repositories before their first commit. The path is the unique registration key, so reinitialization reactivates the existing record rather than creating a duplicate.

## Git Status Semantics

The Git module uses `git2` repository discovery and status APIs. Index changes are reported as staged; working-tree changes are reported as unstaged; new untracked paths are reported separately. A path can occur in both staged and unstaged output if both states apply. Git ignore rules are used when collecting untracked paths.

Phase 1 does not extract diffs, read source context for review, execute hooks, or invoke shell commands. It does not modify repository files.

## Persistence

`ProjectDirs` selects the operating system's local application-data directory. The original `lra` application ID and `local-review.sqlite3` filename are retained for compatibility so existing registrations remain discoverable; changing either requires a data migration. Source files are never copied into the database.

| Table | Purpose in Phase 1 |
| --- | --- |
| `repositories` | Canonical path, name, timestamps, and active state. |
| `repository_config` | Repository-scoped key/value settings. |
| `reviews` | Schema reserved for a future review history; not populated. |
| `findings` | Schema reserved for future review findings; not populated. |

Registration and deactivation use SQLite transactions. Removal sets `is_active` to false; it does not delete the repository record or source files. Configuration values are plain local metadata and must not contain credentials.

## Default Settings

New repository records receive `ai.provider = openai-compatible` and `review.max_diff_bytes = 50000`. These values are configuration placeholders only: Phase 1 has no AI provider, diff review, or cloud transmission.

## Release Installation

`install.sh` selects an asset by operating system and CPU architecture, downloads the archive and adjacent SHA-256 file from a GitHub release, verifies the archive checksum, and installs the `lra` executable under `$HOME/.local/bin`. It appends an idempotent PATH stanza to common profile files for Bash and Zsh. The installer can detect the repository from a GitHub `origin`, or use `LRA_GITHUB_REPOSITORY=owner/repo` when invoked outside a clone. `LRA_VERSION` selects a specific tag; `latest` is the default.

The GitHub Actions workflow builds Linux x86_64/ARM64 and macOS Intel/Apple Silicon assets when a `v*` tag is pushed. Assets are not available until the project is hosted on GitHub and a release has completed. Windows binaries are not part of this release matrix.

## Verification

Integration tests cover rejection of non-Git and unstaged directories, registration with a staged change, support for an unborn `HEAD`, and separation of staged, unstaged, untracked, and ignored paths. Run them with:

```sh
cargo test
```
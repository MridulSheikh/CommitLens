# Architecture

This document describes the implemented architecture of CommitLens. The `lra` CLI coordinates local repository management and staged review; Git operations use `git2`, agent orchestration uses LangChain Rust, and persistent metadata uses SQLite. No source-editing pipeline is implemented.

## Design Boundaries

| Area | Module | Responsibility |
| --- | --- | --- |
| CLI | `src/cli.rs` | Parse commands and render user-facing output. |
| Application | `src/core/application.rs` | Coordinate validation, registration, status, and removal. |
| Git | `src/git/` | Discover working trees and classify Git status. |
| Registry | `src/registry/database.rs` | Create the schema and persist repository records and settings. |
| Review | `src/review/` | Build bounded staged context, run the LangChain tool agent, validate findings, and coordinate persistence. |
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

## Git and Review Input Semantics

The Git module uses `git2` repository discovery and status APIs. Index changes are reported as staged; working-tree changes are reported as unstaged; new untracked paths are reported separately. A path can occur in both staged and unstaged output if both states apply. Git ignore rules are used when collecting untracked paths.

Review input is produced with `Repository::diff_tree_to_index`, which compares `HEAD` with the current index and supports unborn `HEAD`. Untracked and unstaged working-tree content is excluded. Sensitive basenames/extensions, common embedded-secret patterns, non-UTF-8 or NUL-containing blobs, individual files larger than 1 MB, and aggregate source snapshots beyond 4 MB are excluded. The staged patch has a configurable default ceiling of 50,000 bytes and a hard limit of 250,000 bytes.

The model receives the staged patch first. Its only tool is `read_staged_file`, which can return bounded, line-numbered excerpts (at most 12 KB per call) from files in the staged diff. It cannot traverse to arbitrary paths, read other repository files, execute commands, or write files. The LangChain executor is capped at six iterations.

## Persistence

`ProjectDirs` selects the operating system's local application-data directory. The original `lra` application ID and `local-review.sqlite3` filename are retained for compatibility so existing registrations remain discoverable; changing either requires a data migration. Source files are never copied into the database.

| Table | Purpose in Phase 1 |
| --- | --- |
| `repositories` | Canonical path, name, timestamps, and active state. |
| `repository_config` | Repository-scoped key/value settings. |
| `reviews` | Completed review records and the `HEAD` commit hash used as the diff base. |
| `findings` | Validated findings, evidence, suggestions, and workflow status. |

Registration and deactivation use SQLite transactions. Removal sets `is_active` to false; it does not delete the repository record or source files. Configuration values are plain local metadata and must not contain credentials.

Existing databases receive an additive migration for the finding `evidence` column. Existing registry paths and database filename are intentionally unchanged.

## Provider Boundary

New registrations receive `ai.provider = openai-compatible`, `ai.base_url`, `ai.model`, `ai.api_key_env`, and `review.max_diff_bytes` defaults. LangChain's `OpenAiToolAgentBuilder` currently runs through an OpenAI Chat Completions-compatible adapter. Compatible cloud gateways and local endpoints can be selected by changing the base URL and model. Native non-compatible provider adapters are not implemented. The API key is resolved from the configured environment variable and never persisted.

The CLI displays the endpoint and model before invoking the provider. The staged diff and any requested changed-file excerpt are transmitted only after the developer explicitly runs `lra review`.

## Finding Validation and Mutation Boundary

The model response is parsed as JSON. Each finding must name a file in the staged context, a valid one-based line, evidence contained in that exact source line, a known severity/category, and non-empty explanation/suggestion fields. Responses over 100 findings are rejected. Only validated findings and evidence are saved transactionally.

The agent has no patch-application tool. Recommendations are stored and shown by `lra report`; developer approval and patch application are not yet implemented.

## Release Installation

`install.sh` selects an asset by operating system and CPU architecture, downloads the archive and adjacent SHA-256 file from a GitHub release, verifies the archive checksum, and installs the `lra` executable under `$HOME/.local/bin`. It appends an idempotent PATH stanza to common profile files for Bash and Zsh. The installer can detect the repository from a GitHub `origin`, or use `LRA_GITHUB_REPOSITORY=owner/repo` when invoked outside a clone. `LRA_VERSION` selects a specific tag; `latest` is the default.

The GitHub Actions workflow builds Linux x86_64/ARM64 and macOS Intel/Apple Silicon assets when a `v*` tag is pushed. Assets are not available until the project is hosted on GitHub and a release has completed. Windows binaries are not part of this release matrix.

## Verification

Tests cover registration and Git state, sensitive-file exclusion, diff/context bounds, finding evidence validation, persistence migration, endpoint policy, and a mocked LangChain tool-call loop. Run them with:

```sh
cargo test
```
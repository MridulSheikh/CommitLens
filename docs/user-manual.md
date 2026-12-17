# CommitLens User Manual

This guide covers installing CommitLens (`lra`), registering a repository, configuring an OpenAI-compatible model endpoint, and reviewing staged changes. The review agent never edits source files.

## 1. Install

### Prebuilt release

Supported release targets are Linux x86_64, Linux ARM64, macOS Intel, and Apple Silicon. The installer requires `curl` or `wget`, `tar`, and `sha256sum` or `shasum`. Git is required to manage repositories and to detect a GitHub `origin` when installing from a clone.

From a clone of the GitHub repository with an existing release:

```sh
./install.sh
```

To select a specific published release tag:

```sh
LRA_VERSION=v0.1.0 ./install.sh
```

To install directly from the official GitHub repository without cloning it:

```sh
curl -fsSL https://raw.githubusercontent.com/MridulSheikh/CommitLens/main/install.sh | sh
```

The installer selects an asset for the current OS and CPU architecture, downloads the archive and its SHA-256 file, and verifies the checksum before installation. It places `lra` in `$HOME/.local/bin` and adds that directory to common profile files for Bash and Zsh. Fork maintainers can select their own release repository by setting `LRA_GITHUB_REPOSITORY=owner/repo`. Open a new terminal after installation, then verify:

```sh
command -v lra
lra --version
lra --help
```

The repository must have a published GitHub release before the prebuilt installer can succeed. Pushing a tag such as `v0.1.0` triggers the release workflow.

### Build from source

When no release is available, or for an unsupported platform, install Rust and Cargo and run these commands from the project root:

```sh
cargo build --release
cargo test
cargo install --path .
```

Cargo installs the executable in its configured binary directory, which must be on `PATH`.

## 2. Initialize a Repository

Run `lra init` inside the Git working tree you want to register. At least one change must be staged:

```sh
cd /path/to/repository
git add src/main.rs
lra init
```

CommitLens discovers the enclosing Git working tree, requires a staged addition, modification, deletion, rename, or type change, and records the canonical working-tree path. This works before the repository has its first commit. A failed Git or staging check does not register the repository.

If the directory is not inside a Git working tree:

```text
Error: Git repository not initialized.
Run `git init` before initializing CommitLens.
```

If there are no staged changes:

```text
Error: No staged files detected.
Run `git add <files>`, then retry `lra init`.
```

## 3. Manage Registrations

### List repositories

`lra repos` can be run from any directory. It lists active registrations by name and canonical path:

```sh
lra repos
```

### Inspect status

Run `lra status` inside a registered working tree:

```sh
lra status
```

The output groups paths into staged, unstaged, and untracked sections. A tracked path can appear in both staged and unstaged sections when it has staged changes plus additional working-tree changes. Git ignore rules are respected for untracked paths. This command reports Git status; it does not perform a code review.

### Read and write settings

Configuration is scoped to the registered working tree containing the current directory:

```sh
lra config                         # List settings
lra config ai.provider             # Read a setting
lra config ai.provider openai-compatible  # Set a setting
```

New registrations receive these defaults:

| Setting | Default | Description |
| --- | --- | --- |
| `ai.provider` | `openai-compatible` | Tool-calling chat-completions interface. |
| `ai.base_url` | `https://api.openai.com/v1` | Provider API base URL. |
| `ai.model` | `gpt-4o-mini` | Model identifier understood by the endpoint. |
| `ai.api_key_env` | `OPENAI_API_KEY` | Name of the environment variable containing the credential. |
| `review.max_diff_bytes` | `50000` | Maximum staged patch size; configurable up to 250,000 bytes. |

The credential itself must remain in the environment, not in SQLite configuration. HTTPS is required for remote endpoints; HTTP is accepted only for loopback addresses such as `localhost` for local model servers.

## 4. Configure and Run a Review

Set the credential in your shell and review staged changes:

```sh
export OPENAI_API_KEY="your-key"
lra review
```

Configure the endpoint and model for an OpenAI-compatible service:

```sh
lra config ai.base_url https://api.openai.com/v1
lra config ai.model gpt-4o-mini
lra config ai.api_key_env OPENAI_API_KEY
```

An endpoint may be a hosted compatible gateway or a local compatible server such as Ollama. It must support the OpenAI Chat Completions tool/function-calling format. Providers with a different native API are not currently supported by this adapter.

Before contacting the configured endpoint, `lra review` prints the destination and model. The request contains the staged Git diff and may include additional context only when the agent calls its read-only tool for a file in that staged diff. It does not send the complete repository, unstaged changes, or untracked files. `.env` files, common credential/private-key files, files matching common embedded-secret patterns, binary blobs, files over 1 MiB, and total staged-file context beyond 4 MB are excluded. Each tool response is limited to 12 KB. The configured diff limit defaults to 50,000 bytes and cannot exceed 250,000 bytes. Remote endpoints must use HTTPS and cannot embed credentials, query parameters, or fragments; HTTP is allowed only for loopback hosts.

Findings are saved only if the response is valid JSON and each finding references a changed staged file, a valid one-based line number, and evidence present on that exact source line. The agent has no shell or write tool. Suggestions are informational; nothing is applied automatically.

## 5. Read the Latest Report

Display the most recent saved review while inside the registered repository:

```sh
lra report
```

The report includes severity, category, file and line, explanation, source evidence, and suggested remediation. A review with no findings is still saved and reported as `No findings.`.

## 6. Remove a Registration

### Remove a registration

Run `lra remove` inside the registered working tree:

```sh
lra remove
```

This deactivates the registry entry. It does not delete source files, the Git repository, or review data. Running `lra init` again reactivates the entry after the Git and staged-change checks pass.

## 7. Local Data and Privacy

The SQLite database, named `local-review.sqlite3`, is stored in the operating system's local application-data directory. This legacy filename and the `lra` application ID are retained so existing registrations remain discoverable. On Linux this is typically `$XDG_DATA_HOME/lra/local-review.sqlite3`, or `$HOME/.local/share/lra/local-review.sqlite3` when `XDG_DATA_HOME` is unset. macOS and Windows use their platform-specific local application-data locations.

The database stores repository paths, timestamps, settings, reviews, and validated findings. It does not store repository source files or API credentials. Review context is sent to the configured AI endpoint only when `lra review` is explicitly run. CommitLens does not execute Git hooks or shell commands, and it does not apply changes to source files.

## 8. Troubleshooting

| Symptom | Resolution |
| --- | --- |
| `lra: command not found` after install | Open a new terminal. Confirm `$HOME/.local/bin` is on `PATH` and that the installer updated the startup file for your shell. |
| Git repository is not initialized | Change to a Git working tree, or initialize one with `git init` if appropriate. |
| No staged files detected | Stage the intended change with `git add <files>` and retry. |
| Repository is not registered | Run `lra init` from that repository after staging a change. |
| API credential is missing | Export the variable named by `ai.api_key_env` in the same shell before running `lra review`. |
| Provider is unsupported | Set `ai.provider` to `openai-compatible` and use an endpoint that supports OpenAI-style tool calls. |
| No reviewable staged text files | Stage a non-sensitive text source file; sensitive, binary, and oversized files are skipped. |
| Finding response rejected | Retry with a tool-calling model that follows the JSON schema and cites exact source-line evidence. |
| Release download returns 404 | Confirm a release exists and that `LRA_GITHUB_REPOSITORY` or the clone's GitHub `origin` identifies the correct repository. |
| Unsupported OS or architecture | Build from source with Rust and Cargo; Windows prebuilt binaries are not currently published. |

## 9. Current Limitations

The current review flow supports staged changes only and one OpenAI-compatible tool-calling adapter. It does not support full-repository scanning, native non-compatible provider APIs, suggestion approval/rejection, patch application, or watch mode.
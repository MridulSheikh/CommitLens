# CommitLens

**CommitLens (`lra`) is a local-first Git review agent.** It registers working trees, reviews staged changes with a LangChain tool-calling agent and an OpenAI-compatible model endpoint, and stores evidence-backed findings locally. Source files are never changed automatically.

## Current Capabilities

- Register a repository only after Git discovery and staged-change validation pass.
- List registered repositories and report staged, unstaged, and untracked paths.
- Review staged diffs and retrieve bounded context only from changed, non-sensitive staged text files.
- Validate model findings against exact staged-source evidence and save reviews/findings in local SQLite.
- Leave repository files unchanged; the agent has no shell or file-write tools.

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

## Configure and Review

New repositories default to an OpenAI-compatible endpoint. Set the API credential in the environment, not in repository config:

```sh
export OPENAI_API_KEY="your-key"
lra config ai.provider openai-compatible
lra config ai.base_url https://api.openai.com/v1
lra config ai.model gpt-4o-mini
lra config ai.api_key_env OPENAI_API_KEY
lra review
lra report
```

Any endpoint compatible with OpenAI Chat Completions and tool calling can be configured, including compatible hosted gateways and local services such as Ollama. `lra review` displays the endpoint/model before sending staged diffs to that provider. Credentials are read from the configured environment variable and never stored in SQLite.

## Commands

| Command | Behavior |
| --- | --- |
| `lra init` | Validate Git and staged changes, then register the working tree. |
| `lra repos` | List active repository registrations. |
| `lra status` | Show staged, unstaged, and untracked paths for the current registered repository. |
| `lra config` | List settings for the current registered repository. |
| `lra config <key>` | Read one repository setting. |
| `lra config <key> <value>` | Set one repository setting. |
| `lra review` | Review staged changes with the configured agent and save validated findings. |
| `lra report` | Display the latest saved review for the current repository. |
| `lra remove` | Deactivate the current repository registration without deleting files. |

## Data and Scope

The SQLite database is stored in the operating system's local application-data directory. It contains repository metadata, review records, and findings, not repository source files. For an AI review, only the staged diff and bounded requested context from changed text files are sent to the configured endpoint; sensitive paths, detected secret-like files, binary files, and oversized files are excluded. Git ignore rules are honored for untracked paths reported by `lra status`. The project is distributed under the [MIT License](LICENSE).

Suggestion acceptance/rejection, automatic patching, full-repository analysis, watch mode, and providers that do not expose an OpenAI-compatible tool-calling API are not implemented. See the [user manual](docs/user-manual.md) for setup and usage and the [architecture note](docs/architecture.md) for safety boundaries and persistence details.
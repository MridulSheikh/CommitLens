use std::{collections::BTreeMap, path::Path, sync::LazyLock};

use anyhow::{Context, bail};
use git2::{Delta, DiffFormat, DiffOptions, Oid, Repository};
use regex::Regex;

const MAX_SOURCE_FILE_BYTES: usize = 1_000_000;
const MAX_TOTAL_SOURCE_BYTES: usize = 4_000_000;
static SECRET_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----",
        r#"(?i)\b(?:api[_-]?key|client[_-]?secret|access[_-]?token|password|secret|token)\b\s*[:=]\s*['"][A-Za-z0-9_./+=:-]{12,}['"]"#,
        r"\bgh[pousr]_[A-Za-z0-9]{20,}\b",
        r"\bAKIA[0-9A-Z]{16}\b",
        r"\bsk-[A-Za-z0-9_-]{20,}\b",
    ]
    .into_iter()
    .map(|pattern| Regex::new(pattern).expect("secret detector patterns are valid"))
    .collect()
});

#[derive(Debug, Clone)]
pub struct ReviewFile {
    pub content: String,
    pub deleted: bool,
}

#[derive(Debug, Clone)]
pub struct StagedReviewContext {
    pub patch: String,
    pub files: BTreeMap<String, ReviewFile>,
    pub head_hash: Option<String>,
    pub excluded_file_count: usize,
}

pub fn collect_staged_context(
    repository: &Repository,
    max_diff_bytes: usize,
) -> anyhow::Result<StagedReviewContext> {
    if max_diff_bytes == 0 {
        bail!("The staged diff size limit must be greater than zero.");
    }

    let index = repository.index()?;
    let head_tree = if repository.is_empty()? {
        None
    } else {
        Some(repository.head()?.peel_to_tree()?)
    };
    let mut options = DiffOptions::new();
    options.include_untracked(false);
    let diff =
        repository.diff_tree_to_index(head_tree.as_ref(), Some(&index), Some(&mut options))?;

    let mut files = BTreeMap::new();
    let mut excluded_file_count = 0;
    let mut total_source_bytes = 0_usize;
    for delta in diff.deltas() {
        let Some(path) = delta.new_file().path().or_else(|| delta.old_file().path()) else {
            excluded_file_count += 1;
            continue;
        };
        let Some(path_text) = path.to_str() else {
            excluded_file_count += 1;
            continue;
        };
        if !is_safe_relative_path(path) || is_sensitive_path(path) {
            excluded_file_count += 1;
            continue;
        }

        let oid = if delta.status() == Delta::Deleted {
            delta.old_file().id()
        } else {
            delta.new_file().id()
        };
        let Ok(blob) = repository.find_blob(oid) else {
            excluded_file_count += 1;
            continue;
        };
        if blob.size() > MAX_SOURCE_FILE_BYTES
            || total_source_bytes.saturating_add(blob.size()) > MAX_TOTAL_SOURCE_BYTES
        {
            excluded_file_count += 1;
            continue;
        }
        if blob.content().contains(&0) {
            excluded_file_count += 1;
            continue;
        }
        let Ok(content) = std::str::from_utf8(blob.content()) else {
            excluded_file_count += 1;
            continue;
        };
        if contains_potential_secret(content) {
            excluded_file_count += 1;
            continue;
        }

        files.insert(
            path_text.to_owned(),
            ReviewFile {
                content: content.to_owned(),
                deleted: delta.status() == Delta::Deleted,
            },
        );
        total_source_bytes += blob.size();
    }

    if files.is_empty() {
        bail!(
            "No reviewable staged text files found; sensitive, binary, and oversized files are excluded."
        );
    }

    let mut patch = String::new();
    let mut exceeded_limit = false;
    diff.print(DiffFormat::Patch, |delta, _hunk, line| {
        let path = delta.new_file().path().or_else(|| delta.old_file().path());
        let Some(path) = path.and_then(Path::to_str) else {
            return true;
        };
        if !files.contains_key(path) {
            return true;
        }

        let content = String::from_utf8_lossy(line.content());
        let origin = line.origin();
        let prefix = if matches!(origin, ' ' | '+' | '-' | '=' | '>' | '<') {
            origin.to_string()
        } else {
            String::new()
        };
        if patch
            .len()
            .saturating_add(prefix.len())
            .saturating_add(content.len())
            > max_diff_bytes
        {
            exceeded_limit = true;
            return false;
        }
        patch.push_str(&prefix);
        patch.push_str(&content);
        true
    })
    .context("Could not render the staged Git diff")
    .or_else(|error| {
        if exceeded_limit {
            bail!("Staged diff exceeds the configured limit of {max_diff_bytes} bytes.");
        }
        Err(error)
    })?;

    if patch.is_empty() {
        bail!("No textual staged diff is available to review.");
    }

    let head_hash = repository
        .head()
        .ok()
        .and_then(|head| head.target())
        .map(|oid| oid.to_string());

    Ok(StagedReviewContext {
        patch,
        files,
        head_hash,
        excluded_file_count,
    })
}

fn is_safe_relative_path(path: &Path) -> bool {
    !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
}

fn is_sensitive_path(path: &Path) -> bool {
    let path = path.to_string_lossy().to_ascii_lowercase();
    let file_name = path.rsplit('/').next().unwrap_or_default();
    let extension = Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();

    file_name == ".env"
        || file_name.starts_with(".env.")
        || matches!(
            file_name,
            "id_rsa" | "id_ed25519" | "id_ecdsa" | "credentials"
        )
        || file_name.starts_with("credentials.")
        || matches!(extension, "pem" | "key" | "p12" | "pfx")
}

fn contains_potential_secret(content: &str) -> bool {
    SECRET_PATTERNS
        .iter()
        .any(|pattern| pattern.is_match(content))
}

pub fn staged_file_content(oid: Oid, repository: &Repository) -> anyhow::Result<String> {
    let blob = repository.find_blob(oid)?;
    if blob.size() > MAX_SOURCE_FILE_BYTES {
        bail!("The requested source file exceeds the 1 MiB context limit.");
    }
    Ok(std::str::from_utf8(blob.content())
        .context("The requested source file is not UTF-8 text")?
        .to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use git2::{IndexAddOption, Repository};
    use tempfile::tempdir;

    use super::{MAX_TOTAL_SOURCE_BYTES, collect_staged_context, is_sensitive_path};

    #[test]
    fn collects_first_commit_staged_diff_and_source() {
        let directory = tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        std::fs::write(directory.path().join("main.rs"), "fn main() {}\n").unwrap();
        stage(&repository);

        let context = collect_staged_context(&repository, 20_000).unwrap();

        assert!(context.head_hash.is_none());
        assert!(context.patch.contains("+fn main() {}"));
        assert_eq!(context.files["main.rs"].content, "fn main() {}\n");
    }

    #[test]
    fn excludes_sensitive_files_from_diff_and_context() {
        let directory = tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        std::fs::write(directory.path().join("main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(directory.path().join(".env"), "API_KEY=not-for-review\n").unwrap();
        stage(&repository);

        let context = collect_staged_context(&repository, 20_000).unwrap();

        assert!(context.files.contains_key("main.rs"));
        assert!(!context.files.contains_key(".env"));
        assert!(!context.patch.contains("not-for-review"));
        assert_eq!(context.excluded_file_count, 1);
    }

    #[test]
    fn excludes_changed_files_with_embedded_secret_patterns() {
        let directory = tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        std::fs::write(
            directory.path().join("config.rs"),
            "const API_KEY: &str = \"sk-abcdefghijklmnopqrstuvwxyz123456\";\n",
        )
        .unwrap();
        stage(&repository);

        let error = collect_staged_context(&repository, 20_000).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("No reviewable staged text files")
        );
    }

    #[test]
    fn rejects_diff_over_configured_limit() {
        let directory = tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        std::fs::write(
            directory.path().join("main.rs"),
            "fn main() { println!(\"hello\"); }\n",
        )
        .unwrap();
        stage(&repository);

        let error = collect_staged_context(&repository, 8).unwrap_err();

        assert!(error.to_string().contains("exceeds the configured limit"));
    }

    #[test]
    fn caps_aggregate_source_context_across_changed_files() {
        let directory = tempdir().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        for index in 0..5 {
            let contents = format!("file {index}\n{}\n", "x".repeat(900_000));
            std::fs::write(directory.path().join(format!("file-{index}.txt")), contents).unwrap();
        }
        stage(&repository);

        let context = collect_staged_context(&repository, 5_000_000).unwrap();

        assert_eq!(context.files.len(), 4);
        assert_eq!(context.excluded_file_count, 1);
        assert!(
            context
                .files
                .values()
                .map(|file| file.content.len())
                .sum::<usize>()
                <= MAX_TOTAL_SOURCE_BYTES
        );
    }

    #[test]
    fn sensitive_path_check_handles_nested_credentials_and_keys() {
        assert!(is_sensitive_path(Path::new(".aws/credentials")));
        assert!(is_sensitive_path(Path::new("certs/private.pem")));
        assert!(!is_sensitive_path(Path::new("src/main.rs")));
    }

    fn stage(repository: &Repository) {
        let mut index = repository.index().unwrap();
        index.add_all(["*"], IndexAddOption::DEFAULT, None).unwrap();
        index.write().unwrap();
    }
}

use std::{env, path::Path};

use anyhow::{Context, bail};
use directories::ProjectDirs;
use git2::Repository;
use url::Url;

use crate::{
    core::application,
    registry::database::{RegisteredRepository, RepositoryRegistry, StoredReview},
};

use super::{
    agent::{self, ProviderConfig},
    diff::{StagedReviewContext, collect_staged_context},
    findings::{Finding, parse_and_validate},
};

const DEFAULT_DIFF_LIMIT: usize = 50_000;
const MAX_DIFF_LIMIT: usize = 250_000;

pub struct PreparedReview {
    registry_path: std::path::PathBuf,
    pub repository: RegisteredRepository,
    context: StagedReviewContext,
    provider: ProviderConfig,
    pub endpoint: String,
    pub model: String,
}

pub struct ReviewResult {
    pub repository: RegisteredRepository,
    pub review: StoredReview,
    pub findings: Vec<Finding>,
}

pub struct ReviewReport {
    pub repository: RegisteredRepository,
    pub review: StoredReview,
    pub findings: Vec<Finding>,
}

impl PreparedReview {
    pub async fn execute(self) -> anyhow::Result<ReviewResult> {
        let response = agent::review_staged_diff(&self.context, self.provider).await?;
        let findings = parse_and_validate(&response, &self.context.files)?;
        let registry = RepositoryRegistry::open(&self.registry_path)?;
        let review = registry.save_review(
            self.repository.id,
            self.context.head_hash.as_deref(),
            &findings,
        )?;
        Ok(ReviewResult {
            repository: self.repository,
            review,
            findings,
        })
    }
}

pub fn prepare_review(current_dir: &Path, registry_path: &Path) -> anyhow::Result<PreparedReview> {
    let registry = RepositoryRegistry::open(registry_path)?;
    let repository = application::registered_repository(current_dir, &registry)?;
    let provider_name = config_value(&registry, repository.id, "ai.provider", "openai-compatible")?;
    if provider_name != "openai-compatible" {
        bail!("AI provider '{provider_name}' is not supported yet; use 'openai-compatible'.");
    }

    let endpoint = config_value(
        &registry,
        repository.id,
        "ai.base_url",
        "https://api.openai.com/v1",
    )?;
    validate_endpoint(&endpoint)?;
    let model = config_value(&registry, repository.id, "ai.model", "gpt-4o-mini")?;
    let api_key_env = config_value(&registry, repository.id, "ai.api_key_env", "OPENAI_API_KEY")?;
    let api_key = env::var(&api_key_env).with_context(|| {
        format!(
            "Required API credential is not set; export the environment variable '{api_key_env}'. Do not store API keys in repository config."
        )
    })?;

    let diff_limit = config_value(
        &registry,
        repository.id,
        "review.max_diff_bytes",
        &DEFAULT_DIFF_LIMIT.to_string(),
    )?
    .parse::<usize>()
    .context("review.max_diff_bytes must be a positive integer")?;
    if diff_limit == 0 || diff_limit > MAX_DIFF_LIMIT {
        bail!("review.max_diff_bytes must be between 1 and {MAX_DIFF_LIMIT}.");
    }

    let git_repository = Repository::open(&repository.absolute_path)?;
    let context = collect_staged_context(&git_repository, diff_limit)?;
    Ok(PreparedReview {
        registry_path: registry_path.to_owned(),
        repository,
        context,
        provider: ProviderConfig {
            base_url: endpoint.clone(),
            model: model.clone(),
            api_key,
        },
        endpoint,
        model,
    })
}

pub fn latest_report(
    current_dir: &Path,
    registry_path: &Path,
) -> anyhow::Result<Option<ReviewReport>> {
    let registry = RepositoryRegistry::open(registry_path)?;
    let repository = application::registered_repository(current_dir, &registry)?;
    let Some(review) = registry.latest_review(repository.id)? else {
        return Ok(None);
    };
    let findings = registry.findings_for_review(review.id)?;
    Ok(Some(ReviewReport {
        repository,
        review,
        findings,
    }))
}

fn config_value(
    registry: &RepositoryRegistry,
    repository_id: i64,
    key: &str,
    default: &str,
) -> anyhow::Result<String> {
    Ok(registry
        .config_get(repository_id, key)?
        .unwrap_or_else(|| default.to_owned()))
}

fn validate_endpoint(endpoint: &str) -> anyhow::Result<()> {
    let parsed = Url::parse(endpoint).context("ai.base_url must be a valid absolute URL")?;
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        bail!("ai.base_url must not embed credentials, query parameters, or fragments.");
    }
    let secure = parsed.scheme() == "https";
    let loopback_http = parsed.scheme() == "http"
        && matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    if !secure && !loopback_http {
        bail!(
            "ai.base_url must use HTTPS, except for an HTTP loopback endpoint such as Ollama on localhost."
        );
    }
    Ok(())
}

pub fn default_data_dir() -> Option<std::path::PathBuf> {
    ProjectDirs::from("dev", "LocalReview", "lra")
        .map(|project_dirs| project_dirs.data_local_dir().to_owned())
}

#[cfg(test)]
mod tests {
    use super::validate_endpoint;

    #[test]
    fn endpoint_requires_https_except_for_loopback() {
        assert!(validate_endpoint("https://api.example.test/v1").is_ok());
        assert!(validate_endpoint("http://localhost:11434/v1").is_ok());
        assert!(validate_endpoint("http://127.0.0.1:8080/v1").is_ok());
        assert!(validate_endpoint("http://api.example.test/v1").is_err());
        assert!(validate_endpoint("not a url").is_err());
        assert!(validate_endpoint("https://user:secret@example.test/v1").is_err());
        assert!(validate_endpoint("https://api.example.test/v1?token=secret").is_err());
    }
}

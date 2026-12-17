use std::collections::BTreeMap;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use super::diff::ReviewFile;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Finding {
    pub file_path: String,
    pub line_number: usize,
    pub severity: String,
    pub category: String,
    pub title: String,
    pub description: String,
    pub evidence: String,
    pub suggestion: String,
}

#[derive(Debug, Deserialize)]
struct FindingResponse {
    findings: Vec<Finding>,
}

pub fn parse_and_validate(
    response: &str,
    review_files: &BTreeMap<String, ReviewFile>,
) -> anyhow::Result<Vec<Finding>> {
    let json = extract_json(response);
    let parsed: FindingResponse = serde_json::from_str(json).context(
        "The review agent did not return valid JSON. Retry the review or use another model.",
    )?;
    if parsed.findings.len() > 100 {
        bail!("The review agent returned more than 100 findings; refusing to save the response.");
    }

    parsed
        .findings
        .into_iter()
        .map(|mut finding| {
            validate_finding(&finding, review_files)?;
            finding.severity = normalize_severity(&finding.severity)?;
            finding.category = normalize_category(&finding.category)?;
            Ok(finding)
        })
        .collect()
}

fn validate_finding(
    finding: &Finding,
    review_files: &BTreeMap<String, ReviewFile>,
) -> anyhow::Result<()> {
    let file = review_files.get(&finding.file_path).with_context(|| {
        format!(
            "Finding references a file outside the staged review: {}",
            finding.file_path
        )
    })?;
    if finding.line_number == 0 {
        bail!("Finding line numbers must be one-based.");
    }
    let source_line = file
        .content
        .lines()
        .nth(finding.line_number - 1)
        .with_context(|| format!("Finding line number is outside {}", finding.file_path))?;
    if finding.evidence.trim().is_empty() || !source_line.contains(finding.evidence.trim()) {
        bail!(
            "Finding evidence does not match the cited source line in {}",
            finding.file_path
        );
    }
    for (field, value) in [
        ("title", &finding.title),
        ("description", &finding.description),
        ("suggestion", &finding.suggestion),
    ] {
        if value.trim().is_empty() {
            bail!("Finding {field} cannot be empty.");
        }
    }
    Ok(())
}

fn normalize_severity(severity: &str) -> anyhow::Result<String> {
    let normalized = severity.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "critical" | "high" | "medium" | "low" | "informational" => Ok(normalized),
        _ => bail!("Unknown finding severity '{severity}'."),
    }
}

fn normalize_category(category: &str) -> anyhow::Result<String> {
    let normalized = category
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-'], "_");
    match normalized.as_str() {
        "bugs"
        | "security_vulnerabilities"
        | "security"
        | "performance_issues"
        | "performance"
        | "memory_management"
        | "memory"
        | "concurrency_problems"
        | "concurrency"
        | "code_quality"
        | "maintainability"
        | "architecture_issues"
        | "architecture"
        | "error_handling"
        | "best_practices" => Ok(normalized),
        _ => bail!("Unknown finding category '{category}'."),
    }
}

fn extract_json(response: &str) -> &str {
    let response = response.trim();
    if let Some(start) = response.find('{')
        && let Some(end) = response.rfind('}')
        && start <= end
    {
        return &response[start..=end];
    }
    response
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::parse_and_validate;
    use crate::review::diff::ReviewFile;

    #[test]
    fn accepts_json_only_when_evidence_matches_changed_source() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/main.rs".to_owned(),
            ReviewFile {
                content: "unwrap()\n".to_owned(),
                deleted: false,
            },
        );
        let response = r#"{"findings":[{"file_path":"src/main.rs","line_number":1,"severity":"HIGH","category":"best practices","title":"Avoid panic","description":"This may panic.","evidence":"unwrap()","suggestion":"Handle the error."}]}"#;

        let findings = parse_and_validate(response, &files).unwrap();

        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].severity, "high");
        assert_eq!(findings[0].category, "best_practices");
    }

    #[test]
    fn rejects_findings_outside_staged_files_or_without_matching_evidence() {
        let files = BTreeMap::new();
        let response = r#"{"findings":[{"file_path":"secret.txt","line_number":1,"severity":"critical","category":"security","title":"Leak","description":"Issue","evidence":"secret","suggestion":"Remove it."}]}"#;

        assert!(parse_and_validate(response, &files).is_err());
    }

    #[test]
    fn accepts_empty_findings_response() {
        assert!(
            parse_and_validate("{\"findings\":[]}", &BTreeMap::new())
                .unwrap()
                .is_empty()
        );
    }
}

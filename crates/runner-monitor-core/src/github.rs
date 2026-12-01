//! Optional GitHub REST API lookups for step-level progress of the current job.

use crate::model::{StepInfo, StepStatus};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Deserialize)]
pub struct ApiStep {
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub number: Option<u64>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiJob {
    pub id: u64,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub html_url: Option<String>,
    pub runner_name: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub steps: Vec<ApiStep>,
}

#[derive(Debug, Deserialize)]
struct JobsPage {
    jobs: Vec<ApiJob>,
}

impl ApiStep {
    pub fn to_step(&self) -> StepInfo {
        let status = match self.status.as_str() {
            "completed" => StepStatus::Completed,
            "in_progress" => StepStatus::Running,
            _ => StepStatus::Pending,
        };
        StepInfo {
            name: self.name.clone(),
            status,
            result: self.conclusion.clone(),
            started_at: self.started_at,
            completed_at: self.completed_at,
        }
    }
}

/// Small TTL cache so a 2-second poll interval does not hammer the API.
pub struct GithubClient {
    agent: ureq::Agent,
    ttl: Duration,
    cache: HashMap<String, (Instant, Result<Vec<ApiJob>, String>)>,
}

impl Default for GithubClient {
    fn default() -> Self {
        Self::new(Duration::from_secs(5))
    }
}

impl GithubClient {
    pub fn new(ttl: Duration) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(8))
            // Honour HTTPS_PROXY / ALL_PROXY like other developer tools.
            .try_proxy_from_env(true)
            .user_agent(concat!(
                "self-hosted-runner-monitor/",
                env!("CARGO_PKG_VERSION")
            ))
            .build();
        Self {
            agent,
            ttl,
            cache: HashMap::new(),
        }
    }

    /// Jobs of a workflow run (latest attempt). `api_url` is `https://api.github.com` or the GHES equivalent.
    pub fn run_jobs(
        &mut self,
        api_url: &str,
        repo: &str,
        run_id: &str,
        token: &str,
    ) -> Result<Vec<ApiJob>, String> {
        let url = format!(
            "{}/repos/{}/actions/runs/{}/jobs?per_page=100",
            api_url.trim_end_matches('/'),
            repo,
            run_id
        );
        if let Some((at, res)) = self.cache.get(&url) {
            if at.elapsed() < self.ttl {
                return res.clone();
            }
        }
        let res =
            self.agent
                .get(&url)
                .set("Accept", "application/vnd.github+json")
                .set("X-GitHub-Api-Version", "2022-11-28")
                .set("Authorization", &format!("Bearer {token}"))
                .call()
                .map_err(|e| match e {
                    ureq::Error::Status(code, _) => match code {
                        401 => "GitHub API: 401 (token invalid or expired)".to_string(),
                        403 => "GitHub API: 403 (missing permission or rate limited)".to_string(),
                        404 => "GitHub API: 404 (no access to this repository with the token)"
                            .to_string(),
                        c => format!("GitHub API: HTTP {c}"),
                    },
                    ureq::Error::Transport(t) => format!(
                        "GitHub API: {}{}",
                        t.kind(),
                        t.message().map(|m| format!(" ({m})")).unwrap_or_default()
                    ),
                })
                .and_then(|r| {
                    r.into_json::<JobsPage>()
                        .map_err(|e| format!("GitHub API: {e}"))
                })
                .map(|p| p.jobs);
        self.cache
            .retain(|_, (at, _)| at.elapsed() < Duration::from_secs(120));
        self.cache.insert(url, (Instant::now(), res.clone()));
        res
    }
}

/// Picks the job that runs on `runner_name`, preferring the one in progress.
pub fn pick_job<'a>(jobs: &'a [ApiJob], runner_name: &str, job_name: &str) -> Option<&'a ApiJob> {
    let on_runner = |j: &&ApiJob| j.runner_name.as_deref() == Some(runner_name);
    jobs.iter()
        .filter(on_runner)
        .find(|j| j.status == "in_progress")
        .or_else(|| jobs.iter().rfind(on_runner))
        .or_else(|| {
            jobs.iter()
                .find(|j| j.name == job_name && j.status == "in_progress")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jobs_and_picks_runner() {
        let json = r#"{"total_count":2,"jobs":[
          {"id":1,"name":"lint","status":"completed","conclusion":"success","runner_name":"other","steps":[]},
          {"id":2,"name":"build","status":"in_progress","conclusion":null,"html_url":"https://github.com/o/r/actions/runs/9/job/2",
           "runner_name":"my-pc","started_at":"2024-05-01T10:00:05Z",
           "steps":[{"name":"Set up job","status":"completed","conclusion":"success","number":1,"started_at":"2024-05-01T10:00:05Z","completed_at":"2024-05-01T10:00:07Z"},
                    {"name":"Build","status":"in_progress","conclusion":null,"number":2,"started_at":"2024-05-01T10:00:07Z","completed_at":null},
                    {"name":"Test","status":"queued","conclusion":null,"number":3,"started_at":null,"completed_at":null}]}]}"#;
        let page: JobsPage = serde_json::from_str(json).unwrap();
        let j = pick_job(&page.jobs, "my-pc", "build").unwrap();
        assert_eq!(j.id, 2);
        let steps: Vec<_> = j.steps.iter().map(ApiStep::to_step).collect();
        assert_eq!(steps[0].status, StepStatus::Completed);
        assert_eq!(steps[1].status, StepStatus::Running);
        assert_eq!(steps[2].status, StepStatus::Pending);
    }
}

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Everything the UI needs, produced once per poll.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub runners: Vec<RunnerStatus>,
    pub updated_at: DateTime<Utc>,
    /// Non-fatal problems that are not tied to a single runner.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RunnerState {
    /// The listener process is not running.
    Offline,
    /// Listening for jobs.
    Idle,
    /// Running a job.
    Busy,
    /// Could not tell (for example the process list was not readable).
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunnerStatus {
    /// Stable id: the runner's root directory.
    pub id: String,
    pub name: String,
    pub dir: String,
    /// Repository / organisation / enterprise URL the runner is registered to.
    pub github_url: Option<String>,
    pub pool_name: Option<String>,
    pub state: RunnerState,
    pub listener_running: bool,
    /// True when the state was inferred without being able to match a process to this directory.
    pub state_uncertain: bool,
    /// Last line the runner printed to its console (e.g. "Listening for Jobs").
    pub last_message: Option<String>,
    pub last_message_at: Option<DateTime<Utc>>,
    pub current_job: Option<JobInfo>,
    pub recent_jobs: Vec<JobRecord>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JobMeta {
    pub repository: Option<String>,
    pub workflow: Option<String>,
    pub job: Option<String>,
    pub run_id: Option<String>,
    pub run_number: Option<String>,
    pub run_attempt: Option<String>,
    pub ref_name: Option<String>,
    pub event_name: Option<String>,
    pub actor: Option<String>,
    pub sha: Option<String>,
    pub server_url: Option<String>,
    pub api_url: Option<String>,
}

impl JobMeta {
    /// Link to the workflow run on GitHub, if enough is known.
    pub fn run_url(&self) -> Option<String> {
        let server = self.server_url.as_deref().unwrap_or("https://github.com");
        let repo = self.repository.as_deref()?;
        let run = self.run_id.as_deref()?;
        Some(format!(
            "{}/{}/actions/runs/{}",
            server.trim_end_matches('/'),
            repo,
            run
        ))
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StepStatus {
    Pending,
    Running,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StepInfo {
    pub name: String,
    pub status: StepStatus,
    /// succeeded / failed / skipped / cancelled … when known.
    pub result: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StepSource {
    /// Parsed from the local worker log.
    Log,
    /// Fetched from the GitHub REST API.
    Api,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JobInfo {
    pub name: String,
    pub started_at: Option<DateTime<Utc>>,
    #[serde(flatten)]
    pub meta: JobMeta,
    pub run_url: Option<String>,
    /// Direct link to the job page (only when the API was used).
    pub job_url: Option<String>,
    pub steps: Vec<StepInfo>,
    /// Number of steps defined in the workflow (excluding set-up / post / complete steps).
    pub planned_steps: Option<usize>,
    pub steps_source: StepSource,
    /// Why API data is missing, if a token is configured but the call failed.
    pub api_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JobRecord {
    pub name: String,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    /// Succeeded / Failed / Canceled … as printed by the runner; None while running or if unknown.
    pub result: Option<String>,
    pub repository: Option<String>,
    pub workflow: Option<String>,
    pub run_url: Option<String>,
}

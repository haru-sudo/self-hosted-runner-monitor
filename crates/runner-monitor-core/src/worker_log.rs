//! Parser for `_diag/Worker_*.log` (one file per job).
//!
//! * `[.. INFO Worker] Job message:` is followed by the (PII-scrubbed) job request as
//!   multi-line JSON. Its `contextData.github` holds repository, run id, workflow, …
//! * `[.. INFO StepsRunner] Processing step: DisplayName='Run actions/checkout@v4'`
//!   marks the start of each step.
//! * `Step result: Succeeded` / `Job result after all job steps finish: Failed`
//!   are used when present.

use crate::logline::{parse_trace_line, LineSink};
use crate::model::{JobMeta, StepInfo, StepStatus};
use chrono::{DateTime, Utc};
use serde_json::Value;

/// The job message is normally well under 1 MB; refuse to buffer more than this.
const MAX_JOB_JSON: usize = 16 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct WorkerLogState {
    collecting_json: bool,
    json: String,
    pub job_display_name: Option<String>,
    pub meta: Option<JobMeta>,
    /// Steps declared in the job message (user-defined steps only).
    pub planned_steps: Option<usize>,
    pub steps: Vec<StepInfo>,
    pub job_result: Option<String>,
    pub first_at: Option<DateTime<Utc>>,
    pub last_at: Option<DateTime<Utc>>,
}

impl WorkerLogState {
    fn finish_json(&mut self) {
        self.collecting_json = false;
        let json = std::mem::take(&mut self.json);
        if let Ok(v) = serde_json::from_str::<Value>(&json) {
            self.apply_job_message(&v);
        }
    }

    fn apply_job_message(&mut self, v: &Value) {
        self.job_display_name = get_ci(v, "jobDisplayName")
            .and_then(Value::as_str)
            .map(str::to_string);
        self.planned_steps = get_ci(v, "steps")
            .and_then(Value::as_array)
            .map(|a| a.len());
        let github = get_ci(v, "contextData").and_then(|c| get_ci(c, "github"));
        let get = |key: &str| github.and_then(|g| context_value(g, key));
        self.meta = Some(JobMeta {
            repository: get("repository"),
            workflow: get("workflow"),
            job: get("job"),
            run_id: get("run_id"),
            run_number: get("run_number"),
            run_attempt: get("run_attempt"),
            ref_name: get("ref_name").or_else(|| get("ref")),
            event_name: get("event_name"),
            actor: get("actor"),
            sha: get("sha"),
            server_url: get("server_url"),
            api_url: get("api_url"),
        });
    }

    fn complete_running_step(&mut self, at: DateTime<Utc>) {
        if let Some(s) = self.steps.last_mut() {
            if s.status == StepStatus::Running {
                s.status = StepStatus::Completed;
                s.completed_at = Some(at);
            }
        }
    }

    /// Marks the job as finished (called when the listener reports completion).
    pub fn finalize(&mut self, at: DateTime<Utc>) {
        self.complete_running_step(at);
    }
}

/// Object member lookup that tolerates PascalCase / camelCase differences between runner versions.
fn get_ci<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let o = v.as_object()?;
    o.get(key).or_else(|| {
        o.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    })
}

/// Reads a key from a serialised `DictionaryContextData`
/// (`{"t":2,"d":[{"k":"repository","v":"owner/repo"}, …]}`), also accepting a plain object.
fn context_value(dict: &Value, key: &str) -> Option<String> {
    let scalar = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Object(o) => o.get("v").and_then(|x| match x {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }),
        _ => None,
    };
    if let Some(entries) = dict.get("d").and_then(Value::as_array) {
        return entries
            .iter()
            .find(|e| e.get("k").and_then(Value::as_str) == Some(key))
            .and_then(|e| e.get("v"))
            .and_then(scalar);
    }
    dict.get(key).and_then(scalar)
}

fn normalise_result(r: &str) -> String {
    r.trim().trim_end_matches('.').to_string()
}

impl LineSink for WorkerLogState {
    fn line(&mut self, line: &str) {
        let trace = parse_trace_line(line);
        if self.collecting_json {
            if trace.is_none() {
                if self.json.len() + line.len() > MAX_JOB_JSON {
                    self.collecting_json = false;
                    self.json.clear();
                } else {
                    self.json.push_str(line);
                    self.json.push('\n');
                }
                return;
            }
            self.finish_json();
        }
        let Some(t) = trace else { return };
        self.first_at.get_or_insert(t.time);
        self.last_at = Some(t.time);
        let msg = t.message.trim();

        if let Some(rest) = msg.strip_prefix("Job message:") {
            self.collecting_json = true;
            self.json.clear();
            self.json.push_str(rest);
            self.json.push('\n');
        } else if let Some(rest) = msg.strip_prefix("Processing step: DisplayName='") {
            self.complete_running_step(t.time);
            let name = rest.strip_suffix('\'').unwrap_or(rest).to_string();
            self.steps.push(StepInfo {
                name,
                status: StepStatus::Running,
                result: None,
                started_at: Some(t.time),
                completed_at: None,
            });
        } else if t.source != "StepsRunner" {
            // Composite actions log their inner steps with the same wording; only
            // top-level steps (logged by StepsRunner) are tracked.
            if let Some(rest) = msg.strip_prefix("Job result after all job steps finish: ") {
                self.complete_running_step(t.time);
                self.job_result = Some(normalise_result(rest));
            }
        } else if let Some(rest) = msg.strip_prefix("Step result: ") {
            if let Some(s) = self.steps.last_mut() {
                s.result = Some(normalise_result(rest));
                s.status = StepStatus::Completed;
                s.completed_at.get_or_insert(t.time);
            }
        } else if msg.starts_with("Skipping step due to condition evaluation") {
            if let Some(s) = self.steps.last_mut() {
                s.result = Some("Skipped".into());
                s.status = StepStatus::Completed;
                s.completed_at.get_or_insert(t.time);
            }
        } else if let Some(rest) = msg.strip_prefix("Job result after all job steps finish: ") {
            self.complete_running_step(t.time);
            self.job_result = Some(normalise_result(rest));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = r#"[2024-05-01 10:00:06Z INFO HostContext] Well known directory 'Bin': '/home/me/actions-runner/bin'
[2024-05-01 10:00:06Z INFO Worker] Job message:
 {
  "messageType": "PipelineAgentJobRequest",
  "jobDisplayName": "build (ubuntu)",
  "jobName": "__default",
  "contextData": {
    "github": {
      "t": 2,
      "d": [
        { "k": "event", "v": { "t": 2, "d": [ { "k": "repository", "v": { "t": 2, "d": [] } } ] } },
        { "k": "repository", "v": "octo-org/hello" },
        { "k": "run_id", "v": "123456789" },
        { "k": "run_number", "v": "42" },
        { "k": "workflow", "v": "CI" },
        { "k": "ref", "v": "refs/heads/main" },
        { "k": "ref_name", "v": "main" },
        { "k": "event_name", "v": "push" },
        { "k": "server_url", "v": "https://github.com" },
        { "k": "api_url", "v": "https://api.github.com" }
      ]
    }
  },
  "steps": [ { "type": "action" }, { "type": "action" }, { "type": "action" } ]
 }
[2024-05-01 10:00:07Z INFO JobRunner] Job ID abc
[2024-05-01 10:00:10Z INFO StepsRunner] Processing step: DisplayName='Run actions/checkout@v4'
[2024-05-01 10:00:12Z INFO StepsRunner] Step result: Succeeded
[2024-05-01 10:00:12Z INFO StepsRunner] Processing step: DisplayName='Build'
[2024-05-01 10:00:20Z INFO StepsRunner] Processing step: DisplayName='Deploy'
[2024-05-01 10:00:20Z INFO StepsRunner] Skipping step due to condition evaluation.
"#;

    #[test]
    fn parses_worker_log() {
        let mut s = WorkerLogState::default();
        for l in LOG.lines() {
            s.line(l);
        }
        assert_eq!(s.job_display_name.as_deref(), Some("build (ubuntu)"));
        let m = s.meta.as_ref().unwrap();
        assert_eq!(m.repository.as_deref(), Some("octo-org/hello"));
        assert_eq!(m.run_id.as_deref(), Some("123456789"));
        assert_eq!(m.ref_name.as_deref(), Some("main"));
        assert_eq!(
            m.run_url().as_deref(),
            Some("https://github.com/octo-org/hello/actions/runs/123456789")
        );
        assert_eq!(s.planned_steps, Some(3));
        assert_eq!(s.steps.len(), 3);
        assert_eq!(s.steps[0].result.as_deref(), Some("Succeeded"));
        assert_eq!(s.steps[1].status, StepStatus::Completed);
        assert_eq!(s.steps[1].result, None);
        assert_eq!(s.steps[2].result.as_deref(), Some("Skipped"));
    }

    #[test]
    fn ignores_composite_inner_steps() {
        let mut s = WorkerLogState::default();
        s.line("[2024-05-01 10:00:10Z INFO StepsRunner] Processing step: DisplayName='Run ./my-composite'");
        s.line("[2024-05-01 10:00:11Z INFO CompositeActionHandler] Step result: Succeeded");
        s.line("[2024-05-01 10:00:11Z INFO CompositeActionHandler] Skipping step due to condition evaluation.");
        assert_eq!(s.steps[0].status, StepStatus::Running);
        s.line("[2024-05-01 10:00:20Z INFO StepsRunner] Step result: Failed");
        assert_eq!(s.steps[0].result.as_deref(), Some("Failed"));
    }

    #[test]
    fn pascal_case_job_message() {
        let mut s = WorkerLogState::default();
        s.line("[2024-05-01 10:00:06Z INFO Worker] Job message:");
        s.line(r#" {"JobDisplayName":"x","Steps":[{}],"ContextData":{"github":{"t":2,"d":[{"k":"repository","v":"o/r"}]}}}"#);
        s.line("[2024-05-01 10:00:07Z INFO JobRunner] next");
        assert_eq!(s.job_display_name.as_deref(), Some("x"));
        assert_eq!(s.planned_steps, Some(1));
        assert_eq!(s.meta.unwrap().repository.as_deref(), Some("o/r"));
    }

    #[test]
    fn step_in_progress() {
        let mut s = WorkerLogState::default();
        s.line("[2024-05-01 10:00:10Z INFO StepsRunner] Processing step: DisplayName='Build'");
        assert_eq!(s.steps[0].status, StepStatus::Running);
        s.line(
            "[2024-05-01 10:05:00Z INFO StepsRunner] Job result after all job steps finish: Failed",
        );
        assert_eq!(s.steps[0].status, StepStatus::Completed);
        assert_eq!(s.job_result.as_deref(), Some("Failed"));
    }
}

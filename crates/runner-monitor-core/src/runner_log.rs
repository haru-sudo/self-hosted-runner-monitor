//! Parser for `_diag/Runner_*.log` (the listener's log).
//!
//! The listener echoes everything it prints to the console into its trace log as
//! `WRITE LINE: <text>`. The interesting console lines are:
//!
//! * `2024-05-01 10:00:00Z: Listening for Jobs`
//! * `2024-05-01 10:00:05Z: Running job: build (ubuntu)`
//! * `2024-05-01 10:03:12Z: Job build (ubuntu) completed with result: Succeeded`

use crate::logline::{parse_trace_line, LineSink};
use chrono::{DateTime, Utc};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub enum RunnerEvent {
    JobStarted {
        name: String,
        at: DateTime<Utc>,
    },
    JobCompleted {
        name: String,
        result: String,
        at: DateTime<Utc>,
    },
}

#[derive(Debug, Default)]
pub struct RunnerLogState {
    pub events: Vec<RunnerEvent>,
    /// Last non-empty console line and when it was printed.
    pub last_message: Option<(DateTime<Utc>, String)>,
    pub last_activity: Option<DateTime<Utc>>,
}

static CONSOLE_TS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}Z: ").unwrap());
static RUNNING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Running job: (.+?)\s*$").unwrap());
static COMPLETED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^Job (.+) completed with result: (\S+?)\s*$").unwrap());

impl RunnerLogState {
    /// The job that started last and has not completed yet.
    pub fn running_job(&self) -> Option<(&str, DateTime<Utc>)> {
        match self.events.last()? {
            RunnerEvent::JobStarted { name, at } => Some((name, *at)),
            RunnerEvent::JobCompleted { .. } => None,
        }
    }
}

impl LineSink for RunnerLogState {
    fn line(&mut self, line: &str) {
        let Some(t) = parse_trace_line(line) else {
            return;
        };
        self.last_activity = Some(t.time);
        let Some(text) = t.message.strip_prefix("WRITE LINE:") else {
            return;
        };
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let text = CONSOLE_TS.replace(text, "");
        let text = text.trim();
        if let Some(c) = RUNNING.captures(text) {
            self.events.push(RunnerEvent::JobStarted {
                name: c[1].to_string(),
                at: t.time,
            });
        } else if let Some(c) = COMPLETED.captures(text) {
            self.events.push(RunnerEvent::JobCompleted {
                name: c[1].to_string(),
                result: c[2].to_string(),
                at: t.time,
            });
        }
        self.last_message = Some((t.time, text.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(lines: &[&str]) -> RunnerLogState {
        let mut s = RunnerLogState::default();
        for l in lines {
            s.line(l);
        }
        s
    }

    #[test]
    fn tracks_jobs() {
        let s = feed(&[
            "[2024-05-01 09:59:58Z INFO Terminal] WRITE LINE: ",
            "[2024-05-01 09:59:58Z INFO Terminal] WRITE LINE: √ Connected to GitHub",
            "[2024-05-01 10:00:00Z INFO Terminal] WRITE LINE: 2024-05-01 10:00:00Z: Listening for Jobs",
            "[2024-05-01 10:00:05Z INFO Terminal] WRITE LINE: 2024-05-01 10:00:05Z: Running job: build (ubuntu)",
            "[2024-05-01 10:00:06Z INFO JobDispatcher] Start renew job request 12 for job abc.",
        ]);
        assert_eq!(s.running_job().map(|(n, _)| n), Some("build (ubuntu)"));
        assert_eq!(
            s.last_message.as_ref().unwrap().1,
            "Running job: build (ubuntu)"
        );
        assert_eq!(
            s.last_activity.unwrap().to_rfc3339(),
            "2024-05-01T10:00:06+00:00"
        );

        let s = feed(&[
            "[2024-05-01 10:00:05Z INFO Terminal] WRITE LINE: 2024-05-01 10:00:05Z: Running job: build (ubuntu)",
            "[2024-05-01 10:03:12Z INFO Terminal] WRITE LINE: 2024-05-01 10:03:12Z: Job build (ubuntu) completed with result: Failed",
        ]);
        assert!(s.running_job().is_none());
        assert_eq!(
            s.events[1],
            RunnerEvent::JobCompleted {
                name: "build (ubuntu)".into(),
                result: "Failed".into(),
                at: "2024-05-01T10:03:12Z".parse().unwrap()
            }
        );
    }
}

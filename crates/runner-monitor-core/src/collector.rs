//! Ties discovery, log parsing, process detection and the API together into a [`Snapshot`].

use crate::discovery::{self, path_key, read_runner_config};
use crate::github::{pick_job, ApiStep, GithubClient};
use crate::logline::{file_name_time, list_logs, Tail};
use crate::model::*;
use crate::process::{ProcessScan, ProcessScanner};
use crate::runner_log::{RunnerEvent, RunnerLogState};
use crate::worker_log::WorkerLogState;
use chrono::{DateTime, Duration, Utc};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct CollectorOptions {
    /// Runner root directories given explicitly by the user.
    pub runner_dirs: Vec<PathBuf>,
    /// Also look in common install locations and at running processes.
    pub auto_discover: bool,
    /// Token for step-level progress from the GitHub API (optional).
    pub github_token: Option<String>,
    /// How many finished jobs to keep per runner.
    pub history_len: usize,
}

impl Default for CollectorOptions {
    fn default() -> Self {
        Self {
            runner_dirs: Vec::new(),
            auto_discover: true,
            github_token: None,
            history_len: 20,
        }
    }
}

/// How many of the newest `Runner_*.log` files are read for history.
const RUNNER_LOG_FILES: usize = 5;
/// How many of the newest `Worker_*.log` files are read to enrich history.
const WORKER_LOG_FILES: usize = 40;
/// Re-scan common install locations at most this often (seconds).
const DISCOVERY_INTERVAL_SECS: u64 = 30;

pub struct Collector {
    processes: ProcessScanner,
    github: GithubClient,
    runner_logs: HashMap<PathBuf, Tail<RunnerLogState>>,
    worker_logs: HashMap<PathBuf, Tail<WorkerLogState>>,
    discovered: Vec<PathBuf>,
    last_discovery: Option<Instant>,
}

impl Default for Collector {
    fn default() -> Self {
        Self::new()
    }
}

impl Collector {
    pub fn new() -> Self {
        Self {
            processes: ProcessScanner::new(),
            github: GithubClient::default(),
            runner_logs: HashMap::new(),
            worker_logs: HashMap::new(),
            discovered: Vec::new(),
            last_discovery: None,
        }
    }

    pub fn collect(&mut self, opts: &CollectorOptions) -> Snapshot {
        let scan = self.processes.scan();
        self.collect_with(opts, scan)
    }

    fn collect_with(&mut self, opts: &CollectorOptions, scan: Option<ProcessScan>) -> Snapshot {
        let mut warnings = Vec::new();
        if scan.is_none() {
            warnings.push(
                "Process list is not available; online/offline state is estimated from logs."
                    .into(),
            );
        }

        // Which directories to look at, de-duplicated by normalised path.
        let mut dirs: Vec<PathBuf> = opts.runner_dirs.clone();
        if opts.auto_discover {
            let stale = self
                .last_discovery
                .is_none_or(|t| t.elapsed().as_secs() >= DISCOVERY_INTERVAL_SECS);
            if stale {
                self.discovered = discovery::discover_common_locations();
                self.last_discovery = Some(Instant::now());
            }
            dirs.extend(self.discovered.iter().cloned());
            if let Some(s) = &scan {
                dirs.extend(
                    s.listener_dirs
                        .iter()
                        .filter(|d| discovery::is_runner_dir(d))
                        .cloned(),
                );
            }
        }
        let mut seen = HashSet::new();
        dirs.retain(|d| seen.insert(path_key(d)));

        let mut runners = Vec::new();
        let mut keep_logs = HashSet::new();
        for dir in &dirs {
            runners.push(self.runner_status(dir, scan.as_ref(), opts, &mut keep_logs));
        }
        if dirs.is_empty() {
            warnings.push("No runner found. Add the runner's folder (the one containing .runner) in Settings.".into());
        }

        self.runner_logs.retain(|p, _| keep_logs.contains(p));
        self.worker_logs.retain(|p, _| keep_logs.contains(p));
        runners.sort_by_key(|a| a.name.to_lowercase());
        Snapshot {
            runners,
            updated_at: Utc::now(),
            warnings,
        }
    }

    fn runner_status(
        &mut self,
        dir: &Path,
        scan: Option<&ProcessScan>,
        opts: &CollectorOptions,
        keep_logs: &mut HashSet<PathBuf>,
    ) -> RunnerStatus {
        let key = path_key(dir);
        let mut st = RunnerStatus {
            id: key.clone(),
            name: dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| key.clone()),
            dir: dir.to_string_lossy().to_string(),
            github_url: None,
            pool_name: None,
            state: RunnerState::Unknown,
            listener_running: false,
            state_uncertain: false,
            last_message: None,
            last_message_at: None,
            current_job: None,
            recent_jobs: Vec::new(),
            error: None,
        };
        match read_runner_config(dir) {
            Ok(c) => {
                if let Some(n) = c.agent_name {
                    st.name = n;
                }
                st.github_url = c.git_hub_url;
                st.pool_name = c.pool_name;
            }
            Err(e) => {
                st.error = Some(format!("Not a configured runner ({e})"));
                st.state = RunnerState::Offline;
                return st;
            }
        }

        let diag = dir.join("_diag");
        let runner_files = list_logs(&diag, "Runner");
        let worker_files = list_logs(&diag, "Worker");
        let runner_files = &runner_files[runner_files.len().saturating_sub(RUNNER_LOG_FILES)..];
        let worker_files = &worker_files[worker_files.len().saturating_sub(WORKER_LOG_FILES)..];

        // Read listener logs (oldest → newest) and collect job events.
        let mut events: Vec<RunnerEvent> = Vec::new();
        let mut latest: Option<&RunnerLogState> = None;
        for f in runner_files {
            keep_logs.insert(f.clone());
            let tail = self
                .runner_logs
                .entry(f.clone())
                .or_insert_with(|| Tail::new(f.clone()));
            if let Err(e) = tail.update() {
                st.error = Some(format!("Cannot read {}: {e}", f.display()));
            }
        }
        for f in runner_files {
            if let Some(t) = self.runner_logs.get(f) {
                events.extend(t.state.events.iter().cloned());
                latest = Some(&t.state);
            }
        }
        if let Some(l) = latest {
            if let Some((at, msg)) = &l.last_message {
                st.last_message = Some(msg.clone());
                st.last_message_at = Some(*at);
            }
        }
        // Only the newest listener session can have a job in progress.
        let running = latest
            .and_then(|l| l.running_job())
            .map(|(n, a)| (n.to_string(), a));

        // Worker logs (one per job).
        for f in worker_files {
            keep_logs.insert(f.clone());
            let tail = self
                .worker_logs
                .entry(f.clone())
                .or_insert_with(|| Tail::new(f.clone()));
            let _ = tail.update();
        }

        // Process state.
        let (listener, worker, uncertain) = match scan {
            Some(s) => {
                let l = s.listener_roots.contains(&key);
                let w = s.worker_roots.contains(&key);
                // A listener whose path we could not read (e.g. a Windows service running as
                // another account) might be this runner: trust the log in that case.
                let maybe = !l && s.unknown_listeners > 0;
                (
                    l || maybe,
                    w || (maybe && s.unknown_workers > 0 && running.is_some()),
                    maybe,
                )
            }
            None => (latest.is_some(), running.is_some(), true),
        };
        st.listener_running = listener;
        st.state_uncertain = uncertain;
        st.state = match (listener, running.is_some() || worker) {
            (false, _) => RunnerState::Offline,
            (true, true) => RunnerState::Busy,
            (true, false) => RunnerState::Idle,
        };

        // History: pair start/complete events.
        let mut used_workers = HashSet::new();
        let mut history: Vec<JobRecord> = Vec::new();
        let mut open: Option<(String, DateTime<Utc>)> = None;
        for ev in &events {
            match ev {
                RunnerEvent::JobStarted { name, at } => {
                    if let Some((n, a)) = open.take() {
                        // Started again without completion: the previous session was interrupted.
                        history.push(self.record(
                            &n,
                            Some(a),
                            None,
                            Some("Interrupted".into()),
                            worker_files,
                            &mut used_workers,
                        ));
                    }
                    open = Some((name.clone(), *at));
                }
                RunnerEvent::JobCompleted { name, result, at } => {
                    let started = open.take().filter(|(n, _)| n == name).map(|(_, a)| a);
                    history.push(self.record(
                        name,
                        started,
                        Some(*at),
                        Some(result.clone()),
                        worker_files,
                        &mut used_workers,
                    ));
                }
            }
        }
        if let Some((n, a)) = open
            .as_ref()
            .filter(|_| st.state != RunnerState::Busy || running.is_none())
        {
            // Left open in an older session, or the listener stopped mid-job.
            history.push(self.record(
                n,
                Some(*a),
                None,
                Some("Interrupted".into()),
                worker_files,
                &mut used_workers,
            ));
        }
        history.reverse();
        history.truncate(opts.history_len);
        st.recent_jobs = history;

        // Current job details.
        if st.state == RunnerState::Busy {
            let (name, started) = match &running {
                Some((n, a)) => (n.clone(), Some(*a)),
                None => (String::new(), None),
            };
            let worker = worker_files
                .iter()
                .rev()
                .find(|f| match (started, file_name_time(f)) {
                    (Some(s), Some(t)) => t >= s - Duration::seconds(60),
                    _ => true,
                })
                .and_then(|f| self.worker_logs.get(f))
                .map(|t| &t.state);
            let mut job = JobInfo {
                name: if name.is_empty() {
                    worker
                        .and_then(|w| w.job_display_name.clone())
                        .unwrap_or_else(|| "(unknown job)".into())
                } else {
                    name
                },
                started_at: started.or_else(|| worker.and_then(|w| w.first_at)),
                meta: worker.and_then(|w| w.meta.clone()).unwrap_or_default(),
                run_url: None,
                job_url: None,
                steps: worker.map(|w| w.steps.clone()).unwrap_or_default(),
                planned_steps: worker.and_then(|w| w.planned_steps),
                steps_source: StepSource::Log,
                api_error: None,
            };
            job.run_url = job.meta.run_url();
            if let Some(token) = opts
                .github_token
                .as_deref()
                .filter(|t| !t.trim().is_empty())
            {
                self.enrich_from_api(&mut job, &st.name, token.trim());
            }
            st.current_job = Some(job);
        }
        st
    }

    fn record(
        &self,
        name: &str,
        started: Option<DateTime<Utc>>,
        finished: Option<DateTime<Utc>>,
        result: Option<String>,
        worker_files: &[PathBuf],
        used: &mut HashSet<PathBuf>,
    ) -> JobRecord {
        // The worker log is created a moment after the listener prints "Running job".
        let meta = started.and_then(|s| {
            let f = worker_files.iter().find(|f| {
                !used.contains(*f)
                    && file_name_time(f).is_some_and(|t| {
                        t >= s - Duration::seconds(10) && t <= s + Duration::seconds(300)
                    })
            })?;
            used.insert(f.clone());
            self.worker_logs.get(f)?.state.meta.clone()
        });
        JobRecord {
            name: name.to_string(),
            started_at: started,
            finished_at: finished,
            result,
            repository: meta.as_ref().and_then(|m| m.repository.clone()),
            workflow: meta.as_ref().and_then(|m| m.workflow.clone()),
            run_url: meta.as_ref().and_then(JobMeta::run_url),
        }
    }

    fn enrich_from_api(&mut self, job: &mut JobInfo, runner_name: &str, token: &str) {
        let (Some(repo), Some(run_id)) = (job.meta.repository.clone(), job.meta.run_id.clone())
        else {
            return;
        };
        let api = job
            .meta
            .api_url
            .clone()
            .unwrap_or_else(|| "https://api.github.com".into());
        match self.github.run_jobs(&api, &repo, &run_id, token) {
            Ok(jobs) => {
                if let Some(j) = pick_job(&jobs, runner_name, &job.name) {
                    job.job_url = j.html_url.clone();
                    job.steps = j.steps.iter().map(ApiStep::to_step).collect();
                    job.steps_source = StepSource::Api;
                    if job.started_at.is_none() {
                        job.started_at = j.started_at;
                    }
                }
            }
            Err(e) => job.api_error = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn builds_snapshot_from_logs() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("actions-runner");
        write(
            &root.join(".runner"),
            r#"{"agentName":"my-pc","poolName":"Default","gitHubUrl":"https://github.com/octo-org"}"#,
        );
        write(
            &root.join("_diag/Runner_20240501-095950-utc.log"),
            "[2024-05-01 10:00:00Z INFO Terminal] WRITE LINE: 2024-05-01 10:00:00Z: Listening for Jobs\n\
             [2024-05-01 10:00:05Z INFO Terminal] WRITE LINE: 2024-05-01 10:00:05Z: Running job: lint\n\
             [2024-05-01 10:01:00Z INFO Terminal] WRITE LINE: 2024-05-01 10:01:00Z: Job lint completed with result: Succeeded\n\
             [2024-05-01 10:02:00Z INFO Terminal] WRITE LINE: 2024-05-01 10:02:00Z: Running job: build\n",
        );
        write(
            &root.join("_diag/Worker_20240501-100006-utc.log"),
            "[2024-05-01 10:00:06Z INFO Worker] Job message:\n {\"jobDisplayName\":\"lint\",\"contextData\":{\"github\":{\"t\":2,\"d\":[{\"k\":\"repository\",\"v\":\"octo-org/a\"},{\"k\":\"run_id\",\"v\":\"1\"}]}}}\n\
             [2024-05-01 10:00:07Z INFO JobRunner] x\n",
        );
        write(
            &root.join("_diag/Worker_20240501-100201-utc.log"),
            "[2024-05-01 10:02:01Z INFO Worker] Job message:\n {\"jobDisplayName\":\"build\",\"steps\":[{},{}],\"contextData\":{\"github\":{\"t\":2,\"d\":[{\"k\":\"repository\",\"v\":\"octo-org/b\"},{\"k\":\"run_id\",\"v\":\"2\"}]}}}\n\
             [2024-05-01 10:02:03Z INFO StepsRunner] Processing step: DisplayName='Build'\n",
        );
        let mut c = Collector::new();
        let opts = CollectorOptions {
            runner_dirs: vec![root.clone()],
            auto_discover: false,
            ..Default::default()
        };
        let snap = c.collect(&opts);
        let r = &snap.runners[0];
        assert_eq!(r.name, "my-pc");
        // No Runner.Listener process exists in the test environment.
        assert_eq!(r.state, RunnerState::Offline);
        assert!(r.current_job.is_none());
        // "build" never completed and the listener is gone: shown as interrupted.
        assert_eq!(r.recent_jobs.len(), 2);
        assert_eq!(r.recent_jobs[0].name, "build");
        assert_eq!(r.recent_jobs[0].result.as_deref(), Some("Interrupted"));
        assert_eq!(r.recent_jobs[0].repository.as_deref(), Some("octo-org/b"));
        assert_eq!(r.recent_jobs[1].name, "lint");
        assert_eq!(r.recent_jobs[1].result.as_deref(), Some("Succeeded"));
        assert_eq!(r.recent_jobs[1].repository.as_deref(), Some("octo-org/a"));
        assert_eq!(
            r.recent_jobs[1].run_url.as_deref(),
            Some("https://github.com/octo-org/a/actions/runs/1")
        );
        assert_eq!(r.last_message.as_deref(), Some("Running job: build"));
    }

    #[test]
    fn busy_runner_has_current_job() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("actions-runner");
        write(&root.join(".runner"), r#"{"agentName":"my-pc"}"#);
        write(
            &root.join("_diag/Runner_20240501-095950-utc.log"),
            "[2024-05-01 10:02:00Z INFO Terminal] WRITE LINE: 2024-05-01 10:02:00Z: Running job: build\n",
        );
        write(
            &root.join("_diag/Worker_20240501-100201-utc.log"),
            "[2024-05-01 10:02:01Z INFO Worker] Job message:\n {\"jobDisplayName\":\"build\",\"steps\":[{},{}],\"contextData\":{\"github\":{\"t\":2,\"d\":[{\"k\":\"repository\",\"v\":\"octo-org/b\"},{\"k\":\"run_id\",\"v\":\"2\"}]}}}\n\
             [2024-05-01 10:02:03Z INFO StepsRunner] Processing step: DisplayName='Build'\n",
        );
        let mut scan = ProcessScan::default();
        scan.listener_roots.insert(path_key(&root));
        let mut c = Collector::new();
        let opts = CollectorOptions {
            runner_dirs: vec![root.clone()],
            auto_discover: false,
            ..Default::default()
        };
        let snap = c.collect_with(&opts, Some(scan.clone()));
        let r = &snap.runners[0];
        assert_eq!(r.state, RunnerState::Busy);
        assert!(!r.state_uncertain);
        let j = r.current_job.as_ref().unwrap();
        assert_eq!(j.name, "build");
        assert_eq!(j.meta.repository.as_deref(), Some("octo-org/b"));
        assert_eq!(j.planned_steps, Some(2));
        assert_eq!(j.steps.len(), 1);
        assert_eq!(j.steps[0].status, StepStatus::Running);
        assert!(r.recent_jobs.is_empty());

        // Completion appended later is picked up incrementally.
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(root.join("_diag/Runner_20240501-095950-utc.log"))
            .unwrap();
        use std::io::Write;
        writeln!(f, "[2024-05-01 10:05:00Z INFO Terminal] WRITE LINE: 2024-05-01 10:05:00Z: Job build completed with result: Failed").unwrap();
        writeln!(f, "[2024-05-01 10:05:01Z INFO Terminal] WRITE LINE: 2024-05-01 10:05:01Z: Listening for Jobs").unwrap();
        let snap = c.collect_with(&opts, Some(scan));
        let r = &snap.runners[0];
        assert_eq!(r.state, RunnerState::Idle);
        assert_eq!(r.recent_jobs[0].result.as_deref(), Some("Failed"));
        assert_eq!(r.recent_jobs[0].repository.as_deref(), Some("octo-org/b"));
        assert_eq!(r.last_message.as_deref(), Some("Listening for Jobs"));
    }

    #[test]
    fn unknown_listener_is_uncertain() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("r");
        write(&root.join(".runner"), r#"{"agentName":"svc"}"#);
        let scan = ProcessScan {
            unknown_listeners: 1,
            ..Default::default()
        };
        let snap = Collector::new().collect_with(
            &CollectorOptions {
                runner_dirs: vec![root],
                auto_discover: false,
                ..Default::default()
            },
            Some(scan),
        );
        assert_eq!(snap.runners[0].state, RunnerState::Idle);
        assert!(snap.runners[0].state_uncertain);
    }

    #[test]
    fn reports_missing_config() {
        let d = tempfile::tempdir().unwrap();
        let mut c = Collector::new();
        let opts = CollectorOptions {
            runner_dirs: vec![d.path().to_path_buf()],
            auto_discover: false,
            ..Default::default()
        };
        let snap = c.collect(&opts);
        assert!(snap.runners[0].error.is_some());
    }
}

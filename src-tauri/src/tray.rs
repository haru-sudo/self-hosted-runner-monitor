//! Tray icon colour / tooltip and desktop notifications derived from snapshots.

use runner_monitor_core::{RunnerState, Snapshot};
use tauri::image::Image;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overall {
    /// No runner found.
    None,
    Offline,
    Idle,
    Busy,
    /// Idle, but the most recent job failed.
    Failed,
}

pub fn is_failure(result: &str) -> bool {
    matches!(
        result.to_ascii_lowercase().as_str(),
        "failed" | "failure" | "interrupted" | "abandoned"
    )
}

pub fn overall(s: &Snapshot) -> Overall {
    let rs: Vec<_> = s.runners.iter().filter(|r| r.error.is_none()).collect();
    if rs.is_empty() {
        return Overall::None;
    }
    if rs.iter().any(|r| r.state == RunnerState::Busy) {
        return Overall::Busy;
    }
    if rs.iter().all(|r| r.state == RunnerState::Offline) {
        return Overall::Offline;
    }
    let latest = rs
        .iter()
        .filter_map(|r| r.recent_jobs.first())
        .max_by_key(|j| j.finished_at.or(j.started_at));
    if latest
        .and_then(|j| j.result.as_deref())
        .is_some_and(is_failure)
    {
        return Overall::Failed;
    }
    if rs.iter().any(|r| r.state == RunnerState::Offline) {
        // Mixed: some runners down.
        return Overall::Offline;
    }
    Overall::Idle
}

fn color(o: Overall) -> [u8; 3] {
    match o {
        Overall::None | Overall::Offline => [0x8c, 0x95, 0x9f],
        Overall::Idle => [0x2d, 0xa4, 0x4e],
        Overall::Busy => [0x2f, 0x81, 0xf7],
        Overall::Failed => [0xcf, 0x22, 0x2e],
    }
}

/// A filled, anti-aliased circle (busy gets a white centre dot so it is distinguishable without colour).
pub fn icon(o: Overall) -> Image<'static> {
    const N: u32 = 64;
    let [r, g, b] = color(o);
    let c = (N as f32 - 1.0) / 2.0;
    let radius = N as f32 / 2.0 - 3.0;
    let inner = radius * 0.38;
    let mut px = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            let a = (radius + 0.5 - d).clamp(0.0, 1.0);
            let hole = match o {
                Overall::Busy => (inner + 0.5 - d).clamp(0.0, 1.0),
                Overall::Offline | Overall::None => {
                    // Hollow ring for offline.
                    (radius * 0.55 + 0.5 - d).clamp(0.0, 1.0)
                }
                _ => 0.0,
            };
            let (pr, pg, pb, pa) = match o {
                Overall::Busy => {
                    let mix = |ch: u8| (ch as f32 * (1.0 - hole) + 255.0 * hole) as u8;
                    (mix(r), mix(g), mix(b), a)
                }
                Overall::Offline | Overall::None => (r, g, b, a * (1.0 - hole)),
                _ => (r, g, b, a),
            };
            px.extend_from_slice(&[pr, pg, pb, (pa * 255.0) as u8]);
        }
    }
    Image::new_owned(px, N, N)
}

pub struct Texts {
    pub busy: &'static str,
    pub idle: &'static str,
    pub offline: &'static str,
    pub unknown: &'static str,
    pub no_runner: &'static str,
    pub job_started: &'static str,
    pub job_finished: &'static str,
    pub went_offline: &'static str,
    pub open: &'static str,
    pub refresh: &'static str,
    pub quit: &'static str,
}

pub fn texts(lang: &str) -> Texts {
    if lang == "ja" {
        Texts {
            busy: "実行中",
            idle: "待機中",
            offline: "オフライン",
            unknown: "不明",
            no_runner: "ランナーが見つかりません",
            job_started: "ジョブ開始",
            job_finished: "ジョブ終了",
            went_offline: "ランナーがオフラインになりました",
            open: "ダッシュボードを開く",
            refresh: "今すぐ更新",
            quit: "終了",
        }
    } else {
        Texts {
            busy: "Busy",
            idle: "Idle",
            offline: "Offline",
            unknown: "Unknown",
            no_runner: "No runner found",
            job_started: "Job started",
            job_finished: "Job finished",
            went_offline: "Runner went offline",
            open: "Open dashboard",
            refresh: "Refresh now",
            quit: "Quit",
        }
    }
}

pub fn tooltip(s: &Snapshot, t: &Texts) -> String {
    let mut lines = vec!["Runner Monitor".to_string()];
    if s.runners.is_empty() {
        lines.push(t.no_runner.into());
    }
    for r in &s.runners {
        let state = match r.state {
            RunnerState::Busy => t.busy,
            RunnerState::Idle => t.idle,
            RunnerState::Offline => t.offline,
            RunnerState::Unknown => t.unknown,
        };
        let mut l = format!("{}: {}", r.name, state);
        if let Some(j) = &r.current_job {
            l.push_str(&format!(" – {}", j.name));
        }
        lines.push(l);
    }
    let mut out = lines.join("\n");
    // Windows truncates tray tooltips at 127 characters.
    if out.chars().count() > 120 {
        out = out.chars().take(119).collect::<String>() + "…";
    }
    out
}

pub struct Notice {
    pub title: String,
    pub body: String,
}

pub struct NotifyPrefs {
    pub start: bool,
    pub finish: bool,
    pub offline: bool,
}

/// Compares two consecutive snapshots and returns the notifications to show.
pub fn diff(prev: &Snapshot, next: &Snapshot, p: &NotifyPrefs, t: &Texts) -> Vec<Notice> {
    let mut out = Vec::new();
    for r in &next.runners {
        let Some(old) = prev.runners.iter().find(|o| o.id == r.id) else {
            continue;
        };
        if p.start {
            if let Some(j) = &r.current_job {
                let same = old
                    .current_job
                    .as_ref()
                    .is_some_and(|o| o.name == j.name && o.started_at == j.started_at);
                if !same {
                    let repo = j.meta.repository.clone().unwrap_or_default();
                    out.push(Notice {
                        title: format!("▶ {} – {}", t.job_started, r.name),
                        body: if repo.is_empty() {
                            j.name.clone()
                        } else {
                            format!("{}\n{}", j.name, repo)
                        },
                    });
                }
            }
        }
        if p.finish {
            let old_latest = old
                .recent_jobs
                .first()
                .map(|j| (j.name.clone(), j.started_at, j.finished_at));
            if let Some(j) = r.recent_jobs.first() {
                if Some((j.name.clone(), j.started_at, j.finished_at)) != old_latest {
                    let result = j.result.clone().unwrap_or_default();
                    let mark = if is_failure(&result) {
                        "✖"
                    } else if result.eq_ignore_ascii_case("succeeded") {
                        "✔"
                    } else {
                        "■"
                    };
                    let mut body = format!("{} – {}", j.name, result);
                    if let Some(repo) = &j.repository {
                        body.push('\n');
                        body.push_str(repo);
                    }
                    out.push(Notice {
                        title: format!("{mark} {} – {}", t.job_finished, r.name),
                        body,
                    });
                }
            }
        }
        if p.offline
            && old.state != RunnerState::Offline
            && r.state == RunnerState::Offline
            && r.error.is_none()
        {
            out.push(Notice {
                title: t.went_offline.into(),
                body: r.name.clone(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use runner_monitor_core::*;

    fn runner(state: RunnerState) -> RunnerStatus {
        RunnerStatus {
            id: "r".into(),
            name: "my-pc".into(),
            dir: "/r".into(),
            github_url: None,
            pool_name: None,
            state,
            listener_running: state != RunnerState::Offline,
            state_uncertain: false,
            last_message: None,
            last_message_at: None,
            current_job: None,
            recent_jobs: vec![],
            error: None,
        }
    }

    fn snap(r: RunnerStatus) -> Snapshot {
        Snapshot {
            runners: vec![r],
            updated_at: Utc::now(),
            warnings: vec![],
        }
    }

    #[test]
    fn notifies_finish_and_offline() {
        let prefs = NotifyPrefs {
            start: true,
            finish: true,
            offline: true,
        };
        let t = texts("en");
        let a = snap(runner(RunnerState::Idle));
        let mut r = runner(RunnerState::Offline);
        r.recent_jobs.push(JobRecord {
            name: "build".into(),
            started_at: None,
            finished_at: Some(Utc::now()),
            result: Some("Failed".into()),
            repository: Some("o/r".into()),
            workflow: None,
            run_url: None,
        });
        let b = snap(r);
        let n = diff(&a, &b, &prefs, &t);
        assert_eq!(n.len(), 2);
        assert!(n[0].title.starts_with('✖'));
        assert_eq!(n[1].title, "Runner went offline");
        assert!(diff(&b, &b, &prefs, &t).is_empty());
        assert_eq!(overall(&b), Overall::Offline);
    }

    #[test]
    fn overall_states() {
        assert_eq!(overall(&snap(runner(RunnerState::Idle))), Overall::Idle);
        assert_eq!(overall(&snap(runner(RunnerState::Busy))), Overall::Busy);
        let e = Snapshot {
            runners: vec![],
            updated_at: Utc::now(),
            warnings: vec![],
        };
        assert_eq!(overall(&e), Overall::None);
        assert_eq!(icon(Overall::Busy).rgba().len(), 64 * 64 * 4);
    }
}

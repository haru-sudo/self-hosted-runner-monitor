//! Detecting running `Runner.Listener` / `Runner.Worker` processes.

use crate::discovery::{path_key, root_from_exe};
use std::collections::HashSet;
use std::path::PathBuf;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Debug, Default, Clone)]
pub struct ProcessScan {
    /// Runner roots (as [`path_key`]) with a running listener.
    pub listener_roots: HashSet<String>,
    /// Runner roots with a running worker (= a job is executing).
    pub worker_roots: HashSet<String>,
    /// Listener processes whose executable path could not be read
    /// (for example a Windows service running as another user without admin rights).
    pub unknown_listeners: usize,
    pub unknown_workers: usize,
    /// Root directories of listeners, as found (for auto-discovery).
    pub listener_dirs: Vec<PathBuf>,
}

pub struct ProcessScanner {
    sys: Option<System>,
}

impl Default for ProcessScanner {
    fn default() -> Self {
        Self::new()
    }
}

fn base_name(name: &str) -> &str {
    let n = name.rsplit(['/', '\\']).next().unwrap_or(name);
    n.strip_suffix(".exe")
        .or_else(|| n.strip_suffix(".EXE"))
        .unwrap_or(n)
}

impl ProcessScanner {
    pub fn new() -> Self {
        Self {
            sys: System::new().ok(),
        }
    }

    /// Returns None when the process list is not available on this platform.
    pub fn scan(&mut self) -> Option<ProcessScan> {
        let sys = self.sys.as_mut()?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let mut out = ProcessScan::default();
        for p in sys.processes().values() {
            let name = p.name().to_string_lossy();
            let kind = match base_name(&name) {
                "Runner.Listener" => 0,
                "Runner.Worker" => 1,
                _ => continue,
            };
            // Prefer the executable path; fall back to argv[0] (scripts sometimes exec by path).
            let root = p.exe().and_then(root_from_exe).or_else(|| {
                p.cmd()
                    .first()
                    .and_then(|a| root_from_exe(std::path::Path::new(a)))
            });
            match (kind, root) {
                (0, Some(r)) => {
                    out.listener_roots.insert(path_key(&r));
                    out.listener_dirs.push(r);
                }
                (0, None) => out.unknown_listeners += 1,
                (_, Some(r)) => {
                    out.worker_roots.insert(path_key(&r));
                }
                (_, None) => out.unknown_workers += 1,
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::base_name;

    #[test]
    fn base_names() {
        assert_eq!(base_name("Runner.Listener.exe"), "Runner.Listener");
        assert_eq!(base_name("Runner.Worker"), "Runner.Worker");
        assert_eq!(base_name("/a/bin/Runner.Listener"), "Runner.Listener");
    }
}

//! Finding runner installations and reading their `.runner` config.

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Contents of the `.runner` file written by `config.sh` / `config.cmd`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunnerConfig {
    pub agent_id: Option<u64>,
    pub agent_name: Option<String>,
    pub pool_name: Option<String>,
    pub git_hub_url: Option<String>,
    pub work_folder: Option<String>,
}

pub fn read_runner_config(root: &Path) -> Result<RunnerConfig, String> {
    let path = root.join(".runner");
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// A directory looks like a configured runner when it has a `.runner` file.
pub fn is_runner_dir(p: &Path) -> bool {
    p.join(".runner").is_file()
}

/// Returns the runner root for an executable such as `<root>/bin/Runner.Listener(.exe)`.
pub fn root_from_exe(exe: &Path) -> Option<PathBuf> {
    let bin = exe.parent()?;
    if !bin.file_name()?.to_str()?.eq_ignore_ascii_case("bin") {
        return None;
    }
    let root = bin.parent()?;
    Some(root.to_path_buf())
}

/// Directories commonly used for runner installs, searched one level deep for `.runner`.
fn search_bases() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Some(home) = home_dir() {
        bases.push(home.clone());
        bases.push(home.join("runners"));
        bases.push(home.join("actions-runners"));
        bases.push(home.join("github-runners"));
    }
    if cfg!(windows) {
        for drive in ["C:\\", "D:\\", "E:\\"] {
            let d = PathBuf::from(drive);
            bases.push(d.clone());
            bases.push(d.join("runners"));
            bases.push(d.join("actions-runners"));
            bases.push(d.join("github-runners"));
        }
    } else {
        bases.push(PathBuf::from("/opt"));
        bases.push(PathBuf::from("/opt/runners"));
        bases.push(PathBuf::from("/srv"));
        if cfg!(target_os = "macos") {
            bases.push(PathBuf::from("/Users/Shared"));
        }
    }
    bases
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Looks for configured runners in the usual places: any child directory of a base
/// whose name contains "runner", plus every child of the dedicated `runners` folders.
pub fn discover_common_locations() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for base in search_bases() {
        let dedicated = base
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.to_ascii_lowercase().contains("runners"));
        let Ok(rd) = std::fs::read_dir(&base) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if (dedicated || name.contains("runner")) && is_runner_dir(&p) {
                found.push(p);
            }
        }
    }
    found
}

/// Normalised form used to compare paths (case-insensitive on Windows and macOS).
pub fn path_key(p: &Path) -> String {
    let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = canon.to_string_lossy().to_string();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    let s = s.trim_end_matches(['/', '\\']).to_string();
    if cfg!(any(windows, target_os = "macos")) {
        s.to_lowercase()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_config_with_bom() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join(".runner"),
            "\u{feff}{\n  \"agentId\": 7,\n  \"agentName\": \"my-pc\",\n  \"poolName\": \"Default\",\n  \"gitHubUrl\": \"https://github.com/octo-org\",\n  \"workFolder\": \"_work\"\n}",
        )
        .unwrap();
        let c = read_runner_config(d.path()).unwrap();
        assert_eq!(c.agent_name.as_deref(), Some("my-pc"));
        assert_eq!(
            c.git_hub_url.as_deref(),
            Some("https://github.com/octo-org")
        );
        assert!(is_runner_dir(d.path()));
    }

    #[test]
    fn root_from_exe_path() {
        let exe = Path::new("/home/me/actions-runner/bin/Runner.Listener");
        assert_eq!(
            root_from_exe(exe).unwrap(),
            Path::new("/home/me/actions-runner")
        );
        assert!(root_from_exe(Path::new("/usr/local/Runner.Listener")).is_none());
    }
}

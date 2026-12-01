use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Persisted in `<app config dir>/settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub runner_dirs: Vec<String>,
    pub auto_discover: bool,
    /// Personal access token (read-only `actions:read` is enough). Empty = not used.
    pub github_token: String,
    pub poll_interval_secs: u64,
    pub history_len: usize,
    pub notify_job_start: bool,
    pub notify_job_finish: bool,
    pub notify_offline: bool,
    /// "auto", "en" or "ja".
    pub language: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            runner_dirs: Vec::new(),
            auto_discover: true,
            github_token: String::new(),
            poll_interval_secs: 2,
            history_len: 20,
            notify_job_start: false,
            notify_job_finish: true,
            notify_offline: true,
            language: "auto".into(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_default()
            .sanitized()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        restrict_permissions(&tmp);
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn sanitized(mut self) -> Self {
        self.poll_interval_secs = self.poll_interval_secs.clamp(1, 60);
        self.history_len = self.history_len.clamp(1, 200);
        self.runner_dirs = self
            .runner_dirs
            .iter()
            .map(|d| d.trim().trim_matches('"').to_string())
            .filter(|d| !d.is_empty())
            .collect();
        self.github_token = self.github_token.trim().to_string();
        if !matches!(self.language.as_str(), "auto" | "en" | "ja") {
            self.language = "auto".into();
        }
        self
    }

    /// Token from settings, else from `GITHUB_TOKEN` / `GH_TOKEN`.
    pub fn effective_token(&self) -> Option<String> {
        if !self.github_token.is_empty() {
            return Some(self.github_token.clone());
        }
        env_token()
    }

    pub fn runner_paths(&self) -> Vec<PathBuf> {
        self.runner_dirs.iter().map(PathBuf::from).collect()
    }

    /// Resolved UI language.
    pub fn lang(&self) -> &'static str {
        match self.language.as_str() {
            "ja" => "ja",
            "en" => "en",
            _ => {
                if sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("ja")) {
                    "ja"
                } else {
                    "en"
                }
            }
        }
    }
}

pub fn env_token() -> Option<String> {
    ["GITHUB_TOKEN", "GH_TOKEN"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .map(|v| v.trim().to_string())
        .find(|v| !v.is_empty())
}

#[cfg(unix)]
fn restrict_permissions(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_: &Path) {}

/// What the UI sees: never includes the token itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub runner_dirs: Vec<String>,
    pub auto_discover: bool,
    pub has_token: bool,
    pub token_from_env: bool,
    pub poll_interval_secs: u64,
    pub history_len: usize,
    pub notify_job_start: bool,
    pub notify_job_finish: bool,
    pub notify_offline: bool,
    pub language: String,
    pub resolved_language: String,
    pub autostart: bool,
    pub settings_path: String,
    pub version: String,
}

/// Sent by the UI. `github_token`: None = keep current, Some("") = clear.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInput {
    pub runner_dirs: Vec<String>,
    pub auto_discover: bool,
    pub github_token: Option<String>,
    pub poll_interval_secs: u64,
    pub history_len: usize,
    pub notify_job_start: bool,
    pub notify_job_finish: bool,
    pub notify_offline: bool,
    pub language: String,
    pub autostart: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_sanitize() {
        let d = std::env::temp_dir().join(format!("srm-test-{}", std::process::id()));
        let p = d.join("settings.json");
        let s = Settings {
            runner_dirs: vec![" \"C:\\actions-runner\" ".into(), "".into()],
            poll_interval_secs: 0,
            language: "xx".into(),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(s.runner_dirs, vec!["C:\\actions-runner"]);
        assert_eq!(s.poll_interval_secs, 1);
        assert_eq!(s.language, "auto");
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn partial_file_uses_defaults() {
        let s: Settings = serde_json::from_str(r#"{"autoDiscover": false}"#).unwrap();
        assert!(!s.auto_discover);
        assert_eq!(s.poll_interval_secs, 2);
    }
}

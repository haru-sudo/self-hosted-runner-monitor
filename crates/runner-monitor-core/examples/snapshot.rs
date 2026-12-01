//! Prints one snapshot as JSON. Useful to check what the app would see:
//!
//!     cargo run -p runner-monitor-core --example snapshot -- [RUNNER_DIR ...]
//!
//! With no arguments, runners are discovered automatically. `GITHUB_TOKEN` is used if set.
use runner_monitor_core::{Collector, CollectorOptions};

fn main() {
    let dirs: Vec<_> = std::env::args_os().skip(1).map(Into::into).collect();
    let opts = CollectorOptions {
        auto_discover: dirs.is_empty(),
        runner_dirs: dirs,
        github_token: std::env::var("GITHUB_TOKEN").ok(),
        ..Default::default()
    };
    let snap = Collector::new().collect(&opts);
    println!("{}", serde_json::to_string_pretty(&snap).unwrap());
}

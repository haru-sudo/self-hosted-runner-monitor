//! Core logic for Self-hosted Runner Monitor.
//!
//! Everything here is UI-agnostic: it reads the files an `actions/runner`
//! installation writes (`.runner`, `_diag/Runner_*.log`, `_diag/Worker_*.log`),
//! looks at running `Runner.Listener` / `Runner.Worker` processes and,
//! optionally, asks the GitHub REST API for step-level progress.
//! The result is a serialisable [`model::Snapshot`].

pub mod collector;
pub mod discovery;
pub mod github;
pub mod logline;
pub mod model;
pub mod process;
pub mod runner_log;
pub mod worker_log;

pub use collector::{Collector, CollectorOptions};
pub use model::*;

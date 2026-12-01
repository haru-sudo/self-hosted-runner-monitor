//! Parsing of individual `_diag` log lines and incremental ("tail") reading of log files.

use chrono::{DateTime, NaiveDateTime, Utc};
use regex::Regex;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// One trace line: `[2024-05-01 10:00:00Z INFO JobDispatcher] message`.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceLine<'a> {
    pub time: DateTime<Utc>,
    pub level: &'a str,
    pub source: &'a str,
    pub message: &'a str,
}

static TRACE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\[(\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2})(?:\.\d+)?Z? +([A-Za-z]+) +([^\]]*)\] ?(.*)$",
    )
    .unwrap()
});

pub fn parse_trace_line(line: &str) -> Option<TraceLine<'_>> {
    let line = line.trim_start_matches('\u{feff}').trim_end_matches('\r');
    let c = TRACE_RE.captures(line)?;
    let ts = c.get(1)?.as_str().replace('T', " ");
    let time = NaiveDateTime::parse_from_str(&ts, "%Y-%m-%d %H:%M:%S")
        .ok()?
        .and_utc();
    Some(TraceLine {
        time,
        level: c.get(2)?.as_str(),
        source: c.get(3)?.as_str().trim(),
        message: c.get(4).map_or("", |m| m.as_str()),
    })
}

/// Parses the timestamp embedded in `Runner_20240501-100000-utc.log` style file names.
pub fn file_name_time(path: &Path) -> Option<DateTime<Utc>> {
    let name = path.file_name()?.to_str()?;
    let stamp = name.split('_').nth(1)?;
    let stamp = stamp.get(..15)?; // 20240501-100000
    NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S")
        .ok()
        .map(|t| t.and_utc())
}

/// Lists `<prefix>_*.log` files in `dir`, oldest first (file names sort chronologically).
pub fn list_logs(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let want = format!("{prefix}_");
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&want) && n.ends_with(".log"))
        })
        .collect();
    files.sort();
    files
}

/// Something that consumes log lines one at a time.
pub trait LineSink: Default {
    fn line(&mut self, line: &str);
}

/// Reads a growing, append-only file incrementally and feeds complete lines to a [`LineSink`].
pub struct Tail<S: LineSink> {
    path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
    pub state: S,
}

/// Upper bound on bytes read per update, so a huge log cannot stall a poll.
const MAX_READ_PER_UPDATE: u64 = 64 * 1024 * 1024;

impl<S: LineSink> Tail<S> {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            partial: Vec::new(),
            state: S::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads whatever was appended since the last call. Returns true if anything new was read.
    pub fn update(&mut self) -> io::Result<bool> {
        let mut f = File::open(&self.path)?;
        let len = f.metadata()?.len();
        if len < self.offset {
            // Truncated or replaced: start over.
            *self = Self::new(std::mem::take(&mut self.path));
        }
        if len == self.offset {
            return Ok(false);
        }
        f.seek(SeekFrom::Start(self.offset))?;
        let mut buf = Vec::new();
        let n = f.take(MAX_READ_PER_UPDATE).read_to_end(&mut buf)?;
        self.offset += n as u64;
        self.partial.extend_from_slice(&buf);
        let mut start = 0;
        while let Some(pos) = self.partial[start..].iter().position(|&b| b == b'\n') {
            let end = start + pos;
            let line = String::from_utf8_lossy(&self.partial[start..end]);
            self.state.line(line.trim_end_matches('\r'));
            start = end + 1;
        }
        self.partial.drain(..start);
        Ok(n > 0)
    }

    /// Flushes a final line that has no trailing newline yet (without consuming it).
    pub fn peek_partial(&self) -> Option<String> {
        if self.partial.is_empty() {
            None
        } else {
            Some(
                String::from_utf8_lossy(&self.partial)
                    .trim_end_matches('\r')
                    .to_string(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_trace_line() {
        let l = parse_trace_line("[2024-05-01 10:00:00Z INFO Terminal] WRITE LINE: hello").unwrap();
        assert_eq!(l.level, "INFO");
        assert_eq!(l.source, "Terminal");
        assert_eq!(l.message, "WRITE LINE: hello");
        assert_eq!(l.time.to_rfc3339(), "2024-05-01T10:00:00+00:00");
        assert!(parse_trace_line("  \"k\": \"repository\",").is_none());
        let e = parse_trace_line("[2024-05-01 10:00:00Z ERR  JobDispatcher] boom").unwrap();
        assert_eq!(e.level, "ERR");
        assert_eq!(e.source, "JobDispatcher");
    }

    #[test]
    fn parses_file_name_time() {
        let t = file_name_time(Path::new("/x/_diag/Worker_20240501-101530-utc.log")).unwrap();
        assert_eq!(t.to_rfc3339(), "2024-05-01T10:15:30+00:00");
    }

    #[derive(Default)]
    struct Lines(Vec<String>);
    impl LineSink for Lines {
        fn line(&mut self, line: &str) {
            self.0.push(line.to_string());
        }
    }

    #[test]
    fn tail_reads_incrementally_and_handles_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.log");
        std::fs::write(&p, "one\r\ntw").unwrap();
        let mut t: Tail<Lines> = Tail::new(p.clone());
        assert!(t.update().unwrap());
        assert_eq!(t.state.0, vec!["one"]);
        assert_eq!(t.peek_partial().as_deref(), Some("tw"));
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        write!(f, "o\nthree\n").unwrap();
        t.update().unwrap();
        assert_eq!(t.state.0, vec!["one", "two", "three"]);
        assert!(!t.update().unwrap());
        std::fs::write(&p, "x\n").unwrap();
        t.update().unwrap();
        assert_eq!(t.state.0, vec!["x"]);
    }
}

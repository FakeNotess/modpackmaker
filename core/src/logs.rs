use crate::error::Result;
use crate::workspace::read_workspace_file;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFileInfo {
    pub relative_path: String,
    pub name: String,
    pub kind: String, // "log" | "crash"
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    pub line_number: usize,
    pub level: String, // "error" | "warn" | "info" | "debug" | "other"
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedLog {
    pub relative_path: String,
    pub total_lines: usize,
    pub truncated: bool,
    pub lines: Vec<LogLine>,
}

/// List readable `.log` / `.txt` files in `logs/` and `crash-reports/`.
pub fn list_log_files(workspace_dir: &Path) -> Result<Vec<LogFileInfo>> {
    let mut results = Vec::new();

    let logs_dir = workspace_dir.join("logs");
    if logs_dir.is_dir() {
        for entry in std::fs::read_dir(&logs_dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".log") || lower.ends_with(".txt")) {
                continue;
            }
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            results.push(LogFileInfo {
                relative_path: format!("logs/{name}"),
                name,
                kind: "log".to_string(),
                size_bytes,
            });
        }
    }

    let crash_dir = workspace_dir.join("crash-reports");
    if crash_dir.is_dir() {
        let mut crashes = Vec::new();
        for entry in std::fs::read_dir(&crash_dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.to_ascii_lowercase().ends_with(".txt") {
                continue;
            }
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            crashes.push(LogFileInfo {
                relative_path: format!("crash-reports/{name}"),
                name,
                kind: "crash".to_string(),
                size_bytes,
            });
        }
        // Newest crash reports first (filenames contain YYYY-MM-DD_HH.MM.SS)
        crashes.sort_by(|a, b| b.name.cmp(&a.name));
        results.extend(crashes);
    }

    // Prioritize latest.log, then debug.log, then crash reports, then other logs
    results.sort_by(|a, b| {
        let rank = |f: &LogFileInfo| match f.relative_path.as_str() {
            "logs/latest.log" => 0,
            "logs/debug.log" => 1,
            _ if f.kind == "crash" => 2,
            _ => 3,
        };
        rank(a).cmp(&rank(b))
    });

    Ok(results)
}

/// Read up to the last `max_lines` lines of a log/crash file and classify severity per line.
pub fn read_log_file(
    workspace_dir: &Path,
    relative_path: &str,
    max_lines: usize,
) -> Result<ParsedLog> {
    let raw = read_workspace_file(workspace_dir, relative_path)?;
    let all_lines: Vec<&str> = raw.lines().collect();
    let total_lines = all_lines.len();
    let cap = max_lines.max(1);
    let start = total_lines.saturating_sub(cap);
    let truncated = start > 0;

    let lines = all_lines[start..]
        .iter()
        .enumerate()
        .map(|(idx, text)| LogLine {
            line_number: start + idx + 1,
            level: classify_line(text).to_string(),
            text: (*text).to_string(),
        })
        .collect();

    Ok(ParsedLog {
        relative_path: relative_path.to_string(),
        total_lines,
        truncated,
        lines,
    })
}

fn classify_line(line: &str) -> &'static str {
    if line.contains("/ERROR]")
        || line.contains("/FATAL]")
        || line.contains("Exception")
        || line.contains("Error:")
        || line.starts_with("Caused by:")
        || line.starts_with("\tat ")
    {
        "error"
    } else if line.contains("/WARN]") || line.contains("[WARN]") {
        "warn"
    } else if line.contains("/DEBUG]") || line.contains("/TRACE]") {
        "debug"
    } else if line.contains("/INFO]") || line.contains("[INFO]") {
        "info"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn lists_and_classifies_logs_and_crashes() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("logs")).unwrap();
        std::fs::create_dir_all(dir.path().join("crash-reports")).unwrap();
        std::fs::write(
            dir.path().join("logs/latest.log"),
            "[12:00:00] [main/INFO]: Loading Minecraft\n[12:00:01] [main/WARN]: Low memory\n[12:00:02] [main/ERROR]: Crash!\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("crash-reports/crash-2026-01-01.txt"),
            "---- Minecraft Crash Report ----\njava.lang.RuntimeException: Boom\n",
        )
        .unwrap();

        let files = list_log_files(dir.path()).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].relative_path, "logs/latest.log");
        assert_eq!(files[1].kind, "crash");

        let parsed = read_log_file(dir.path(), "logs/latest.log", 100).unwrap();
        assert_eq!(parsed.lines.len(), 3);
        assert_eq!(parsed.lines[0].level, "info");
        assert_eq!(parsed.lines[1].level, "warn");
        assert_eq!(parsed.lines[2].level, "error");
    }
}

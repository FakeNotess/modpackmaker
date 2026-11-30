use crate::diagnostics::{diagnose_workspace, DiagnosticItem};
use crate::error::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JavaInstallation {
    pub path: String,
    pub version: String,
    pub major_version: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmokeTestResult {
    pub passed: bool,
    pub duration_secs: u64,
    pub exit_code: Option<i32>,
    pub reason: String,
    pub diagnostics: Vec<DiagnosticItem>,
}

/// Detect installed Java runtimes from `JAVA_HOME`, `PATH`, and common JDK installation directories.
pub fn detect_java_installations() -> Vec<JavaInstallation> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    let bin = if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    };

    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        candidates.push(PathBuf::from(java_home).join("bin").join(bin));
    }

    // Standard `java` on PATH
    candidates.push(PathBuf::from(bin));

    #[cfg(target_os = "windows")]
    {
        for base in [
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Java",
            r"C:\Program Files\Microsoft",
            r"C:\Program Files\Zulu",
        ] {
            let root = Path::new(base);
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let p = entry.path().join("bin").join("java.exe");
                    if p.is_file() {
                        candidates.push(p);
                    }
                }
            }
        }
    }

    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for path in candidates {
        let key = path.display().to_string();
        if !seen.insert(key.clone()) {
            continue;
        }
        if let Some(version) = probe_java_version(&path) {
            let major_version = parse_major_version(&version);
            found.push(JavaInstallation {
                path: key,
                version,
                major_version,
            });
        }
    }

    found.sort_by(|a, b| b.major_version.cmp(&a.major_version));
    found
}

fn probe_java_version(java_bin: &Path) -> Option<String> {
    let out = Command::new(java_bin).arg("-version").output().ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    for line in combined.lines() {
        if let Some(start) = line.find('"') {
            if let Some(end) = line[start + 1..].find('"') {
                return Some(line[start + 1..start + 1 + end].to_string());
            }
        }
    }
    None
}

fn parse_major_version(ver: &str) -> Option<u32> {
    let mut parts = ver.split('.');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

/// Boot a headless Minecraft server jar in `workspace_dir` and verify it reaches `"Done ("`
/// within `timeout_secs` without crashing.
pub fn run_server_smoke_test(
    workspace_dir: &Path,
    server_jar: &Path,
    java_bin: Option<&str>,
    timeout_secs: u64,
) -> Result<SmokeTestResult> {
    if !server_jar.is_file() {
        return Err(CoreError::Other(format!(
            "Server jar not found: {}",
            server_jar.display()
        )));
    }

    let java = java_bin
        .map(ToString::to_string)
        .or_else(|| detect_java_installations().into_iter().next().map(|j| j.path))
        .ok_or_else(|| CoreError::Other("No Java runtime found on this system.".to_string()))?;

    // Ensure eula.txt is accepted so the headless smoke test can boot
    let eula = workspace_dir.join("eula.txt");
    if !eula.exists() {
        std::fs::write(&eula, "eula=true\n")?;
    }

    let start = Instant::now();
    let mut child = Command::new(&java)
        .args(["-Xmx2G", "-jar"])
        .arg(server_jar)
        .arg("nogui")
        .current_dir(workspace_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take();
    let mut passed = false;
    let mut reason = "Server exited before reaching Ready state".to_string();

    if let Some(out) = stdout {
        let reader = BufReader::new(out);
        for line in reader.lines().map_while(std::result::Result::ok) {
            if line.contains("Done (") && line.contains("For help, type") {
                passed = true;
                reason = "Server booted cleanly and reached Done!".to_string();
                let _ = child.kill();
                break;
            }
            if start.elapsed() > Duration::from_secs(timeout_secs) {
                reason = format!("Timed out after {timeout_secs}s waiting for server startup");
                let _ = child.kill();
                break;
            }
        }
    }

    let status = child.wait().ok();
    let diagnostics = if passed {
        Vec::new()
    } else {
        diagnose_workspace(workspace_dir)
    };

    Ok(SmokeTestResult {
        passed,
        duration_secs: start.elapsed().as_secs(),
        exit_code: status.and_then(|s| s.code()),
        reason,
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_java_major_versions() {
        assert_eq!(parse_major_version("1.8.0_402"), Some(8));
        assert_eq!(parse_major_version("17.0.10"), Some(17));
        assert_eq!(parse_major_version("21.0.5"), Some(21));
    }
}

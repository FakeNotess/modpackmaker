use crate::diagnostics_suite::{diagnose_workspace, DiagnosticItem};
use crate::error::{CoreError, Result};
use crate::manifest::{sha256_hex, PackManifest};
use crate::server_runner::{
    cleanup_runner_temp_files, ensure_java_for_mc, ensure_managed_server,
    stage_workspace_into_runner,
};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn managed_runtimes_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("modpack-studio")
        .join("runtimes")
}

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

    // Scan Modpack Studio managed runtimes (%LOCALAPPDATA%\modpack-studio\runtimes)
    let managed_root = managed_runtimes_dir();
    if let Ok(entries) = std::fs::read_dir(&managed_root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            let direct = dir.join("bin").join(bin);
            if direct.is_file() {
                candidates.push(direct);
            } else if let Ok(sub_entries) = std::fs::read_dir(&dir) {
                for sub in sub_entries.flatten() {
                    let nested = sub.path().join("bin").join(bin);
                    if nested.is_file() {
                        candidates.push(nested);
                    }
                }
            }
        }
    }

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

    #[cfg(target_os = "macos")]
    {
        if let Ok(entries) = std::fs::read_dir("/Library/Java/JavaVirtualMachines") {
            for entry in entries.flatten() {
                let p = entry
                    .path()
                    .join("Contents")
                    .join("Home")
                    .join("bin")
                    .join("java");
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(entries) = std::fs::read_dir("/usr/lib/jvm") {
            for entry in entries.flatten() {
                let p = entry.path().join("bin").join("java");
                if p.is_file() {
                    candidates.push(p);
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

    found.sort_by_key(|a| std::cmp::Reverse(a.major_version));
    found
}

fn probe_java_version(java_bin: &Path) -> Option<String> {
    let mut cmd = Command::new(java_bin);
    cmd.arg("-version");
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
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
    let mut cmd = Command::new(&java);
    cmd.args(["-Xmx2G", "-Dmixin.debug.export=true", "-jar"])
        .arg(server_jar)
        .arg("nogui")
        .current_dir(workspace_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn()?;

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

/// Boot a headless server using explicit `java_bin` and `launch_args` inside `run_dir`.
pub fn run_headless_server_args(
    run_dir: &Path,
    java_bin: &str,
    launch_args: &[String],
    timeout_secs: u64,
) -> Result<SmokeTestResult> {
    let start = Instant::now();
    let mut cmd = Command::new(java_bin);
    if !launch_args.iter().any(|a| a.contains("mixin.debug.export")) {
        cmd.arg("-Dmixin.debug.export=true");
    }
    cmd.args(launch_args)
        .current_dir(run_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd.spawn()?;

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
        diagnose_workspace(run_dir)
    };

    Ok(SmokeTestResult {
        passed,
        duration_secs: start.elapsed().as_secs(),
        exit_code: status.and_then(|s| s.code()),
        reason,
        diagnostics,
    })
}

/// 1-Click automatic headless smoke test: ensures Java + managed server JAR, stages pack mods/configs
/// into an isolated runner, tests startup, collects diagnostics, and cleans up transient runner files.
pub async fn run_auto_smoke_test(
    workspace_dir: &Path,
    preferred_java: Option<&str>,
    timeout_secs: u64,
) -> Result<SmokeTestResult> {
    let manifest = PackManifest::load(workspace_dir)?;
    let java_bin = ensure_java_for_mc(&manifest.mc_version, preferred_java).await?;
    let prepared = ensure_managed_server(&manifest.mc_version, manifest.loader, &java_bin).await?;
    stage_workspace_into_runner(workspace_dir, &prepared.runner_dir)?;

    let runner_dir = prepared.runner_dir.clone();
    let launch_args = prepared.launch_args.clone();
    let java_owned = prepared.java_bin.clone();

    tokio::task::spawn_blocking(move || {
        let res = run_headless_server_args(&runner_dir, &java_owned, &launch_args, timeout_secs);
        cleanup_runner_temp_files(&runner_dir);
        res
    })
    .await
    .map_err(|e| CoreError::Other(e.to_string()))?
}

/// Download and extract an official Eclipse Adoptium Temurin **JRE** (8, 17, or 21)
/// into Modpack Studio's managed runtimes directory, verifying its SHA-256 checksum from
/// the Adoptium API before extraction.
pub async fn download_java_runtime(major_version: u32) -> Result<JavaInstallation> {
    download_java_runtime_with_progress(major_version, |_, _| {}).await
}

/// Same as `download_java_runtime` but invokes `on_progress(percent, stage_message)` for UI feedback.
pub async fn download_java_runtime_with_progress<F>(
    major_version: u32,
    mut on_progress: F,
) -> Result<JavaInstallation>
where
    F: FnMut(u8, &str),
{
    if !matches!(major_version, 8 | 17 | 21) {
        return Err(CoreError::Other(format!(
            "Unsupported Java major version {major_version}. Supported: 8, 17, 21."
        )));
    }

    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x64"
    };

    let client = reqwest::Client::builder()
        .user_agent("ModpackStudio/0.1.0")
        .build()?;

    on_progress(10, &format!("Resolving Temurin JRE {major_version} metadata..."));

    // Resolve exact JRE download URL + SHA-256 checksum from Adoptium assets API
    let meta_url = format!(
        "https://api.adoptium.net/v3/assets/latest/{major_version}/hotspot?architecture={arch}&image_type=jre&os={os}"
    );
    let mut download_url = format!(
        "https://api.adoptium.net/v3/binary/latest/{major_version}/ga/{os}/{arch}/jre/hotspot/normal/eclipse"
    );
    let mut expected_sha256: Option<String> = None;

    if let Ok(resp) = client.get(&meta_url).send().await {
        if let Ok(arr) = resp.json::<serde_json::Value>().await {
            if let Some(pkg) = arr
                .as_array()
                .and_then(|a| a.first())
                .and_then(|item| item.pointer("/binary/package"))
            {
                if let Some(link) = pkg.get("link").and_then(|v| v.as_str()) {
                    download_url = link.to_string();
                }
                if let Some(sum) = pkg.get("checksum").and_then(|v| v.as_str()) {
                    expected_sha256 = Some(sum.to_ascii_lowercase());
                }
            }
        }
    }

    on_progress(35, &format!("Downloading Temurin JRE {major_version}..."));
    let resp = client.get(&download_url).send().await?.error_for_status()?;
    let bytes = resp.bytes().await?;

    if let Some(expected) = &expected_sha256 {
        let actual = sha256_hex(&bytes);
        if actual != *expected {
            return Err(CoreError::HashMismatch {
                filename: format!("temurin-jre-{major_version}"),
                expected: expected.clone(),
                actual,
            });
        }
    }

    on_progress(75, &format!("Extracting Temurin JRE {major_version}..."));
    let target_dir = managed_runtimes_dir().join(format!("temurin-{major_version}"));
    if target_dir.exists() {
        let _ = std::fs::remove_dir_all(&target_dir);
    }
    std::fs::create_dir_all(&target_dir)?;

    let cursor = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| CoreError::Other(format!("Failed to read Adoptium archive: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| CoreError::Other(format!("Zip entry error: {e}")))?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let out_path = target_dir.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out_file = std::fs::File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
    }

    let bin = if cfg!(target_os = "windows") {
        "java.exe"
    } else {
        "java"
    };
    let mut found_bin: Option<PathBuf> = None;
    let direct = target_dir.join("bin").join(bin);
    if direct.is_file() {
        found_bin = Some(direct);
    } else if let Ok(entries) = std::fs::read_dir(&target_dir) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("bin").join(bin);
            if candidate.is_file() {
                found_bin = Some(candidate);
                break;
            }
        }
    }

    let java_path = found_bin.ok_or_else(|| {
        CoreError::Other("Extracted archive did not contain bin/java executable.".to_string())
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&java_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(&java_path, perms);
        }
    }

    let version = probe_java_version(&java_path).unwrap_or_else(|| format!("{major_version}.0.0"));
    let parsed_major = parse_major_version(&version).or(Some(major_version));
    on_progress(100, &format!("Temurin JRE {major_version} ready."));

    Ok(JavaInstallation {
        path: java_path.display().to_string(),
        version,
        major_version: parsed_major,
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

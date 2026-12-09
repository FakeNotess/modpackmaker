use crate::error::{CoreError, Result};
use crate::java::{detect_java_installations, download_java_runtime};
use crate::model::{DependencyKind, ModLoader};
use crate::modrinth::ModrinthClient;
use sha1::{Digest as _, Sha1};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Describes how to launch a prepared headless Minecraft server in `runner_dir`.
#[derive(Debug, Clone)]
pub struct PreparedServer {
    pub runner_dir: PathBuf,
    pub java_bin: String,
    pub launch_args: Vec<String>,
}

/// Recommended Java major version for a given Minecraft version string (e.g. "1.21.1" -> 21).
pub fn recommended_java_major(mc_version: &str) -> u32 {
    let parts: Vec<u32> = mc_version
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    let minor = parts.get(1).copied().unwrap_or(21);
    let patch = parts.get(2).copied().unwrap_or(0);
    if minor > 20 || (minor == 20 && patch >= 5) {
        21
    } else if minor >= 17 {
        17
    } else {
        8
    }
}

/// Ensures a suitable Java runtime is available for `mc_version`, automatically downloading
/// official Eclipse Temurin JDK if no matching major version is installed.
pub async fn ensure_java_for_mc(mc_version: &str, preferred_java: Option<&str>) -> Result<String> {
    if let Some(pref) = preferred_java.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(pref.to_string());
    }
    let wanted = recommended_java_major(mc_version);
    let installed = detect_java_installations();
    if let Some(exact) = installed.iter().find(|j| j.major_version == Some(wanted)) {
        return Ok(exact.path.clone());
    }
    if wanted == 17 {
        if let Some(j21) = installed.iter().find(|j| j.major_version == Some(21)) {
            return Ok(j21.path.clone());
        }
    }
    let downloaded = download_java_runtime(wanted).await?;
    Ok(downloaded.path)
}

fn runners_root_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("modpack-studio")
        .join("server-runners")
}

fn cache_root_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("modpack-studio")
        .join("cache")
}

/// Download and SHA-1 verify the official Mojang vanilla `server.jar` for `mc_version`
/// via Piston `version_manifest_v2.json`, caching it at `<app_data_dir>/cache/vanilla/{mc_version}/server.jar`.
pub async fn ensure_vanilla_server_jar(mc_version: &str) -> Result<PathBuf> {
    let safe_mc: String = mc_version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    let dir = cache_root_dir().join("vanilla").join(&safe_mc);
    let jar_path = dir.join("server.jar");
    if jar_path.is_file() {
        return Ok(jar_path);
    }
    fs::create_dir_all(&dir)?;

    let client = reqwest::Client::builder()
        .user_agent("ModpackStudio/0.1.0")
        .build()?;

    let manifest: serde_json::Value = client
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let ver_url = manifest
        .get("versions")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|item| item.get("id").and_then(|id| id.as_str()) == Some(mc_version))
        })
        .and_then(|item| item.get("url"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| {
            CoreError::Other(format!(
                "Minecraft version `{mc_version}` not found in Mojang Piston manifest."
            ))
        })?;

    let meta: serde_json::Value = client
        .get(ver_url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let server_dl = meta
        .pointer("/downloads/server")
        .ok_or_else(|| {
            CoreError::Other(format!(
                "No vanilla server download metadata found for MC {mc_version}."
            ))
        })?;
    let server_url = server_dl
        .get("url")
        .and_then(|u| u.as_str())
        .ok_or_else(|| CoreError::Other("Missing vanilla server JAR URL.".to_string()))?;
    let expected_sha1 = server_dl.get("sha1").and_then(|s| s.as_str());

    let bytes = client
        .get(server_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    if let Some(expected) = expected_sha1 {
        let digest = Sha1::digest(&bytes);
        let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if actual != expected {
            return Err(CoreError::HashMismatch {
                filename: format!("vanilla-{mc_version}-server.jar"),
                expected: expected.to_string(),
                actual,
            });
        }
    }

    fs::write(&jar_path, bytes)?;
    Ok(jar_path)
}

/// Ensures an isolated headless server installation exists for `(loader, mc_version)` under
/// `%LOCALAPPDATA%\modpack-studio\server-runners\<loader>-<mc>\`, downloading the official
/// Fabric, NeoForge, Forge, or Quilt server automatically if not yet cached.
pub async fn ensure_managed_server(
    mc_version: &str,
    loader: ModLoader,
    java_bin: &str,
) -> Result<PreparedServer> {
    let safe_mc: String = mc_version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    let runner_dir = runners_root_dir().join(format!("{loader}-{safe_mc}"));
    fs::create_dir_all(&runner_dir)?;

    let client = reqwest::Client::builder()
        .user_agent("ModpackStudio/0.1.0")
        .build()?;

    let launch_args = match loader {
        ModLoader::Fabric => prepare_fabric_server(&client, &runner_dir, mc_version).await?,
        ModLoader::NeoForge => {
            prepare_neoforge_server(&client, &runner_dir, mc_version, java_bin).await?
        }
        ModLoader::Forge => {
            prepare_forge_server(&client, &runner_dir, mc_version, java_bin).await?
        }
        ModLoader::Quilt => {
            prepare_quilt_server(&client, &runner_dir, mc_version, java_bin).await?
        }
    };

    // Fast flat-world server.properties & EULA so headless dump boots quickly
    let eula = runner_dir.join("eula.txt");
    if !eula.exists() {
        fs::write(&eula, "eula=true\n")?;
    }
    let props = runner_dir.join("server.properties");
    if !props.exists() {
        fs::write(
            &props,
            "online-mode=false\n\
             spawn-protection=0\n\
             max-tick-time=-1\n\
             level-type=minecraft\\:flat\n\
             generate-structures=false\n\
             max-players=1\n\
             view-distance=2\n\
             simulation-distance=2\n",
        )?;
    }

    Ok(PreparedServer {
        runner_dir,
        java_bin: java_bin.to_string(),
        launch_args,
    })
}

async fn prepare_fabric_server(
    client: &reqwest::Client,
    runner_dir: &Path,
    mc_version: &str,
) -> Result<Vec<String>> {
    let jar_path = runner_dir.join("fabric-server-launch.jar");
    if !jar_path.is_file() {
        let loader_url = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
        let loaders: serde_json::Value = client
            .get(&loader_url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let loader_ver = loaders
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|v| v.pointer("/loader/version"))
            .and_then(|s| s.as_str())
            .ok_or_else(|| {
                CoreError::Other(format!("No Fabric loader version found for MC {mc_version}"))
            })?;

        let installers: serde_json::Value = client
            .get("https://meta.fabricmc.net/v2/versions/installer")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let installer_ver = installers
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|v| v.get("version"))
            .and_then(|s| s.as_str())
            .unwrap_or("1.0.1");

        let server_url = format!(
            "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader_ver}/{installer_ver}/server/jar"
        );
        let bytes = client
            .get(&server_url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        fs::write(&jar_path, bytes)?;
    }

    Ok(vec![
        "-Xmx2G".to_string(),
        "-jar".to_string(),
        jar_path.display().to_string(),
        "nogui".to_string(),
    ])
}

async fn prepare_neoforge_server(
    client: &reqwest::Client,
    runner_dir: &Path,
    mc_version: &str,
    java_bin: &str,
) -> Result<Vec<String>> {
    if let Some(args_file) = find_args_file(runner_dir, "net/neoforged/neoforge") {
        return Ok(vec![
            "-Xmx2G".to_string(),
            format!("@{}", args_file.display()),
            "nogui".to_string(),
        ]);
    }

    // NeoForge version prefix: "1.21.1" -> "21.1.", "1.20.4" -> "20.4."
    let mc_prefix = mc_version.strip_prefix("1.").unwrap_or(mc_version);
    let prefix_dot = format!("{mc_prefix}.");

    let meta: serde_json::Value = client
        .get("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let nf_ver = meta
        .get("versions")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter_map(|s| s.as_str())
                .rfind(|v| v.starts_with(&prefix_dot))
        })
        .ok_or_else(|| {
            CoreError::Other(format!("No NeoForge server release found for MC {mc_version}"))
        })?;

    let installer_url = format!(
        "https://maven.neoforged.net/releases/net/neoforged/neoforge/{nf_ver}/neoforge-{nf_ver}-installer.jar"
    );
    let installer_path = runner_dir.join(format!("neoforge-{nf_ver}-installer.jar"));
    let bytes = client
        .get(&installer_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    fs::write(&installer_path, bytes)?;

    run_silent_installer(java_bin, runner_dir, &installer_path, &["--installServer"])?;
    let _ = fs::remove_file(&installer_path);

    let args_file = find_args_file(runner_dir, "net/neoforged/neoforge").ok_or_else(|| {
        CoreError::Other("NeoForge server install succeeded but win_args.txt was not found.".to_string())
    })?;

    Ok(vec![
        "-Xmx2G".to_string(),
        format!("@{}", args_file.display()),
        "nogui".to_string(),
    ])
}

async fn prepare_forge_server(
    client: &reqwest::Client,
    runner_dir: &Path,
    mc_version: &str,
    java_bin: &str,
) -> Result<Vec<String>> {
    if let Some(args_file) = find_args_file(runner_dir, "net/minecraftforge/forge") {
        return Ok(vec![
            "-Xmx2G".to_string(),
            format!("@{}", args_file.display()),
            "nogui".to_string(),
        ]);
    }
    if let Some(legacy_jar) = find_legacy_forge_jar(runner_dir) {
        return Ok(vec![
            "-Xmx2G".to_string(),
            "-jar".to_string(),
            legacy_jar.display().to_string(),
            "nogui".to_string(),
        ]);
    }

    let promos: serde_json::Value = client
        .get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let promo_map = promos.get("promos").and_then(|p| p.as_object());
    let forge_ver = promo_map
        .and_then(|m| {
            m.get(&format!("{mc_version}-recommended"))
                .or_else(|| m.get(&format!("{mc_version}-latest")))
        })
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            CoreError::Other(format!("No Forge server release found for MC {mc_version}"))
        })?;

    let full_ver = format!("{mc_version}-{forge_ver}");
    let installer_url = format!(
        "https://maven.minecraftforge.net/net/minecraftforge/forge/{full_ver}/forge-{full_ver}-installer.jar"
    );
    let installer_path = runner_dir.join(format!("forge-{full_ver}-installer.jar"));
    let bytes = client
        .get(&installer_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    fs::write(&installer_path, bytes)?;

    run_silent_installer(java_bin, runner_dir, &installer_path, &["--installServer"])?;
    let _ = fs::remove_file(&installer_path);

    if let Some(args_file) = find_args_file(runner_dir, "net/minecraftforge/forge") {
        return Ok(vec![
            "-Xmx2G".to_string(),
            format!("@{}", args_file.display()),
            "nogui".to_string(),
        ]);
    }
    if let Some(legacy_jar) = find_legacy_forge_jar(runner_dir) {
        return Ok(vec![
            "-Xmx2G".to_string(),
            "-jar".to_string(),
            legacy_jar.display().to_string(),
            "nogui".to_string(),
        ]);
    }

    Err(CoreError::Other(
        "Forge installer completed, but no runnable server jar or args file was found.".to_string(),
    ))
}

async fn prepare_quilt_server(
    client: &reqwest::Client,
    runner_dir: &Path,
    mc_version: &str,
    java_bin: &str,
) -> Result<Vec<String>> {
    let jar_path = runner_dir.join("quilt-server-launch.jar");
    if !jar_path.is_file() {
        let installers: serde_json::Value = client
            .get("https://meta.quiltmc.org/v3/versions/installer")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let url = installers
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| v.get("url"))
            .and_then(|s| s.as_str())
            .ok_or_else(|| CoreError::Other("No Quilt installer found".to_string()))?;
        let installer_path = runner_dir.join("quilt-installer.jar");
        let bytes = client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        fs::write(&installer_path, bytes)?;

        run_silent_installer(
            java_bin,
            runner_dir,
            &installer_path,
            &[
                "install",
                "server",
                mc_version,
                "--install-dir=.",
                "--download-server",
            ],
        )?;
        let _ = fs::remove_file(&installer_path);
    }

    Ok(vec![
        "-Xmx2G".to_string(),
        "-jar".to_string(),
        jar_path.display().to_string(),
        "nogui".to_string(),
    ])
}

fn run_silent_installer(
    java_bin: &str,
    runner_dir: &Path,
    installer_jar: &Path,
    extra_args: &[&str],
) -> Result<()> {
    let mut cmd = Command::new(java_bin);
    cmd.arg("-jar")
        .arg(installer_jar)
        .args(extra_args)
        .current_dir(runner_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        return Err(CoreError::Other(format!(
            "Server installer failed: {} {}",
            stderr.trim(),
            stdout.trim()
        )));
    }
    Ok(())
}

fn find_args_file(runner_dir: &Path, lib_subpath: &str) -> Option<PathBuf> {
    let args_name = if cfg!(target_os = "windows") {
        "win_args.txt"
    } else {
        "unix_args.txt"
    };
    let base = runner_dir.join("libraries").join(lib_subpath);
    let entries = fs::read_dir(base).ok()?;
    for entry in entries.flatten() {
        let candidate = entry.path().join(args_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_legacy_forge_jar(runner_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(runner_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("forge-") && name.ends_with(".jar") && !name.contains("installer") {
            return Some(entry.path());
        }
    }
    None
}

/// Removes transient world/logs/crash-reports/installer artifacts inside a managed runner
/// so headless tests and dumps never accumulate disk bloat.
pub fn cleanup_runner_temp_files(runner_dir: &Path) {
    for sub in ["world", "logs", "crash-reports", "mods"] {
        let p = runner_dir.join(sub);
        if p.exists() {
            let _ = fs::remove_dir_all(p);
        }
    }
    if let Ok(entries) = fs::read_dir(runner_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".log") || name.contains("installer.jar") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Stages enabled `mods/*.jar` (via hardlink/copy) and `config/` from `workspace_dir` into `runner_dir`.
pub fn stage_workspace_into_runner(workspace_dir: &Path, runner_dir: &Path) -> Result<Vec<String>> {
    let runner_mods = runner_dir.join("mods");
    if runner_mods.exists() {
        let _ = fs::remove_dir_all(&runner_mods);
    }
    fs::create_dir_all(&runner_mods)?;

    let mut staged_jars = Vec::new();
    let user_mods = workspace_dir.join("mods");
    if let Ok(entries) = fs::read_dir(&user_mods) {
        for entry in entries.flatten() {
            let p = entry.path();
            let is_jar = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("jar"))
                .unwrap_or(false);
            if !is_jar {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let dest = runner_mods.join(&name);
            if fs::hard_link(&p, &dest).is_err() {
                let _ = fs::copy(&p, &dest);
            }
            staged_jars.push(name);
        }
    }
    staged_jars.sort();

    let user_config = workspace_dir.join("config");
    let runner_config = runner_dir.join("config");
    if user_config.is_dir() {
        let _ = copy_dir_recursive_runner(&user_config, &runner_config);
    }

    Ok(staged_jars)
}

fn copy_dir_recursive_runner(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive_runner(&p, &target)?;
        } else {
            let _ = fs::copy(&p, &target);
        }
    }
    Ok(())
}

/// Ensures KubeJS (and its required Modrinth dependencies like Rhino / Architectury)
/// is present inside `runner_mods_dir` so headless auto-dump works even if the user's pack
/// does not include KubeJS.
pub async fn ensure_kubejs_in_runner_mods(
    runner_mods_dir: &Path,
    mc_version: &str,
    loader: ModLoader,
) -> Result<()> {
    let has_kubejs = fs::read_dir(runner_mods_dir)
        .ok()
        .map(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_lowercase();
                n.contains("kubejs") && n.ends_with(".jar")
            })
        })
        .unwrap_or(false);

    if has_kubejs {
        return Ok(());
    }

    // Reuse globally cached audit mods (`<app_data_dir>/cache/audit-mods/{mc}-{loader}/`) when available
    let safe_mc: String = mc_version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    let audit_cache_dir = cache_root_dir()
        .join("audit-mods")
        .join(format!("{safe_mc}-{loader}"));
    if audit_cache_dir.is_dir() {
        let mut linked_any = false;
        if let Ok(entries) = fs::read_dir(&audit_cache_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("jar") {
                    let dest = runner_mods_dir.join(entry.file_name());
                    if !dest.is_file() && fs::hard_link(&p, &dest).is_err() {
                        let _ = fs::copy(&p, &dest);
                    }
                    linked_any = true;
                }
            }
        }
        if linked_any {
            return Ok(());
        }
    }
    let _ = fs::create_dir_all(&audit_cache_dir);

    let client = ModrinthClient::new();
    let http = reqwest::Client::builder()
        .user_agent("ModpackStudio/0.1.0")
        .build()?;

    let mut queue: Vec<String> = vec!["kubejs".to_string()];
    let mut visited = std::collections::HashSet::new();

    while let Some(project_id) = queue.pop() {
        if !visited.insert(project_id.clone()) {
            continue;
        }
        let versions = client
            .get_versions(&project_id, Some(mc_version), Some(loader))
            .await
            .unwrap_or_default();
        let Some(ver) = versions.first() else {
            if project_id == "kubejs" {
                return Err(CoreError::Other(format!(
                    "No KubeJS release found on Modrinth for MC {mc_version} ({loader})."
                )));
            }
            continue;
        };

        if let Some(file) = ver.files.iter().find(|f| f.primary).or_else(|| ver.files.first()) {
            let cached = audit_cache_dir.join(&file.filename);
            if !cached.is_file() {
                let bytes = http
                    .get(&file.url)
                    .send()
                    .await?
                    .error_for_status()?
                    .bytes()
                    .await?;
                fs::write(&cached, bytes)?;
            }
            let dest = runner_mods_dir.join(&file.filename);
            if !dest.is_file() && fs::hard_link(&cached, &dest).is_err() {
                let _ = fs::copy(&cached, &dest);
            }
        }

        for dep in &ver.dependencies {
            if dep.kind == DependencyKind::Required {
                if let Some(dep_id) = &dep.project_id {
                    if !visited.contains(dep_id) {
                        queue.push(dep_id.clone());
                    }
                }
            }
        }
    }

    Ok(())
}

/// Ensures Spark profiler is present inside the isolated `runner_mods_dir` using the global
/// `<app_data_dir>/cache/audit-mods/` cache (hardlinked only into the runner — never into user `mods/`).
pub async fn ensure_spark_in_runner_mods(
    runner_mods_dir: &Path,
    mc_version: &str,
    loader: ModLoader,
) -> Result<()> {
    let has_spark = fs::read_dir(runner_mods_dir)
        .ok()
        .map(|entries| {
            entries.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_lowercase();
                n.contains("spark") && n.ends_with(".jar")
            })
        })
        .unwrap_or(false);
    if has_spark {
        return Ok(());
    }

    let safe_mc: String = mc_version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    let spark_cache_dir = cache_root_dir()
        .join("audit-mods")
        .join(format!("{safe_mc}-{loader}-spark"));
    if spark_cache_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&spark_cache_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("jar") {
                    let dest = runner_mods_dir.join(entry.file_name());
                    if !dest.is_file() && fs::hard_link(&p, &dest).is_err() {
                        let _ = fs::copy(&p, &dest);
                    }
                    return Ok(());
                }
            }
        }
    }
    let _ = fs::create_dir_all(&spark_cache_dir);

    let client = ModrinthClient::new();
    let versions = client
        .get_versions("spark", Some(mc_version), Some(loader))
        .await
        .unwrap_or_default();
    let Some(ver) = versions.first() else {
        return Err(CoreError::Other(format!(
            "No Spark release found on Modrinth for MC {mc_version} ({loader})."
        )));
    };
    if let Some(file) = ver.files.iter().find(|f| f.primary).or_else(|| ver.files.first()) {
        let cached = spark_cache_dir.join(&file.filename);
        if !cached.is_file() {
            let http = reqwest::Client::builder()
                .user_agent("ModpackStudio/0.1.0")
                .build()?;
            let bytes = http
                .get(&file.url)
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?;
            fs::write(&cached, bytes)?;
        }
        let dest = runner_mods_dir.join(&file.filename);
        if !dest.is_file() && fs::hard_link(&cached, &dest).is_err() {
            let _ = fs::copy(&cached, &dest);
        }
    }
    Ok(())
}

/// Return version-appropriate JVM GC logging flags (`-Xlog:gc*` on Java 17/21, `-XX:+PrintGCDetails` on Java 8).
pub fn gc_logging_jvm_args(java_major: u32) -> Vec<String> {
    if java_major >= 9 {
        vec!["-Xlog:gc*:file=gc.log:time,uptime,level,tags".to_string()]
    } else {
        vec![
            "-XX:+PrintGCDetails".to_string(),
            "-Xloggc:gc.log".to_string(),
        ]
    }
}

/// Write localhost-only `server.properties` enabling ephemeral RCON for isolated stress runs.
pub fn write_stress_server_properties(
    runner_dir: &Path,
    rcon_port: u16,
    rcon_password: &str,
) -> Result<()> {
    let props = format!(
        "server-ip=127.0.0.1\n\
         online-mode=false\n\
         enable-rcon=true\n\
         rcon.port={rcon_port}\n\
         rcon.password={rcon_password}\n\
         max-tick-time=120000\n\
         spawn-protection=0\n\
         view-distance=6\n\
         level-name=world\n"
    );
    fs::write(runner_dir.join("server.properties"), props)?;
    Ok(())
}

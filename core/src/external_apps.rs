use crate::error::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalAppOption {
    pub id: String,
    pub label: String,
    pub available: bool,
    pub binary_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedExternalApps {
    pub editors: Vec<ExternalAppOption>,
    pub launchers: Vec<ExternalAppOption>,
    pub git_terminals: Vec<ExternalAppOption>,
}

fn which_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(target_os = "windows")]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{bin}.{ext}"));
                if with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

fn find_editor_binary(id: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
        let pf = std::env::var("ProgramFiles").ok().map(PathBuf::from);
        let pf86 = std::env::var("ProgramFiles(x86)").ok().map(PathBuf::from);

        let candidates: Vec<PathBuf> = match id {
            "vscode" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("Microsoft VS Code").join("bin").join("code.cmd"));
                    v.push(l.join("Programs").join("Microsoft VS Code").join("Code.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("Microsoft VS Code").join("bin").join("code.cmd"));
                    v.push(p.join("Microsoft VS Code").join("Code.exe"));
                }
                v
            }
            "cursor" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("cursor").join("Cursor.exe"));
                }
                v
            }
            "zed" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("Zed").join("Zed.exe"));
                }
                v
            }
            "codium" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("VSCodium").join("VSCodium.exe"));
                }
                v
            }
            "notepadpp" => [pf, pf86]
                .into_iter()
                .flatten()
                .map(|b| b.join("Notepad++").join("notepad++.exe"))
                .collect(),
            _ => Vec::new(),
        };
        if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
            return Some(found);
        }
        let cli = match id {
            "vscode" => Some("code"),
            "cursor" => Some("cursor"),
            "zed" => Some("zed"),
            "codium" => Some("codium"),
            "notepadpp" => Some("notepad++"),
            _ => None,
        };
        cli.and_then(which_in_path)
    }

    #[cfg(target_os = "macos")]
    {
        let cli = match id {
            "vscode" => Some("code"),
            "cursor" => Some("cursor"),
            "zed" => Some("zed"),
            "codium" => Some("codium"),
            _ => None,
        };
        if let Some(found) = cli.and_then(which_in_path) {
            return Some(found);
        }
        let app_path = match id {
            "vscode" => Some("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code"),
            "cursor" => Some("/Applications/Cursor.app/Contents/Resources/app/bin/cursor"),
            "zed" => Some("/Applications/Zed.app/Contents/MacOS/cli"),
            "codium" => Some("/Applications/VSCodium.app/Contents/Resources/app/bin/codium"),
            _ => None,
        };
        app_path.map(PathBuf::from).filter(|p| p.is_file())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let cli = match id {
            "vscode" => Some("code"),
            "cursor" => Some("cursor"),
            "zed" => Some("zed"),
            "codium" => Some("codium"),
            _ => None,
        };
        cli.and_then(which_in_path)
    }
}

fn find_launcher_binary(id: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
        let pf = std::env::var("ProgramFiles").ok().map(PathBuf::from);
        let candidates: Vec<PathBuf> = match id {
            "prism" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("PrismLauncher").join("prismlauncher.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("PrismLauncher").join("prismlauncher.exe"));
                }
                v
            }
            "modrinth" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("Modrinth App").join("Modrinth App.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("Modrinth App").join("Modrinth App.exe"));
                }
                v
            }
            "curseforge" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("CurseForge Windows").join("CurseForge.exe"));
                }
                v
            }
            _ => Vec::new(),
        };
        if let Some(found) = candidates.into_iter().find(|p| p.is_file()) {
            return Some(found);
        }
        let cli = match id {
            "prism" => Some("prismlauncher"),
            "modrinth" => Some("modrinth-app"),
            _ => None,
        };
        cli.and_then(which_in_path)
    }

    #[cfg(target_os = "macos")]
    {
        let app = match id {
            "prism" => Some("/Applications/Prism Launcher.app"),
            "modrinth" => Some("/Applications/Modrinth App.app"),
            "curseforge" => Some("/Applications/CurseForge.app"),
            _ => None,
        };
        app.map(PathBuf::from).filter(|p| p.exists())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let cli = match id {
            "prism" => Some("prismlauncher"),
            "modrinth" => Some("modrinth-app"),
            _ => None,
        };
        cli.and_then(which_in_path)
    }
}

fn find_git_or_terminal_binary(id: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
        match id {
            "github-desktop" => local
                .map(|l| l.join("GitHubDesktop").join("GitHubDesktop.exe"))
                .filter(|p| p.is_file()),
            "fork" => local
                .map(|l| l.join("Fork").join("Fork.exe"))
                .filter(|p| p.is_file()),
            "terminal" => which_in_path("wt")
                .or_else(|| which_in_path("pwsh"))
                .or_else(|| Some(PathBuf::from("powershell.exe"))),
            _ => None,
        }
    }

    #[cfg(target_os = "macos")]
    {
        match id {
            "github-desktop" => Some(PathBuf::from("/Applications/GitHub Desktop.app")).filter(|p| p.exists()),
            "fork" => Some(PathBuf::from("/Applications/Fork.app")).filter(|p| p.exists()),
            "terminal" => {
                let iterm = PathBuf::from("/Applications/iTerm.app");
                if iterm.exists() {
                    Some(iterm)
                } else {
                    Some(PathBuf::from("/System/Applications/Utilities/Terminal.app"))
                }
            }
            _ => None,
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        match id {
            "github-desktop" => which_in_path("github-desktop"),
            "terminal" => which_in_path("x-terminal-emulator")
                .or_else(|| which_in_path("gnome-terminal"))
                .or_else(|| which_in_path("konsole"))
                .or_else(|| which_in_path("kitty"))
                .or_else(|| which_in_path("alacritty")),
            _ => None,
        }
    }
}

/// Auto-detect installed code editors, Minecraft launchers, and Git / terminal clients.
pub fn detect_external_apps() -> DetectedExternalApps {
    let mut editors = Vec::new();
    for (id, label) in [
        ("vscode", "VS Code"),
        ("cursor", "Cursor"),
        ("zed", "Zed"),
        ("codium", "VSCodium"),
        ("notepadpp", "Notepad++"),
    ] {
        let bin = find_editor_binary(id);
        editors.push(ExternalAppOption {
            id: id.to_string(),
            label: label.to_string(),
            available: bin.is_some(),
            binary_path: bin.map(|p| p.display().to_string()),
        });
    }
    editors.push(ExternalAppOption {
        id: "default".to_string(),
        label: "System Default".to_string(),
        available: true,
        binary_path: None,
    });

    let launchers = [
        ("prism", "Prism Launcher"),
        ("modrinth", "Modrinth App"),
        ("curseforge", "CurseForge App"),
    ]
    .into_iter()
    .map(|(id, label)| {
        let bin = find_launcher_binary(id);
        ExternalAppOption {
            id: id.to_string(),
            label: label.to_string(),
            available: bin.is_some(),
            binary_path: bin.map(|p| p.display().to_string()),
        }
    })
    .collect();

    let git_terminals = [
        ("github-desktop", "GitHub Desktop"),
        ("fork", "Fork"),
        ("terminal", "Terminal"),
    ]
    .into_iter()
    .map(|(id, label)| {
        let bin = find_git_or_terminal_binary(id);
        ExternalAppOption {
            id: id.to_string(),
            label: label.to_string(),
            available: bin.is_some(),
            binary_path: bin.map(|p| p.display().to_string()),
        }
    })
    .collect();

    DetectedExternalApps {
        editors,
        launchers,
        git_terminals,
    }
}

/// Build CLI arguments for opening `target_path` in `editor_id` with optional 1-based `line` and `col`.
pub fn build_editor_args(
    editor_id: &str,
    target_path: &Path,
    line: Option<usize>,
    col: Option<usize>,
) -> Vec<String> {
    let path_str = target_path.to_string_lossy().to_string();
    match editor_id {
        "vscode" | "cursor" | "codium" | "zed" => {
            if let Some(ln) = line {
                let goto_target = match col {
                    Some(c) => format!("{path_str}:{ln}:{c}"),
                    None => format!("{path_str}:{ln}"),
                };
                if editor_id == "zed" {
                    vec![goto_target]
                } else {
                    vec!["--goto".to_string(), goto_target]
                }
            } else {
                vec![path_str]
            }
        }
        "notepadpp" => {
            let mut args = Vec::new();
            if let Some(ln) = line {
                args.push(format!("-n{ln}"));
            }
            if let Some(c) = col {
                args.push(format!("-c{c}"));
            }
            args.push(path_str);
            args
        }
        _ => vec![path_str],
    }
}

/// Resolve the effective editor ID: explicit preference -> first installed code editor -> `"default"`.
pub fn resolve_editor_id(preferred: Option<&str>) -> String {
    if let Some(id) = preferred.map(str::trim).filter(|s| !s.is_empty() && *s != "auto") {
        if id == "default" || find_editor_binary(id).is_some() {
            return id.to_string();
        }
    }
    for id in ["vscode", "cursor", "zed", "codium", "notepadpp"] {
        if find_editor_binary(id).is_some() {
            return id.to_string();
        }
    }
    "default".to_string()
}

/// Open a file or workspace directory in an external editor with optional `file:line:col` jump.
pub fn open_in_editor(
    target_path: &Path,
    editor_id: Option<&str>,
    line: Option<usize>,
    col: Option<usize>,
) -> Result<String> {
    if !target_path.exists() {
        return Err(CoreError::Other(format!(
            "Target path does not exist: {}",
            target_path.display()
        )));
    }

    let resolved = resolve_editor_id(editor_id);
    if resolved == "default" {
        open_with_os_default(target_path)?;
        return Ok("default".to_string());
    }

    let bin = find_editor_binary(&resolved).ok_or_else(|| {
        CoreError::Other(format!("External editor `{resolved}` is not installed."))
    })?;
    let args = build_editor_args(&resolved, target_path, line, col);
    spawn_detached(&bin, &args, target_path.parent())?;
    Ok(resolved)
}

/// Open the workspace inside a detected Minecraft launcher (Prism, Modrinth App, CurseForge)
/// or fall back to revealing the workspace directory.
pub fn open_in_launcher(workspace_dir: &Path, preferred_launcher: Option<&str>) -> Result<String> {
    if !workspace_dir.exists() {
        return Err(CoreError::Other(format!(
            "Workspace does not exist: {}",
            workspace_dir.display()
        )));
    }
    let candidate = preferred_launcher
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "auto")
        .and_then(|id| find_launcher_binary(id).map(|b| (id.to_string(), b)))
        .or_else(|| {
            ["prism", "modrinth", "curseforge"]
                .into_iter()
                .find_map(|id| find_launcher_binary(id).map(|b| (id.to_string(), b)))
        });

    if let Some((id, bin)) = candidate {
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(&bin).spawn()?;
        }
        #[cfg(not(target_os = "macos"))]
        {
            spawn_detached(&bin, &[], Some(workspace_dir))?;
        }
        return Ok(id);
    }

    open_with_os_default(workspace_dir)?;
    Ok("folder".to_string())
}

/// Open the workspace in a Git client (GitHub Desktop, Fork) or an OS terminal window.
pub fn open_in_git_or_terminal(
    workspace_dir: &Path,
    preferred_client: Option<&str>,
) -> Result<String> {
    if !workspace_dir.is_dir() {
        return Err(CoreError::Other(format!(
            "Workspace directory does not exist: {}",
            workspace_dir.display()
        )));
    }
    let choice = preferred_client
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "auto")
        .and_then(|id| find_git_or_terminal_binary(id).map(|b| (id.to_string(), b)))
        .or_else(|| {
            ["github-desktop", "fork", "terminal"]
                .into_iter()
                .find_map(|id| find_git_or_terminal_binary(id).map(|b| (id.to_string(), b)))
        });

    let Some((id, bin)) = choice else {
        open_with_os_default(workspace_dir)?;
        return Ok("folder".to_string());
    };

    let dir_str = workspace_dir.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        match id.as_str() {
            "terminal" => {
                let bin_name = bin
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if bin_name.starts_with("wt") {
                    Command::new(&bin)
                        .args(["-d", &dir_str])
                        .spawn()?;
                } else {
                    Command::new("cmd")
                        .args(["/C", "start", "powershell", "-NoExit", "-Command", &format!("Set-Location -LiteralPath '{dir_str}'")])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn()?;
                }
            }
            _ => {
                spawn_detached(&bin, &[dir_str], Some(workspace_dir))?;
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-a", &bin.to_string_lossy(), &dir_str])
            .spawn()?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        spawn_detached(&bin, &[dir_str], Some(workspace_dir))?;
    }

    Ok(id)
}

fn spawn_detached(bin: &Path, args: &[String], cwd: Option<&Path>) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let is_batch = bin
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        let mut cmd = if is_batch {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(bin);
            c
        } else {
            Command::new(bin)
        };
        cmd.args(args);
        if let Some(d) = cwd {
            cmd.current_dir(d);
        }
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn()?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut cmd = Command::new(bin);
        cmd.args(args);
        if let Some(d) = cwd {
            cmd.current_dir(d);
        }
        cmd.spawn()?;
    }
    Ok(())
}

fn open_with_os_default(target: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &target.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(target).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(target).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_line_and_column_goto_args_per_editor() {
        let p = Path::new("C:/packs/test/kubejs/server_scripts/main.js");
        assert_eq!(
            build_editor_args("vscode", p, Some(42), Some(8)),
            vec!["--goto", "C:/packs/test/kubejs/server_scripts/main.js:42:8"]
        );
        assert_eq!(
            build_editor_args("cursor", p, Some(15), None),
            vec!["--goto", "C:/packs/test/kubejs/server_scripts/main.js:15"]
        );
        assert_eq!(
            build_editor_args("zed", p, Some(10), Some(2)),
            vec!["C:/packs/test/kubejs/server_scripts/main.js:10:2"]
        );
        assert_eq!(
            build_editor_args("notepadpp", p, Some(99), Some(4)),
            vec!["-n99", "-c4", "C:/packs/test/kubejs/server_scripts/main.js"]
        );
    }

    #[test]
    fn detect_external_apps_always_includes_system_default_editor() {
        let detected = detect_external_apps();
        assert!(detected
            .editors
            .iter()
            .any(|e| e.id == "default" && e.available));
        assert!(detected.launchers.iter().any(|l| l.id == "prism"));
        assert!(detected.git_terminals.iter().any(|g| g.id == "terminal"));
    }
}

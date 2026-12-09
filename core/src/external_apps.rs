use crate::error::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(target_os = "windows")]
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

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

/// Returns true if `p` exists as an executable file or Windows AppExecutionAlias reparse point.
fn path_is_executable(p: &Path) -> bool {
    if p.is_file() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(meta) = std::fs::symlink_metadata(p) {
            return !meta.is_dir();
        }
    }
    false
}

fn which_in_path(bin: &str) -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            #[cfg(target_os = "windows")]
            {
                for ext in ["exe", "cmd", "bat"] {
                    let with_ext = dir.join(format!("{bin}.{ext}"));
                    if path_is_executable(&with_ext) {
                        return Some(with_ext);
                    }
                }
            }
            let candidate = dir.join(bin);
            if path_is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = Command::new("where.exe")
            .arg(bin)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let p = PathBuf::from(line.trim());
                    if path_is_executable(&p) {
                        return Some(p);
                    }
                }
            }
        }
    }

    None
}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone)]
struct WinUninstallEntry {
    display_name: String,
    install_location: Option<PathBuf>,
    display_icon: Option<PathBuf>,
}

#[cfg(target_os = "windows")]
fn windows_uninstall_entries() -> &'static [WinUninstallEntry] {
    use std::sync::OnceLock;
    static CACHE: OnceLock<Vec<WinUninstallEntry>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut entries = Vec::new();
        for key in [
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
            r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall",
            r"HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ] {
            let Ok(out) = Command::new("reg.exe")
                .args(["query", key, "/s"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            else {
                continue;
            };
            if !out.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&out.stdout);
            let mut cur_name: Option<String> = None;
            let mut cur_loc: Option<PathBuf> = None;
            let mut cur_icon: Option<PathBuf> = None;

            for raw_line in text.lines() {
                let line = raw_line.trim();
                if line.starts_with("HKEY_") {
                    if let Some(name) = cur_name.take() {
                        entries.push(WinUninstallEntry {
                            display_name: name,
                            install_location: cur_loc.take(),
                            display_icon: cur_icon.take(),
                        });
                    } else {
                        cur_loc = None;
                        cur_icon = None;
                    }
                    continue;
                }
                if let Some((val_name, rest)) = line.split_once("REG_SZ") {
                    let k = val_name.trim();
                    let v = rest.trim().trim_matches('"');
                    if v.is_empty() {
                        continue;
                    }
                    if k.eq_ignore_ascii_case("DisplayName") {
                        cur_name = Some(v.to_string());
                    } else if k.eq_ignore_ascii_case("InstallLocation") {
                        cur_loc = Some(PathBuf::from(v));
                    } else if k.eq_ignore_ascii_case("DisplayIcon") {
                        let icon_path = v.split(',').next().unwrap_or(v).trim().trim_matches('"');
                        if !icon_path.is_empty() {
                            cur_icon = Some(PathBuf::from(icon_path));
                        }
                    }
                }
            }
            if let Some(name) = cur_name {
                entries.push(WinUninstallEntry {
                    display_name: name,
                    install_location: cur_loc,
                    display_icon: cur_icon,
                });
            }
        }
        entries
    })
}

#[cfg(target_os = "windows")]
fn find_from_windows_registry(name_needle: &str, exe_names: &[&str]) -> Option<PathBuf> {
    let needle = name_needle.to_ascii_lowercase();
    for entry in windows_uninstall_entries() {
        if !entry.display_name.to_ascii_lowercase().contains(&needle) {
            continue;
        }
        if let Some(loc) = &entry.install_location {
            for exe in exe_names {
                let candidate = loc.join(exe);
                if path_is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
        if let Some(icon) = &entry.display_icon {
            if icon
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && path_is_executable(icon)
            {
                let fname = icon
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !fname.contains("unins") {
                    return Some(icon.clone());
                }
            }
            if let Some(parent) = icon.parent() {
                for exe in exe_names {
                    let candidate = parent.join(exe);
                    if path_is_executable(&candidate) {
                        return Some(candidate);
                    }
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

        // Always prefer native GUI `.exe` over `.cmd` shims to avoid cmd.exe quote-stripping issues.
        let candidates: Vec<PathBuf> = match id {
            "vscode" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("Microsoft VS Code").join("Code.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("Microsoft VS Code").join("Code.exe"));
                }
                if let Some(p86) = &pf86 {
                    v.push(p86.join("Microsoft VS Code").join("Code.exe"));
                }
                v
            }
            "cursor" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("cursor").join("Cursor.exe"));
                    v.push(l.join("cursor").join("Cursor.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("Cursor").join("Cursor.exe"));
                }
                v
            }
            "zed" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("Zed").join("Zed.exe"));
                    v.push(l.join("Zed").join("Zed.exe"));
                }
                v
            }
            "codium" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("VSCodium").join("VSCodium.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("VSCodium").join("VSCodium.exe"));
                }
                v
            }
            "sublime" => [pf.clone(), pf86.clone()]
                .into_iter()
                .flatten()
                .map(|b| b.join("Sublime Text").join("sublime_text.exe"))
                .collect(),
            "notepadpp" => [pf, pf86]
                .into_iter()
                .flatten()
                .map(|b| b.join("Notepad++").join("notepad++.exe"))
                .collect(),
            _ => Vec::new(),
        };
        if let Some(found) = candidates.into_iter().find(|p| path_is_executable(p)) {
            return Some(found);
        }

        let reg_lookup: Option<(&str, &[&str])> = match id {
            "vscode" => Some(("Visual Studio Code", &["Code.exe"])),
            "cursor" => Some(("Cursor", &["Cursor.exe"])),
            "zed" => Some(("Zed", &["Zed.exe"])),
            "codium" => Some(("VSCodium", &["VSCodium.exe"])),
            "sublime" => Some(("Sublime Text", &["sublime_text.exe"])),
            "notepadpp" => Some(("Notepad++", &["notepad++.exe"])),
            _ => None,
        };
        if let Some((needle, exes)) = reg_lookup {
            if let Some(found) = find_from_windows_registry(needle, exes) {
                return Some(found);
            }
        }

        let cli = match id {
            "vscode" => Some("code"),
            "cursor" => Some("cursor"),
            "zed" => Some("zed"),
            "codium" => Some("codium"),
            "sublime" => Some("subl"),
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
            "sublime" => Some("subl"),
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
            "sublime" => Some("/Applications/Sublime Text.app/Contents/SharedSupport/bin/subl"),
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
            "sublime" => Some("subl"),
            _ => None,
        };
        cli.and_then(which_in_path)
    }
}

fn find_launcher_binary(id: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
        let appdata = std::env::var("APPDATA").ok().map(PathBuf::from);
        let userprofile = std::env::var("USERPROFILE").ok().map(PathBuf::from);
        let pf = std::env::var("ProgramFiles").ok().map(PathBuf::from);
        let pf86 = std::env::var("ProgramFiles(x86)").ok().map(PathBuf::from);

        let candidates: Vec<PathBuf> = match id {
            "prism" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("PrismLauncher").join("prismlauncher.exe"));
                    v.push(l.join("PrismLauncher").join("prismlauncher.exe"));
                }
                if let Some(a) = &appdata {
                    v.push(a.join("PrismLauncher").join("prismlauncher.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("PrismLauncher").join("prismlauncher.exe"));
                }
                if let Some(u) = &userprofile {
                    v.push(
                        u.join("scoop")
                            .join("apps")
                            .join("prismlauncher")
                            .join("current")
                            .join("prismlauncher.exe"),
                    );
                }
                v
            }
            "modrinth" => {
                let mut v = Vec::new();
                if let Some(l) = &local {
                    v.push(l.join("Modrinth App").join("Modrinth App.exe"));
                    v.push(l.join("Programs").join("Modrinth App").join("Modrinth App.exe"));
                    v.push(l.join("ModrinthApp").join("Modrinth App.exe"));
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
                    v.push(l.join("CurseForge Windows").join("CurseForge.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("CurseForge Windows").join("CurseForge.exe"));
                    v.push(p.join("Overwolf").join("OverwolfLauncher.exe"));
                }
                if let Some(p86) = &pf86 {
                    v.push(p86.join("Overwolf").join("OverwolfLauncher.exe"));
                }
                v
            }
            _ => Vec::new(),
        };
        if let Some(found) = candidates.into_iter().find(|p| path_is_executable(p)) {
            return Some(found);
        }

        let reg_lookup: Option<(&str, &[&str])> = match id {
            "prism" => Some(("Prism Launcher", &["prismlauncher.exe"])),
            "modrinth" => Some(("Modrinth App", &["Modrinth App.exe"])),
            "curseforge" => Some(("CurseForge", &["CurseForge.exe", "OverwolfLauncher.exe"])),
            _ => None,
        };
        if let Some((needle, exes)) = reg_lookup {
            if let Some(found) = find_from_windows_registry(needle, exes) {
                return Some(found);
            }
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
        let pf = std::env::var("ProgramFiles").ok().map(PathBuf::from);
        match id {
            "github-desktop" => {
                if let Some(l) = &local {
                    let direct = l.join("GitHubDesktop").join("GitHubDesktop.exe");
                    if path_is_executable(&direct) {
                        return Some(direct);
                    }
                    if let Ok(rd) = std::fs::read_dir(l.join("GitHubDesktop")) {
                        let mut app_dirs: Vec<PathBuf> = rd
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| {
                                p.file_name()
                                    .and_then(|n| n.to_str())
                                    .is_some_and(|n| n.starts_with("app-"))
                            })
                            .collect();
                        app_dirs.sort();
                        if let Some(latest) = app_dirs.pop() {
                            let exe = latest.join("GitHubDesktop.exe");
                            if path_is_executable(&exe) {
                                return Some(exe);
                            }
                        }
                    }
                }
                find_from_windows_registry("GitHub Desktop", &["GitHubDesktop.exe"])
            }
            "fork" => {
                if let Some(l) = &local {
                    for sub in [
                        l.join("Fork").join("Fork.exe"),
                        l.join("Fork").join("current").join("Fork.exe"),
                    ] {
                        if path_is_executable(&sub) {
                            return Some(sub);
                        }
                    }
                }
                find_from_windows_registry("Fork", &["Fork.exe"])
            }
            "git-bash" => {
                let mut candidates = Vec::new();
                if let Some(p) = &pf {
                    candidates.push(p.join("Git").join("git-bash.exe"));
                }
                if let Some(l) = &local {
                    candidates.push(l.join("Programs").join("Git").join("git-bash.exe"));
                }
                candidates
                    .into_iter()
                    .find(|p| path_is_executable(p))
                    .or_else(|| which_in_path("git-bash"))
            }
            "terminal" => {
                if let Some(l) = &local {
                    let wt_alias = l.join("Microsoft").join("WindowsApps").join("wt.exe");
                    if path_is_executable(&wt_alias) {
                        return Some(wt_alias);
                    }
                }
                which_in_path("wt")
                    .or_else(|| which_in_path("pwsh"))
                    .or_else(|| which_in_path("powershell"))
                    .or_else(|| Some(PathBuf::from("powershell.exe")))
            }
            _ => None,
        }
    }

    #[cfg(target_os = "macos")]
    {
        match id {
            "github-desktop" => {
                Some(PathBuf::from("/Applications/GitHub Desktop.app")).filter(|p| p.exists())
            }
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
        ("sublime", "Sublime Text"),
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
        ("git-bash", "Git Bash"),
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
        "vscode" | "cursor" | "codium" | "zed" | "sublime" => {
            if let Some(ln) = line {
                let goto_target = match col {
                    Some(c) => format!("{path_str}:{ln}:{c}"),
                    None => format!("{path_str}:{ln}"),
                };
                if editor_id == "zed" || editor_id == "sublime" {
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
    for id in ["vscode", "cursor", "zed", "codium", "sublime", "notepadpp"] {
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
    let cwd = if target_path.is_dir() {
        Some(target_path)
    } else {
        target_path.parent()
    };
    spawn_detached(&bin, &args, cwd)?;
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
            let is_overwolf = bin
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("OverwolfLauncher.exe"));
            let args: Vec<String> = if is_overwolf {
                vec![
                    "-launchapp".to_string(),
                    "cchhcaiapeikjbdbpfplgmpobbcdkdaphclbmkbj".to_string(),
                ]
            } else {
                Vec::new()
            };
            spawn_detached(&bin, &args, Some(workspace_dir))?;
        }
        return Ok(id);
    }

    open_with_os_default(workspace_dir)?;
    Ok("folder".to_string())
}

/// Open the workspace in a Git client (GitHub Desktop, Fork, Git Bash) or an OS terminal window.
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
            ["github-desktop", "fork", "git-bash", "terminal"]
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
                    Command::new(&bin).args(["-d", &dir_str]).spawn()?;
                } else {
                    Command::new(&bin)
                        .current_dir(workspace_dir)
                        .arg("-NoExit")
                        .creation_flags(CREATE_NEW_CONSOLE)
                        .spawn()?;
                }
            }
            "git-bash" => {
                Command::new(&bin)
                    .arg(format!("--cd={dir_str}"))
                    .spawn()?;
            }
            "github-desktop" => {
                spawn_detached(
                    &bin,
                    &["--open-repo".to_string(), dir_str],
                    Some(workspace_dir),
                )?;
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

/// Open an external `https://` or `http://` URL in the user's default system browser.
pub fn open_external_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err(CoreError::Other(format!(
            "Refusing to open non-HTTP(S) URL: {trimmed}"
        )));
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(trimmed).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(trimmed).spawn()?;
    }
    Ok(())
}

fn spawn_detached(bin: &Path, args: &[String], cwd: Option<&Path>) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let is_batch = bin
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        if is_batch {
            // Quote batch file + each argument inside outer quotes for `cmd.exe /C "<bin> <args>"`
            let mut cmdline = format!("\"{}\"", bin.display());
            for a in args {
                cmdline.push_str(&format!(" \"{}\"", a.replace('"', "\\\"")));
            }
            let mut cmd = Command::new("cmd.exe");
            cmd.arg("/D").arg("/S").arg("/C").raw_arg(format!("\"{cmdline}\""));
            if let Some(d) = cwd {
                cmd.current_dir(d);
            }
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.spawn()?;
        } else {
            let mut cmd = Command::new(bin);
            cmd.args(args);
            if let Some(d) = cwd {
                cmd.current_dir(d);
            }
            cmd.spawn()?;
        }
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
        if target.is_dir() {
            Command::new("explorer.exe").arg(target).spawn()?;
        } else {
            Command::new("rundll32.exe")
                .args(["url.dll,FileProtocolHandler", &target.to_string_lossy()])
                .spawn()?;
        }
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
            build_editor_args("sublime", p, Some(7), None),
            vec!["C:/packs/test/kubejs/server_scripts/main.js:7"]
        );
        assert_eq!(
            build_editor_args("notepadpp", p, Some(99), Some(4)),
            vec!["-n99", "-c4", "C:/packs/test/kubejs/server_scripts/main.js"]
        );
    }

    #[test]
    fn rejects_non_http_external_urls() {
        assert!(open_external_url("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(open_external_url("javascript:alert(1)").is_err());
        assert!(open_external_url("").is_err());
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

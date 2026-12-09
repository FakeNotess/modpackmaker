use crate::error::{CoreError, Result};
use crate::model::{
    Dependency, DependencyKind, ModFile, ModLoader, Platform, Project, ProjectVersion,
};
use crate::modrinth::ModrinthClient;
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const CURSEFORGE_API_BASE: &str = "https://api.curseforge.com/v1";
const MINECRAFT_GAME_ID: u32 = 432;
const MODS_CLASS_ID: u32 = 6;

/// Async client for the CurseForge Core API v1.
#[derive(Clone)]
pub struct CurseForgeClient {
    http: Client,
    api_key: String,
    base_url: String,
}

impl CurseForgeClient {
    /// Create a client from an explicit API key.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        let key = api_key.into();
        if key.trim().is_empty() {
            return Err(CoreError::Other(
                "CurseForge API key is empty. Set CURSEFORGE_API_KEY to enable CurseForge API search."
                    .to_string(),
            ));
        }
        let http = Client::builder()
            .user_agent(concat!("modpack-studio/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            http,
            api_key: key,
            base_url: CURSEFORGE_API_BASE.to_string(),
        })
    }

    /// Create a client from `CURSEFORGE_API_KEY` env var or saved `AppSettings`.
    pub fn from_env() -> Option<Self> {
        if let Ok(key) = std::env::var("CURSEFORGE_API_KEY") {
            if let Ok(client) = Self::new(key) {
                return Some(client);
            }
        }
        let settings = crate::settings::AppSettings::load();
        if !settings.curseforge_api_key.trim().is_empty() {
            return Self::new(settings.curseforge_api_key).ok();
        }
        None
    }

    fn loader_id(loader: ModLoader) -> u32 {
        match loader {
            ModLoader::Forge => 1,
            ModLoader::Fabric => 4,
            ModLoader::Quilt => 5,
            ModLoader::NeoForge => 6,
        }
    }

    /// Search CurseForge mods with optional Minecraft version and loader filters.
    pub async fn search(
        &self,
        query: &str,
        mc_version: Option<&str>,
        loader: Option<ModLoader>,
        limit: usize,
    ) -> Result<Vec<Project>> {
        let url = format!("{}/mods/search", self.base_url);
        let mut params: Vec<(&str, String)> = vec![
            ("gameId", MINECRAFT_GAME_ID.to_string()),
            ("classId", MODS_CLASS_ID.to_string()),
            ("searchFilter", query.to_string()),
            ("pageSize", limit.clamp(1, 50).to_string()),
            ("sortField", "2".to_string()), // Popularity
            ("sortOrder", "desc".to_string()),
        ];
        if let Some(mc) = mc_version {
            if !mc.trim().is_empty() {
                params.push(("gameVersion", mc.to_string()));
            }
        }
        if let Some(l) = loader {
            params.push(("modLoaderType", Self::loader_id(l).to_string()));
        }

        let resp: CfSearchResponse = self
            .http
            .get(&url)
            .header("x-api-key", &self.api_key)
            .query(&params)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp.data.into_iter().map(Into::into).collect())
    }

    /// Fetch a single CurseForge mod by numeric ID.
    pub async fn get_mod(&self, mod_id: &str) -> Result<Project> {
        let url = format!("{}/mods/{mod_id}", self.base_url);
        let resp: CfSingleModResponse = self
            .http
            .get(&url)
            .header("x-api-key", &self.api_key)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(resp.data.into())
    }

    /// Fetch downloadable files/versions for a CurseForge mod.
    pub async fn get_files(
        &self,
        mod_id: &str,
        mc_version: Option<&str>,
        loader: Option<ModLoader>,
    ) -> Result<Vec<ProjectVersion>> {
        let url = format!("{}/mods/{mod_id}/files", self.base_url);
        let mut params: Vec<(&str, String)> = vec![("pageSize", "25".to_string())];
        if let Some(mc) = mc_version {
            params.push(("gameVersion", mc.to_string()));
        }
        if let Some(l) = loader {
            params.push(("modLoaderType", Self::loader_id(l).to_string()));
        }

        let resp: CfFilesResponse = self
            .http
            .get(&url)
            .header("x-api-key", &self.api_key)
            .query(&params)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp.data.into_iter().map(Into::into).collect())
    }
}

/// Locate the bundled `packwiz` sidecar binary (or system `packwiz` on PATH).
pub fn find_packwiz_binary() -> Option<PathBuf> {
    let mut search_dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            search_dirs.push(dir.to_path_buf());
            if let Some(parent) = dir.parent() {
                search_dirs.push(parent.join("binaries"));
                if let Some(grand) = parent.parent() {
                    search_dirs.push(grand.join("src-tauri").join("binaries"));
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        search_dirs.push(cwd.join("src-tauri").join("binaries"));
        if let Some(parent) = cwd.parent() {
            search_dirs.push(parent.join("src-tauri").join("binaries"));
        }
    }

    for dir in search_dirs {
        for exact in ["packwiz.exe", "packwiz"] {
            let p = dir.join(exact);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let fname = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if fname.starts_with("packwiz-") {
                    #[cfg(target_os = "windows")]
                    if !fname.ends_with(".exe") {
                        continue;
                    }
                    #[cfg(target_os = "macos")]
                    if !fname.contains("apple-darwin") {
                        continue;
                    }
                    #[cfg(all(unix, not(target_os = "macos")))]
                    if !fname.contains("linux") {
                        continue;
                    }
                    return Some(p);
                }
            }
        }
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for exact in ["packwiz.exe", "packwiz"] {
                let p = dir.join(exact);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn slugify_query(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch == ' ' || ch == '-' || ch == '_') && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn run_packwiz_with_stdin(
    packwiz_bin: &Path,
    cwd: &Path,
    args: &[&str],
    stdin_payload: &[u8],
) -> Option<String> {
    let mut cmd = Command::new(packwiz_bin);
    cmd.current_dir(cwd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_payload);
    }
    let output = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

fn is_likely_modpack_summary(name: &str, summary: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let s = summary.to_ascii_lowercase();
    if n.ends_with(" modpack") || n.contains("[modpack]") || n.contains("(modpack)") {
        return true;
    }
    [
        "this modpack",
        "this is a modpack",
        "a modpack ",
        "my modpack",
        "mudpack",
        "modpack with",
        "modpack centered",
        "modpack blending",
        "modpack that",
        "modpack featuring",
        "modpack focused",
        "mod pack ",
        "standalone world file",
    ]
    .iter()
    .any(|needle| s.contains(needle))
}

fn split_name_and_summary(entry_body: &str) -> (String, String) {
    let trimmed = entry_body.trim().trim_start_matches('*').trim();
    if trimmed.ends_with(')') {
        let bytes = trimmed.as_bytes();
        let mut depth = 0i32;
        let mut open_idx = None;
        for i in (0..bytes.len()).rev() {
            match bytes[i] {
                b')' => depth += 1,
                b'(' => {
                    depth -= 1;
                    if depth == 0 {
                        open_idx = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(idx) = open_idx {
            if idx > 0 {
                let name = trimmed[..idx].trim().to_string();
                let summary = trimmed[idx + 1..trimmed.len() - 1].trim().to_string();
                if !name.is_empty() {
                    return (name, summary);
                }
            }
        }
    }
    (trimmed.to_string(), String::new())
}

/// Parse stdout of `"0\n" | packwiz curseforge add "<query> "` into CurseForge `Project` entries.
pub fn parse_packwiz_search_stdout(stdout: &str) -> Vec<Project> {
    let mut raw_items: Vec<String> = Vec::new();
    let mut in_list = false;

    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line == "0) Cancel" {
            in_list = true;
            continue;
        }
        if !in_list {
            continue;
        }
        if line.starts_with("Choose a number") || line.starts_with("Cancelled") {
            break;
        }
        if line.is_empty() {
            continue;
        }
        let is_numbered = line
            .split_once(") ")
            .is_some_and(|(num, _)| !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()));
        if is_numbered {
            if let Some((_, rest)) = line.split_once(") ") {
                raw_items.push(rest.to_string());
            }
        } else if let Some(last) = raw_items.last_mut() {
            last.push(' ');
            last.push_str(line);
        }
    }

    let mut projects = Vec::new();
    for item in raw_items {
        let (name, summary) = split_name_and_summary(&item);
        if name.is_empty() || is_likely_modpack_summary(&name, &summary) {
            continue;
        }
        let slug = slugify_query(&name);
        if slug.is_empty() {
            continue;
        }
        projects.push(Project {
            id: slug.clone(),
            slug: slug.clone(),
            name,
            summary,
            platform: Platform::CurseForge,
            downloads: 0,
            icon_url: None,
            url: format!("https://www.curseforge.com/minecraft/mc-mods/{slug}"),
            categories: Vec::new(),
            loaders: Vec::new(),
            license_id: None,
            allow_mod_distribution: None,
        });
    }
    projects
}

fn parse_pw_toml_project(pw_path: &Path) -> Option<Project> {
    let raw = std::fs::read_to_string(pw_path).ok()?;
    let val: toml::Value = toml::from_str(&raw).ok()?;
    let slug = pw_path
        .file_stem()
        .and_then(|s| s.to_str())?
        .trim_end_matches(".pw")
        .to_string();
    let name = val
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&slug)
        .to_string();
    let filename = val
        .get("filename")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let project_id = val
        .get("update")
        .and_then(|u| u.get("curseforge"))
        .and_then(|cf| cf.get("project-id"))
        .and_then(|v| v.as_integer())
        .map(|n| n.to_string())
        .unwrap_or_else(|| slug.clone());
    Some(Project {
        id: project_id,
        slug: slug.clone(),
        name: name.clone(),
        summary: if filename.is_empty() {
            format!("CurseForge mod ({name})")
        } else {
            format!("CurseForge release: {filename}")
        },
        platform: Platform::CurseForge,
        downloads: 0,
        icon_url: None,
        url: format!("https://www.curseforge.com/minecraft/mc-mods/{slug}"),
        categories: Vec::new(),
        loaders: Vec::new(),
        license_id: None,
        allow_mod_distribution: None,
    })
}

struct TempProbeDir(PathBuf);

impl TempProbeDir {
    fn create() -> Option<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "modpack_studio_pw_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&dir).ok()?;
        Some(Self(dir))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempProbeDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Search CurseForge mods via the bundled `packwiz` CLI (requires zero CurseForge API key).
pub fn packwiz_curseforge_search_blocking(
    query: &str,
    mc_version: Option<&str>,
    loader: Option<ModLoader>,
    limit: usize,
) -> Vec<Project> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Some(packwiz_bin) = find_packwiz_binary() else {
        return Vec::new();
    };
    let Some(tmp) = TempProbeDir::create() else {
        return Vec::new();
    };

    let mc = mc_version
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1.21.1");
    let loader_line = match loader.unwrap_or(ModLoader::NeoForge) {
        ModLoader::Fabric => "fabric = \"0.16.9\"",
        ModLoader::Quilt => "quilt = \"0.26.0\"",
        ModLoader::Forge => "forge = \"47.3.0\"",
        ModLoader::NeoForge => "neoforge = \"21.1.77\"",
    };

    let pack_toml = format!(
        "name = \"SearchProbe\"\npack-format = \"packwiz:1.1.0\"\n\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\n\n[versions]\nminecraft = \"{mc}\"\n{loader_line}\n"
    );
    if std::fs::write(tmp.path().join("pack.toml"), pack_toml).is_err() {
        return Vec::new();
    }
    let _ = std::fs::write(tmp.path().join("index.toml"), "hash-format = \"sha256\"\n");

    let mut results = Vec::new();

    // 1. Exact slug lookup (`packwiz curseforge add --category mc-mods <slug>`)
    let slug_probe = slugify_query(trimmed);
    if !slug_probe.is_empty() {
        let _ = run_packwiz_with_stdin(
            &packwiz_bin,
            tmp.path(),
            &["curseforge", "add", "--category", "mc-mods", &slug_probe],
            b"n\n",
        );
        if let Ok(rd) = std::fs::read_dir(tmp.path().join("mods")) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".pw.toml"))
                {
                    if let Some(proj) = parse_pw_toml_project(&p) {
                        results.push(proj);
                    }
                }
            }
        }
    }

    // 2. Keyword search (`packwiz curseforge add "<query> "` forces search mode even on single words)
    let search_arg = format!("{trimmed} ");
    if let Some(stdout) = run_packwiz_with_stdin(
        &packwiz_bin,
        tmp.path(),
        &["curseforge", "add", &search_arg],
        b"0\n",
    ) {
        results.extend(parse_packwiz_search_stdout(&stdout));
    }

    results.truncate(limit);
    results
}

fn strip_bracketed_suffixes(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut paren_depth = 0i32;
    let mut bracket_depth = 0i32;
    for ch in name.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' if paren_depth > 0 => paren_depth -= 1,
            '[' => bracket_depth += 1,
            ']' if bracket_depth > 0 => bracket_depth -= 1,
            _ if paren_depth == 0 && bracket_depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn normalize_dedup_key(raw: &str) -> String {
    let stripped = strip_bracketed_suffixes(raw).to_ascii_lowercase();
    let tokens: Vec<&str> = stripped
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    // Strip trailing loader/platform qualifiers so `create-fabric` matches `create`
    let mut end = tokens.len();
    while end > 1
        && matches!(
            tokens[end - 1],
            "forge" | "fabric" | "neoforge" | "quilt" | "mod"
        )
    {
        end -= 1;
    }

    tokens[..end].concat()
}

/// Merge Modrinth and CurseForge search results while culling cross-platform and intra-platform duplicates.
/// Keeps Modrinth as the primary record when a mod exists on both platforms (for direct CDN & version pinning),
/// preserving the higher download count across platforms, while appending CurseForge-exclusive mods cleanly.
pub fn deduplicate_projects(modrinth_hits: Vec<Project>, curseforge_hits: Vec<Project>) -> Vec<Project> {
    let mut out: Vec<Project> = Vec::new();
    let mut slug_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut name_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut seen_exact_ids: HashSet<(String, String)> = HashSet::new();

    for proj in modrinth_hits.into_iter().chain(curseforge_hits) {
        let exact_pair = (format!("{:?}", proj.platform), proj.id.to_ascii_lowercase());
        if !seen_exact_ids.insert(exact_pair) {
            continue;
        }

        let slug_key = normalize_dedup_key(&proj.slug);
        let name_key = normalize_dedup_key(&proj.name);

        let existing_idx = (!slug_key.is_empty())
            .then(|| slug_index.get(&slug_key).copied())
            .flatten()
            .or_else(|| {
                (name_key.len() >= 3)
                    .then(|| name_index.get(&name_key).copied())
                    .flatten()
            });

        if let Some(idx) = existing_idx {
            if proj.downloads > out[idx].downloads {
                out[idx].downloads = proj.downloads;
            }
            continue;
        }

        let idx = out.len();
        if !slug_key.is_empty() {
            slug_index.insert(slug_key, idx);
        }
        if name_key.len() >= 3 {
            name_index.insert(name_key, idx);
        }
        out.push(proj);
    }

    // Keep download-sorted entries at top while preserving relative relevance order for 0-download packwiz hits
    out.sort_by_key(|a| std::cmp::Reverse(a.downloads));
    out
}

/// Search Modrinth and CurseForge in parallel (using CurseForge API if key is set,
/// otherwise falling back to the bundled `packwiz` CLI), culling duplicates between platforms.
pub async fn unified_search(
    query: &str,
    mc_version: Option<&str>,
    loader: Option<ModLoader>,
    limit: usize,
) -> Result<Vec<Project>> {
    let mr = ModrinthClient::new();
    let cf = CurseForgeClient::from_env();
    let q_owned = query.to_string();
    let mc_owned = mc_version.map(ToString::to_string);

    let (mr_res, cf_res) = tokio::join!(
        mr.search(query, mc_version, loader, limit),
        async move {
            match cf {
                Some(client) => client
                    .search(&q_owned, mc_owned.as_deref(), loader, limit)
                    .await
                    .unwrap_or_default(),
                None => tokio::task::spawn_blocking(move || {
                    packwiz_curseforge_search_blocking(
                        &q_owned,
                        mc_owned.as_deref(),
                        loader,
                        limit,
                    )
                })
                .await
                .unwrap_or_default(),
            }
        }
    );

    let mr_hits = mr_res.unwrap_or_default();
    let merged = deduplicate_projects(mr_hits, cf_res);
    Ok(merged)
}

#[derive(Deserialize)]
struct CfSearchResponse {
    data: Vec<CfMod>,
}

#[derive(Deserialize)]
struct CfSingleModResponse {
    data: CfMod,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfMod {
    id: u64,
    slug: String,
    name: String,
    summary: String,
    download_count: u64,
    logo: Option<CfLogo>,
    links: Option<CfLinks>,
    #[serde(default)]
    categories: Vec<CfCategory>,
    #[serde(default)]
    allow_mod_distribution: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLogo {
    thumbnail_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLinks {
    website_url: Option<String>,
}

#[derive(Deserialize)]
struct CfCategory {
    name: String,
}

impl From<CfMod> for Project {
    fn from(m: CfMod) -> Self {
        let slug = m.slug.clone();
        Project {
            id: m.id.to_string(),
            slug: slug.clone(),
            name: m.name,
            summary: m.summary,
            platform: Platform::CurseForge,
            downloads: m.download_count,
            icon_url: m.logo.and_then(|l| l.thumbnail_url),
            url: m
                .links
                .and_then(|l| l.website_url)
                .unwrap_or_else(|| format!("https://www.curseforge.com/minecraft/mc-mods/{slug}")),
            categories: m.categories.into_iter().map(|c| c.name).collect(),
            loaders: Vec::new(),
            license_id: None,
            allow_mod_distribution: m.allow_mod_distribution,
        }
    }
}

#[derive(Deserialize)]
struct CfFilesResponse {
    data: Vec<CfFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFile {
    id: u64,
    mod_id: u64,
    display_name: String,
    file_name: String,
    file_length: u64,
    download_url: Option<String>,
    file_date: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    hashes: Vec<CfHash>,
    #[serde(default)]
    dependencies: Vec<CfDependency>,
}

#[derive(Deserialize)]
struct CfHash {
    value: String,
    algo: u8, // 1 = SHA1, 2 = MD5
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfDependency {
    mod_id: u64,
    relation_type: u8, // 3 = Required, 2 = Optional, 5 = Incompatible, 1 = Embedded
}

impl From<CfFile> for ProjectVersion {
    fn from(f: CfFile) -> Self {
        let sha1 = f
            .hashes
            .iter()
            .find(|h| h.algo == 1)
            .map(|h| h.value.clone());

        let files = match f.download_url {
            Some(url) => vec![ModFile {
                filename: f.file_name.clone(),
                url,
                size: f.file_length,
                sha1,
                sha512: None,
                primary: true,
            }],
            None => Vec::new(),
        };

        ProjectVersion {
            id: f.id.to_string(),
            project_id: f.mod_id.to_string(),
            version_number: f.display_name.clone(),
            name: f.display_name,
            mc_versions: f.game_versions,
            loaders: Vec::new(),
            files,
            dependencies: f
                .dependencies
                .into_iter()
                .map(|d| Dependency {
                    project_id: Some(d.mod_id.to_string()),
                    version_id: None,
                    kind: match d.relation_type {
                        3 => DependencyKind::Required,
                        2 => DependencyKind::Optional,
                        5 => DependencyKind::Incompatible,
                        _ => DependencyKind::Embedded,
                    },
                })
                .collect(),
            published: f.file_date,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_project(id: &str, slug: &str, name: &str, platform: Platform, downloads: u64) -> Project {
        Project {
            id: id.to_string(),
            slug: slug.to_string(),
            name: name.to_string(),
            summary: String::new(),
            platform,
            downloads,
            icon_url: None,
            url: String::new(),
            categories: Vec::new(),
            loaders: Vec::new(),
            license_id: None,
            allow_mod_distribution: None,
        }
    }

    #[test]
    fn parses_packwiz_search_stdout_with_nested_parens_and_filters_modpacks() {
        let stdout = r#"Searching CurseForge...
0) Cancel
1) *Cobblemon Universe (This Modpack has all of your Cobblemon needs.)
2) Metal Barrels (Like Iron Chests but it's barrels and better)
3) Condensed ink (Iron's Spells) (Condense the inks from Iron's Spells to save space)
4) PowerAddGridOn (Draws shapes on a CRT (Cathode Ray Tube) display.)
Choose a number:
Cancelled!
"#;
        let parsed = parse_packwiz_search_stdout(stdout);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].name, "Metal Barrels");
        assert_eq!(parsed[0].slug, "metal-barrels");
        assert_eq!(
            parsed[0].summary,
            "Like Iron Chests but it's barrels and better"
        );
        assert_eq!(parsed[1].name, "Condensed ink (Iron's Spells)");
        assert_eq!(
            parsed[1].summary,
            "Condense the inks from Iron's Spells to save space"
        );
        assert_eq!(parsed[2].name, "PowerAddGridOn");
        assert_eq!(
            parsed[2].summary,
            "Draws shapes on a CRT (Cathode Ray Tube) display."
        );
    }

    #[test]
    fn deduplicates_between_modrinth_and_curseforge_preserving_exclusives() {
        let mr = vec![
            sample_project("u6dRKJwZ", "jei", "Just Enough Items", Platform::Modrinth, 12_000_000),
            sample_project("EsAfCjCV", "appleskin", "AppleSkin", Platform::Modrinth, 8_000_000),
        ];
        let cf = vec![
            sample_project("238222", "jei", "Just Enough Items (JEI)", Platform::CurseForge, 90_000_000),
            sample_project("appleskin-forge", "appleskin-forge", "AppleSkin [NeoForge]", Platform::CurseForge, 0),
            sample_project("239286", "cyclic", "Cyclic", Platform::CurseForge, 0),
        ];

        let merged = deduplicate_projects(mr, cf);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].slug, "jei");
        assert_eq!(merged[0].platform, Platform::Modrinth);
        assert_eq!(merged[0].downloads, 90_000_000);
        assert_eq!(merged[1].slug, "appleskin");
        assert_eq!(merged[1].platform, Platform::Modrinth);
        assert_eq!(merged[2].slug, "cyclic");
        assert_eq!(merged[2].platform, Platform::CurseForge);
    }
}

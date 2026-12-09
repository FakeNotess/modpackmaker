use crate::error::Result;
use crate::model::{
    Dependency, DependencyKind, ModFile, ModLoader, Platform, Project, ProjectVersion,
};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;

const MODRINTH_API_BASE: &str = "https://api.modrinth.com/v2";
const USER_AGENT: &str = concat!("modpack-studio/", env!("CARGO_PKG_VERSION"));

/// Async client for the Modrinth v2 REST API.
#[derive(Clone)]
pub struct ModrinthClient {
    http: Client,
    base_url: String,
}

impl Default for ModrinthClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ModrinthClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .expect("failed to build reqwest client");
        Self {
            http,
            base_url: MODRINTH_API_BASE.to_string(),
        }
    }

    /// Search Modrinth mods with optional Minecraft version and loader filters.
    pub async fn search(
        &self,
        query: &str,
        mc_version: Option<&str>,
        loader: Option<ModLoader>,
        limit: usize,
    ) -> Result<Vec<Project>> {
        self.search_by_type(query, "mod", mc_version, loader, limit)
            .await
    }

    /// Search Modrinth projects of a given `project_type` (`mod`, `shader`, `resourcepack`, `datapack`).
    pub async fn search_by_type(
        &self,
        query: &str,
        project_type: &str,
        mc_version: Option<&str>,
        loader: Option<ModLoader>,
        limit: usize,
    ) -> Result<Vec<Project>> {
        let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{project_type}")]];
        if let Some(mc) = mc_version {
            if !mc.trim().is_empty() {
                facets.push(vec![format!("versions:{mc}")]);
            }
        }
        if project_type == "mod" {
            if let Some(l) = loader {
                facets.push(vec![format!("categories:{}", l.as_str())]);
            }
        }

        let facets_json = serde_json::to_string(&facets)?;
        let url = format!("{}/search", self.base_url);
        let resp: SearchResponse = self
            .http
            .get(&url)
            .query(&[
                ("query", query),
                ("facets", &facets_json),
                ("limit", &limit.clamp(1, 50).to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(resp
            .hits
            .into_iter()
            .map(|hit| Project {
                id: hit.project_id,
                slug: hit.slug.clone(),
                name: hit.title,
                summary: hit.description,
                platform: Platform::Modrinth,
                downloads: hit.downloads,
                icon_url: hit.icon_url,
                url: format!("https://modrinth.com/{project_type}/{}", hit.slug),
                categories: hit.categories,
                loaders: Vec::new(),
                license_id: hit.license,
                allow_mod_distribution: Some(true),
            })
            .collect())
    }

    /// Fetch full project metadata by Modrinth project ID or slug.
    pub async fn get_project(&self, id_or_slug: &str) -> Result<Project> {
        let url = format!("{}/project/{}", self.base_url, id_or_slug);
        let p: RawProject = self
            .http
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(Project {
            id: p.id,
            slug: p.slug.clone(),
            name: p.title,
            summary: p.description,
            platform: Platform::Modrinth,
            downloads: p.downloads,
            icon_url: p.icon_url,
            url: format!("https://modrinth.com/mod/{}", p.slug),
            categories: p.categories,
            loaders: p.loaders,
            license_id: p.license.map(|l| l.id),
            allow_mod_distribution: Some(true),
        })
    }

    /// Fetch versions for a project filtered by Minecraft version and loader.
    pub async fn get_versions(
        &self,
        id_or_slug: &str,
        mc_version: Option<&str>,
        loader: Option<ModLoader>,
    ) -> Result<Vec<ProjectVersion>> {
        let url = format!("{}/project/{}/version", self.base_url, id_or_slug);
        let mut req = self.http.get(&url);

        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(l) = loader {
            params.push(("loaders", serde_json::to_string(&[l.as_str()])?));
        }
        if let Some(mc) = mc_version {
            params.push(("game_versions", serde_json::to_string(&[mc])?));
        }
        if !params.is_empty() {
            req = req.query(&params);
        }

        let raw: Vec<RawVersion> = req.send().await?.error_for_status()?.json().await?;
        Ok(raw.into_iter().map(Into::into).collect())
    }

    /// Look up a Modrinth version by a `.jar` file's SHA-1 hash.
    pub async fn get_version_by_hash(&self, sha1: &str) -> Result<Option<ProjectVersion>> {
        let url = format!("{}/version_file/{}?algorithm=sha1", self.base_url, sha1);
        let resp = self.http.get(&url).send().await?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        let raw: RawVersion = resp.error_for_status()?.json().await?;
        Ok(Some(raw.into()))
    }

    /// Bulk-lookup Modrinth versions by SHA-1 hashes (`POST /v2/version_files`).
    pub async fn get_versions_by_hashes(
        &self,
        sha1_hashes: &[String],
    ) -> Result<HashMap<String, ProjectVersion>> {
        if sha1_hashes.is_empty() {
            return Ok(HashMap::new());
        }
        let url = format!("{}/version_files", self.base_url);
        let body = serde_json::json!({
            "hashes": sha1_hashes,
            "algorithm": "sha1"
        });
        let raw: HashMap<String, RawVersion> = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(raw.into_iter().map(|(k, v)| (k, v.into())).collect())
    }

    /// Bulk-fetch Modrinth projects by IDs (`GET /v2/projects?ids=[...]`).
    pub async fn get_projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/projects", self.base_url);
        let ids_json = serde_json::to_string(ids)?;
        let raw: Vec<RawProject> = self
            .http
            .get(&url)
            .query(&[("ids", &ids_json)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(raw
            .into_iter()
            .map(|p| Project {
                id: p.id,
                slug: p.slug.clone(),
                name: p.title,
                summary: p.description,
                platform: Platform::Modrinth,
                downloads: p.downloads,
                icon_url: p.icon_url,
                url: format!("https://modrinth.com/mod/{}", p.slug),
                categories: p.categories,
                loaders: p.loaders,
                license_id: p.license.map(|l| l.id),
                allow_mod_distribution: Some(true),
            })
            .collect())
    }
}

#[derive(Deserialize)]
struct SearchResponse {
    hits: Vec<SearchHit>,
}

#[derive(Deserialize)]
struct SearchHit {
    project_id: String,
    slug: String,
    title: String,
    description: String,
    downloads: u64,
    icon_url: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    license: Option<String>,
}

#[derive(Deserialize)]
struct RawLicense {
    id: String,
}

#[derive(Deserialize)]
struct RawProject {
    id: String,
    slug: String,
    title: String,
    description: String,
    downloads: u64,
    icon_url: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    license: Option<RawLicense>,
}

#[derive(Deserialize)]
struct RawVersion {
    id: String,
    project_id: String,
    version_number: String,
    name: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    files: Vec<RawFile>,
    #[serde(default)]
    dependencies: Vec<RawDependency>,
    date_published: String,
}

#[derive(Deserialize)]
struct RawFile {
    filename: String,
    url: String,
    size: u64,
    #[serde(default)]
    hashes: HashMap<String, String>,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
struct RawDependency {
    project_id: Option<String>,
    version_id: Option<String>,
    dependency_type: String,
}

impl From<RawVersion> for ProjectVersion {
    fn from(v: RawVersion) -> Self {
        ProjectVersion {
            id: v.id,
            project_id: v.project_id,
            version_number: v.version_number,
            name: v.name,
            mc_versions: v.game_versions,
            loaders: v.loaders,
            files: v
                .files
                .into_iter()
                .map(|f| ModFile {
                    filename: f.filename,
                    url: f.url,
                    size: f.size,
                    sha1: f.hashes.get("sha1").cloned(),
                    sha512: f.hashes.get("sha512").cloned(),
                    primary: f.primary,
                })
                .collect(),
            dependencies: v
                .dependencies
                .into_iter()
                .map(|d| Dependency {
                    project_id: d.project_id,
                    version_id: d.version_id,
                    kind: match d.dependency_type.as_str() {
                        "required" => DependencyKind::Required,
                        "optional" => DependencyKind::Optional,
                        "incompatible" => DependencyKind::Incompatible,
                        _ => DependencyKind::Embedded,
                    },
                })
                .collect(),
            published: v.date_published,
        }
    }
}

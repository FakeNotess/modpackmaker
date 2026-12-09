use crate::error::{CoreError, Result};
use crate::model::{
    Dependency, DependencyKind, ModFile, ModLoader, Platform, Project, ProjectVersion,
};
use crate::modrinth::ModrinthClient;
use reqwest::Client;
use serde::Deserialize;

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
                "CurseForge API key is empty. Set CURSEFORGE_API_KEY to enable CurseForge search."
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

/// Search Modrinth and (if `CURSEFORGE_API_KEY` is configured) CurseForge in parallel,
/// returning a merged list sorted by downloads.
pub async fn unified_search(
    query: &str,
    mc_version: Option<&str>,
    loader: Option<ModLoader>,
    limit: usize,
) -> Result<Vec<Project>> {
    let mr = ModrinthClient::new();
    let cf = CurseForgeClient::from_env();

    let (mr_res, cf_res) = tokio::join!(
        mr.search(query, mc_version, loader, limit),
        async {
            match &cf {
                Some(client) => client.search(query, mc_version, loader, limit).await.ok(),
                None => None,
            }
        }
    );

    let mut combined = mr_res?;
    if let Some(cf_hits) = cf_res {
        combined.extend(cf_hits);
    }
    combined.sort_by_key(|a| std::cmp::Reverse(a.downloads));
    Ok(combined)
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

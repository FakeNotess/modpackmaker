use thiserror::Error;

/// Unified error type for `modpack-core`.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("HTTP request error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("TOML parse error: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Manifest not found in {0} (run `modpack init` first)")]
    ManifestNotFound(String),

    #[error("No compatible version found for `{mod_id}` (MC {mc_version}, loader {loader})")]
    NoCompatibleVersion {
        mod_id: String,
        mc_version: String,
        loader: String,
    },

    #[error("Hash mismatch for `{filename}`: expected {expected}, got {actual}")]
    HashMismatch {
        filename: String,
        expected: String,
        actual: String,
    },

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

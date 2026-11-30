use crate::error::{CoreError, Result};
use crate::workspace::{read_workspace_file, write_workspace_file};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Auto-detected value type for a config setting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum ConfigValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    List(Vec<String>),
}

/// Single editable setting extracted from a config file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigEntry {
    pub path: String,
    pub section: String,
    pub key: String,
    pub value: ConfigValue,
    pub comment: Option<String>,
}

/// Metadata for a discovered config file in a modpack workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigFileInfo {
    pub relative_path: String,
    pub name: String,
    pub format: String,
}

/// Parsed structured representation of a config file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedConfig {
    pub relative_path: String,
    pub format: String,
    pub entries: Vec<ConfigEntry>,
    pub raw_content: String,
}

/// List editable config files in `config/`, `defaultconfigs/`, `serverconfig/`, and root `options.txt`.
pub fn list_config_files(workspace_dir: &Path) -> Result<Vec<ConfigFileInfo>> {
    let mut files = Vec::new();

    if workspace_dir.join("options.txt").is_file() {
        files.push(ConfigFileInfo {
            relative_path: "options.txt".to_string(),
            name: "options.txt".to_string(),
            format: "properties".to_string(),
        });
    }

    for folder in ["config", "defaultconfigs", "serverconfig"] {
        let dir = workspace_dir.join(folder);
        if dir.is_dir() {
            collect_configs(workspace_dir, &dir, &mut files)?;
        }
    }

    files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(files)
}

fn collect_configs(root: &Path, dir: &Path, out: &mut Vec<ConfigFileInfo>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_configs(root, &path, out)?;
        } else if path.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            let format = detect_format(&name);
            if format == "unknown" {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(ConfigFileInfo {
                relative_path: rel,
                name,
                format: format.to_string(),
            });
        }
    }
    Ok(())
}

fn detect_format(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".toml") {
        "toml"
    } else if lower.ends_with(".json") || lower.ends_with(".json5") {
        "json"
    } else if lower.ends_with(".properties") || lower.ends_with(".cfg") || lower == "options.txt" {
        "properties"
    } else if lower.ends_with(".txt") || lower.ends_with(".ini") || lower.ends_with(".yaml") || lower.ends_with(".yml") {
        "raw"
    } else {
        "unknown"
    }
}

/// Parse a workspace config file into structured auto-typed entries.
pub fn parse_config_file(workspace_dir: &Path, relative_path: &str) -> Result<ParsedConfig> {
    let raw = read_workspace_file(workspace_dir, relative_path)?;
    let filename = Path::new(relative_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let format = detect_format(&filename);

    let (resolved_format, entries) = match format {
        "toml" => match parse_toml_entries(&raw) {
            Ok(e) => ("toml", e),
            Err(_) => ("raw", Vec::new()),
        },
        "json" => match parse_json_entries(&raw) {
            Ok(e) => ("json", e),
            Err(_) => ("raw", Vec::new()),
        },
        "properties" => ("properties", parse_properties_entries(&raw, filename == "options.txt")),
        _ => ("raw", Vec::new()),
    };

    Ok(ParsedConfig {
        relative_path: relative_path.to_string(),
        format: resolved_format.to_string(),
        entries,
        raw_content: raw,
    })
}

/// Apply structured entry edits back to a workspace config file.
pub fn save_config_entries(
    workspace_dir: &Path,
    relative_path: &str,
    entries: &[ConfigEntry],
) -> Result<()> {
    let raw = read_workspace_file(workspace_dir, relative_path)?;
    let filename = Path::new(relative_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let format = detect_format(&filename);

    let updated = match format {
        "toml" => apply_toml_edits(&raw, entries)?,
        "json" => apply_json_edits(&raw, entries)?,
        "properties" => apply_properties_edits(&raw, entries, filename == "options.txt"),
        _ => {
            return Err(CoreError::Other(
                "Structured save is not supported for raw files; use Raw mode.".to_string(),
            ))
        }
    };

    write_workspace_file(workspace_dir, relative_path, &updated)
}

fn parse_toml_entries(raw: &str) -> std::result::Result<Vec<ConfigEntry>, toml::de::Error> {
    let val: toml::Value = toml::from_str(raw)?;
    let comments = extract_toml_comments(raw);
    let mut out = Vec::new();
    flatten_toml(&val, "", &comments, &mut out);
    Ok(out)
}

fn extract_toml_comments(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut section = String::new();
    let mut pending_comments: Vec<String> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            pending_comments.clear();
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            pending_comments.push(comment.trim().to_string());
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_string();
            pending_comments.clear();
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            let key = k.trim().trim_matches('"');
            let path = if section.is_empty() {
                key.to_string()
            } else {
                format!("{section}.{key}")
            };
            if !pending_comments.is_empty() {
                map.insert(path, pending_comments.join(" "));
                pending_comments.clear();
            }
        } else {
            pending_comments.clear();
        }
    }
    map
}

fn flatten_toml(
    val: &toml::Value,
    prefix: &str,
    comments: &HashMap<String, String>,
    out: &mut Vec<ConfigEntry>,
) {
    if let toml::Value::Table(table) = val {
        for (k, v) in table {
            let path = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            match v {
                toml::Value::Table(_) => flatten_toml(v, &path, comments, out),
                _ => {
                    if let Some(cv) = toml_to_config_value(v) {
                        out.push(ConfigEntry {
                            path: path.clone(),
                            section: prefix.to_string(),
                            key: k.clone(),
                            value: cv,
                            comment: comments.get(&path).cloned(),
                        });
                    }
                }
            }
        }
    }
}

fn toml_to_config_value(v: &toml::Value) -> Option<ConfigValue> {
    match v {
        toml::Value::Boolean(b) => Some(ConfigValue::Bool(*b)),
        toml::Value::Integer(i) => Some(ConfigValue::Int(*i)),
        toml::Value::Float(f) => Some(ConfigValue::Float(*f)),
        toml::Value::String(s) => Some(ConfigValue::String(s.clone())),
        toml::Value::Array(arr) => Some(ConfigValue::List(
            arr.iter()
                .map(|item| match item {
                    toml::Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .collect(),
        )),
        _ => None,
    }
}

fn config_value_to_toml(v: &ConfigValue) -> toml::Value {
    match v {
        ConfigValue::Bool(b) => toml::Value::Boolean(*b),
        ConfigValue::Int(i) => toml::Value::Integer(*i),
        ConfigValue::Float(f) => toml::Value::Float(*f),
        ConfigValue::String(s) => toml::Value::String(s.clone()),
        ConfigValue::List(items) => {
            toml::Value::Array(items.iter().cloned().map(toml::Value::String).collect())
        }
    }
}

fn apply_toml_edits(raw: &str, entries: &[ConfigEntry]) -> Result<String> {
    let mut root: toml::Value = toml::from_str(raw)?;
    for entry in entries {
        let parts: Vec<&str> = entry.path.split('.').collect();
        set_toml_path(&mut root, &parts, config_value_to_toml(&entry.value));
    }
    Ok(toml::to_string_pretty(&root)?)
}

fn set_toml_path(node: &mut toml::Value, parts: &[&str], value: toml::Value) {
    if parts.is_empty() {
        return;
    }
    if let toml::Value::Table(map) = node {
        if parts.len() == 1 {
            map.insert(parts[0].to_string(), value);
        } else if let Some(child) = map.get_mut(parts[0]) {
            set_toml_path(child, &parts[1..], value);
        }
    }
}

fn strip_json_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_string = false;
    let mut escape = false;
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if in_string {
            out.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
            i += 1;
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn parse_json_entries(raw: &str) -> std::result::Result<Vec<ConfigEntry>, serde_json::Error> {
    let cleaned = strip_json_comments(raw);
    let val: serde_json::Value = serde_json::from_str(&cleaned)?;
    let mut out = Vec::new();
    flatten_json(&val, "", &mut out);
    Ok(out)
}

fn flatten_json(val: &serde_json::Value, prefix: &str, out: &mut Vec<ConfigEntry>) {
    if let serde_json::Value::Object(map) = val {
        for (k, v) in map {
            let path = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            match v {
                serde_json::Value::Object(_) => flatten_json(v, &path, out),
                _ => {
                    if let Some(cv) = json_to_config_value(v) {
                        out.push(ConfigEntry {
                            path,
                            section: prefix.to_string(),
                            key: k.clone(),
                            value: cv,
                            comment: None,
                        });
                    }
                }
            }
        }
    }
}

fn json_to_config_value(v: &serde_json::Value) -> Option<ConfigValue> {
    match v {
        serde_json::Value::Bool(b) => Some(ConfigValue::Bool(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(ConfigValue::Int(i))
            } else {
                n.as_f64().map(ConfigValue::Float)
            }
        }
        serde_json::Value::String(s) => Some(ConfigValue::String(s.clone())),
        serde_json::Value::Array(arr) => Some(ConfigValue::List(
            arr.iter()
                .map(|item| match item {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .collect(),
        )),
        _ => None,
    }
}

fn config_value_to_json(v: &ConfigValue) -> serde_json::Value {
    match v {
        ConfigValue::Bool(b) => serde_json::Value::Bool(*b),
        ConfigValue::Int(i) => serde_json::Value::from(*i),
        ConfigValue::Float(f) => serde_json::Value::from(*f),
        ConfigValue::String(s) => serde_json::Value::String(s.clone()),
        ConfigValue::List(items) => {
            serde_json::Value::Array(items.iter().cloned().map(serde_json::Value::String).collect())
        }
    }
}

fn apply_json_edits(raw: &str, entries: &[ConfigEntry]) -> Result<String> {
    let cleaned = strip_json_comments(raw);
    let mut root: serde_json::Value = serde_json::from_str(&cleaned)?;
    for entry in entries {
        let parts: Vec<&str> = entry.path.split('.').collect();
        set_json_path(&mut root, &parts, config_value_to_json(&entry.value));
    }
    Ok(serde_json::to_string_pretty(&root)?)
}

fn set_json_path(node: &mut serde_json::Value, parts: &[&str], value: serde_json::Value) {
    if parts.is_empty() {
        return;
    }
    if let serde_json::Value::Object(map) = node {
        if parts.len() == 1 {
            map.insert(parts[0].to_string(), value);
        } else if let Some(child) = map.get_mut(parts[0]) {
            set_json_path(child, &parts[1..], value);
        }
    }
}

fn infer_scalar(raw: &str) -> ConfigValue {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        return ConfigValue::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return ConfigValue::Bool(false);
    }
    if let Ok(i) = trimmed.parse::<i64>() {
        return ConfigValue::Int(i);
    }
    if let Ok(f) = trimmed.parse::<f64>() {
        return ConfigValue::Float(f);
    }
    ConfigValue::String(trimmed.to_string())
}

fn format_scalar(v: &ConfigValue) -> String {
    match v {
        ConfigValue::Bool(b) => b.to_string(),
        ConfigValue::Int(i) => i.to_string(),
        ConfigValue::Float(f) => f.to_string(),
        ConfigValue::String(s) => s.clone(),
        ConfigValue::List(items) => items.join(","),
    }
}

fn parse_properties_entries(raw: &str, colon_sep: bool) -> Vec<ConfigEntry> {
    let sep = if colon_sep { ':' } else { '=' };
    let mut out = Vec::new();
    let mut pending_comments: Vec<String> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            pending_comments.clear();
            continue;
        }
        if let Some(c) = trimmed.strip_prefix('#').or_else(|| trimmed.strip_prefix("//")) {
            pending_comments.push(c.trim().to_string());
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(sep) {
            let key = k.trim().to_string();
            let comment = if pending_comments.is_empty() {
                None
            } else {
                let joined = pending_comments.join(" ");
                pending_comments.clear();
                Some(joined)
            };
            out.push(ConfigEntry {
                path: key.clone(),
                section: String::new(),
                key,
                value: infer_scalar(v),
                comment,
            });
        } else {
            pending_comments.clear();
        }
    }
    out
}

fn apply_properties_edits(raw: &str, entries: &[ConfigEntry], colon_sep: bool) -> String {
    let sep = if colon_sep { ':' } else { '=' };
    let map: HashMap<&str, &ConfigValue> = entries
        .iter()
        .map(|e| (e.key.as_str(), &e.value))
        .collect();

    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') && !trimmed.starts_with("//") {
            if let Some((k, _)) = trimmed.split_once(sep) {
                let key = k.trim();
                if let Some(new_val) = map.get(key) {
                    lines.push(format!("{key}{sep}{}", format_scalar(new_val)));
                    continue;
                }
            }
        }
        lines.push(line.to_string());
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_and_saves_toml_and_properties() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        std::fs::write(
            dir.path().join("config/demo.toml"),
            "[general]\n# Enable fancy particles\nparticles = true\nmaxCount = 42\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("options.txt"), "renderDistance:12\nfullscreen:false\n")
            .unwrap();

        let files = list_config_files(dir.path()).unwrap();
        assert_eq!(files.len(), 2);

        let mut parsed = parse_config_file(dir.path(), "config/demo.toml").unwrap();
        assert_eq!(parsed.entries.len(), 2);
        let particles = parsed
            .entries
            .iter_mut()
            .find(|e| e.key == "particles")
            .unwrap();
        assert_eq!(particles.value, ConfigValue::Bool(true));
        assert_eq!(
            particles.comment.as_deref(),
            Some("Enable fancy particles")
        );

        particles.value = ConfigValue::Bool(false);
        save_config_entries(dir.path(), "config/demo.toml", &parsed.entries).unwrap();
        let reloaded = parse_config_file(dir.path(), "config/demo.toml").unwrap();
        let reloaded_particles = reloaded
            .entries
            .iter()
            .find(|e| e.key == "particles")
            .unwrap();
        assert_eq!(reloaded_particles.value, ConfigValue::Bool(false));

        let mut opts = parse_config_file(dir.path(), "options.txt").unwrap();
        assert_eq!(opts.entries[0].value, ConfigValue::Int(12));
        opts.entries[0].value = ConfigValue::Int(16);
        save_config_entries(dir.path(), "options.txt", &opts.entries).unwrap();
        let opts_raw = read_workspace_file(dir.path(), "options.txt").unwrap();
        assert!(opts_raw.contains("renderDistance:16"));
    }
}

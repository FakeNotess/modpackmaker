use crate::error::{CoreError, Result};
use crate::snapshot::create_snapshot;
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

/// Optional numeric range / enum constraints extracted from inline/header comments.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConfigConstraints {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_values: Vec<String>,
}

/// Single editable setting extracted from a config file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigEntry {
    pub path: String,
    pub section: String,
    pub key: String,
    pub value: ConfigValue,
    pub comment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<ConfigConstraints>,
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

/// Extract numeric min/max (`Range: a ~ b`, `Range: > a`, `Range: < b`) and enum
/// (`Allowed Values: A, B, C`) constraints from a config comment string.
pub fn parse_constraints_from_comment(comment: &str) -> Option<ConfigConstraints> {
    let mut constraints = ConfigConstraints::default();
    let mut found = false;

    let lower = comment.to_ascii_lowercase();
    if let Some(idx) = lower.find("range:") {
        let rest = comment[idx + 6..].trim();
        let segment = rest.split([';', '\n']).next().unwrap_or(rest).trim();
        if let Some((a, b)) = segment.split_once('~') {
            if let Ok(min_v) = a.trim().parse::<f64>() {
                constraints.min = Some(min_v);
                found = true;
            }
            let max_token = b.split_whitespace().next().unwrap_or("");
            if let Ok(max_v) = max_token.trim_end_matches([',', '.']).parse::<f64>() {
                constraints.max = Some(max_v);
                found = true;
            }
        } else if let Some(after) = segment.strip_prefix(">=").or_else(|| segment.strip_prefix('>')) {
            let tok = after.split_whitespace().next().unwrap_or("");
            if let Ok(min_v) = tok.parse::<f64>() {
                constraints.min = Some(min_v);
                found = true;
            }
        } else if let Some(after) = segment.strip_prefix("<=").or_else(|| segment.strip_prefix('<')) {
            let tok = after.split_whitespace().next().unwrap_or("");
            if let Ok(max_v) = tok.parse::<f64>() {
                constraints.max = Some(max_v);
                found = true;
            }
        }
    }

    if let Some(idx) = lower.find("allowed values:") {
        let rest = comment[idx + 15..].trim();
        let segment = rest.split([';', '\n', '#']).next().unwrap_or(rest).trim();
        let vals: Vec<String> = segment
            .split(',')
            .map(|s| s.trim().trim_matches(['"', '\'', '[', ']']).to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !vals.is_empty() {
            constraints.allowed_values = vals;
            found = true;
        }
    }

    if found {
        Some(constraints)
    } else {
        None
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

/// Apply structured entry edits back to a workspace config file, preserving original comments
/// and key ordering, and creating a pre-edit snapshot prior to writing.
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
        "toml" => apply_toml_edits_preserving(&raw, entries)?,
        "json" => apply_json_edits_preserving(&raw, entries)?,
        "properties" => apply_properties_edits(&raw, entries, filename == "options.txt"),
        _ => {
            return Err(CoreError::Other(
                "Structured save is not supported for raw files; use Raw mode.".to_string(),
            ))
        }
    };

    if updated != raw {
        let _ = create_snapshot(workspace_dir, &format!("pre_config_{filename}"));
    }

    write_workspace_file(workspace_dir, relative_path, &updated)
}

/// Patch a single typed key in a config file (used by MCP `config_patch` and automation),
/// creating a pre-edit snapshot prior to writing.
pub fn patch_config_key(
    workspace_dir: &Path,
    relative_path: &str,
    key_path: &str,
    new_value: ConfigValue,
) -> Result<ConfigEntry> {
    let mut parsed = parse_config_file(workspace_dir, relative_path)?;
    if let Some(existing) = parsed.entries.iter_mut().find(|e| e.path == key_path) {
        existing.value = new_value;
        let updated_entry = existing.clone();
        save_config_entries(workspace_dir, relative_path, &parsed.entries)?;
        Ok(updated_entry)
    } else {
        Err(CoreError::Other(format!(
            "Key `{key_path}` not found in `{relative_path}`"
        )))
    }
}

fn parse_toml_entries(raw: &str) -> std::result::Result<Vec<ConfigEntry>, toml::de::Error> {
    let val: toml::Value = toml::from_str(raw)?;
    let comments = extract_toml_comments(raw);
    let mut out = Vec::new();
    flatten_toml(&val, "", &comments, &mut out);
    Ok(out)
}

fn extract_inline_comment(line: &str, marker: &str) -> Option<String> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    let bytes = line.as_bytes();
    let m_bytes = marker.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if escape {
            escape = false;
            i += 1;
            continue;
        }
        if (in_single || in_double) && c == '\\' {
            escape = true;
            i += 1;
            continue;
        }
        if !in_single && c == '"' {
            in_double = !in_double;
        } else if !in_double && c == '\'' {
            in_single = !in_single;
        } else if !in_single && !in_double && bytes[i..].starts_with(m_bytes) {
            return Some(line[i + m_bytes.len()..].trim().to_string());
        }
        i += 1;
    }
    None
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
        if let Some((k, rhs)) = trimmed.split_once('=') {
            let key = k.trim().trim_matches('"');
            let path = if section.is_empty() {
                key.to_string()
            } else {
                format!("{section}.{key}")
            };
            if let Some(inline) = extract_inline_comment(rhs, "#") {
                if !inline.is_empty() {
                    pending_comments.push(inline);
                }
            }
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
                        let comment = comments.get(&path).cloned();
                        let constraints = comment
                            .as_deref()
                            .and_then(parse_constraints_from_comment);
                        out.push(ConfigEntry {
                            path: path.clone(),
                            section: prefix.to_string(),
                            key: k.clone(),
                            value: cv,
                            comment,
                            constraints,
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

fn format_toml_value(v: &ConfigValue) -> String {
    match v {
        ConfigValue::Bool(b) => b.to_string(),
        ConfigValue::Int(i) => i.to_string(),
        ConfigValue::Float(f) => {
            let s = f.to_string();
            if s.contains('.') || s.contains('e') || s.contains('E') {
                s
            } else {
                format!("{s}.0")
            }
        }
        ConfigValue::String(s) => serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\"")),
        ConfigValue::List(items) => {
            let formatted: Vec<String> = items
                .iter()
                .map(|s| serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\"")))
                .collect();
            format!("[{}]", formatted.join(", "))
        }
    }
}

/// Surgical line-preserving TOML updater that keeps original comments, blank lines,
/// inline `#` comments, and key ordering intact.
fn apply_toml_edits_preserving(raw: &str, entries: &[ConfigEntry]) -> Result<String> {
    // Validate input is valid TOML first
    let _: toml::Value = toml::from_str(raw)?;
    let map: HashMap<&str, &ConfigValue> = entries
        .iter()
        .map(|e| (e.path.as_str(), &e.value))
        .collect();

    let mut out_lines: Vec<String> = Vec::new();
    let mut section = String::new();
    let lines: Vec<&str> = raw.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') && !trimmed.starts_with("[[") {
            section = trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_string();
            out_lines.push(line.to_string());
            i += 1;
            continue;
        }
        if !trimmed.starts_with('#') && !trimmed.is_empty() {
            if let Some(eq_pos) = line.find('=') {
                let lhs = &line[..eq_pos];
                let rhs = &line[eq_pos + 1..];
                let key = lhs.trim().trim_matches('"');
                let path = if section.is_empty() {
                    key.to_string()
                } else {
                    format!("{section}.{key}")
                };
                if let Some(new_val) = map.get(path.as_str()) {
                    // Handle multi-line array values by consuming lines until closing `]`
                    let rhs_trimmed = rhs.trim();
                    let mut inline_comment = extract_inline_comment(rhs, "#");
                    if rhs_trimmed.starts_with('[') && !rhs_trimmed.contains(']') {
                        i += 1;
                        while i < lines.len() {
                            if lines[i].contains(']') {
                                inline_comment = extract_inline_comment(lines[i], "#");
                                break;
                            }
                            i += 1;
                        }
                    }
                    let formatted = format_toml_value(new_val);
                    let suffix = match inline_comment {
                        Some(c) if !c.is_empty() => format!(" # {c}"),
                        _ => String::new(),
                    };
                    out_lines.push(format!("{}= {}{}", lhs, formatted, suffix));
                    i += 1;
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
        i += 1;
    }

    let mut result = out_lines.join("\n");
    if raw.ends_with('\n') {
        result.push('\n');
    }
    Ok(result)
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
    // Also strip trailing commas before `}` or `]` for JSON5 compatibility
    let mut clean = String::with_capacity(out.len());
    let out_chars: Vec<char> = out.chars().collect();
    let mut j = 0;
    in_string = false;
    escape = false;
    while j < out_chars.len() {
        let c = out_chars[j];
        if in_string {
            clean.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_string = false;
            }
            j += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            clean.push(c);
            j += 1;
        } else if c == ',' {
            let mut k = j + 1;
            while k < out_chars.len() && out_chars[k].is_whitespace() {
                k += 1;
            }
            if k < out_chars.len() && (out_chars[k] == '}' || out_chars[k] == ']') {
                j += 1;
            } else {
                clean.push(c);
                j += 1;
            }
        } else {
            clean.push(c);
            j += 1;
        }
    }
    clean
}

fn extract_json_comments(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut pending: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            pending.clear();
            continue;
        }
        if let Some(c) = trimmed.strip_prefix("//") {
            pending.push(c.trim().to_string());
            continue;
        }
        if let Some((k, rhs)) = trimmed.split_once(':') {
            let key = k.trim().trim_matches(['"', '\'']);
            if let Some(inline) = extract_inline_comment(rhs, "//") {
                if !inline.is_empty() {
                    pending.push(inline);
                }
            }
            if !key.is_empty() && !pending.is_empty() {
                map.insert(key.to_string(), pending.join(" "));
                pending.clear();
            }
        } else {
            pending.clear();
        }
    }
    map
}

fn parse_json_entries(raw: &str) -> std::result::Result<Vec<ConfigEntry>, serde_json::Error> {
    let cleaned = strip_json_comments(raw);
    let val: serde_json::Value = serde_json::from_str(&cleaned)?;
    let comments = extract_json_comments(raw);
    let mut out = Vec::new();
    flatten_json(&val, "", &comments, &mut out);
    Ok(out)
}

fn flatten_json(
    val: &serde_json::Value,
    prefix: &str,
    comments: &HashMap<String, String>,
    out: &mut Vec<ConfigEntry>,
) {
    if let serde_json::Value::Object(map) = val {
        for (k, v) in map {
            let path = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            match v {
                serde_json::Value::Object(_) => flatten_json(v, &path, comments, out),
                _ => {
                    if let Some(cv) = json_to_config_value(v) {
                        let comment = comments
                            .get(&path)
                            .or_else(|| comments.get(k))
                            .cloned();
                        let constraints = comment
                            .as_deref()
                            .and_then(parse_constraints_from_comment);
                        out.push(ConfigEntry {
                            path,
                            section: prefix.to_string(),
                            key: k.clone(),
                            value: cv,
                            comment,
                            constraints,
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

/// Preserves JSON5 `//` comments and key ordering when editing scalar fields,
/// falling back to `serde_json::to_string_pretty` only when a file has no comments.
fn apply_json_edits_preserving(raw: &str, entries: &[ConfigEntry]) -> Result<String> {
    let has_comments = raw.contains("//") || raw.contains("/*");
    if !has_comments {
        let mut root: serde_json::Value = serde_json::from_str(raw)?;
        for entry in entries {
            let parts: Vec<&str> = entry.path.split('.').collect();
            set_json_path(&mut root, &parts, config_value_to_json(&entry.value));
        }
        return Ok(serde_json::to_string_pretty(&root)?);
    }

    let key_map: HashMap<&str, &ConfigValue> = entries
        .iter()
        .map(|e| (e.key.as_str(), &e.value))
        .collect();
    let mut out_lines = Vec::new();
    let lines: Vec<&str> = raw.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if !trimmed.starts_with("//") && !trimmed.starts_with("/*") {
            if let Some(colon) = line.find(':') {
                let lhs = &line[..colon];
                let rhs = &line[colon + 1..];
                let key = lhs.trim().trim_matches(['"', '\'']);
                if let Some(new_val) = key_map.get(key) {
                    let rhs_trimmed = rhs.trim();
                    let mut trailing_comma = rhs_trimmed.trim_end_matches(|c: char| c.is_whitespace()).contains(',');
                    let mut inline_comment = extract_inline_comment(rhs, "//");
                    if rhs_trimmed.starts_with('[') && !rhs_trimmed.contains(']') {
                        i += 1;
                        while i < lines.len() {
                            if lines[i].contains(']') {
                                trailing_comma = lines[i].contains("],");
                                inline_comment = extract_inline_comment(lines[i], "//");
                                break;
                            }
                            i += 1;
                        }
                    } else if let Some(no_comment) = rhs_trimmed.split("//").next() {
                        trailing_comma = no_comment.trim().ends_with(',');
                    }
                    let formatted = serde_json::to_string(&config_value_to_json(new_val))?;
                    let comma = if trailing_comma { "," } else { "" };
                    let suffix = match inline_comment {
                        Some(c) if !c.is_empty() => format!(" // {c}"),
                        _ => String::new(),
                    };
                    out_lines.push(format!("{lhs}: {formatted}{comma}{suffix}"));
                    i += 1;
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
        i += 1;
    }

    let mut result = out_lines.join("\n");
    if raw.ends_with('\n') {
        result.push('\n');
    }
    Ok(result)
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
            let (val_part, inline) = if let Some((vp, c)) = v.split_once('#') {
                (vp, Some(c.trim().to_string()))
            } else {
                (v, None)
            };
            if let Some(ic) = inline {
                if !ic.is_empty() {
                    pending_comments.push(ic);
                }
            }
            let comment = if pending_comments.is_empty() {
                None
            } else {
                let joined = pending_comments.join(" ");
                pending_comments.clear();
                Some(joined)
            };
            let constraints = comment
                .as_deref()
                .and_then(parse_constraints_from_comment);
            out.push(ConfigEntry {
                path: key.clone(),
                section: String::new(),
                key,
                value: infer_scalar(val_part),
                comment,
                constraints,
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
            if let Some((k, v)) = trimmed.split_once(sep) {
                let key = k.trim();
                if let Some(new_val) = map.get(key) {
                    let suffix = v
                        .split_once('#')
                        .map(|(_, c)| format!(" # {}", c.trim()))
                        .unwrap_or_default();
                    lines.push(format!("{key}{sep}{}{suffix}", format_scalar(new_val)));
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
    use crate::manifest::init_pack;
    use crate::model::ModLoader;
    use crate::snapshot::list_snapshots;
    use tempfile::tempdir;

    #[test]
    fn parses_constraints_preserves_comments_and_creates_snapshot() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "CfgTest", "1.21.1", ModLoader::Fabric).unwrap();
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        std::fs::write(
            dir.path().join("config/demo.toml"),
            "[general]\n# Enable fancy particles\nparticles = true # inline note\n# Max particles\n# Range: 0 ~ 100\nmaxCount = 42\n# Mode\n# Allowed Values: LOW, MEDIUM, HIGH\nquality = \"HIGH\"\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("options.txt"), "renderDistance:12\nfullscreen:false\n")
            .unwrap();

        let files = list_config_files(dir.path()).unwrap();
        assert_eq!(files.len(), 2);

        let mut parsed = parse_config_file(dir.path(), "config/demo.toml").unwrap();
        assert_eq!(parsed.entries.len(), 3);

        let particles = parsed
            .entries
            .iter_mut()
            .find(|e| e.key == "particles")
            .unwrap();
        assert_eq!(particles.value, ConfigValue::Bool(true));
        assert!(particles
            .comment
            .as_deref()
            .unwrap()
            .contains("inline note"));

        let max_count = parsed
            .entries
            .iter()
            .find(|e| e.key == "maxCount")
            .unwrap();
        let c = max_count.constraints.as_ref().unwrap();
        assert_eq!(c.min, Some(0.0));
        assert_eq!(c.max, Some(100.0));

        let quality = parsed
            .entries
            .iter()
            .find(|e| e.key == "quality")
            .unwrap();
        assert_eq!(
            quality.constraints.as_ref().unwrap().allowed_values,
            vec!["LOW", "MEDIUM", "HIGH"]
        );

        let particles_mut = parsed
            .entries
            .iter_mut()
            .find(|e| e.key == "particles")
            .unwrap();
        particles_mut.value = ConfigValue::Bool(false);
        save_config_entries(dir.path(), "config/demo.toml", &parsed.entries).unwrap();

        // Verify original comments and inline comments are preserved
        let raw_after = read_workspace_file(dir.path(), "config/demo.toml").unwrap();
        assert!(raw_after.contains("# Enable fancy particles"));
        assert!(raw_after.contains("particles = false # inline note"));
        assert!(raw_after.contains("# Range: 0 ~ 100"));

        // Verify pre-edit snapshot was automatically created
        let snaps = list_snapshots(dir.path()).unwrap();
        assert!(!snaps.is_empty());

        let mut opts = parse_config_file(dir.path(), "options.txt").unwrap();
        assert_eq!(opts.entries[0].value, ConfigValue::Int(12));
        opts.entries[0].value = ConfigValue::Int(16);
        save_config_entries(dir.path(), "options.txt", &opts.entries).unwrap();
        let opts_raw = read_workspace_file(dir.path(), "options.txt").unwrap();
        assert!(opts_raw.contains("renderDistance:16"));
    }

    #[test]
    fn config_scope_sync_promotes_serverconfig_with_snapshot() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "ScopePack", "1.21.1", ModLoader::NeoForge).unwrap();
        std::fs::create_dir_all(dir.path().join("saves/TestWorld/serverconfig")).unwrap();
        std::fs::write(
            dir.path().join("saves/TestWorld/serverconfig/create-server.toml"),
            "maxKineticSpeed = 512\n",
        )
        .unwrap();

        let pending = scan_config_scopes(dir.path()).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].status, "missing_in_default");
        assert_eq!(pending[0].save_name, "TestWorld");

        let promoted = promote_serverconfig_to_default(
            dir.path(),
            "TestWorld",
            "create-server.toml",
            false,
        )
        .unwrap();
        assert_eq!(promoted, "defaultconfigs/create-server.toml");
        assert!(dir.path().join("defaultconfigs/create-server.toml").is_file());
        assert!(!list_snapshots(dir.path()).unwrap().is_empty());

        // Re-scan should now show zero out-of-sync files
        assert!(scan_config_scopes(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn keybind_auditor_is_modifier_aware_and_exports_non_destructive_patch() {
        let dir = tempdir().unwrap();
        init_pack(dir.path(), "KeyPack", "1.21.1", ModLoader::NeoForge).unwrap();
        std::fs::write(
            dir.path().join("options.txt"),
            concat!(
                "key_key.mod_a.dash:key.keyboard.g:SHIFT\n",
                "key_key.mod_b.crawl:key.keyboard.h:SHIFT\n",
                "key_key.mod_c.map:key.keyboard.g:SHIFT\n",
                "key_key.mod_d.unbound:key.keyboard.unknown\n"
            ),
        )
        .unwrap();

        let report = audit_keybinds(dir.path()).unwrap();
        assert_eq!(report.total_bindings, 3);
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(report.conflicts[0].combo, "SHIFT+key.keyboard.g");
        assert_eq!(report.conflicts[0].bindings.len(), 2);

        let patch_path = export_default_keybinds_patch(
            dir.path(),
            &[("key_key.mod_c.map".to_string(), "key.keyboard.m".to_string())],
            false,
        )
        .unwrap();
        assert_eq!(patch_path, "config/defaultoptions/keybindings.txt");
        let raw = read_workspace_file(dir.path(), &patch_path).unwrap();
        assert!(raw.contains("key_key.mod_c.map:key.keyboard.m"));
        // Original options.txt untouched
        let orig = read_workspace_file(dir.path(), "options.txt").unwrap();
        assert!(orig.contains("key_key.mod_c.map:key.keyboard.g:SHIFT"));
    }
}

// ============================================================================
// Phase 1: Config Scope Sync (`saves/*/serverconfig` -> `defaultconfigs/`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigScopeEntry {
    pub save_name: String,
    pub filename: String,
    pub source_rel_path: String,
    pub target_rel_path: String,
    pub status: String, // "missing_in_default" | "differs_from_default"
    pub source_content: String,
    pub default_content: String,
}

/// Scan `saves/*/serverconfig/*.{toml,json,json5}` and report files missing from or differing from `defaultconfigs/`.
pub fn scan_config_scopes(workspace_dir: &Path) -> Result<Vec<ConfigScopeEntry>> {
    let saves_dir = workspace_dir.join("saves");
    if !saves_dir.is_dir() {
        return Ok(Vec::new());
    }
    let default_dir = workspace_dir.join("defaultconfigs");
    let mut out = Vec::new();

    for save_entry in std::fs::read_dir(&saves_dir)? {
        let save_entry = save_entry?;
        let save_path = save_entry.path();
        if !save_path.is_dir() {
            continue;
        }
        let save_name = save_entry.file_name().to_string_lossy().to_string();
        let sc_dir = save_path.join("serverconfig");
        if !sc_dir.is_dir() {
            continue;
        }
        for file_entry in std::fs::read_dir(&sc_dir)? {
            let file_entry = file_entry?;
            let p = file_entry.path();
            if !p.is_file() {
                continue;
            }
            let filename = file_entry.file_name().to_string_lossy().to_string();
            let lower = filename.to_ascii_lowercase();
            if !(lower.ends_with(".toml") || lower.ends_with(".json") || lower.ends_with(".json5")) {
                continue;
            }
            let source_content = std::fs::read_to_string(&p).unwrap_or_default();
            let default_path = default_dir.join(&filename);
            let (status, default_content) = if !default_path.is_file() {
                ("missing_in_default".to_string(), String::new())
            } else {
                let def = std::fs::read_to_string(&default_path).unwrap_or_default();
                if def.replace("\r\n", "\n") == source_content.replace("\r\n", "\n") {
                    continue;
                }
                ("differs_from_default".to_string(), def)
            };

            out.push(ConfigScopeEntry {
                save_name: save_name.clone(),
                filename: filename.clone(),
                source_rel_path: format!("saves/{save_name}/serverconfig/{filename}"),
                target_rel_path: format!("defaultconfigs/{filename}"),
                status,
                source_content,
                default_content,
            });
        }
    }

    out.sort_by(|a, b| {
        a.filename
            .cmp(&b.filename)
            .then_with(|| a.save_name.cmp(&b.save_name))
    });
    Ok(out)
}

/// Promote a single `saves/<save_name>/serverconfig/<filename>` file into `defaultconfigs/<filename>`.
/// Always creates a snapshot before writing unless `skip_snapshot` is true.
pub fn promote_serverconfig_to_default(
    workspace_dir: &Path,
    save_name: &str,
    filename: &str,
    skip_snapshot: bool,
) -> Result<String> {
    if save_name.contains("..")
        || save_name.contains('/')
        || save_name.contains('\\')
        || filename.contains("..")
        || filename.contains('/')
        || filename.contains('\\')
    {
        return Err(CoreError::Other("Invalid save name or config filename.".to_string()));
    }
    let src = workspace_dir
        .join("saves")
        .join(save_name)
        .join("serverconfig")
        .join(filename);
    if !src.is_file() {
        return Err(CoreError::Other(format!(
            "Source serverconfig does not exist: {}",
            src.display()
        )));
    }
    if !skip_snapshot {
        let _ = create_snapshot(workspace_dir, &format!("pre_promote_scope_{filename}"));
    }
    let content = std::fs::read_to_string(&src)?;
    let target_rel = format!("defaultconfigs/{filename}");
    write_workspace_file(workspace_dir, &target_rel, &content)?;
    Ok(target_rel)
}

// ============================================================================
// Phase 1: Modifier-Aware Keybind Conflict Auditor
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindBinding {
    pub action_id: String,
    pub key_code: String,
    pub modifier: Option<String>,
    pub combo: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindConflict {
    pub combo: String,
    pub bindings: Vec<KeybindBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindAuditReport {
    pub total_bindings: usize,
    pub conflicts: Vec<KeybindConflict>,
    pub bindings: Vec<KeybindBinding>,
}

fn parse_keybind_file(raw: &str, source: &str, out: &mut Vec<KeybindBinding>) {
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || !trimmed.starts_with("key_") {
            continue;
        }
        let Some((action_id, rest)) = trimmed.split_once(':') else {
            continue;
        };
        let rest = rest.trim();
        if rest.is_empty()
            || rest.eq_ignore_ascii_case("key.keyboard.unknown")
            || rest == "0"
            || rest == "-1"
        {
            continue;
        }
        // Forge/NeoForge format: `key.keyboard.g:SHIFT` or `key.keyboard.g:NONE`
        let (key_code, modifier) = if let Some((k, m)) = rest.split_once(':') {
            let m_up = m.trim().to_ascii_uppercase();
            let modifier = if m_up.is_empty() || m_up == "NONE" {
                None
            } else {
                Some(m_up)
            };
            (k.trim().to_string(), modifier)
        } else {
            (rest.to_string(), None)
        };
        if key_code.eq_ignore_ascii_case("key.keyboard.unknown") {
            continue;
        }
        let combo = match &modifier {
            Some(m) => format!("{m}+{key_code}"),
            None => key_code.clone(),
        };
        out.push(KeybindBinding {
            action_id: action_id.trim().to_string(),
            key_code,
            modifier,
            combo,
            source: source.to_string(),
        });
    }
}

/// Audit keybindings in `options.txt` and `config/defaultoptions/keybindings.txt`
/// with modifier-aware conflict detection.
pub fn audit_keybinds(workspace_dir: &Path) -> Result<KeybindAuditReport> {
    let mut by_action: HashMap<String, KeybindBinding> = HashMap::new();

    for rel in ["options.txt", "config/defaultoptions/keybindings.txt"] {
        let p = workspace_dir.join(rel);
        if p.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&p) {
                let mut parsed = Vec::new();
                parse_keybind_file(&raw, rel, &mut parsed);
                for b in parsed {
                    by_action.insert(b.action_id.clone(), b);
                }
            }
        }
    }

    let mut bindings: Vec<KeybindBinding> = by_action.into_values().collect();
    bindings.sort_by(|a, b| a.action_id.cmp(&b.action_id));

    let mut grouped: HashMap<String, Vec<KeybindBinding>> = HashMap::new();
    for b in &bindings {
        grouped
            .entry(b.combo.to_ascii_lowercase())
            .or_default()
            .push(b.clone());
    }

    let mut conflicts: Vec<KeybindConflict> = grouped
        .into_values()
        .filter(|list| list.len() > 1)
        .map(|list| KeybindConflict {
            combo: list[0].combo.clone(),
            bindings: list,
        })
        .collect();
    conflicts.sort_by(|a, b| a.combo.cmp(&b.combo));

    Ok(KeybindAuditReport {
        total_bindings: bindings.len(),
        conflicts,
        bindings,
    })
}

/// Export a clean, non-destructive default keybind patch to `config/defaultoptions/keybindings.txt`
/// without overwriting the player's `options.txt`. Creates a pre-edit snapshot unless `skip_snapshot` is true.
pub fn export_default_keybinds_patch(
    workspace_dir: &Path,
    overrides: &[(String, String)],
    skip_snapshot: bool,
) -> Result<String> {
    if !skip_snapshot {
        let _ = create_snapshot(workspace_dir, "pre_keybind_patch");
    }
    let rel = "config/defaultoptions/keybindings.txt";
    let mut merged: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    if let Ok(existing) = read_workspace_file(workspace_dir, rel) {
        for line in existing.lines() {
            if let Some((k, v)) = line.trim().split_once(':') {
                merged.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    for (k, v) in overrides {
        let key = if k.starts_with("key_") {
            k.trim().to_string()
        } else {
            format!("key_{}", k.trim())
        };
        merged.insert(key, v.trim().to_string());
    }
    let mut content = String::from("# Generated by Modpack Studio Keybind Conflict Auditor\n");
    for (k, v) in merged {
        content.push_str(&format!("{k}:{v}\n"));
    }
    write_workspace_file(workspace_dir, rel, &content)?;
    Ok(rel.to_string())
}

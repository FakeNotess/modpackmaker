use crate::config_editor::list_config_files;
use crate::curseforge::unified_search;
use crate::diagnostics::diagnose_workspace;
use crate::error::Result;
use crate::manifest::PackManifest;
use crate::model::ModLoader;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::str::FromStr;

/// Run a newline-delimited JSON-RPC 2.0 Model Context Protocol (`mcp`) server over stdio.
pub async fn run_stdio_server(workspace_dir: &Path) -> Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or(json!({}));

        // Notifications have no `id` and expect no response
        let Some(req_id) = id else {
            continue;
        };

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "modpack-studio",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "tools": [
                        {
                            "name": "pack_status",
                            "description": "Inspect pack.toml metadata, installed mods, and diagnostics for the active modpack workspace.",
                            "inputSchema": { "type": "object", "properties": {} }
                        },
                        {
                            "name": "search_mods",
                            "description": "Search Modrinth (and CurseForge if configured) for Minecraft mods.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "query": { "type": "string" },
                                    "mc_version": { "type": "string" },
                                    "loader": { "type": "string" }
                                },
                                "required": ["query"]
                            }
                        },
                        {
                            "name": "diagnose_pack",
                            "description": "Run sync and crash-log/latest.log diagnostics on the active modpack workspace.",
                            "inputSchema": { "type": "object", "properties": {} }
                        },
                        {
                            "name": "list_configs",
                            "description": "List editable config files in config/, defaultconfigs/, and options.txt.",
                            "inputSchema": { "type": "object", "properties": {} }
                        }
                    ]
                }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let result_text = execute_tool(workspace_dir, tool_name, &args).await;
                json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": result_text }]
                    }
                })
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
        stdout.flush()?;
    }

    Ok(())
}

async fn execute_tool(workspace_dir: &Path, name: &str, args: &Value) -> String {
    match name {
        "pack_status" => match PackManifest::load(workspace_dir) {
            Ok(manifest) => {
                let diags = diagnose_workspace(workspace_dir);
                serde_json::to_string_pretty(&json!({
                    "workspace": workspace_dir.display().to_string(),
                    "manifest": manifest,
                    "diagnostic_count": diags.len(),
                }))
                .unwrap_or_default()
            }
            Err(e) => format!("No pack.toml loaded: {e}"),
        },
        "search_mods" => {
            let query = args.get("query").and_then(|q| q.as_str()).unwrap_or("");
            let mc = args.get("mc_version").and_then(|m| m.as_str());
            let loader = args
                .get("loader")
                .and_then(|l| l.as_str())
                .and_then(|s| ModLoader::from_str(s).ok());
            match unified_search(query, mc, loader, 10).await {
                Ok(hits) => serde_json::to_string_pretty(&hits).unwrap_or_default(),
                Err(e) => format!("Search error: {e}"),
            }
        }
        "diagnose_pack" => {
            let diags = diagnose_workspace(workspace_dir);
            serde_json::to_string_pretty(&diags).unwrap_or_default()
        }
        "list_configs" => match list_config_files(workspace_dir) {
            Ok(files) => serde_json::to_string_pretty(&files).unwrap_or_default(),
            Err(e) => format!("Error listing configs: {e}"),
        },
        other => format!("Unknown tool: {other}"),
    }
}

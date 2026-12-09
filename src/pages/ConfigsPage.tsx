import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ExternalLink, FileSearch, Search, X } from "lucide-react";
import { ConfigEditor, type ExternalEditor } from "../components/ConfigEditor";
import { ConfigScopeBanner } from "../components/ConfigScopeBanner";
import type { TextMatch } from "../types";

interface ConfigsPageProps {
  workspacePath: string;
  editors: ExternalEditor[];
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function ConfigsPage({
  workspacePath,
  editors,
  onNotify,
}: ConfigsPageProps) {
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<TextMatch[]>([]);
  const [searching, setSearching] = useState(false);
  const [selectedConfigPath, setSelectedConfigPath] = useState<string | null>(
    null
  );
  const [refreshTick, setRefreshTick] = useState(0);

  async function handleSearch() {
    if (!query.trim()) return;
    setSearching(true);
    try {
      const res = await invoke<TextMatch[]>("search_workspace_text_cmd", {
        path: workspacePath,
        query: query.trim(),
      });
      setHits(res);
      if (res.length === 0) onNotify("info", `No matches for "${query}".`);
    } catch (err) {
      onNotify("error", `Search failed: ${err}`);
    } finally {
      setSearching(false);
    }
  }

  async function openExternal(relativePath: string, line?: number) {
    try {
      await invoke("open_in_editor_cmd", {
        path: workspacePath,
        relativePath,
        editorId: null,
        line: line ?? null,
        col: null,
      });
    } catch (err) {
      onNotify("error", `Could not open external editor: ${err}`);
    }
  }

  return (
    <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
      {/* Compact Search-in-Files bar */}
      <div className="px-4 py-2 border-b border-[var(--border)] bg-[var(--surface)]/70 flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="text-[var(--muted)]">
          Visual editor for TOML, JSON, JSON5 &amp; Properties (auto-creates a
          snapshot before saving).
        </div>
        <button
          type="button"
          onClick={() => setSearchOpen((v) => !v)}
          className={`px-2.5 py-1 rounded-[3px] border inline-flex items-center gap-1.5 ${
            searchOpen
              ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)]"
              : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
          }`}
        >
          <FileSearch className="w-3.5 h-3.5" />
          <span>Search Pack Files</span>
        </button>
      </div>

      {searchOpen && (
        <div className="border-b border-[var(--border)] bg-[var(--bg-well)] p-3 space-y-2 text-xs">
          <div className="flex items-center gap-2">
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleSearch();
              }}
              placeholder="Search across config/, defaultconfigs/, kubejs/, pack.toml…"
              className="flex-1 bg-[var(--surface)] border border-[var(--border)] rounded px-2.5 py-1 text-[var(--ink)]"
              autoFocus
            />
            <button
              type="button"
              disabled={searching || !query.trim()}
              onClick={() => void handleSearch()}
              className="px-3 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1 disabled:opacity-40"
            >
              <Search className="w-3 h-3" />
              <span>{searching ? "Searching…" : "Find"}</span>
            </button>
            <button
              type="button"
              onClick={() => setSearchOpen(false)}
              className="p-1 text-[var(--muted)] hover:text-[var(--ink)]"
            >
              <X className="w-4 h-4" />
            </button>
          </div>

          {hits.length > 0 && (
            <div className="max-h-44 overflow-auto space-y-1 font-mono text-[11px]">
              {hits.slice(0, 60).map((h, i) => {
                const isConfig =
                  h.relative_path.startsWith("config/") ||
                  h.relative_path.startsWith("defaultconfigs/");
                return (
                  <div
                    key={`${h.relative_path}:${h.line_number}:${i}`}
                    className="px-2 py-1 rounded bg-[var(--surface)] border border-[var(--border)]/60 flex items-center justify-between gap-2"
                  >
                    <button
                      type="button"
                      onClick={() => {
                        if (isConfig) {
                          setSelectedConfigPath(h.relative_path);
                        } else {
                          void openExternal(h.relative_path, h.line_number);
                        }
                      }}
                      className="text-left min-w-0 flex-1 truncate hover:text-[var(--accent)]"
                    >
                      <span className="text-[var(--accent)]">
                        {h.relative_path}:{h.line_number}
                      </span>{" "}
                      <span className="text-[var(--muted)]">
                        {h.line_text.trim()}
                      </span>
                    </button>
                    <button
                      type="button"
                      onClick={() => void openExternal(h.relative_path, h.line_number)}
                      title={`Open at line ${h.line_number} in external editor`}
                      className="text-[var(--muted)] hover:text-[var(--ink)] shrink-0"
                    >
                      <ExternalLink className="w-3 h-3" />
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      <ConfigScopeBanner
        workspacePath={workspacePath}
        onPromoted={() => setRefreshTick((t) => t + 1)}
        onNotify={onNotify}
      />

      <div className="flex-1 min-h-0 flex w-full overflow-hidden">
        <ConfigEditor
          key={`${workspacePath}:${refreshTick}`}
          workspacePath={workspacePath}
          editors={editors}
          initialFile={selectedConfigPath}
          onStatus={(msg) => onNotify("info", msg)}
        />
      </div>
    </div>
  );
}

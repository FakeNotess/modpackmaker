import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  ArrowUpRight,
  CheckCircle2,
  Eye,
  Keyboard,
  RefreshCw,
} from "lucide-react";

interface ConfigScopeEntry {
  save_name: string;
  filename: string;
  source_rel_path: string;
  target_rel_path: string;
  status: "missing_in_default" | "differs_from_default";
  source_content: string;
  default_content: string;
}

interface KeybindBinding {
  action_id: string;
  key_code: string;
  modifier: string | null;
  combo: string;
  source: string;
}

interface KeybindConflict {
  combo: string;
  bindings: KeybindBinding[];
}

interface KeybindAuditReport {
  total_bindings: number;
  conflicts: KeybindConflict[];
  bindings: KeybindBinding[];
}

interface ConfigScopeBannerProps {
  workspacePath: string;
  onPromoted: () => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function ConfigScopeBanner({
  workspacePath,
  onPromoted,
  onNotify,
}: ConfigScopeBannerProps) {
  const [scopes, setScopes] = useState<ConfigScopeEntry[]>([]);
  const [previewEntry, setPreviewEntry] = useState<ConfigScopeEntry | null>(
    null
  );
  const [keybindsOpen, setKeybindsOpen] = useState(false);
  const [keybindReport, setKeybindReport] =
    useState<KeybindAuditReport | null>(null);
  const [rebindMap, setRebindMap] = useState<Record<string, string>>({});

  async function refreshScopes() {
    try {
      const list = await invoke<ConfigScopeEntry[]>("scan_config_scopes_cmd", {
        path: workspacePath,
      });
      setScopes(list);
    } catch {
      setScopes([]);
    }
  }

  async function runKeybindAudit() {
    try {
      const report = await invoke<KeybindAuditReport>("audit_keybinds_cmd", {
        path: workspacePath,
      });
      setKeybindReport(report);
    } catch (err) {
      onNotify("error", `Keybind audit failed: ${err}`);
    }
  }

  useEffect(() => {
    void refreshScopes();
    setPreviewEntry(null);
    setKeybindReport(null);
  }, [workspacePath]);

  async function handlePromote(entry: ConfigScopeEntry) {
    try {
      const target = await invoke<string>("promote_serverconfig_cmd", {
        path: workspacePath,
        saveName: entry.save_name,
        filename: entry.filename,
        skipSnapshot: false,
      });
      onNotify("success", `Promoted ${entry.filename} → ${target} (snapshot saved).`);
      setPreviewEntry(null);
      await refreshScopes();
      onPromoted();
    } catch (err) {
      onNotify("error", `Promote failed: ${err}`);
    }
  }

  async function handleExportKeybindPatch() {
    const overrides = Object.entries(rebindMap).filter(
      ([, v]) => v.trim().length > 0
    );
    if (overrides.length === 0) {
      onNotify("info", "Enter at least one replacement key code first.");
      return;
    }
    try {
      const rel = await invoke<string>("export_keybinds_patch_cmd", {
        path: workspacePath,
        overrides,
        skipSnapshot: false,
      });
      setRebindMap({});
      onNotify("success", `Wrote non-destructive keybind patch to ${rel}.`);
      await runKeybindAudit();
    } catch (err) {
      onNotify("error", `Keybind patch export failed: ${err}`);
    }
  }

  return (
    <div className="border-b border-[var(--border)] bg-[var(--surface)]/80 text-xs">
      {/* Scope Sync Banner (only shown when out-of-sync serverconfigs exist) */}
      {scopes.length > 0 && (
        <div className="px-4 py-2.5 bg-amber-500/10 border-b border-amber-500/30 space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-amber-300 font-medium">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span>
                {scopes.length} world <code>serverconfig</code> file
                {scopes.length === 1 ? "" : "s"} out of sync with{" "}
                <code>defaultconfigs/</code>
              </span>
            </div>
            <button
              type="button"
              onClick={() => void refreshScopes()}
              className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)] inline-flex items-center gap-1"
            >
              <RefreshCw className="w-3 h-3" />
              <span>Rescan</span>
            </button>
          </div>

          <div className="space-y-1">
            {scopes.map((e) => (
              <div
                key={`${e.save_name}/${e.filename}`}
                className="px-2.5 py-1.5 rounded bg-[var(--bg-well)] border border-[var(--border)] flex flex-wrap items-center justify-between gap-2"
              >
                <div className="min-w-0 font-mono text-[11px]">
                  <span className="text-[var(--ink)]">{e.filename}</span>{" "}
                  <span className="text-[var(--faint)]">
                    (from save {e.save_name})
                  </span>{" "}
                  <span className="px-1.5 py-0.2 rounded bg-amber-500/15 text-amber-300 text-[10px]">
                    {e.status === "missing_in_default"
                      ? "missing in defaultconfigs/"
                      : "differs from defaultconfigs/"}
                  </span>
                </div>
                <div className="flex items-center gap-1.5 shrink-0">
                  <button
                    type="button"
                    onClick={() =>
                      setPreviewEntry(
                        previewEntry?.source_rel_path === e.source_rel_path
                          ? null
                          : e
                      )
                    }
                    className="px-2 py-0.5 rounded border border-[var(--border)] bg-[var(--surface)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1 text-[11px]"
                  >
                    <Eye className="w-3 h-3" />
                    <span>Diff</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handlePromote(e)}
                    className="px-2.5 py-0.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1 text-[11px]"
                  >
                    <ArrowUpRight className="w-3 h-3" />
                    <span>Promote to defaultconfigs/</span>
                  </button>
                </div>
              </div>
            ))}
          </div>

          {previewEntry && (
            <div className="grid grid-cols-2 gap-2 pt-1 font-mono text-[11px]">
              <div className="rounded border border-[var(--border)] bg-[var(--bg-well)] overflow-hidden">
                <div className="px-2 py-1 border-b border-[var(--border)] text-[10px] text-[var(--muted)]">
                  Current: {previewEntry.target_rel_path}
                </div>
                <pre className="p-2 max-h-40 overflow-auto text-[var(--ink-2)] whitespace-pre-wrap">
                  {previewEntry.default_content || "(does not exist yet)"}
                </pre>
              </div>
              <div className="rounded border border-[var(--accent-line)] bg-[var(--bg-well)] overflow-hidden">
                <div className="px-2 py-1 border-b border-[var(--border)] text-[10px] text-[var(--accent)]">
                  Promote from: {previewEntry.source_rel_path}
                </div>
                <pre className="p-2 max-h-40 overflow-auto text-[var(--ink)] whitespace-pre-wrap">
                  {previewEntry.source_content}
                </pre>
              </div>
            </div>
          )}
        </div>
      )}

      {/* Compact Keybind Conflict Auditor toggle strip */}
      <div className="px-4 py-1.5 flex items-center justify-between gap-2">
        <button
          type="button"
          onClick={() => {
            const next = !keybindsOpen;
            setKeybindsOpen(next);
            if (next && !keybindReport) {
              void runKeybindAudit();
            }
          }}
          className="inline-flex items-center gap-1.5 text-[11px] text-[var(--ink-2)] hover:text-[var(--accent)] font-medium"
        >
          <Keyboard className="w-3.5 h-3.5 text-[var(--accent)]" />
          <span>Keybind Conflict Auditor</span>
          {keybindReport && (
            <span
              className={`px-1.5 rounded-full text-[10px] font-mono ${
                keybindReport.conflicts.length > 0
                  ? "bg-rose-500/20 text-rose-400"
                  : "bg-emerald-500/15 text-emerald-400"
              }`}
            >
              {keybindReport.conflicts.length} conflict
              {keybindReport.conflicts.length === 1 ? "" : "s"}
            </span>
          )}
        </button>

        {keybindsOpen && (
          <button
            type="button"
            onClick={() => void runKeybindAudit()}
            className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)] inline-flex items-center gap-1"
          >
            <RefreshCw className="w-3 h-3" />
            <span>Re-audit</span>
          </button>
        )}
      </div>

      {keybindsOpen && keybindReport && (
        <div className="px-4 pb-3 space-y-2">
          {keybindReport.conflicts.length === 0 ? (
            <div className="p-2.5 rounded border border-[var(--border)] bg-[var(--bg-well)] text-[11px] text-emerald-400 flex items-center gap-1.5">
              <CheckCircle2 className="w-3.5 h-3.5" />
              <span>
                No modifier-aware keybind conflicts detected across{" "}
                {keybindReport.total_bindings} binding(s).
              </span>
            </div>
          ) : (
            <div className="space-y-2">
              {keybindReport.conflicts.map((c) => (
                <div
                  key={c.combo}
                  className="p-2.5 rounded border border-rose-500/30 bg-[var(--bg-well)] space-y-1.5"
                >
                  <div className="font-mono text-[11px] text-rose-400 font-semibold">
                    Conflict on {c.combo} ({c.bindings.length} bindings)
                  </div>
                  <div className="space-y-1">
                    {c.bindings.map((b) => (
                      <div
                        key={b.action_id}
                        className="flex flex-wrap items-center justify-between gap-2 text-[11px]"
                      >
                        <span className="font-mono text-[var(--ink-2)]">
                          {b.action_id}{" "}
                          <span className="text-[var(--faint)]">
                            ({b.source})
                          </span>
                        </span>
                        <input
                          type="text"
                          value={rebindMap[b.action_id] ?? ""}
                          onChange={(e) =>
                            setRebindMap((prev) => ({
                              ...prev,
                              [b.action_id]: e.target.value,
                            }))
                          }
                          placeholder="e.g. key.keyboard.k or key.keyboard.unknown"
                          className="w-60 bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-0.5 font-mono text-[11px] text-[var(--ink)]"
                        />
                      </div>
                    ))}
                  </div>
                </div>
              ))}
              <button
                type="button"
                onClick={() => void handleExportKeybindPatch()}
                className="px-3 py-1 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold text-[11px]"
              >
                Export Non-Destructive Keybind Patch (defaultoptions)
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

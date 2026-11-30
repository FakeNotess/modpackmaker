import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Settings, Trash2, X, KeyRound, HardDrive } from "lucide-react";

export interface AppSettings {
  curseforge_api_key: string;
  default_side: "client" | "server" | "both";
  editor_font_size: number;
}

interface CacheStats {
  cached_jars: number;
  total_bytes: number;
  db_path: string;
}

interface SettingsModalProps {
  open: boolean;
  onClose: () => void;
  settings: AppSettings;
  cacheStats: CacheStats | null;
  onSaved: (next: AppSettings) => void;
  onCacheCleared: () => void;
}

export function SettingsModal({
  open,
  onClose,
  settings,
  cacheStats,
  onSaved,
  onCacheCleared,
}: SettingsModalProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (open) {
      setDraft(settings);
    }
  }, [open, settings]);

  if (!open) return null;

  async function handleSave() {
    setSaving(true);
    try {
      await invoke("save_settings_cmd", { settings: draft });
      onSaved(draft);
      onClose();
    } finally {
      setSaving(false);
    }
  }

  async function handleClearCache() {
    await invoke<number>("clear_jar_cache_cmd");
    onCacheCleared();
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Application Settings"
      onClick={onClose}
      className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-lg rounded-[4px] border border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl overflow-hidden"
      >
        <div className="px-4 py-3 border-b border-[var(--border)] flex items-center justify-between">
          <div className="flex items-center gap-2 text-sm font-semibold text-[var(--ink)]">
            <Settings className="w-4 h-4 text-[var(--accent)]" />
            <span>Settings</span>
          </div>
          <button
            type="button"
            aria-label="Close settings"
            onClick={onClose}
            className="text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-5 text-xs">
          {/* CurseForge API Key */}
          <div className="space-y-1.5">
            <label className="flex items-center gap-1.5 font-semibold text-[var(--ink-2)]">
              <KeyRound className="w-3.5 h-3.5 text-[var(--danger)]" />
              <span>CurseForge API Key</span>
            </label>
            <p className="text-[11px] text-[var(--muted)]">
              Stored locally in your user config folder. Enables unified
              CurseForge search &amp; direct downloads without setting
              environment variables.
            </p>
            <input
              type="password"
              value={draft.curseforge_api_key}
              onChange={(e) =>
                setDraft({ ...draft, curseforge_api_key: e.target.value })
              }
              placeholder="$2a$10$..."
              className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-2 font-mono text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>

          {/* Default Mod Side & Editor Font Size */}
          <div className="grid grid-cols-2 gap-3">
            <label className="space-y-1.5">
              <span className="font-semibold text-[var(--ink-2)] block">
                Default Mod Side
              </span>
              <select
                value={draft.default_side}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    default_side: e.target.value as AppSettings["default_side"],
                  })
                }
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-2 text-[var(--ink)]"
              >
                <option value="both">Client &amp; Server</option>
                <option value="client">Client Only</option>
                <option value="server">Server Only</option>
              </select>
            </label>

            <label className="space-y-1.5">
              <span className="font-semibold text-[var(--ink-2)] block">
                Code Editor Font Size (px)
              </span>
              <input
                type="number"
                min={10}
                max={20}
                value={draft.editor_font_size}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    editor_font_size: Math.min(
                      20,
                      Math.max(10, parseInt(e.target.value, 10) || 12)
                    ),
                  })
                }
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-2 font-mono text-[var(--ink)]"
              />
            </label>
          </div>

          {/* Global SQLite Cache */}
          <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3.5 flex items-center justify-between gap-3">
            <div className="space-y-0.5 min-w-0">
              <div className="flex items-center gap-1.5 font-semibold text-[var(--ink-2)]">
                <HardDrive className="w-3.5 h-3.5 text-[var(--accent)]" />
                <span>Global .jar Cache</span>
              </div>
              <div className="text-[11px] text-[var(--muted)] font-mono">
                {cacheStats
                  ? `${cacheStats.cached_jars} jars • ${(cacheStats.total_bytes / (1024 * 1024)).toFixed(1)} MB`
                  : "0 jars cached"}
              </div>
            </div>
            <button
              type="button"
              onClick={handleClearCache}
              className="px-3 py-1.5 rounded-[3px] border border-[var(--danger-line)] text-[var(--danger)] hover:bg-[var(--danger-soft)] inline-flex items-center gap-1.5 shrink-0"
            >
              <Trash2 className="w-3.5 h-3.5" />
              <span>Clear Cache</span>
            </button>
          </div>
        </div>

        <div className="px-4 py-3 border-t border-[var(--border)] bg-[var(--bg-well)] flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] text-xs text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={saving}
            onClick={handleSave}
            className="px-4 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-xs font-semibold text-[var(--accent-ink)]"
          >
            {saving ? "Saving…" : "Save Settings"}
          </button>
        </div>
      </div>
    </div>
  );
}

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Coffee,
  Download,
  HardDrive,
  KeyRound,
  RefreshCw,
  Settings,
  Trash2,
  X,
} from "lucide-react";

export interface AppSettings {
  curseforge_api_key: string;
  default_side: "client" | "server" | "both";
  editor_font_size: number;
}

export interface JavaRuntimeInfo {
  path: string;
  version: string;
  major_version: number | null;
}

interface CacheStats {
  cached_jars: number;
  total_bytes: number;
  db_path: string;
}

interface SettingsModalProps {
  open: boolean;
  initialTab?: "general" | "java";
  onClose: () => void;
  settings: AppSettings;
  cacheStats: CacheStats | null;
  javaRuntimes: JavaRuntimeInfo[];
  onJavaRuntimesChanged: (next: JavaRuntimeInfo[]) => void;
  onSaved: (next: AppSettings) => void;
  onCacheCleared: () => void;
  onNotify?: (kind: "success" | "error" | "info", msg: string) => void;
}

const JAVA_DOWNLOAD_PRESETS: { major: number; label: string; mcRange: string }[] = [
  { major: 21, label: "Java 21 LTS", mcRange: "MC 1.20.5 – 1.21+" },
  { major: 17, label: "Java 17 LTS", mcRange: "MC 1.18 – 1.20.4" },
  { major: 8, label: "Java 8 LTS", mcRange: "MC 1.7 – 1.16.5" },
];

export function SettingsModal({
  open,
  initialTab = "general",
  onClose,
  settings,
  cacheStats,
  javaRuntimes,
  onJavaRuntimesChanged,
  onSaved,
  onCacheCleared,
  onNotify,
}: SettingsModalProps) {
  const [tab, setTab] = useState<"general" | "java">(initialTab);
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [scanningJava, setScanningJava] = useState(false);
  const [downloadingJava, setDownloadingJava] = useState<number | null>(null);

  useEffect(() => {
    if (open) {
      setDraft(settings);
      setTab(initialTab);
    }
  }, [open, settings, initialTab]);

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

  async function handleRescanJava() {
    setScanningJava(true);
    try {
      const list = await invoke<JavaRuntimeInfo[]>("detect_java_cmd");
      onJavaRuntimesChanged(list);
      onNotify?.("info", `Detected ${list.length} Java runtime(s)`);
    } catch (err) {
      onNotify?.("error", `Java scan failed: ${err}`);
    } finally {
      setScanningJava(false);
    }
  }

  async function handleDownloadJava(major: number) {
    setDownloadingJava(major);
    onNotify?.("info", `Downloading Eclipse Temurin Java ${major}…`);
    try {
      const installed = await invoke<JavaRuntimeInfo>(
        "download_java_runtime_cmd",
        { majorVersion: major }
      );
      const list = await invoke<JavaRuntimeInfo[]>("detect_java_cmd");
      onJavaRuntimesChanged(list);
      onNotify?.(
        "success",
        `Installed Java ${installed.major_version ?? major} (${installed.version})`
      );
    } catch (err) {
      onNotify?.("error", `Java ${major} download failed: ${err}`);
    } finally {
      setDownloadingJava(null);
    }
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
        className="w-full max-w-xl rounded-[4px] border border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl overflow-hidden"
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

        {/* Settings Section Tabs */}
        <div className="px-4 border-b border-[var(--border)] bg-[var(--bg-well)] flex items-center gap-1 text-xs">
          <button
            type="button"
            onClick={() => setTab("general")}
            className={`px-3 py-2 border-b-2 font-medium transition-colors ${
              tab === "general"
                ? "border-[var(--accent)] text-[var(--ink)]"
                : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            General &amp; Cache
          </button>
          <button
            type="button"
            onClick={() => setTab("java")}
            className={`px-3 py-2 border-b-2 font-medium inline-flex items-center gap-1.5 transition-colors ${
              tab === "java"
                ? "border-[var(--accent)] text-[var(--ink)]"
                : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <Coffee className="w-3.5 h-3.5" />
            <span>Java Runtimes ({javaRuntimes.length})</span>
          </button>
        </div>

        {tab === "general" ? (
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
        ) : (
          <div className="p-5 space-y-4 text-xs max-h-[65vh] overflow-auto">
            {/* Detected Local Runtimes */}
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <span className="spec-label">
                  Detected Java Runtimes ({javaRuntimes.length})
                </span>
                <button
                  type="button"
                  disabled={scanningJava}
                  onClick={handleRescanJava}
                  className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)] inline-flex items-center gap-1"
                >
                  <RefreshCw
                    className={`w-3 h-3 ${scanningJava ? "animate-spin" : ""}`}
                  />
                  <span>Rescan</span>
                </button>
              </div>
              {javaRuntimes.length === 0 ? (
                <div className="p-3 rounded-[3px] border border-dashed border-[var(--border-strong)] bg-[var(--bg-well)] text-[11px] text-[var(--muted)]">
                  No local Java runtimes detected yet. Download an official
                  Eclipse Temurin JDK below.
                </div>
              ) : (
                <div className="space-y-1.5">
                  {javaRuntimes.map((j) => (
                    <div
                      key={j.path}
                      className="flex items-center justify-between gap-2 px-3 py-2 rounded-[3px] bg-[var(--bg-well)] border border-[var(--border)]"
                    >
                      <span className="font-mono font-semibold text-[var(--accent)] shrink-0">
                        Java {j.major_version ?? "?"} ({j.version})
                      </span>
                      <span
                        title={j.path}
                        className="text-[11px] text-[var(--faint)] font-mono truncate"
                      >
                        {j.path}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {/* Direct Adoptium Temurin Downloader */}
            <div className="space-y-2 pt-2 border-t border-[var(--border)]">
              <div>
                <span className="spec-label">Download Java Runtimes (Eclipse Temurin)</span>
                <p className="text-[11px] text-[var(--muted)] mt-0.5">
                  Downloads official Adoptium Temurin builds directly into
                  Modpack Studio&apos;s managed runtimes folder for smoke tests
                  and bisect.
                </p>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                {JAVA_DOWNLOAD_PRESETS.map((preset) => {
                  const hasMajor = javaRuntimes.some(
                    (j) => j.major_version === preset.major
                  );
                  const isBusy = downloadingJava === preset.major;
                  return (
                    <div
                      key={preset.major}
                      className="p-3 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] flex flex-col justify-between gap-2.5"
                    >
                      <div>
                        <div className="font-semibold text-[var(--ink)] flex items-center justify-between gap-1">
                          <span>{preset.label}</span>
                          {hasMajor && (
                            <span className="font-mono text-[9px] text-[var(--ok)]">
                              INSTALLED
                            </span>
                          )}
                        </div>
                        <div className="font-mono text-[10px] text-[var(--muted)] mt-0.5">
                          {preset.mcRange}
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={downloadingJava !== null}
                        onClick={() => handleDownloadJava(preset.major)}
                        className="btn-tactile w-full py-1.5 px-2 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:border-[var(--accent-line)] hover:text-[var(--accent)] text-[11px] font-medium text-[var(--ink-2)] inline-flex items-center justify-center gap-1.5 disabled:opacity-40"
                      >
                        <Download className="w-3 h-3" />
                        <span>
                          {isBusy
                            ? "Downloading…"
                            : hasMajor
                              ? "Reinstall"
                              : `Install Java ${preset.major}`}
                        </span>
                      </button>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        )}

        <div className="px-4 py-3 border-t border-[var(--border)] bg-[var(--bg-well)] flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] text-xs text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
          >
            {tab === "java" ? "Close" : "Cancel"}
          </button>
          {tab === "general" && (
            <button
              type="button"
              disabled={saving}
              onClick={handleSave}
              className="px-4 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-xs font-semibold text-[var(--accent-ink)]"
            >
              {saving ? "Saving…" : "Save Settings"}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

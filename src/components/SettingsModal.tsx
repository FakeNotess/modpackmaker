import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Coffee,
  Download,
  ExternalLink,
  HardDrive,
  Heart,
  KeyRound,
  Palette,
  RefreshCw,
  Settings,
  Trash2,
  X,
} from "lucide-react";
import {
  StudioFinish,
  useUiPreferencesStore,
} from "../store/useUiPreferencesStore";
import type { DetectedExternalApps } from "../types";

export interface AppSettings {
  curseforge_api_key: string;
  default_side: "client" | "server" | "both";
  editor_font_size: number;
  preferred_editor?: string;
  preferred_launcher?: string;
  preferred_git_client?: string;
  rcon_port?: number;
  rcon_password?: string;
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

interface StorageBreakdown {
  jar_cache_bytes: number;
  jar_cache_files: number;
  server_runners_bytes: number;
  server_runners_count: number;
  runner_temp_junk_bytes: number;
  java_runtimes_bytes: number;
  java_runtimes_count: number;
  workspace_snapshots_bytes: number;
  workspace_snapshots_count: number;
  total_bytes: number;
}

interface PurgeResult {
  scope: string;
  freed_bytes: number;
  removed_items: number;
  breakdown: StorageBreakdown;
}

interface SettingsModalProps {
  open: boolean;
  initialTab?: "general" | "java" | "storage" | "credits";
  workspacePath?: string | null;
  onClose: () => void;
  settings: AppSettings;
  cacheStats: CacheStats | null;
  javaRuntimes: JavaRuntimeInfo[];
  onJavaRuntimesChanged: (next: JavaRuntimeInfo[]) => void;
  onSaved: (next: AppSettings) => void;
  onCacheCleared: () => void;
  onNotify?: (kind: "success" | "error" | "info", msg: string) => void;
}

const CREDITS_LIST: {
  name: string;
  role: string;
  license: string;
  url: string;
}[] = [
  {
    name: "packwiz",
    role: "Git-friendly modpack manifest format (pack.toml, index.toml, *.pw.toml) & bundled CLI sidecar",
    license: "MIT",
    url: "https://github.com/packwiz/packwiz",
  },
  {
    name: "Eclipse Adoptium (Temurin)",
    role: "Automatic managed Java 8, 17, and 21 JRE runtimes",
    license: "GPL-2.0 w/ CPE",
    url: "https://adoptium.net/",
  },
  {
    name: "Modrinth & CurseForge APIs",
    role: "Unified mod, shader, resourcepack, and hash-based adoption metadata",
    license: "Platform API",
    url: "https://modrinth.com/",
  },
  {
    name: "Fabric, NeoForge, Forge & Quilt",
    role: "Mod loader metadata APIs and headless server bootstrappers",
    license: "Open Source",
    url: "https://fabricmc.net/",
  },
  {
    name: "KubeJS",
    role: "Non-destructive recipe, tag, loot, and combat override scripting target",
    license: "LGPL-3.0",
    url: "https://kubejs.com/",
  },
  {
    name: "Spark",
    role: "Isolated headless server TPS, MSPT, and GC stress profiling",
    license: "MIT",
    url: "https://spark.lucko.me/",
  },
  {
    name: "Tauri v2",
    role: "Native desktop runtime, sidecar integration, and lightweight installers",
    license: "MIT / Apache-2.0",
    url: "https://tauri.app/",
  },
  {
    name: "SQLite (rusqlite)",
    role: "Dual-hash .jar & package reverse index cache",
    license: "Public Domain / MIT",
    url: "https://www.sqlite.org/",
  },
  {
    name: "React, Zustand, Tailwind CSS & Lucide",
    role: "Frontend UI architecture, persisted preferences, styling, and iconography",
    license: "MIT / ISC",
    url: "https://lucide.dev/",
  },
];

const JAVA_DOWNLOAD_PRESETS: { major: number; label: string; mcRange: string }[] = [
  { major: 21, label: "Java 21 LTS", mcRange: "MC 1.20.5 – 1.21+" },
  { major: 17, label: "Java 17 LTS", mcRange: "MC 1.18 – 1.20.4" },
  { major: 8, label: "Java 8 LTS", mcRange: "MC 1.7 – 1.16.5" },
];

function formatMb(bytes: number): string {
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(0)} KB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function SettingsModal({
  open,
  initialTab = "general",
  workspacePath = null,
  onClose,
  settings,
  cacheStats,
  javaRuntimes,
  onJavaRuntimesChanged,
  onSaved,
  onCacheCleared,
  onNotify,
}: SettingsModalProps) {
  const [tab, setTab] = useState<"general" | "java" | "storage" | "credits">(initialTab);
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [scanningJava, setScanningJava] = useState(false);
  const [downloadingJava, setDownloadingJava] = useState<number | null>(null);
  const [storage, setStorage] = useState<StorageBreakdown | null>(null);
  const [purgingScope, setPurgingScope] = useState<string | null>(null);
  const [detectedApps, setDetectedApps] = useState<DetectedExternalApps | null>(null);
  const { studioFinish, setStudioFinish } = useUiPreferencesStore();

  useEffect(() => {
    if (open) {
      setDraft(settings);
      setTab(initialTab);
      invoke<DetectedExternalApps>("detect_external_apps_cmd")
        .then(setDetectedApps)
        .catch(() => {});
    }
  }, [open, settings, initialTab]);

  async function refreshStorage() {
    try {
      const b = await invoke<StorageBreakdown>("get_storage_breakdown_cmd", {
        workspacePath,
      });
      setStorage(b);
    } catch {
      // ignore in browser preview
    }
  }

  useEffect(() => {
    if (open && tab === "storage") {
      refreshStorage();
    }
  }, [open, tab, workspacePath]);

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
    if (tab === "storage") refreshStorage();
  }

  async function handlePurge(scope: string, label: string) {
    setPurgingScope(scope);
    try {
      const res = await invoke<PurgeResult>("purge_storage_cmd", {
        scope,
        workspacePath,
      });
      setStorage(res.breakdown);
      onCacheCleared();
      if (scope === "java_runtimes") {
        const list = await invoke<JavaRuntimeInfo[]>("detect_java_cmd");
        onJavaRuntimesChanged(list);
      }
      onNotify?.(
        "success",
        `Purged ${label}: freed ${formatMb(res.freed_bytes)} (${res.removed_items} item${res.removed_items === 1 ? "" : "s"})`
      );
    } catch (err) {
      onNotify?.("error", `Purge failed: ${err}`);
    } finally {
      setPurgingScope(null);
    }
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
            General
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
          <button
            type="button"
            onClick={() => setTab("storage")}
            className={`px-3 py-2 border-b-2 font-medium inline-flex items-center gap-1.5 transition-colors ${
              tab === "storage"
                ? "border-[var(--accent)] text-[var(--ink)]"
                : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <HardDrive className="w-3.5 h-3.5" />
            <span>Storage &amp; Cleanup</span>
          </button>
          <button
            type="button"
            onClick={() => setTab("credits")}
            className={`px-3 py-2 border-b-2 font-medium inline-flex items-center gap-1.5 transition-colors ${
              tab === "credits"
                ? "border-[var(--accent)] text-[var(--ink)]"
                : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <Heart className="w-3.5 h-3.5" />
            <span>Credits</span>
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

            {/* Studio Finish & IDE Contextual Drawer */}
            <div className="space-y-3 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3.5">
              <div className="space-y-1.5">
                <span className="flex items-center gap-1.5 font-semibold text-[var(--ink-2)]">
                  <Palette className="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>Studio Finish</span>
                </span>
                <div className="grid grid-cols-3 gap-2">
                  {(
                    [
                      ["graphite-copper", "Graphite & Copper", "#D97742"],
                      ["studio-paper", "Studio Paper", "#C2592B"],
                      ["forest-ink", "Forest Ink", "#38B28B"],
                    ] as [StudioFinish, string, string][]
                  ).map(([id, label, swatch]) => (
                    <button
                      key={id}
                      type="button"
                      onClick={() => setStudioFinish(id)}
                      className={`px-2.5 py-2 rounded-[3px] border text-left text-[11px] font-medium flex items-center gap-2 transition-colors ${
                        studioFinish === id
                          ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--ink)]"
                          : "border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      <span
                        className="w-2.5 h-2.5 rounded-full shrink-0"
                        style={{ backgroundColor: swatch }}
                      />
                      <span className="truncate">{label}</span>
                    </button>
                  ))}
                </div>
              </div>
            </div>

            {/* 3rd-Party App Handoff Preferences */}
            <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3.5 space-y-2.5">
              <div className="font-semibold text-[var(--ink-2)]">
                3rd-Party App Handoff
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                <label className="space-y-1">
                  <span className="text-[11px] text-[var(--muted)]">Code Editor</span>
                  <select
                    value={draft.preferred_editor ?? "auto"}
                    onChange={(e) =>
                      setDraft({ ...draft, preferred_editor: e.target.value })
                    }
                    className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink)]"
                  >
                    <option value="auto">Auto-detect</option>
                    {(detectedApps?.editors ?? []).map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.label}
                        {a.available ? "" : " (not found)"}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="space-y-1">
                  <span className="text-[11px] text-[var(--muted)]">Launcher</span>
                  <select
                    value={draft.preferred_launcher ?? "auto"}
                    onChange={(e) =>
                      setDraft({ ...draft, preferred_launcher: e.target.value })
                    }
                    className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink)]"
                  >
                    <option value="auto">Auto-detect</option>
                    {(detectedApps?.launchers ?? []).map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.label}
                        {a.available ? "" : " (not found)"}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="space-y-1">
                  <span className="text-[11px] text-[var(--muted)]">Git / Terminal</span>
                  <select
                    value={draft.preferred_git_client ?? "auto"}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        preferred_git_client: e.target.value,
                      })
                    }
                    className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink)]"
                  >
                    <option value="auto">Auto-detect</option>
                    {(detectedApps?.git_terminals ?? []).map((a) => (
                      <option key={a.id} value={a.id}>
                        {a.label}
                        {a.available ? "" : " (not found)"}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            </div>

            {/* Local Test Server RCON (127.0.0.1 only) */}
            <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3.5 space-y-2">
              <div className="font-semibold text-[var(--ink-2)]">
                Local Test Server RCON (127.0.0.1 Only)
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                <label className="space-y-1">
                  <span className="text-[11px] text-[var(--muted)]">RCON Port</span>
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={draft.rcon_port ?? 25575}
                    onChange={(e) =>
                      setDraft({ ...draft, rcon_port: Number(e.target.value) })
                    }
                    className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 font-mono text-xs text-[var(--ink)]"
                  />
                </label>
                <label className="space-y-1">
                  <span className="text-[11px] text-[var(--muted)]">RCON Password</span>
                  <input
                    type="password"
                    value={draft.rcon_password ?? ""}
                    onChange={(e) =>
                      setDraft({ ...draft, rcon_password: e.target.value })
                    }
                    placeholder="Matches server.properties rcon.password"
                    className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 font-mono text-xs text-[var(--ink)]"
                  />
                </label>
              </div>
            </div>

            {/* Quick Cache Summary */}
            <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3.5 flex items-center justify-between gap-3">
              <div className="space-y-0.5 min-w-0">
                <div className="flex items-center gap-1.5 font-semibold text-[var(--ink-2)]">
                  <HardDrive className="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>Global .jar Cache</span>
                </div>
                <div className="text-[11px] text-[var(--muted)] font-mono">
                  {cacheStats
                    ? `${cacheStats.cached_jars} jars • ${formatMb(cacheStats.total_bytes)}`
                    : "0 jars cached"}
                </div>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={() => setTab("storage")}
                  className="px-2.5 py-1.5 rounded-[3px] border border-[var(--border-strong)] text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
                >
                  Manage Storage…
                </button>
                <button
                  type="button"
                  onClick={handleClearCache}
                  className="px-2.5 py-1.5 rounded-[3px] border border-[var(--danger-line)] text-[var(--danger)] hover:bg-[var(--danger-soft)] inline-flex items-center gap-1"
                >
                  <Trash2 className="w-3 h-3" />
                  <span>Clear</span>
                </button>
              </div>
            </div>
          </div>
        ) : tab === "java" ? (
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
                  Eclipse Temurin JDK below (or let 1-Click Testing auto-download one).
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
                  Modpack Studio&apos;s managed runtimes folder for smoke tests,
                  bisect, and auto-dumps.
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
        ) : tab === "storage" ? (
          <div className="p-5 space-y-4 text-xs max-h-[65vh] overflow-auto">
            <div className="flex items-center justify-between gap-2">
              <div>
                <div className="spec-label">Disk Usage &amp; Leftover Files</div>
                <p className="text-[11px] text-[var(--muted)] mt-0.5">
                  Purge temporary test worlds, caches, managed server runners, or old backup snapshots.
                </p>
              </div>
              <button
                type="button"
                onClick={refreshStorage}
                className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)] inline-flex items-center gap-1"
              >
                <RefreshCw className="w-3 h-3" />
                <span>Refresh</span>
              </button>
            </div>

            {storage && (
              <>
                <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] divide-y divide-[var(--border)]">
                  {[
                    {
                      scope: "temp_junk",
                      label: "Runner Temp Junk (worlds, logs, installers)",
                      meta: formatMb(storage.runner_temp_junk_bytes),
                      btn: "Clean Temp",
                    },
                    {
                      scope: "jar_cache",
                      label: `Global .jar Cache (${storage.jar_cache_files} files)`,
                      meta: formatMb(storage.jar_cache_bytes),
                      btn: "Clear Cache",
                    },
                    {
                      scope: "server_runners",
                      label: `Managed Server Runners (${storage.server_runners_count} cached)`,
                      meta: formatMb(storage.server_runners_bytes),
                      btn: "Purge Runners",
                    },
                    {
                      scope: "old_snapshots",
                      label: `Active Pack Snapshots (${storage.workspace_snapshots_count} total, keeps newest 3)`,
                      meta: formatMb(storage.workspace_snapshots_bytes),
                      btn: "Prune Old",
                    },
                    {
                      scope: "java_runtimes",
                      label: `Managed Java Runtimes (${storage.java_runtimes_count} installed)`,
                      meta: formatMb(storage.java_runtimes_bytes),
                      btn: "Remove Java",
                    },
                  ].map((row) => (
                    <div
                      key={row.scope}
                      className="px-3 py-2.5 flex items-center justify-between gap-3"
                    >
                      <div className="min-w-0">
                        <div className="text-[var(--ink)] font-medium truncate">
                          {row.label}
                        </div>
                        <div className="font-mono text-[11px] text-[var(--muted)]">
                          {row.meta}
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={purgingScope !== null}
                        onClick={() => handlePurge(row.scope, row.label)}
                        className="btn-tactile px-2.5 py-1 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:border-[var(--danger-line)] hover:text-[var(--danger)] text-[11px] text-[var(--ink-2)] shrink-0 disabled:opacity-40"
                      >
                        {purgingScope === row.scope ? "Purging…" : row.btn}
                      </button>
                    </div>
                  ))}
                </div>

                <div className="p-3.5 rounded-[3px] border border-[var(--danger-line)] bg-[var(--danger-soft)] flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <div className="font-semibold text-[var(--ink)]">
                      Total Managed Storage: {formatMb(storage.total_bytes)}
                    </div>
                    <div className="text-[11px] text-[var(--muted)]">
                      Purges temp junk, jar cache, server runners, and old snapshots (keeps installed Java runtimes).
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={purgingScope !== null}
                    onClick={() =>
                      handlePurge("all_leftovers", "All Leftovers & Caches")
                    }
                    className="btn-tactile px-3.5 py-1.5 rounded-[3px] bg-[var(--danger)] text-[var(--accent-ink)] font-semibold text-xs inline-flex items-center gap-1.5 disabled:opacity-40"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    <span>
                      {purgingScope === "all_leftovers"
                        ? "Purging…"
                        : "Purge All Leftovers"}
                    </span>
                  </button>
                </div>
              </>
            )}
          </div>
        ) : (
          <div className="p-5 space-y-3 text-xs max-h-[65vh] overflow-auto">
            <div className="space-y-1">
              <div className="font-semibold text-[var(--ink)]">
                Open-Source Software &amp; Ecosystem Credits
              </div>
              <p className="text-[11px] text-[var(--muted)]">
                Modpack Studio stands on the shoulders of the Minecraft modding and open-source developer ecosystem.
              </p>
            </div>
            <div className="divide-y divide-[var(--border)] rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)]">
              {CREDITS_LIST.map((item) => (
                <div
                  key={item.name}
                  className="px-3.5 py-2.5 flex items-start justify-between gap-3"
                >
                  <div className="min-w-0 space-y-0.5">
                    <div className="flex items-center gap-2">
                      <span className="font-semibold text-[var(--ink)]">
                        {item.name}
                      </span>
                      <span className="px-1.5 py-0.5 rounded bg-[var(--surface-2)] text-[10px] font-mono text-[var(--muted)]">
                        {item.license}
                      </span>
                    </div>
                    <p className="text-[11px] text-[var(--muted)]">
                      {item.role}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      void invoke("open_external_url_cmd", { url: item.url });
                    }}
                    className="shrink-0 text-[11px] text-[var(--accent)] hover:underline inline-flex items-center gap-1 pt-0.5"
                  >
                    <span>Site</span>
                    <ExternalLink className="w-3 h-3" />
                  </button>
                </div>
              ))}
            </div>
            <p className="text-[10.5px] text-[var(--faint)]">
              Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
            </p>
          </div>
        )}

        <div className="px-4 py-3 border-t border-[var(--border)] bg-[var(--bg-well)] flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] text-xs text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
          >
            {tab === "general" ? "Cancel" : "Close"}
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

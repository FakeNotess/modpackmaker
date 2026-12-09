import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  AlertTriangle,
  ExternalLink,
  FileText,
  FlaskConical,
  RefreshCw,
  ShieldAlert,
} from "lucide-react";
import type { ExternalEditor } from "../components/ConfigEditor";
import { SparkProfileView } from "../components/SparkProfileView";
import { TestingAutomationPanel } from "../components/TestingAutomationPanel";
import { Tier1CrashForensicsCard } from "../components/Tier1CrashForensicsCard";
import type { JavaInstallation, WorkspaceSnapshot } from "../types";

interface LogFileInfo {
  relative_path: string;
  name: string;
  kind: string;
  size_bytes: number;
}

interface ParsedLogLine {
  line_number: number;
  level: string;
  text: string;
}

interface ParsedLog {
  relative_path: string;
  total_lines: number;
  error_count: number;
  warn_count: number;
  lines: ParsedLogLine[];
}

interface TestingPageProps {
  workspace: WorkspaceSnapshot;
  javaRuntimes: JavaInstallation[];
  editors: ExternalEditor[];
  serverJarPath: string;
  onServerJarChange: (path: string) => void;
  selectedJava: string;
  onSelectedJavaChange: (path: string) => void;
  onManageJava: () => void;
  onDisableMod: (modSlug: string) => Promise<void>;
  onOpenConfigs: () => void;
  onOpenExternalFile: (relativePath: string, line?: number) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function TestingPage({
  workspace,
  javaRuntimes,
  editors,
  serverJarPath,
  onServerJarChange,
  selectedJava,
  onSelectedJavaChange,
  onManageJava,
  onDisableMod,
  onOpenConfigs,
  onOpenExternalFile,
  onNotify,
}: TestingPageProps) {
  const [subTab, setSubTab] = useState<"suites" | "spark" | "forensics" | "logs">(
    "suites"
  );

  // Logs & Problems state (migrated from removed BottomPanel)
  const [logFiles, setLogFiles] = useState<LogFileInfo[]>([]);
  const [selectedLog, setSelectedLog] = useState<string>("");
  const [parsedLog, setParsedLog] = useState<ParsedLog | null>(null);
  const [logFilter, setLogFilter] = useState<"all" | "error" | "warn">("all");
  const [logSearch, setLogSearch] = useState("");
  const [loadingLog, setLoadingLog] = useState(false);

  const manifest = workspace.manifest!;
  const enabledModCount = manifest.mods.filter((m) => m.enabled).length;
  const detectedRootJars = workspace.tree
    .filter((n) => !n.is_dir && n.name.endsWith(".jar"))
    .map((n) => n.name);

  async function refreshLogList() {
    try {
      const files = await invoke<LogFileInfo[]>("list_log_files_cmd", {
        path: workspace.path,
      });
      setLogFiles(files);
      if (files.length > 0 && !files.some((f) => f.relative_path === selectedLog)) {
        setSelectedLog(files[0].relative_path);
      }
    } catch {
      setLogFiles([]);
    }
  }

  async function loadLog(relPath: string) {
    if (!relPath) return;
    setLoadingLog(true);
    try {
      const data = await invoke<ParsedLog>("read_log_file_cmd", {
        path: workspace.path,
        relativePath: relPath,
        maxLines: 1500,
      });
      setParsedLog(data);
    } catch (err) {
      onNotify("error", `Could not read ${relPath}: ${err}`);
    } finally {
      setLoadingLog(false);
    }
  }

  useEffect(() => {
    if (subTab === "logs") {
      void refreshLogList();
    }
  }, [subTab, workspace.path]);

  useEffect(() => {
    if (subTab === "logs" && selectedLog) {
      void loadLog(selectedLog);
    }
  }, [subTab, selectedLog]);

  const filteredLogLines = (parsedLog?.lines ?? []).filter((l) => {
    if (logFilter === "error" && l.level !== "error") return false;
    if (logFilter === "warn" && l.level !== "error" && l.level !== "warn") {
      return false;
    }
    if (
      logSearch.trim() &&
      !l.text.toLowerCase().includes(logSearch.trim().toLowerCase())
    ) {
      return false;
    }
    return true;
  });

  const diagErrors = workspace.diagnostics.filter(
    (d) => d.severity === "error"
  ).length;

  return (
    <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
      {/* Sub-tabs */}
      <div className="px-5 py-2.5 border-b border-[var(--border)] bg-[var(--surface)]/70 flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="inline-flex rounded-[3px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)]">
          <button
            type="button"
            onClick={() => setSubTab("suites")}
            className={`px-3 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
              subTab === "suites"
                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                : "text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <FlaskConical className="w-3.5 h-3.5" />
            <span>Suites, Smoke Test &amp; Bisect</span>
          </button>
          <button
            type="button"
            onClick={() => setSubTab("spark")}
            className={`px-3 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
              subTab === "spark"
                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                : "text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <Activity className="w-3.5 h-3.5" />
            <span>Spark, GC &amp; RCON</span>
          </button>
          <button
            type="button"
            onClick={() => setSubTab("forensics")}
            className={`px-3 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
              subTab === "forensics"
                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                : "text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <ShieldAlert className="w-3.5 h-3.5" />
            <span>Tier-1 Crash Forensics</span>
          </button>
          <button
            type="button"
            onClick={() => setSubTab("logs")}
            className={`px-3 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
              subTab === "logs"
                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                : "text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <FileText className="w-3.5 h-3.5" />
            <span>Problems &amp; Logs</span>
            {diagErrors > 0 && (
              <span className="px-1.5 rounded-full bg-rose-500/20 text-rose-400 text-[10px] font-mono">
                {diagErrors}
              </span>
            )}
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-auto p-5">
        {subTab === "suites" && (
          <TestingAutomationPanel
            workspacePath={workspace.path}
            mcVersion={manifest.mc_version}
            enabledModCount={enabledModCount}
            detectedRootJars={detectedRootJars}
            javaRuntimes={javaRuntimes}
            serverJarPath={serverJarPath}
            onServerJarChange={onServerJarChange}
            selectedJava={selectedJava}
            onSelectedJavaChange={onSelectedJavaChange}
            onManageJava={onManageJava}
            onDisableCulpritMod={(slug) => void onDisableMod(slug)}
            onOpenExternalFile={onOpenExternalFile}
            onNotify={onNotify}
          />
        )}

        {subTab === "spark" && (
          <SparkProfileView
            workspacePath={workspace.path}
            selectedJava={selectedJava}
            onDisableMod={onDisableMod}
            onOpenConfigs={onOpenConfigs}
            onNotify={onNotify}
          />
        )}

        {subTab === "forensics" && (
          <Tier1CrashForensicsCard
            workspacePath={workspace.path}
            onDisableMod={(slug) => void onDisableMod(slug)}
            onOpenFileInIde={onOpenExternalFile}
            onNotify={onNotify}
          />
        )}

        {subTab === "logs" && (
          <div className="max-w-6xl mx-auto space-y-5 text-xs">
            {/* Workspace Problems */}
            <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
              <div className="flex items-center justify-between">
                <h3 className="font-semibold text-[var(--ink)] flex items-center gap-1.5">
                  <AlertTriangle className="w-4 h-4 text-[var(--accent)]" />
                  <span>Workspace Problems ({workspace.diagnostics.length})</span>
                </h3>
              </div>

              {workspace.diagnostics.length === 0 ? (
                <p className="text-[var(--faint)]">
                  No workspace integrity or latest.log problems detected.
                </p>
              ) : (
                <div className="space-y-1.5">
                  {workspace.diagnostics.map((d, i) => (
                    <div
                      key={i}
                      className="p-2.5 rounded border border-[var(--border)] bg-[var(--bg-well)] flex items-start justify-between gap-3"
                    >
                      <div className="min-w-0 space-y-0.5">
                        <div className="flex items-center gap-2">
                          <span
                            className={`px-1.5 py-0.2 rounded text-[10px] uppercase font-semibold ${
                              d.severity === "error"
                                ? "bg-rose-500/20 text-rose-400"
                                : d.severity === "warning"
                                  ? "bg-amber-500/20 text-amber-400"
                                  : "bg-sky-500/20 text-sky-400"
                            }`}
                          >
                            {d.severity}
                          </span>
                          <span className="font-mono text-[10px] text-[var(--faint)]">
                            {d.source}
                          </span>
                          {d.related_mod && (
                            <span className="px-1.5 py-0.2 rounded bg-[var(--surface)] border border-[var(--border)] font-mono text-[10px] text-[var(--accent)]">
                              {d.related_mod}
                            </span>
                          )}
                        </div>
                        <div className="text-[var(--ink)] break-words">
                          {d.message}
                        </div>
                        {d.suggestion && (
                          <div className="text-[11px] text-[var(--muted)]">
                            {d.suggestion}
                          </div>
                        )}
                      </div>
                      {d.related_mod && (
                        <button
                          type="button"
                          onClick={() => void onDisableMod(d.related_mod!)}
                          className="shrink-0 px-2 py-1 rounded border border-rose-500/30 bg-rose-500/10 text-rose-400 hover:bg-rose-500/20 text-[11px]"
                        >
                          Disable Mod
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </section>

            {/* Structured Log Viewer */}
            <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] flex flex-col overflow-hidden">
              <div className="p-3 border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <select
                    aria-label="Select log file"
                    value={selectedLog}
                    onChange={(e) => setSelectedLog(e.target.value)}
                    className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-xs font-mono text-[var(--ink)]"
                  >
                    {logFiles.length === 0 ? (
                      <option value="">No logs/ or crash-reports/ found</option>
                    ) : (
                      logFiles.map((f) => (
                        <option key={f.relative_path} value={f.relative_path}>
                          {f.relative_path} ({(f.size_bytes / 1024).toFixed(1)} KB)
                        </option>
                      ))
                    )}
                  </select>
                  <button
                    type="button"
                    onClick={() => void refreshLogList()}
                    className="p-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--muted)]"
                    title="Refresh log list"
                  >
                    <RefreshCw className="w-3.5 h-3.5" />
                  </button>
                  {selectedLog && (
                    <button
                      type="button"
                      onClick={() => onOpenExternalFile(selectedLog)}
                      className="px-2 py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1"
                    >
                      <ExternalLink className="w-3 h-3" />
                      <span>
                        Open in {editors[0]?.label ?? "External Editor"}
                      </span>
                    </button>
                  )}
                </div>

                <div className="flex items-center gap-2">
                  <select
                    aria-label="Log severity filter"
                    value={logFilter}
                    onChange={(e) =>
                      setLogFilter(e.target.value as "all" | "error" | "warn")
                    }
                    className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px]"
                  >
                    <option value="all">All ({parsedLog?.total_lines ?? 0})</option>
                    <option value="error">
                      Errors ({parsedLog?.error_count ?? 0})
                    </option>
                    <option value="warn">
                      Warnings+ ({(parsedLog?.error_count ?? 0) + (parsedLog?.warn_count ?? 0)})
                    </option>
                  </select>
                  <input
                    type="search"
                    value={logSearch}
                    onChange={(e) => setLogSearch(e.target.value)}
                    placeholder="Filter log lines…"
                    className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px]"
                  />
                </div>
              </div>

              <div className="h-96 overflow-auto bg-[var(--bg-well)] p-3 font-mono text-[11px] leading-relaxed select-text">
                {loadingLog ? (
                  <p className="text-[var(--faint)]">Loading log…</p>
                ) : filteredLogLines.length === 0 ? (
                  <p className="text-[var(--faint)]">No matching log lines.</p>
                ) : (
                  filteredLogLines.map((l) => (
                    <div
                      key={l.line_number}
                      className={`whitespace-pre-wrap break-all ${
                        l.level === "error"
                          ? "text-rose-400"
                          : l.level === "warn"
                            ? "text-amber-300"
                            : "text-[var(--ink-2)]"
                      }`}
                    >
                      <span className="text-[var(--faint)] mr-2 select-none">
                        {l.line_number}
                      </span>
                      {l.text}
                    </div>
                  ))
                )}
              </div>
            </section>
          </div>
        )}
      </div>
    </div>
  );
}

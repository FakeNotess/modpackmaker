import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ExternalEditor } from "./ConfigEditor";
import { ContextMenu, ContextMenuItem, ContextMenuState } from "./ContextMenu";

export type BottomTab = "problems" | "logs" | "terminal";

export interface DiagnosticItem {
  severity: "error" | "warning" | "info";
  source: string;
  message: string;
  suggestion: string | null;
  related_mod?: string | null;
}

interface LogFileInfo {
  relative_path: string;
  name: string;
  kind: string;
  size_bytes: number;
}

interface LogLine {
  line_number: number;
  level: string;
  text: string;
}

interface ParsedLog {
  relative_path: string;
  total_lines: usizeLike;
  truncated: boolean;
  lines: LogLine[];
}

interface Tier1ForensicsReport {
  log_path: string;
  signature: string;
  summary: string;
  exception_class: string | null;
  exception_message: string | null;
  first_blamed_frame: string | null;
  culprit_mod: string | null;
  culprit_pw_toml: string | null;
  confidence: string;
  implicated_file: string | null;
  implicated_line: number | null;
  mixin_target_class: string | null;
}

type usizeLike = number;

interface CommandOutput {
  stdout: string;
  stderr: string;
  exit_code: number;
}

interface TerminalEntry {
  id: number;
  command: string;
  stdout: string;
  stderr: string;
  exitCode: number | null;
  running: boolean;
}

interface BottomPanelProps {
  workspacePath: string;
  activeTab: BottomTab;
  onChangeTab: (tab: BottomTab) => void;
  onClose: () => void;
  diagnostics: DiagnosticItem[];
  editors: ExternalEditor[];
  onStatus: (msg: string) => void;
  onRefreshWorkspace: () => void;
  onDisableMod?: (modSlug: string) => void;
  height?: number;
}

export function BottomPanel({
  workspacePath,
  activeTab,
  onChangeTab,
  onClose,
  diagnostics,
  editors,
  onStatus,
  onRefreshWorkspace,
  onDisableMod,
  height = 256,
}: BottomPanelProps) {
  // Log Viewer state
  const [logFiles, setLogFiles] = useState<LogFileInfo[]>([]);
  const [selectedLog, setSelectedLog] = useState<string>("");
  const [parsedLog, setParsedLog] = useState<ParsedLog | null>(null);
  const [culpritReport, setCulpritReport] = useState<Tier1ForensicsReport | null>(null);
  const [logLevelFilter, setLogLevelFilter] = useState<string>("all");
  const [logSearch, setLogSearch] = useState("");
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);
  const logContainerRef = useRef<HTMLDivElement | null>(null);
  const logFileInputRef = useRef<HTMLInputElement | null>(null);

  // Terminal state
  const [cmdInput, setCmdInput] = useState("");
  const [history, setHistory] = useState<string[]>([]);
  const [historyIdx, setHistoryIdx] = useState<number>(-1);
  const [entries, setEntries] = useState<TerminalEntry[]>([]);
  const termEndRef = useRef<HTMLDivElement | null>(null);
  const nextIdRef = useRef(1);

  async function refreshLogList() {
    try {
      const files = await invoke<LogFileInfo[]>("list_log_files_cmd", {
        path: workspacePath,
      });
      setLogFiles(files);
      if (files.length > 0 && !files.some((f) => f.relative_path === selectedLog)) {
        setSelectedLog(files[0].relative_path);
      } else if (files.length === 0) {
        setSelectedLog("");
        setParsedLog(null);
      }
    } catch (err) {
      onStatus(`Failed to list logs: ${err}`);
    }
  }

  async function loadLog(relPath: string) {
    if (!relPath) return;
    try {
      const data = await invoke<ParsedLog>("read_log_file_cmd", {
        path: workspacePath,
        relativePath: relPath,
        maxLines: 1500,
      });
      setParsedLog(data);
      invoke<Tier1ForensicsReport>("forensics_parse_log_cmd", {
        path: workspacePath,
        logPath: relPath,
      })
        .then(setCulpritReport)
        .catch(() => setCulpritReport(null));
    } catch (err) {
      onStatus(`Failed to read ${relPath}: ${err}`);
    }
  }

  async function importDroppedLog(file: File) {
    try {
      const text = await file.text();
      const lines = text.split(/\r?\n/).slice(-1500).map((t, idx) => ({
        line_number: idx + 1,
        level: t.includes("ERROR") || t.includes("FATAL")
          ? "error"
          : t.includes("WARN")
            ? "warn"
            : "info",
        text: t,
      }));
      setParsedLog({
        relative_path: file.name,
        total_lines: lines.length,
        truncated: false,
        lines,
      });
      const report = await invoke<Tier1ForensicsReport>("forensics_parse_text_cmd", {
        path: workspacePath,
        displayName: file.name,
        rawText: text,
      });
      setCulpritReport(report);
      onStatus(`Analyzed imported log: ${file.name}`);
    } catch (err) {
      onStatus(`Failed to analyze log: ${err}`);
    }
  }

  useEffect(() => {
    if (activeTab === "logs") {
      refreshLogList();
    }
  }, [workspacePath, activeTab]);

  useEffect(() => {
    if (activeTab === "logs" && selectedLog) {
      loadLog(selectedLog);
    }
  }, [selectedLog, activeTab]);

  useEffect(() => {
    termEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [entries]);

  const logCounts = useMemo(() => {
    const lines = parsedLog?.lines ?? [];
    let error = 0;
    let warn = 0;
    let info = 0;
    for (const l of lines) {
      if (l.level === "error") error++;
      else if (l.level === "warn") warn++;
      else if (l.level === "info") info++;
    }
    return { total: lines.length, error, warn, info };
  }, [parsedLog]);

  const filteredLogLines = useMemo(() => {
    const q = logSearch.trim().toLowerCase();
    return (parsedLog?.lines ?? []).filter((l) => {
      if (logLevelFilter !== "all" && l.level !== logLevelFilter) return false;
      if (q && !l.text.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [parsedLog, logLevelFilter, logSearch]);

  async function runCommand(rawCmd: string) {
    const cmd = rawCmd.trim();
    if (!cmd) return;

    const id = nextIdRef.current++;
    setEntries((prev) => [
      ...prev.slice(-39),
      { id, command: cmd, stdout: "", stderr: "", exitCode: null, running: true },
    ]);
    setHistory((prev) => [cmd, ...prev.slice(0, 49)]);
    setHistoryIdx(-1);
    setCmdInput("");

    try {
      const res = await invoke<CommandOutput>("run_workspace_command", {
        path: workspacePath,
        command: cmd,
      });
      const MAX_OUT = 65_536;
      const trimOut = (s: string) =>
        s.length > MAX_OUT ? `…(truncated)\n${s.slice(-MAX_OUT)}` : s;
      setEntries((prev) =>
        prev.map((e) =>
          e.id === id
            ? {
                ...e,
                stdout: trimOut(res.stdout),
                stderr: trimOut(res.stderr),
                exitCode: res.exit_code,
                running: false,
              }
            : e
        )
      );
      if (cmd.startsWith("modpack")) {
        onRefreshWorkspace();
      }
    } catch (err) {
      setEntries((prev) =>
        prev.map((e) =>
          e.id === id
            ? {
                ...e,
                stderr: String(err),
                exitCode: 1,
                running: false,
              }
            : e
        )
      );
    }
  }

  return (
    <div
      style={{ height }}
      className="shrink-0 border-t border-[var(--border)] bg-[var(--surface)] flex flex-col"
    >
      {/* Tab Header */}
      <div className="h-8 shrink-0 px-3 border-b border-[var(--border)] flex items-center justify-between text-xs">
        <div className="flex items-center gap-1" role="tablist">
          {(
            [
              ["problems", `Problems (${diagnostics.length})`],
              ["logs", "Log Viewer"],
              ["terminal", "Terminal"],
            ] as [BottomTab, string][]
          ).map(([tab, label]) => (
            <button
              key={tab}
              type="button"
              role="tab"
              aria-selected={activeTab === tab}
              onClick={() => onChangeTab(tab)}
              className={`px-2.5 py-1 rounded-t text-xs font-medium transition-colors border-b-2 ${
                activeTab === tab
                  ? "border-[var(--accent)] text-[var(--ink)]"
                  : "border-transparent text-[var(--muted)] hover:text-[var(--ink-2)]"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <button
          type="button"
          onClick={onClose}
          aria-label="Close bottom panel"
          className="text-[var(--muted)] hover:text-[var(--ink-2)] px-1.5"
        >
          ×
        </button>
      </div>

      {/* PROBLEMS TAB */}
      {activeTab === "problems" && (
        <div className="flex-1 overflow-auto p-2 space-y-1.5 text-xs">
          {diagnostics.length === 0 ? (
            <div className="text-[var(--faint)] p-2">
              No problems detected in workspace or logs.
            </div>
          ) : (
            diagnostics.map((d, idx) => (
              <div
                key={idx}
                onContextMenu={(e) => {
                  e.preventDefault();
                  const items: ContextMenuItem[] = [
                    {
                      id: "copy-diag",
                      label: "Copy Diagnostic Message",
                      onClick: () => {
                        navigator.clipboard?.writeText(`[${d.source}] ${d.message}`);
                        onStatus("Copied diagnostic message");
                      },
                    },
                    {
                      id: "refresh-ws",
                      label: "Re-check Workspace",
                      onClick: onRefreshWorkspace,
                    },
                  ];
                  if (d.related_mod && onDisableMod) {
                    items.push({
                      id: "disable-rel",
                      label: `Disable ${d.related_mod}`,
                      danger: true,
                      separatorBefore: true,
                      onClick: () => onDisableMod(d.related_mod!),
                    });
                  }
                  setCtxMenu({ x: e.clientX, y: e.clientY, items });
                }}
                className="p-2 rounded border border-[var(--border)] bg-[var(--bg-well)]"
              >
                <div className="flex items-center gap-2">
                  <span
                    className={`uppercase text-[10px] font-bold ${
                      d.severity === "error"
                        ? "text-[var(--danger)]"
                        : d.severity === "warning"
                          ? "text-[var(--danger)]"
                          : "text-sky-400"
                    }`}
                  >
                    {d.severity}
                  </span>
                  <span className="text-[var(--faint)] font-mono">[{d.source}]</span>
                  <span className="text-[var(--ink-2)]">{d.message}</span>
                </div>
                {d.suggestion && (
                  <div className="text-[11px] text-[var(--muted)] mt-1 flex items-center justify-between gap-2">
                    <span>Fix: {d.suggestion}</span>
                    {d.related_mod && onDisableMod && (
                      <button
                        type="button"
                        onClick={() => onDisableMod(d.related_mod!)}
                        className="shrink-0 px-2 py-0.5 rounded border border-[var(--danger-line)] bg-[var(--danger-soft)] text-[var(--danger)] hover:bg-amber-500/25 text-[11px]"
                      >
                        Disable {d.related_mod}
                      </button>
                    )}
                  </div>
                )}
              </div>
            ))
          )}
        </div>
      )}

      {/* LOG VIEWER TAB */}
      {activeTab === "logs" && (
        <div
          className="flex-1 flex flex-col min-h-0"
          onDragOver={(e) => e.preventDefault()}
          onDrop={(e) => {
            e.preventDefault();
            const f = e.dataTransfer.files?.[0];
            if (f) importDroppedLog(f);
          }}
        >
          <div className="px-3 py-1.5 border-b border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center gap-2 text-xs">
            <select
              aria-label="Select log or crash report"
              value={selectedLog}
              onChange={(e) => setSelectedLog(e.target.value)}
              className="bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink-2)] max-w-xs"
            >
              {logFiles.length === 0 ? (
                <option value="">No logs or crash reports found</option>
              ) : (
                logFiles.map((f) => (
                  <option key={f.relative_path} value={f.relative_path}>
                    {f.kind === "crash" ? "[CRASH] " : ""}
                    {f.relative_path} ({Math.max(1, Math.round(f.size_bytes / 1024))} KB)
                  </option>
                ))
              )}
            </select>

            <input
              ref={logFileInputRef}
              type="file"
              accept=".log,.txt"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) importDroppedLog(f);
              }}
            />
            <button
              type="button"
              onClick={() => logFileInputRef.current?.click()}
              className="px-2 py-1 rounded border border-[var(--border)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
              title="Drop or import an external latest.log or crash report for Tier 1 analysis"
            >
              + Import / Drop Log
            </button>

            <button
              type="button"
              onClick={() => {
                refreshLogList();
                if (selectedLog) loadLog(selectedLog);
              }}
              className="px-2 py-1 rounded border border-[var(--border)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
            >
              ↻ Refresh
            </button>

            <div className="inline-flex rounded bg-[var(--surface)] border border-[var(--border)] p-0.5 text-[11px]">
              {(
                [
                  ["all", `All (${logCounts.total})`],
                  ["error", `Errors (${logCounts.error})`],
                  ["warn", `Warn (${logCounts.warn})`],
                  ["info", `Info (${logCounts.info})`],
                ] as [string, string][]
              ).map(([lvl, label]) => (
                <button
                  key={lvl}
                  type="button"
                  onClick={() => setLogLevelFilter(lvl)}
                  className={`px-2 py-0.5 rounded ${
                    logLevelFilter === lvl
                      ? lvl === "error"
                        ? "bg-red-500/25 text-[var(--danger)]"
                        : lvl === "warn"
                          ? "bg-amber-500/25 text-[var(--danger)]"
                          : "bg-[var(--surface-2)] text-[var(--ink)]"
                      : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            <input
              type="search"
              aria-label="Filter log lines"
              value={logSearch}
              onChange={(e) => setLogSearch(e.target.value)}
              placeholder="Search log…"
              className="flex-1 min-w-36 bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink-2)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
            />

            {selectedLog && (
              <>
                <button
                  type="button"
                  onClick={() => {
                    if (logContainerRef.current) {
                      logContainerRef.current.scrollTop =
                        logContainerRef.current.scrollHeight;
                    }
                  }}
                  className="px-2 py-1 rounded border border-[var(--border)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] text-[11px]"
                >
                  ↓ Bottom
                </button>
                <select
                  aria-label="Open log in external app"
                  value=""
                  onChange={(e) => {
                    const editorId = e.target.value;
                    if (!editorId) return;
                    invoke("open_file_in_app", {
                      path: workspacePath,
                      relativePath: selectedLog,
                      editorId,
                    }).catch((err) => onStatus(`Open failed: ${err}`));
                  }}
                  className="bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 text-[11px] text-[var(--ink-2)]"
                >
                  <option value="">Open in App…</option>
                  {editors.map((ed) => (
                    <option key={ed.id} value={ed.id}>
                      {ed.label}
                    </option>
                  ))}
                </select>
              </>
            )}
          </div>

          {/* Pinned Tier 1 Culprit Attribution Banner */}
          {culpritReport && culpritReport.signature !== "unknown" && (
            <div className="px-3 py-2 border-b border-[var(--danger-line)] bg-[var(--danger-soft)] flex flex-wrap items-center justify-between gap-2 text-xs">
              <div className="min-w-0 space-y-0.5">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="px-1.5 py-0.5 rounded bg-red-500/20 text-[var(--danger)] font-mono text-[10px] uppercase font-bold">
                    {culpritReport.signature.replace("_", " ")}
                  </span>
                  {culpritReport.culprit_mod && (
                    <span className="font-mono font-semibold text-[var(--ink)]">
                      Culprit: {culpritReport.culprit_mod} ({culpritReport.confidence})
                    </span>
                  )}
                  {culpritReport.implicated_file && (
                    <span className="font-mono text-[11px] text-[var(--muted)]">
                      {culpritReport.implicated_file}
                      {culpritReport.implicated_line ? `:${culpritReport.implicated_line}` : ""}
                    </span>
                  )}
                </div>
                <div className="text-[11px] text-[var(--ink-2)] truncate">
                  {culpritReport.summary}
                  {culpritReport.mixin_target_class
                    ? ` (Target: ${culpritReport.mixin_target_class})`
                    : ""}
                </div>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                {culpritReport.culprit_mod && onDisableMod && (
                  <button
                    type="button"
                    onClick={() => onDisableMod(culpritReport.culprit_mod!)}
                    className="px-2.5 py-1 rounded border border-[var(--danger-line)] bg-[var(--surface)] text-[var(--danger)] hover:bg-red-500/20 font-medium text-[11px]"
                  >
                    Disable {culpritReport.culprit_mod}
                  </button>
                )}
              </div>
            </div>
          )}

          <div
            ref={logContainerRef}
            className="flex-1 overflow-auto bg-[var(--bg-well)] font-mono text-[11px] p-2 space-y-0.5 select-text"
          >
            {!parsedLog ? (
              <div className="text-[var(--faint)] p-2">
                No `logs/latest.log` or `crash-reports/*.txt` found in this
                workspace yet.
              </div>
            ) : filteredLogLines.length === 0 ? (
              <div className="text-[var(--faint)] p-2">
                No log lines match the current filter.
              </div>
            ) : (
              <>
                {parsedLog.truncated && (
                  <div className="text-[var(--faint)] pb-1 border-b border-[var(--border)]">
                    … showing last {parsedLog.lines.length} of{" "}
                    {parsedLog.total_lines} lines
                  </div>
                )}
                {filteredLogLines.map((line) => (
                  <div
                    key={line.line_number}
                    className={`flex gap-2 leading-relaxed whitespace-pre-wrap break-all ${
                      line.level === "error"
                        ? "text-[var(--danger)] bg-red-500/5"
                        : line.level === "warn"
                          ? "text-[var(--danger)] bg-amber-500/5"
                          : line.level === "debug"
                            ? "text-[var(--faint)]"
                            : "text-[var(--ink-2)]"
                    }`}
                  >
                    <span className="w-10 shrink-0 text-right text-[var(--faint)] select-none">
                      {line.line_number}
                    </span>
                    <span>{line.text}</span>
                  </div>
                ))}
              </>
            )}
          </div>
        </div>
      )}

      {/* INTEGRATED TERMINAL TAB */}
      {activeTab === "terminal" && (
        <div className="flex-1 flex flex-col min-h-0 bg-[var(--bg-well)] font-mono text-xs">
          {/* Quick Command Chips */}
          <div className="px-3 py-1.5 border-b border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
              <span className="text-[var(--faint)] font-sans">Quick:</span>
              {[
                "modpack doctor",
                "modpack sync",
                "modpack update --dry-run",
                "java -version",
              ].map((preset) => (
                <button
                  key={preset}
                  type="button"
                  onClick={() => runCommand(preset)}
                  className="px-2 py-0.5 rounded bg-[var(--surface)] border border-[var(--border)] text-[var(--ink-2)] hover:border-[var(--accent-line)] hover:text-white"
                >
                  {preset}
                </button>
              ))}
            </div>
            <button
              type="button"
              onClick={() => setEntries([])}
              className="text-[11px] font-sans text-[var(--muted)] hover:text-[var(--ink-2)]"
            >
              Clear
            </button>
          </div>

          {/* Output History */}
          <div className="flex-1 overflow-auto p-3 space-y-3 select-text">
            {entries.length === 0 ? (
              <div className="text-[var(--faint)] text-[11px]">
                Integrated terminal rooted at{" "}
                <span className="text-[var(--ink-2)]">{workspacePath}</span>. Type any
                PowerShell or <span className="text-[var(--accent)]">modpack</span>{" "}
                CLI command below.
              </div>
            ) : (
              entries.map((entry) => (
                <div key={entry.id} className="space-y-1">
                  <div className="flex items-center gap-2 text-[var(--accent)]">
                    <span className="text-[var(--accent)]">❯</span>
                    <span>{entry.command}</span>
                    {entry.running && (
                      <span className="text-[10px] text-[var(--danger)] animate-pulse">
                        running…
                      </span>
                    )}
                    {!entry.running && entry.exitCode !== null && entry.exitCode !== 0 && (
                      <span className="text-[10px] text-[var(--danger)]">
                        exit {entry.exitCode}
                      </span>
                    )}
                  </div>
                  {entry.stdout && (
                    <pre className="text-[var(--ink-2)] whitespace-pre-wrap break-words text-[11px] pl-4">
                      {entry.stdout}
                    </pre>
                  )}
                  {entry.stderr && (
                    <pre className="text-[var(--danger)] whitespace-pre-wrap break-words text-[11px] pl-4">
                      {entry.stderr}
                    </pre>
                  )}
                </div>
              ))
            )}
            <div ref={termEndRef} />
          </div>

          {/* Command Prompt Input */}
          <div className="px-3 py-2 border-t border-[var(--border)] flex items-center gap-2 bg-[var(--bg-well)]">
            <span className="text-[var(--accent)] font-bold">❯</span>
            <input
              type="text"
              aria-label="Terminal command input"
              value={cmdInput}
              onChange={(e) => setCmdInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  runCommand(cmdInput);
                } else if (e.key === "ArrowUp") {
                  e.preventDefault();
                  if (history.length > 0) {
                    const nextIdx = Math.min(historyIdx + 1, history.length - 1);
                    setHistoryIdx(nextIdx);
                    setCmdInput(history[nextIdx]);
                  }
                } else if (e.key === "ArrowDown") {
                  e.preventDefault();
                  if (historyIdx <= 0) {
                    setHistoryIdx(-1);
                    setCmdInput("");
                  } else {
                    const nextIdx = historyIdx - 1;
                    setHistoryIdx(nextIdx);
                    setCmdInput(history[nextIdx]);
                  }
                }
              }}
              placeholder="Run command (e.g. modpack search create, modpack doctor, dir)…"
              className="flex-1 bg-transparent text-[var(--ink)] placeholder:text-[var(--faint)] focus:outline-none text-xs"
            />
          </div>
        </div>
      )}
      <ContextMenu menu={ctxMenu} onClose={() => setCtxMenu(null)} />
    </div>
  );
}

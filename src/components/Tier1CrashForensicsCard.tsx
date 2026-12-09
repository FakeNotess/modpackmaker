import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  CheckCircle2,
  FileCode2,
  FileWarning,
  RefreshCw,
  SearchCheck,
  ShieldAlert,
  Upload,
} from "lucide-react";
import { ContextMenu, ContextMenuItem, ContextMenuState } from "./ContextMenu";

interface LogFileInfo {
  relative_path: string;
  name: string;
  kind: string;
  size_bytes: number;
}

interface SuspectMod {
  mod_slug: string;
  mod_name: string;
  pw_toml_path: string;
  confidence: string;
  reason: string;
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
  suspects: SuspectMod[];
  implicated_file: string | null;
  implicated_line: number | null;
  mixin_target_class: string | null;
  mixin_source_class: string | null;
}

interface Tier1CrashForensicsCardProps {
  workspacePath: string;
  onDisableMod?: (modSlug: string) => void;
  onOpenFileInIde?: (relativePath: string, line?: number) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function Tier1CrashForensicsCard({
  workspacePath,
  onDisableMod,
  onOpenFileInIde,
  onNotify,
}: Tier1CrashForensicsCardProps) {
  const [logFiles, setLogFiles] = useState<LogFileInfo[]>([]);
  const [selectedLog, setSelectedLog] = useState<string>("");
  const [report, setReport] = useState<Tier1ForensicsReport | null>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [pasteOpen, setPasteOpen] = useState(false);
  const [pastedText, setPastedText] = useState("");
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  async function refreshLogs(autoAnalyzeNewest = false) {
    try {
      const files = await invoke<LogFileInfo[]>("list_log_files_cmd", {
        path: workspacePath,
      });
      setLogFiles(files);
      if (files.length > 0) {
        const preferred =
          files.find((f) => f.kind === "crash")?.relative_path ??
          files[0].relative_path;
        setSelectedLog((prev) =>
          files.some((f) => f.relative_path === prev) ? prev : preferred
        );
        if (autoAnalyzeNewest) {
          analyzeWorkspaceLog(preferred);
        }
      } else {
        setSelectedLog("");
      }
    } catch {
      // ignore in browser preview
    }
  }

  useEffect(() => {
    setReport(null);
    refreshLogs(true);
  }, [workspacePath]);

  async function analyzeWorkspaceLog(relPath: string) {
    if (!relPath) return;
    setAnalyzing(true);
    try {
      const res = await invoke<Tier1ForensicsReport>("forensics_parse_log_cmd", {
        path: workspacePath,
        logPath: relPath,
      });
      setReport(res);
    } catch (err) {
      onNotify("error", `Crash analysis failed: ${err}`);
    } finally {
      setAnalyzing(false);
    }
  }

  async function analyzeRawText(displayName: string, rawText: string) {
    if (!rawText.trim()) return;
    setAnalyzing(true);
    try {
      const res = await invoke<Tier1ForensicsReport>("forensics_parse_text_cmd", {
        path: workspacePath,
        displayName,
        rawText,
      });
      setReport(res);
      onNotify("info", `Analyzed ${displayName}`);
    } catch (err) {
      onNotify("error", `Crash analysis failed: ${err}`);
    } finally {
      setAnalyzing(false);
    }
  }

  async function handleFileImport(file: File) {
    const text = await file.text();
    await analyzeRawText(file.name, text);
  }

  const hasFault = report && report.signature !== "unknown";

  return (
    <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] overflow-hidden">
      {/* Header */}
      <div className="px-4 py-3 border-b border-[var(--border)] bg-[var(--surface-2)] flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <ShieldAlert className="w-4 h-4 text-[var(--accent)]" />
          <div>
            <h3 className="text-sm font-semibold text-[var(--ink)]">
              Level 1 Crash &amp; Log Forensics
            </h3>
            <p className="text-[11px] text-[var(--muted)]">
              Instant deterministic culprit attribution for Mixin conflicts, Watchdog hangs, missing dependencies, and KubeJS errors.
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={() => refreshLogs(false)}
          className="px-2.5 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] text-[11px] text-[var(--ink-2)] hover:text-[var(--ink)] inline-flex items-center gap-1"
        >
          <RefreshCw className="w-3 h-3" />
          <span>Rescan Logs</span>
        </button>
      </div>

      <div className="p-4 space-y-4">
        {/* Source Picker + Dropzone */}
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
          {/* Workspace crash-reports & logs selector */}
          <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3 space-y-2">
            <span className="spec-label block">Workspace Crash Reports &amp; Logs</span>
            <div className="flex gap-2">
              <select
                aria-label="Select workspace crash report or log"
                value={selectedLog}
                onChange={(e) => setSelectedLog(e.target.value)}
                className="flex-1 min-w-0 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-xs text-[var(--ink)]"
              >
                {logFiles.length === 0 ? (
                  <option value="">No crash reports or latest.log detected</option>
                ) : (
                  logFiles.map((f) => (
                    <option key={f.relative_path} value={f.relative_path}>
                      {f.kind === "crash" ? "[CRASH] " : ""}
                      {f.relative_path} ({Math.max(1, Math.round(f.size_bytes / 1024))} KB)
                    </option>
                  ))
                )}
              </select>
              <button
                type="button"
                disabled={!selectedLog || analyzing}
                onClick={() => analyzeWorkspaceLog(selectedLog)}
                className="px-3 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-40 text-[var(--accent-ink)] text-xs font-semibold inline-flex items-center gap-1.5 shrink-0"
              >
                <SearchCheck className="w-3.5 h-3.5" />
                <span>{analyzing ? "Analyzing…" : "Analyze"}</span>
              </button>
            </div>
            <button
              type="button"
              onClick={() => setPasteOpen((v) => !v)}
              className="text-[11px] text-[var(--muted)] hover:text-[var(--accent)] underline"
            >
              {pasteOpen ? "Hide paste box" : "Or paste raw stack trace / log snippet"}
            </button>
          </div>

          {/* Drag-and-Drop External Log Zone */}
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setDragging(true);
            }}
            onDragLeave={() => setDragging(false)}
            onDrop={(e) => {
              e.preventDefault();
              setDragging(false);
              const f = e.dataTransfer.files?.[0];
              if (f) handleFileImport(f);
            }}
            onClick={() => fileInputRef.current?.click()}
            role="button"
            tabIndex={0}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") fileInputRef.current?.click();
            }}
            className={`rounded-[3px] border border-dashed p-3 flex items-center justify-center gap-3 cursor-pointer transition-colors ${
              dragging
                ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                : "border-[var(--border-strong)] bg-[var(--bg-well)] hover:border-[var(--accent)]"
            }`}
          >
            <input
              ref={fileInputRef}
              type="file"
              accept=".log,.txt"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) handleFileImport(f);
              }}
            />
            <Upload className="w-4 h-4 text-[var(--accent)] shrink-0" />
            <div className="text-xs">
              <div className="font-medium text-[var(--ink)]">
                Drop external crash report or log file here
              </div>
              <div className="text-[11px] text-[var(--muted)]">
                Supports crash-*.txt, latest.log, debug.log, hs_err_pid*.log
              </div>
            </div>
          </div>
        </div>

        {/* Optional Paste Box */}
        {pasteOpen && (
          <div className="space-y-2">
            <textarea
              value={pastedText}
              onChange={(e) => setPastedText(e.target.value)}
              rows={5}
              placeholder="Paste crash report or exception stack trace here…"
              className="w-full rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-2.5 font-mono text-[11px] text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
            />
            <button
              type="button"
              disabled={!pastedText.trim() || analyzing}
              onClick={() => analyzeRawText("pasted-log.txt", pastedText)}
              className="px-3 py-1.5 rounded-[3px] bg-[var(--accent)] text-[var(--accent-ink)] text-xs font-semibold disabled:opacity-40"
            >
              Analyze Pasted Text
            </button>
          </div>
        )}

        {/* Tier 1 Result Panel */}
        {report && (
          <div
            className={`rounded-[4px] border p-4 space-y-3 ${
              hasFault
                ? "border-[var(--danger-line)] bg-[var(--danger-soft)]"
                : "border-[var(--ok-line)] bg-[var(--ok-soft)]"
            }`}
          >
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="space-y-1 min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  {hasFault ? (
                    <AlertTriangle className="w-4 h-4 text-[var(--danger)] shrink-0" />
                  ) : (
                    <CheckCircle2 className="w-4 h-4 text-[var(--ok)] shrink-0" />
                  )}
                  <span className="px-2 py-0.5 rounded font-mono text-[10px] uppercase font-bold bg-[var(--surface)] border border-[var(--border)] text-[var(--ink)]">
                    {report.signature.replace(/_/g, " ")}
                  </span>
                  <span className="text-xs font-mono text-[var(--muted)] truncate">
                    {report.log_path}
                  </span>
                </div>
                <p className="text-xs font-medium text-[var(--ink)]">
                  {report.summary}
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2 shrink-0">
                {report.implicated_file && onOpenFileInIde && (
                  <button
                    type="button"
                    onClick={() =>
                      onOpenFileInIde(
                        report.implicated_file!,
                        report.implicated_line ?? undefined
                      )
                    }
                    className="px-2.5 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] text-xs text-[var(--ink)] hover:border-[var(--accent)] inline-flex items-center gap-1.5"
                  >
                    <FileCode2 className="w-3.5 h-3.5 text-[var(--accent)]" />
                    <span>
                      Open {report.implicated_file}
                      {report.implicated_line ? `:${report.implicated_line}` : ""}
                    </span>
                  </button>
                )}
                {report.culprit_mod && onDisableMod && (
                  <button
                    type="button"
                    onClick={() => onDisableMod(report.culprit_mod!)}
                    className="px-3 py-1.5 rounded-[3px] bg-[var(--danger)] text-white text-xs font-semibold hover:opacity-90"
                  >
                    Disable {report.culprit_mod}
                  </button>
                )}
              </div>
            </div>

            {/* Primary Attribution Details */}
            {hasFault && (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5 text-xs">
                {report.culprit_mod && (
                  <div className="rounded-[3px] border border-[var(--border)] bg-[var(--surface)] p-2.5 space-y-0.5">
                    <span className="spec-label">Primary Blamed Mod</span>
                    <div className="font-mono font-semibold text-[var(--ink)] flex items-center gap-2">
                      <span>{report.culprit_mod}</span>
                      <span className="px-1.5 py-0.5 rounded text-[10px] bg-[var(--accent-soft)] text-[var(--accent)]">
                        {report.confidence} confidence
                      </span>
                    </div>
                    {report.culprit_pw_toml && (
                      <div className="text-[11px] font-mono text-[var(--muted)]">
                        {report.culprit_pw_toml}
                      </div>
                    )}
                  </div>
                )}

                {(report.exception_class || report.mixin_target_class) && (
                  <div className="rounded-[3px] border border-[var(--border)] bg-[var(--surface)] p-2.5 space-y-0.5 min-w-0">
                    <span className="spec-label">Exception / Mixin Target</span>
                    {report.exception_class && (
                      <div className="font-mono text-[11px] text-[var(--danger)] truncate">
                        {report.exception_class}
                      </div>
                    )}
                    {report.exception_message && (
                      <div className="text-[11px] text-[var(--ink-2)] truncate" title={report.exception_message}>
                        {report.exception_message}
                      </div>
                    )}
                    {report.mixin_target_class && (
                      <div className="text-[11px] font-mono text-[var(--muted)] truncate">
                        Target: {report.mixin_target_class}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}

            {report.first_blamed_frame && (
              <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] px-3 py-2 font-mono text-[11px] text-[var(--ink-2)] overflow-x-auto">
                <span className="text-[var(--faint)] mr-2">First Mod Frame:</span>
                {report.first_blamed_frame}
              </div>
            )}

            {/* Ranked Suspects List */}
            {report.suspects.length > 0 && (
              <div className="space-y-1.5">
                <span className="spec-label block">
                  Suspected Mods ({report.suspects.length})
                </span>
                <div className="divide-y divide-[var(--border)] rounded-[3px] border border-[var(--border)] bg-[var(--surface)]">
                  {report.suspects.map((s, idx) => (
                    <div
                      key={`${s.mod_slug}-${idx}`}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        const items: ContextMenuItem[] = [
                          {
                            id: "copy-suspect",
                            label: `Copy Mod Slug (${s.mod_slug})`,
                            onClick: () => {
                              navigator.clipboard?.writeText(s.mod_slug);
                              onNotify("info", `Copied ${s.mod_slug}`);
                            },
                          },
                        ];
                        if (onOpenFileInIde && s.pw_toml_path) {
                          items.push({
                            id: "open-pw",
                            label: `Open ${s.pw_toml_path} in IDE`,
                            onClick: () => onOpenFileInIde(s.pw_toml_path),
                          });
                        }
                        if (onDisableMod) {
                          items.push({
                            id: "disable-suspect",
                            label: `Disable ${s.mod_slug}`,
                            danger: true,
                            separatorBefore: true,
                            onClick: () => onDisableMod(s.mod_slug),
                          });
                        }
                        setCtxMenu({ x: e.clientX, y: e.clientY, items });
                      }}
                      className="px-3 py-2 flex flex-wrap items-center justify-between gap-2 text-xs"
                    >
                      <div className="flex items-center gap-2 min-w-0">
                        <FileWarning className="w-3.5 h-3.5 text-[var(--danger)] shrink-0" />
                        <span className="font-mono font-semibold text-[var(--ink)]">
                          {s.mod_slug}
                        </span>
                        <span className="px-1.5 py-0.5 rounded text-[10px] font-mono bg-[var(--surface-2)] text-[var(--muted)]">
                          {s.confidence}
                        </span>
                        <span className="text-[11px] text-[var(--muted)] truncate">
                          {s.reason}
                        </span>
                      </div>
                      {onDisableMod && (
                        <button
                          type="button"
                          onClick={() => onDisableMod(s.mod_slug)}
                          className="px-2 py-0.5 rounded border border-[var(--danger-line)] text-[11px] text-[var(--danger)] hover:bg-[var(--danger-soft)] shrink-0"
                        >
                          Disable
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
      </div>
      <ContextMenu menu={ctxMenu} onClose={() => setCtxMenu(null)} />
    </div>
  );
}

import { memo, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Clock,
  Coffee,
  Copy,
  FlaskConical,
  FolderOpen,
  Play,
  SearchCheck,
  Terminal,
  XCircle,
} from "lucide-react";

interface DiagnosticItem {
  severity: "error" | "warning" | "info";
  source: string;
  message: string;
  suggestion: string | null;
  related_mod?: string | null;
}

interface SmokeTestResult {
  passed: boolean;
  duration_secs: number;
  exit_code: number | null;
  reason: string;
  diagnostics: DiagnosticItem[];
}

interface BisectResult {
  culprit: string | null;
  steps_taken: number;
  summary: string;
}

interface SuiteIssue {
  severity: string;
  suite: string;
  culprit_mod: string | null;
  file_path: string | null;
  line: number | null;
  message: string;
  suggested_fix: string | null;
}

interface SuiteRunReport {
  suites_run: string[];
  issues: SuiteIssue[];
  error_count: number;
  warning_count: number;
  avg_mspt: number | null;
  p95_mspt: number | null;
}

interface JavaRuntimeOption {
  path: string;
  version: string;
  major_version: number | null;
}

interface TestingAutomationPanelProps {
  workspacePath: string;
  mcVersion: string;
  enabledModCount: number;
  detectedRootJars: string[];
  javaRuntimes: JavaRuntimeOption[];
  serverJarPath: string;
  onServerJarChange: (next: string) => void;
  selectedJava: string;
  onSelectedJavaChange: (next: string) => void;
  onManageJava: () => void;
  onDisableCulpritMod?: (jarOrName: string) => void;
  onOpenExternalFile?: (relativePath: string, line?: number) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

function recommendedJavaForMc(mcVersion: string): number {
  const parts = mcVersion.split(".").map((n) => parseInt(n, 10));
  const minor = parts[1] ?? 21;
  const patch = parts[2] ?? 0;
  if (minor > 20 || (minor === 20 && patch >= 5)) return 21;
  if (minor >= 17) return 17;
  return 8;
}

export const TestingAutomationPanel = memo(function TestingAutomationPanel({
  workspacePath,
  mcVersion,
  enabledModCount,
  detectedRootJars,
  javaRuntimes,
  serverJarPath,
  onServerJarChange,
  selectedJava,
  onSelectedJavaChange,
  onManageJava,
  onDisableCulpritMod,
  onOpenExternalFile,
  onNotify,
}: TestingAutomationPanelProps) {
  const [timeoutSecs, setTimeoutSecs] = useState<number>(180);
  const [useCustomJar, setUseCustomJar] = useState<boolean>(false);
  const [runningMode, setRunningMode] = useState<"smoke" | "bisect" | null>(null);
  const [elapsedSecs, setElapsedSecs] = useState<number>(0);
  const [smokeResult, setSmokeResult] = useState<SmokeTestResult | null>(null);
  const [bisectResult, setBisectResult] = useState<BisectResult | null>(null);
  const [suiteReport, setSuiteReport] = useState<SuiteRunReport | null>(null);
  const [runningSuite, setRunningSuite] = useState<string | null>(null);
  const [bisectOracleKind, setBisectOracleKind] = useState<
    "crash" | "log_regex" | "mspt" | "missing_id"
  >("crash");
  const [bisectPattern, setBisectPattern] = useState("Exception ticking world");
  const [bisectMaxMspt, setBisectMaxMspt] = useState<number>(45);
  const [bisectTargetId, setBisectTargetId] = useState("minecraft:diamond_sword");
  const [automationOpen, setAutomationOpen] = useState<boolean>(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const recommendedJava = useMemo(() => recommendedJavaForMc(mcVersion), [mcVersion]);
  const hasRecommendedJava = useMemo(
    () => javaRuntimes.some((j) => j.major_version === recommendedJava),
    [javaRuntimes, recommendedJava]
  );

  const estimatedBisectRuns = useMemo(() => {
    if (enabledModCount <= 1) return 1;
    return Math.ceil(Math.log2(enabledModCount));
  }, [enabledModCount]);

  useEffect(() => {
    if (!runningMode) {
      setElapsedSecs(0);
      return;
    }
    const id = window.setInterval(() => setElapsedSecs((s) => s + 1), 1000);
    return () => window.clearInterval(id);
  }, [runningMode]);

  async function handlePickJar() {
    const picked = await open({
      multiple: false,
      title: "Select Minecraft Server .jar (Fabric / NeoForge / Forge / Vanilla)",
      filters: [{ name: "Server JAR", extensions: ["jar"] }],
    });
    if (typeof picked === "string" && picked.trim()) {
      onServerJarChange(picked);
    }
  }

  async function handleRunSmokeTest() {
    if (useCustomJar && !serverJarPath.trim()) {
      await handlePickJar();
      return;
    }
    setRunningMode("smoke");
    setSmokeResult(null);
    setBisectResult(null);
    if (!useCustomJar) {
      onNotify(
        "info",
        "Preparing isolated server (auto-downloading Java & server JAR if needed) and running smoke test…"
      );
    }
    try {
      const res = await invoke<SmokeTestResult>("run_smoke_test_cmd", {
        opts: {
          path: workspacePath,
          server_jar: useCustomJar ? serverJarPath.trim() : null,
          java_bin: selectedJava.trim() || null,
          timeout_secs: timeoutSecs,
        },
      });
      setSmokeResult(res);
      onNotify(
        res.passed ? "success" : "error",
        res.passed
          ? `Smoke test passed in ${res.duration_secs}s`
          : `Smoke test failed (${res.duration_secs}s): ${res.reason}`
      );
    } catch (err) {
      onNotify("error", `Smoke test error: ${err}`);
    } finally {
      setRunningMode(null);
    }
  }

  async function handleRunBisect() {
    if (useCustomJar && !serverJarPath.trim()) {
      await handlePickJar();
      return;
    }
    setRunningMode("bisect");
    setSmokeResult(null);
    setBisectResult(null);
    if (!useCustomJar) {
      onNotify(
        "info",
        "Preparing isolated server (auto-downloading Java & server JAR if needed) and bisecting mods…"
      );
    }
    try {
      const oraclePayload =
        bisectOracleKind === "log_regex"
          ? { kind: "log_regex", pattern: bisectPattern.trim() || "Exception" }
          : bisectOracleKind === "mspt"
            ? { kind: "mspt", max_mspt: bisectMaxMspt || 45 }
            : bisectOracleKind === "missing_id"
              ? { kind: "missing_id", target_id: bisectTargetId.trim() }
              : { kind: "crash" };

      const res = await invoke<BisectResult>("run_bisect_cmd", {
        opts: {
          path: workspacePath,
          server_jar: useCustomJar ? serverJarPath.trim() : null,
          oracle: useCustomJar ? null : oraclePayload,
          java_bin: selectedJava.trim() || null,
          timeout_secs: timeoutSecs,
        },
      });
      setBisectResult(res);
      onNotify(
        res.culprit ? "info" : "success",
        res.culprit
          ? `Bisect isolated culprit: ${res.culprit}`
          : res.summary
      );
    } catch (err) {
      onNotify("error", `Auto-Bisect error: ${err}`);
    } finally {
      setRunningMode(null);
    }
  }

  function copySnippet(key: string, text: string) {
    navigator.clipboard?.writeText(text).catch(() => {});
    setCopiedKey(key);
    window.setTimeout(() => setCopiedKey(null), 1500);
  }

  const cliBase = `modpack -C "${workspacePath}"`;
  const jarArg = serverJarPath.trim()
    ? `"${serverJarPath.trim()}"`
    : `"path/to/server.jar"`;
  const mcpConfig = JSON.stringify(
    {
      mcpServers: {
        "modpack-studio": {
          command: "modpack",
          args: ["-C", workspacePath, "mcp"],
        },
      },
    },
    null,
    2
  );

  return (
    <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] overflow-hidden text-xs">
      {/* Header */}
      <div className="px-4 py-3 border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2.5">
          <FlaskConical className="w-4 h-4 text-[var(--accent)] shrink-0" />
          <div>
            <h3 className="font-display text-sm font-semibold text-[var(--ink)]">
              Testing &amp; Crash Automation
            </h3>
            <p className="text-[11px] text-[var(--muted)]">
              Test server startup silently in the background, isolate crashing mods automatically, or automate via CLI &amp; MCP.
            </p>
          </div>
        </div>
        {runningMode && (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-[3px] bg-[var(--accent-soft)] border border-[var(--accent-line)] text-[var(--accent)] font-mono text-[11px]">
            <Clock className="w-3 h-3 animate-pulse" />
            <span>
              {runningMode === "smoke" ? "Testing startup…" : "Bisecting mods…"} ({elapsedSecs}s)
            </span>
          </span>
        )}
      </div>

      <div className="p-4 space-y-4">
        {/* Step 1: Zero-Config Mode Banner + Optional Custom JAR Toggle */}
        <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-[11px]">
              <span className="spec-label">Auto-Managed Runner</span>
              <span
                className={`font-mono ${
                  hasRecommendedJava ? "text-[var(--ok)]" : "text-[var(--accent)]"
                }`}
              >
                MC {mcVersion} → Java {recommendedJava}
                {hasRecommendedJava ? " ready" : " (auto-downloads on run)"}
              </span>
            </div>
            <div className="flex items-center gap-3 text-[11px]">
              <button
                type="button"
                onClick={onManageJava}
                className="text-[var(--ink-2)] hover:text-[var(--accent)] underline underline-offset-2 inline-flex items-center gap-1"
              >
                <Coffee className="w-3 h-3" />
                <span>Java Runtimes</span>
              </button>
              <label className="inline-flex items-center gap-1.5 text-[var(--muted)] cursor-pointer">
                <input
                  type="checkbox"
                  checked={useCustomJar}
                  onChange={(e) => setUseCustomJar(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>Use custom server .jar</span>
              </label>
            </div>
          </div>

          {useCustomJar && (
            <>
              <div className="flex flex-wrap gap-2">
                <input
                  type="text"
                  value={serverJarPath}
                  onChange={(e) => onServerJarChange(e.target.value)}
                  placeholder="Select a Minecraft server .jar (e.g. fabric-server-launch.jar)…"
                  className="flex-1 min-w-56 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-xs text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                />
                <button
                  type="button"
                  onClick={handlePickJar}
                  className="btn-tactile px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
                >
                  <FolderOpen className="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>Browse .jar…</span>
                </button>
                <select
                  aria-label="Select Java runtime"
                  value={selectedJava}
                  onChange={(e) => onSelectedJavaChange(e.target.value)}
                  className="bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2 py-1.5 text-xs text-[var(--ink-2)]"
                >
                  <option value="">Auto Java ({javaRuntimes[0] ? `Java ${javaRuntimes[0].major_version ?? "?"}` : "auto-download"})</option>
                  {javaRuntimes.map((j) => (
                    <option key={j.path} value={j.path}>
                      Java {j.major_version ?? "?"} ({j.version})
                    </option>
                  ))}
                </select>
                <select
                  aria-label="Boot timeout"
                  value={timeoutSecs}
                  onChange={(e) => setTimeoutSecs(Number(e.target.value))}
                  className="bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2 py-1.5 font-mono text-xs text-[var(--muted)]"
                >
                  <option value={60}>60s timeout</option>
                  <option value={120}>120s timeout</option>
                  <option value={180}>180s timeout</option>
                  <option value={300}>300s timeout</option>
                </select>
              </div>

              {detectedRootJars.length > 0 && (
                <div className="flex flex-wrap items-center gap-1.5 pt-0.5 text-[11px]">
                  <span className="text-[var(--faint)] font-mono">Found in folder:</span>
                  {detectedRootJars.map((jarRel) => {
                    const full = `${workspacePath}\\${jarRel}`;
                    return (
                      <button
                        key={jarRel}
                        type="button"
                        onClick={() => onServerJarChange(full)}
                        className={`px-2 py-0.5 rounded-[2px] border font-mono text-[10px] ${
                          serverJarPath === full
                            ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)]"
                            : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-2)] hover:border-[var(--accent-line)]"
                        }`}
                      >
                        {jarRel}
                      </button>
                    );
                  })}
                </div>
              )}
            </>
          )}
        </div>

        {/* Step 2: Friendly Action Cards */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {/* Smoke Test Card */}
          <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3.5 flex flex-col justify-between gap-3">
            <div className="space-y-1">
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-[var(--ink)] inline-flex items-center gap-1.5">
                  <Play className="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>Headless Smoke Test</span>
                </span>
                <span className="font-mono text-[10px] text-[var(--faint)]">
                  1 boot · no window
                </span>
              </div>
              <p className="text-[11px] text-[var(--muted)] leading-relaxed">
                Boots your pack silently (<code className="text-[var(--ink-2)]">nogui</code>) and verifies it reaches server ready state without crashing. Great quick check after updating mods.
              </p>
            </div>
            <button
              type="button"
              disabled={runningMode !== null}
              onClick={handleRunSmokeTest}
              className="btn-tactile w-full py-2 px-3 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold text-xs inline-flex items-center justify-center gap-1.5 disabled:opacity-40"
            >
              <Play className="w-3.5 h-3.5" />
              <span>
                {runningMode === "smoke"
                  ? `Running Smoke Test (${elapsedSecs}s)…`
                  : useCustomJar && !serverJarPath.trim()
                    ? "Pick Server .jar & Run"
                    : "Run Smoke Test (1-Click)"}
              </span>
            </button>
          </div>

          {/* Auto-Bisect Card */}
          <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3.5 flex flex-col justify-between gap-3">
            <div className="space-y-1">
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-[var(--ink)] inline-flex items-center gap-1.5">
                  <SearchCheck className="w-3.5 h-3.5 text-[var(--danger)]" />
                  <span>Auto-Bisect Crash Finder</span>
                </span>
                <span className="font-mono text-[10px] text-[var(--faint)]">
                  ~{estimatedBisectRuns} boots ({enabledModCount} mods)
                </span>
              </div>
              <p className="text-[11px] text-[var(--muted)] leading-relaxed">
                DAG-aware binary search that keeps hard dependencies enabled while isolating crashing, lagging, or misbehaving mods.
              </p>
              {!useCustomJar && (
                <div className="pt-1 space-y-1.5">
                  <select
                    aria-label="Bisect symptom oracle"
                    value={bisectOracleKind}
                    onChange={(e) =>
                      setBisectOracleKind(
                        e.target.value as "crash" | "log_regex" | "mspt" | "missing_id"
                      )
                    }
                    className="w-full bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2 py-1 text-[11px] text-[var(--ink)]"
                  >
                    <option value="crash">Oracle: Boot Crash / Mixin Failure</option>
                    <option value="log_regex">Oracle: Custom Log Pattern Match</option>
                    <option value="mspt">Oracle: MSPT Tick-Lag Threshold</option>
                    <option value="missing_id">Oracle: Missing Item / Recipe ID</option>
                  </select>
                  {bisectOracleKind === "log_regex" && (
                    <input
                      type="text"
                      value={bisectPattern}
                      onChange={(e) => setBisectPattern(e.target.value)}
                      placeholder="Log error text to detect…"
                      className="w-full bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
                    />
                  )}
                  {bisectOracleKind === "mspt" && (
                    <input
                      type="number"
                      min={10}
                      max={200}
                      value={bisectMaxMspt}
                      onChange={(e) => setBisectMaxMspt(Number(e.target.value) || 45)}
                      placeholder="Max MSPT (e.g. 45)"
                      className="w-full bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
                    />
                  )}
                  {bisectOracleKind === "missing_id" && (
                    <input
                      type="text"
                      value={bisectTargetId}
                      onChange={(e) => setBisectTargetId(e.target.value)}
                      placeholder="Item/Recipe ID that must exist…"
                      className="w-full bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
                    />
                  )}
                </div>
              )}
            </div>
            <button
              type="button"
              disabled={runningMode !== null}
              onClick={handleRunBisect}
              className="btn-tactile w-full py-2 px-3 rounded-[3px] border border-[var(--danger-line)] bg-[var(--danger-soft)] hover:bg-[var(--danger)] hover:text-[var(--accent-ink)] text-[var(--danger)] font-semibold text-xs inline-flex items-center justify-center gap-1.5 disabled:opacity-40"
            >
              <SearchCheck className="w-3.5 h-3.5" />
              <span>
                {runningMode === "bisect"
                  ? `Bisecting (${elapsedSecs}s)…`
                  : useCustomJar && !serverJarPath.trim()
                    ? "Pick Server .jar & Bisect"
                    : "Find Crashing Mod (1-Click)"}
              </span>
            </button>
          </div>
        </div>

        {/* Structured Smoke Test Result Card */}
        {smokeResult && (
          <div
            className={`rounded-[3px] border p-3.5 space-y-2.5 ${
              smokeResult.passed
                ? "border-[var(--ok-line)] bg-[var(--ok-soft)]"
                : "border-[var(--danger-line)] bg-[var(--danger-soft)]"
            }`}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 font-semibold text-xs">
                {smokeResult.passed ? (
                  <CheckCircle2 className="w-4 h-4 text-[var(--ok)]" />
                ) : (
                  <XCircle className="w-4 h-4 text-[var(--danger)]" />
                )}
                <span className="text-[var(--ink)]">
                  {smokeResult.passed ? "Smoke Test Passed" : "Smoke Test Failed"}
                </span>
              </div>
              <span className="font-mono text-[11px] text-[var(--muted)]">
                {smokeResult.duration_secs}s
                {smokeResult.exit_code !== null ? ` · exit ${smokeResult.exit_code}` : ""}
              </span>
            </div>
            <p className="text-xs text-[var(--ink-2)]">{smokeResult.reason}</p>
            {smokeResult.diagnostics.length > 0 && (
              <div className="space-y-1.5 pt-1">
                {smokeResult.diagnostics.map((d, idx) => (
                  <div
                    key={idx}
                    className="p-2 rounded-[3px] bg-[var(--bg-well)] border border-[var(--border)] text-[11px] space-y-0.5"
                  >
                    <div className="flex items-center gap-2">
                      <AlertTriangle className="w-3 h-3 text-[var(--danger)] shrink-0" />
                      <span className="font-mono text-[var(--faint)]">[{d.source}]</span>
                      <span className="text-[var(--ink)]">{d.message}</span>
                    </div>
                    {d.suggestion && (
                      <div className="text-[var(--muted)] pl-5">{d.suggestion}</div>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Structured Bisect Result Card */}
        {bisectResult && (
          <div
            className={`rounded-[3px] border p-3.5 space-y-2.5 ${
              bisectResult.culprit
                ? "border-[var(--accent-line)] bg-[var(--accent-soft)]"
                : "border-[var(--ok-line)] bg-[var(--ok-soft)]"
            }`}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                {bisectResult.culprit ? (
                  <AlertTriangle className="w-4 h-4 text-[var(--accent)]" />
                ) : (
                  <CheckCircle2 className="w-4 h-4 text-[var(--ok)]" />
                )}
                <span className="font-semibold text-xs text-[var(--ink)]">
                  {bisectResult.culprit
                    ? `Culprit Isolated: ${bisectResult.culprit}`
                    : "Auto-Bisect Complete"}
                </span>
              </div>
              <span className="font-mono text-[11px] text-[var(--muted)]">
                {bisectResult.steps_taken} step{bisectResult.steps_taken === 1 ? "" : "s"}
              </span>
            </div>
            <p className="text-xs text-[var(--ink-2)]">{bisectResult.summary}</p>
            {bisectResult.culprit && onDisableCulpritMod && (
              <button
                type="button"
                onClick={() => onDisableCulpritMod(bisectResult.culprit!)}
                className="btn-tactile px-3 py-1.5 rounded-[3px] bg-[var(--danger)] text-[var(--accent-ink)] font-semibold text-[11px]"
              >
                Disable Culprit Mod
              </button>
            )}
          </div>
        )}

        {/* Collapsible CLI & MCP Automation Helpers */}
        {/* Automated Diagnostic Suites (A-E) */}
        <div className="border-t border-[var(--border)] pt-3 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="spec-label">Automated Diagnostic Suites (Pre-Flight Lint, Scripts, Stress, Parity)</span>
            <div className="flex flex-wrap items-center gap-1.5">
              {(
                [
                  ["lint", "Lint"],
                  ["scripts", "Scripts & Recipes"],
                  ["stress", "Stress / MSPT"],
                  ["parity", "Server Parity"],
                  ["all", "Run All Suites"],
                ] as [string, string][]
              ).map(([suiteId, label]) => (
                <button
                  key={suiteId}
                  type="button"
                  disabled={runningSuite !== null}
                  onClick={async () => {
                    setRunningSuite(suiteId);
                    try {
                      const rep = await invoke<SuiteRunReport>("run_diagnostic_suites_cmd", {
                        path: workspacePath,
                        suites: [suiteId],
                        msptThreshold: 50.0,
                      });
                      setSuiteReport(rep);
                      onNotify(
                        rep.error_count > 0 ? "error" : "success",
                        `Suites [${rep.suites_run.join(", ")}]: ${rep.error_count} error(s), ${rep.warning_count} warning(s)`
                      );
                    } catch (err) {
                      onNotify("error", `Diagnostics failed: ${err}`);
                    } finally {
                      setRunningSuite(null);
                    }
                  }}
                  className={`px-2.5 py-1 rounded-[3px] text-[11px] font-medium border transition-colors ${
                    suiteId === "all"
                      ? "bg-[var(--accent-soft)] border-[var(--accent-line)] text-[var(--accent)] hover:bg-[var(--accent)] hover:text-[var(--accent-ink)]"
                      : "bg-[var(--bg-well)] border-[var(--border)] text-[var(--ink-2)] hover:border-[var(--border-strong)]"
                  }`}
                >
                  {runningSuite === suiteId ? "Running…" : label}
                </button>
              ))}
            </div>
          </div>

          {suiteReport && (
            <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3 space-y-2 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-mono text-[11px] text-[var(--ink)]">
                  Ran [{suiteReport.suites_run.join(", ")}] — {suiteReport.error_count} error(s), {suiteReport.warning_count} warning(s)
                  {suiteReport.avg_mspt != null ? ` · Avg MSPT ${suiteReport.avg_mspt}ms` : ""}
                </span>
              </div>
              {suiteReport.issues.length === 0 ? (
                <p className="text-[11px] text-[var(--ok)]">All checks passed with zero issues.</p>
              ) : (
                <div className="max-h-48 overflow-auto divide-y divide-[var(--border)]">
                  {suiteReport.issues.map((issue, idx) => (
                    <div key={idx} className="py-1.5 space-y-0.5">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-1.5 min-w-0">
                          <span
                            className={`uppercase font-mono text-[10px] font-bold ${
                              issue.severity === "error"
                                ? "text-[var(--danger)]"
                                : "text-amber-400"
                            }`}
                          >
                            {issue.severity}
                          </span>
                          <span className="font-mono text-[10px] text-[var(--faint)]">
                            [{issue.suite}]
                          </span>
                          <span className="text-[11px] text-[var(--ink-2)] truncate">
                            {issue.message}
                          </span>
                        </div>
                        <div className="flex items-center gap-1.5 shrink-0">
                          {issue.file_path && onOpenExternalFile && (
                            <button
                              type="button"
                              onClick={() =>
                                onOpenExternalFile(
                                  issue.file_path!,
                                  issue.line ?? undefined
                                )
                              }
                              className="shrink-0 px-2 py-0.5 rounded border border-[var(--border-strong)] text-[10px] font-mono text-[var(--accent)] hover:bg-[var(--accent-soft)]"
                            >
                              {issue.file_path}
                              {issue.line ? `:${issue.line}` : ""}
                            </button>
                          )}
                          {issue.culprit_mod && onDisableCulpritMod && (
                            <button
                              type="button"
                              onClick={() => onDisableCulpritMod(issue.culprit_mod!)}
                              className="shrink-0 px-2 py-0.5 rounded border border-[var(--danger-line)] text-[10px] text-[var(--danger)] hover:bg-[var(--danger-soft)]"
                            >
                              Disable {issue.culprit_mod}
                            </button>
                          )}
                        </div>
                      </div>
                      {issue.suggested_fix && (
                        <div className="text-[10.5px] text-[var(--muted)]">
                          Fix: {issue.suggested_fix}
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>

        <div className="border-t border-[var(--border)] pt-3">
          <button
            type="button"
            onClick={() => setAutomationOpen((v) => !v)}
            className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--muted)] hover:text-[var(--ink)]"
          >
            {automationOpen ? (
              <ChevronDown className="w-3.5 h-3.5" />
            ) : (
              <ChevronRight className="w-3.5 h-3.5" />
            )}
            <Terminal className="w-3.5 h-3.5 text-[var(--accent)]" />
            <span>CLI &amp; AI Agent (MCP) Automation Snippets</span>
          </button>

          {automationOpen && (
            <div className="mt-3 space-y-2.5">
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                {(
                  [
                    ["doctor", "Health Check", `${cliBase} doctor`],
                    ["test", "CLI Smoke Test", `${cliBase} test --server-jar ${jarArg}`],
                    ["bisect", "CLI Auto-Bisect", `${cliBase} bisect --server-jar ${jarArg}`],
                    ["export", "CLI Export .mrpack", `${cliBase} export -o pack.mrpack`],
                  ] as [string, string, string][]
                ).map(([key, label, cmd]) => (
                  <div
                    key={key}
                    className="p-2.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] space-y-1"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="spec-label">{label}</span>
                      <button
                        type="button"
                        onClick={() => copySnippet(key, cmd)}
                        className="text-[10px] font-mono text-[var(--muted)] hover:text-[var(--accent)] inline-flex items-center gap-1"
                      >
                        {copiedKey === key ? (
                          <>
                            <Check className="w-3 h-3 text-[var(--ok)]" />
                            <span>Copied</span>
                          </>
                        ) : (
                          <>
                            <Copy className="w-3 h-3" />
                            <span>Copy</span>
                          </>
                        )}
                      </button>
                    </div>
                    <code className="block text-[10.5px] font-mono text-[var(--ink-2)] truncate">
                      {cmd}
                    </code>
                  </div>
                ))}
              </div>

              <div className="p-2.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] space-y-1.5">
                <div className="flex items-center justify-between">
                  <span className="spec-label">MCP Server Config (for AI Agents)</span>
                  <button
                    type="button"
                    onClick={() => copySnippet("mcp", mcpConfig)}
                    className="text-[10px] font-mono text-[var(--muted)] hover:text-[var(--accent)] inline-flex items-center gap-1"
                  >
                    {copiedKey === "mcp" ? (
                      <>
                        <Check className="w-3 h-3 text-[var(--ok)]" />
                        <span>Copied</span>
                      </>
                    ) : (
                      <>
                        <Copy className="w-3 h-3" />
                        <span>Copy JSON</span>
                      </>
                    )}
                  </button>
                </div>
                <pre className="text-[10.5px] font-mono text-[var(--ink-2)] overflow-x-auto">
                  {mcpConfig}
                </pre>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
});

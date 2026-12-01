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
  onNotify,
}: TestingAutomationPanelProps) {
  const [timeoutSecs, setTimeoutSecs] = useState<number>(120);
  const [runningMode, setRunningMode] = useState<"smoke" | "bisect" | null>(null);
  const [elapsedSecs, setElapsedSecs] = useState<number>(0);
  const [smokeResult, setSmokeResult] = useState<SmokeTestResult | null>(null);
  const [bisectResult, setBisectResult] = useState<BisectResult | null>(null);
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
    if (!serverJarPath.trim()) {
      await handlePickJar();
      return;
    }
    setRunningMode("smoke");
    setSmokeResult(null);
    setBisectResult(null);
    try {
      const res = await invoke<SmokeTestResult>("run_smoke_test_cmd", {
        path: workspacePath,
        serverJar: serverJarPath.trim(),
        javaBin: selectedJava.trim() || null,
        timeoutSecs,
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
    if (!serverJarPath.trim()) {
      await handlePickJar();
      return;
    }
    setRunningMode("bisect");
    setSmokeResult(null);
    setBisectResult(null);
    try {
      const res = await invoke<BisectResult>("run_bisect_cmd", {
        path: workspacePath,
        serverJar: serverJarPath.trim(),
        javaBin: selectedJava.trim() || null,
        timeoutSecs,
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
        {/* Step 1: Server JAR & Java Setup */}
        <div className="rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] p-3 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="spec-label">1. Server Runtime Setup</span>
            <div className="flex items-center gap-2 text-[11px]">
              <span
                className={`font-mono ${
                  hasRecommendedJava ? "text-[var(--ok)]" : "text-[var(--accent)]"
                }`}
              >
                MC {mcVersion} → Java {recommendedJava} recommended
                {hasRecommendedJava ? " (installed)" : " (missing)"}
              </span>
              <button
                type="button"
                onClick={onManageJava}
                className="text-[11px] text-[var(--ink-2)] hover:text-[var(--accent)] underline underline-offset-2 inline-flex items-center gap-1"
              >
                <Coffee className="w-3 h-3" />
                <span>Manage / Download Java</span>
              </button>
            </div>
          </div>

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
              <option value="">Auto Java ({javaRuntimes[0] ? `Java ${javaRuntimes[0].major_version ?? "?"}` : "none"})</option>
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
                  : serverJarPath.trim()
                    ? "Run Smoke Test"
                    : "Pick Server .jar & Run"}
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
                Disables half your mods repeatedly to pinpoint which mod causes a startup crash, then restores your full mod list automatically.
              </p>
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
                  : serverJarPath.trim()
                    ? "Find Crashing Mod (Auto-Bisect)"
                    : "Pick Server .jar & Bisect"}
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

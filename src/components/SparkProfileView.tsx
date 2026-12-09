import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  AlertTriangle,
  Cpu,
  Play,
  RefreshCw,
  Send,
  Settings2,
} from "lucide-react";

interface GcLogSummary {
  peak_heap_mb: number;
  xmx_mb: number;
  peak_heap_pct: number;
  pause_count: number;
  max_pause_ms: number;
  total_pause_ms: number;
  stw_pause_pct: number;
  leak_suspected: boolean;
  post_gc_baseline_mb: number[];
}

interface LagCulpritEntry {
  mod_slug: string;
  mod_name: string;
  sample_pct: number;
  est_mspt: number;
  hot_class: string;
}

interface SparkStressReport {
  avg_mspt: number | null;
  p95_mspt: number | null;
  gc: GcLogSummary | null;
  top_culprits: LagCulpritEntry[];
  spark_summary: string;
  ran_live_stress: boolean;
}

interface SparkProfileViewProps {
  workspacePath: string;
  selectedJava: string;
  onDisableMod: (modSlug: string) => Promise<void>;
  onOpenConfigs: () => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function SparkProfileView({
  workspacePath,
  selectedJava,
  onDisableMod,
  onOpenConfigs,
  onNotify,
}: SparkProfileViewProps) {
  const [report, setReport] = useState<SparkStressReport | null>(null);
  const [runningStress, setRunningStress] = useState(false);
  const [durationSecs, setDurationSecs] = useState(45);
  const [chunkRadius, setChunkRadius] = useState(64);
  const [entityCount, setEntityCount] = useState(10);

  // Live localhost RCON state
  const [rconCmd, setRconCmd] = useState("reload");
  const [rconOutput, setRconOutput] = useState<string | null>(null);
  const [rconBusy, setRconBusy] = useState(false);

  async function loadExisting() {
    try {
      const r = await invoke<SparkStressReport>("analyze_spark_gc_cmd", {
        path: workspacePath,
      });
      setReport(r);
    } catch {
      // ignore if none
    }
  }

  useEffect(() => {
    void loadExisting();
  }, [workspacePath]);

  async function handleRunStress() {
    setRunningStress(true);
    onNotify(
      "info",
      "Starting isolated headless server with Spark + GC logging & chunk stress over 127.0.0.1 RCON…"
    );
    try {
      const r = await invoke<SparkStressReport>("run_spark_stress_cmd", {
        path: workspacePath,
        javaBin: selectedJava.trim() || null,
        durationSecs,
        chunkRadius,
        entityCount,
      });
      setReport(r);
      onNotify("success", "Spark + GC stress suite completed.");
    } catch (err) {
      onNotify("error", `Spark stress failed: ${err}`);
    } finally {
      setRunningStress(false);
    }
  }

  async function handleSendRcon(command: string) {
    setRconBusy(true);
    try {
      const out = await invoke<string>("rcon_send_command_cmd", {
        command,
        port: null,
        password: null,
      });
      setRconOutput(out || `(OK: /${command.replace(/^\//, "")})`);
      onNotify("success", `RCON /${command.replace(/^\//, "")} sent to 127.0.0.1.`);
    } catch (err) {
      setRconOutput(`Error: ${err}`);
      onNotify("error", `RCON failed: ${err}`);
    } finally {
      setRconBusy(false);
    }
  }

  return (
    <div className="max-w-6xl mx-auto space-y-5 text-xs">
      {/* Live Localhost RCON /reload Bar */}
      <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="font-semibold text-sm text-[var(--ink)] flex items-center gap-1.5">
              <Send className="w-4 h-4 text-[var(--accent)]" />
              <span>Live Localhost RCON (127.0.0.1 Only)</span>
            </h3>
            <p className="text-[11px] text-[var(--muted)]">
              Push KubeJS/datapack changes to your running local test server
              without restarting Minecraft. Configure port/password in Settings.
            </p>
          </div>
          <button
            type="button"
            disabled={rconBusy}
            onClick={() => void handleSendRcon("reload")}
            className="px-3.5 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1.5 disabled:opacity-40"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${rconBusy ? "animate-spin" : ""}`} />
            <span>1-Click /reload</span>
          </button>
        </div>

        <div className="flex gap-2">
          <input
            type="text"
            value={rconCmd}
            onChange={(e) => setRconCmd(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && rconCmd.trim()) {
                void handleSendRcon(rconCmd.trim());
              }
            }}
            placeholder="spark tps | reload | kubejs reload server_scripts"
            className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-[var(--ink)]"
          />
          <button
            type="button"
            disabled={rconBusy || !rconCmd.trim()}
            onClick={() => void handleSendRcon(rconCmd.trim())}
            className="px-3 py-1.5 rounded border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink)] font-medium disabled:opacity-40"
          >
            Send
          </button>
        </div>

        {rconOutput && (
          <pre className="p-2.5 rounded bg-[var(--bg-well)] border border-[var(--border)] font-mono text-[11px] text-[var(--ink-2)] whitespace-pre-wrap max-h-32 overflow-auto">
            {rconOutput}
          </pre>
        )}
      </section>

      {/* Isolated Spark + GC Chunk Stress Runner */}
      <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 className="font-semibold text-sm text-[var(--ink)] flex items-center gap-1.5">
              <Activity className="w-4 h-4 text-[var(--accent)]" />
              <span>Spark Profiler &amp; GC / Chunk-Gen Stress Suite</span>
            </h3>
            <p className="text-[11px] text-[var(--muted)]">
              Auto-provisions Spark strictly into the isolated headless runner
              cache (zero pollution of your <code>mods/</code>), records GC heap
              telemetry, and ranks laggiest mods.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void loadExisting()}
              className="px-2.5 py-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
            >
              Read Existing Logs
            </button>
            <button
              type="button"
              disabled={runningStress}
              onClick={() => void handleRunStress()}
              className="px-3.5 py-1.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1.5 disabled:opacity-40"
            >
              <Play className="w-3.5 h-3.5" />
              <span>
                {runningStress ? "Running Stress…" : "Run Spark + GC Stress"}
              </span>
            </button>
          </div>
        </div>

        {/* Configurable Stress Parameters */}
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 p-3 rounded bg-[var(--bg-well)] border border-[var(--border)]">
          <label className="space-y-1">
            <span className="text-[11px] text-[var(--muted)]">
              Profiler Timeout (sec)
            </span>
            <input
              type="number"
              min={15}
              max={180}
              value={durationSecs}
              onChange={(e) => setDurationSecs(Number(e.target.value))}
              className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 font-mono"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-[var(--muted)]">
              Forceload Chunk Radius (blocks)
            </span>
            <input
              type="number"
              min={16}
              max={256}
              value={chunkRadius}
              onChange={(e) => setChunkRadius(Number(e.target.value))}
              className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 font-mono"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-[var(--muted)]">
              Test Entities Spawned
            </span>
            <input
              type="number"
              min={0}
              max={30}
              value={entityCount}
              onChange={(e) => setEntityCount(Number(e.target.value))}
              className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 font-mono"
            />
          </label>
        </div>

        {/* Summary KPI Cards */}
        {report && (
          <div className="space-y-4">
            <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
              <div className="p-3 rounded border border-[var(--border)] bg-[var(--bg-well)]">
                <div className="text-[10px] uppercase text-[var(--faint)]">
                  Avg / p95 MSPT
                </div>
                <div className="text-base font-mono font-semibold text-[var(--ink)] mt-0.5">
                  {report.avg_mspt != null ? `${report.avg_mspt}ms` : "—"} /{" "}
                  {report.p95_mspt != null ? `${report.p95_mspt}ms` : "—"}
                </div>
              </div>
              <div className="p-3 rounded border border-[var(--border)] bg-[var(--bg-well)]">
                <div className="text-[10px] uppercase text-[var(--faint)]">
                  Peak Heap Usage
                </div>
                <div className="text-base font-mono font-semibold text-[var(--ink)] mt-0.5">
                  {report.gc
                    ? `${report.gc.peak_heap_mb} MB (${report.gc.peak_heap_pct}%)`
                    : "—"}
                </div>
              </div>
              <div className="p-3 rounded border border-[var(--border)] bg-[var(--bg-well)]">
                <div className="text-[10px] uppercase text-[var(--faint)]">
                  Max GC Pause / STW %
                </div>
                <div className="text-base font-mono font-semibold text-[var(--ink)] mt-0.5">
                  {report.gc
                    ? `${report.gc.max_pause_ms}ms (${report.gc.stw_pause_pct}%)`
                    : "—"}
                </div>
              </div>
              <div className="p-3 rounded border border-[var(--border)] bg-[var(--bg-well)]">
                <div className="text-[10px] uppercase text-[var(--faint)]">
                  Heap Trend / Leak Check
                </div>
                <div className="text-sm font-semibold mt-1 flex items-center gap-1">
                  {report.gc?.leak_suspected ? (
                    <span className="text-rose-400 inline-flex items-center gap-1">
                      <AlertTriangle className="w-3.5 h-3.5" />
                      <span>Leak Suspected</span>
                    </span>
                  ) : report.gc ? (
                    <span className="text-emerald-400">Stable Baseline</span>
                  ) : (
                    <span className="text-[var(--faint)]">No gc.log</span>
                  )}
                </div>
              </div>
            </div>

            {/* Top 10 Culprit Mods Table */}
            <div className="space-y-2">
              <h4 className="font-semibold text-[var(--ink)] flex items-center gap-1.5">
                <Cpu className="w-3.5 h-3.5 text-[var(--accent)]" />
                <span>Top Lag Culprit Mods ({report.top_culprits.length})</span>
              </h4>
              {report.top_culprits.length === 0 ? (
                <p className="text-[var(--faint)]">
                  {report.spark_summary}
                </p>
              ) : (
                <div className="rounded border border-[var(--border)] overflow-hidden">
                  <table className="w-full text-left border-collapse">
                    <thead className="bg-[var(--bg-well)] text-[10px] uppercase text-[var(--muted)]">
                      <tr>
                        <th className="px-3 py-2">Mod</th>
                        <th className="px-3 py-2">Tick Share</th>
                        <th className="px-3 py-2">Est. MSPT</th>
                        <th className="px-3 py-2">Hot Class</th>
                        <th className="px-3 py-2 text-right">Actions</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-[var(--border)] font-mono text-[11px]">
                      {report.top_culprits.map((c) => (
                        <tr key={c.mod_slug} className="hover:bg-[var(--bg-well)]/60">
                          <td className="px-3 py-2 text-[var(--ink)] font-semibold">
                            {c.mod_name}
                          </td>
                          <td className="px-3 py-2 text-amber-300">
                            {c.sample_pct}%
                          </td>
                          <td className="px-3 py-2 text-[var(--ink-2)]">
                            {c.est_mspt}ms
                          </td>
                          <td className="px-3 py-2 text-[var(--faint)] truncate max-w-xs">
                            {c.hot_class}
                          </td>
                          <td className="px-3 py-2 text-right font-sans space-x-1.5 whitespace-nowrap">
                            <button
                              type="button"
                              onClick={onOpenConfigs}
                              className="px-2 py-0.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1 text-[11px]"
                            >
                              <Settings2 className="w-3 h-3" />
                              <span>Config</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => void onDisableMod(c.mod_slug)}
                              className="px-2 py-0.5 rounded border border-rose-500/30 bg-rose-500/10 text-rose-400 hover:bg-rose-500/20 text-[11px]"
                            >
                              Disable
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}

import { memo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ArrowRight,
  CheckCircle2,
  FolderOpen,
  Rocket,
  Search,
} from "lucide-react";

type ModLoader = "fabric" | "neoforge" | "forge" | "quilt";

interface MigrationModStatus {
  name: string;
  slug: string;
  platform: string;
  side: string;
  current_version: string | null;
  compatible: boolean;
  target_version: string | null;
  reason: string;
}

interface MigrationReport {
  from_mc: string;
  from_loader: ModLoader;
  target_mc: string;
  target_loader: ModLoader;
  compatible_count: number;
  missing_count: number;
  override_folders: string[];
  mods: MigrationModStatus[];
}

interface MigrationExecutionResult {
  target_path: string;
  pack_name: string;
  target_mc: string;
  target_loader: ModLoader;
  migrated_mods: number;
  skipped_mods: string[];
  copied_files: number;
  report_path: string;
}

interface MigrationAssistantProps {
  workspacePath: string;
  currentName: string;
  currentMc: string;
  currentLoader: ModLoader;
  compact?: boolean;
  onOpenNewWorkspace: (path: string, name: string) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export const MigrationAssistant = memo(function MigrationAssistant({
  workspacePath,
  currentName,
  currentMc,
  currentLoader,
  compact = false,
  onOpenNewWorkspace,
  onNotify,
}: MigrationAssistantProps) {
  const [targetMc, setTargetMc] = useState("1.21.1");
  const [targetLoader, setTargetLoader] = useState<ModLoader>(currentLoader);
  const [newPackName, setNewPackName] = useState("");
  const [targetDir, setTargetDir] = useState("");
  const [statusFilter, setStatusFilter] = useState<"all" | "ok" | "missing">("all");

  const [copyConfigs, setCopyConfigs] = useState(true);
  const [copyKubejs, setCopyKubejs] = useState(true);
  const [copyDatapacks, setCopyDatapacks] = useState(true);
  const [copyResources, setCopyResources] = useState(true);
  const [copyOptions, setCopyOptions] = useState(true);

  const [checking, setChecking] = useState(false);
  const [migrating, setMigrating] = useState(false);
  const [report, setReport] = useState<MigrationReport | null>(null);
  const [execResult, setExecResult] = useState<MigrationExecutionResult | null>(null);

  async function handleCheck() {
    if (!targetMc.trim()) return;
    setChecking(true);
    setExecResult(null);
    try {
      const rep = await invoke<MigrationReport>("check_migration_cmd", {
        path: workspacePath,
        targetMc: targetMc.trim(),
        targetLoader,
      });
      setReport(rep);
    } catch (err) {
      onNotify("error", `Migration check failed: ${err}`);
    } finally {
      setChecking(false);
    }
  }

  async function handlePickTargetDir() {
    const picked = await open({
      directory: true,
      multiple: false,
      title: "Select Destination Folder for New Migrated Instance",
    });
    if (typeof picked === "string" && picked.trim()) {
      setTargetDir(picked);
    }
  }

  async function handleExecuteMigration() {
    if (!targetDir.trim()) {
      await handlePickTargetDir();
      return;
    }
    setMigrating(true);
    onNotify("info", `Migrating pack to MC ${targetMc} (${targetLoader})…`);
    try {
      const res = await invoke<MigrationExecutionResult>("execute_migration_cmd", {
        sourcePath: workspacePath,
        targetPath: targetDir.trim(),
        newPackName: newPackName.trim() || null,
        targetMc: targetMc.trim(),
        targetLoader,
        options: {
          copy_configs: copyConfigs,
          copy_kubejs: copyKubejs,
          copy_datapacks: copyDatapacks,
          copy_resource_and_shaders: copyResources,
          copy_options_txt: copyOptions,
        },
      });
      setExecResult(res);
      onNotify(
        "success",
        `Migrated ${res.migrated_mods} mods & ${res.copied_files} files into "${res.pack_name}"`
      );
    } catch (err) {
      onNotify("error", `Migration transfer failed: ${err}`);
    } finally {
      setMigrating(false);
    }
  }

  const visibleMods = (report?.mods ?? []).filter((m) => {
    if (statusFilter === "ok") return m.compatible;
    if (statusFilter === "missing") return !m.compatible;
    return true;
  });

  return (
    <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3.5 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-[var(--ink)] flex items-center gap-2">
            <Rocket className="w-4 h-4 text-[var(--accent)]" />
            <span>Version &amp; Loader Migration Assistant</span>
          </h3>
          <p className="text-[11px] text-[var(--muted)] mt-0.5">
            Current:{" "}
            <code className="text-[var(--ink-2)]">
              MC {currentMc} ({currentLoader})
            </code>{" "}
            — Check mod compatibility and automatically transfer your pack into a new instance.
          </p>
        </div>
      </div>

      {/* Step 1: Target Version & Compatibility Scan */}
      <div className="space-y-2">
        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={targetMc}
            onChange={(e) => setTargetMc(e.target.value)}
            placeholder="Target MC (e.g. 1.21.1)"
            className="w-28 bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-xs text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
          />
          <select
            aria-label="Target loader"
            value={targetLoader}
            onChange={(e) => setTargetLoader(e.target.value as ModLoader)}
            className="bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-xs text-[var(--ink)]"
          >
            <option value="fabric">Fabric</option>
            <option value="neoforge">NeoForge</option>
            <option value="forge">Forge</option>
            <option value="quilt">Quilt</option>
          </select>
          <button
            type="button"
            disabled={checking || !targetMc.trim()}
            onClick={handleCheck}
            className="btn-tactile px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface-2)] hover:border-[var(--accent-line)] text-[var(--ink)] font-medium inline-flex items-center gap-1.5 disabled:opacity-50"
          >
            <Search className="w-3.5 h-3.5 text-[var(--accent)]" />
            <span>{checking ? "Checking…" : "Check Compatibility"}</span>
          </button>
        </div>
        {!compact && (
          <div className="flex flex-wrap items-center gap-1.5 text-[10px] font-mono">
            <span className="text-[var(--faint)]">Quick targets:</span>
            {["1.21.4", "1.21.1", "1.20.4", "1.20.1", "1.19.2", "1.18.2"].map((ver) => (
              <button
                key={ver}
                type="button"
                onClick={() => setTargetMc(ver)}
                className={`px-1.5 py-0.5 rounded-[2px] border ${
                  targetMc === ver
                    ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)] hover:text-[var(--ink)]"
                }`}
              >
                {ver}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Compatibility Report */}
      {report && (
        <div className="space-y-2.5 pt-2 border-t border-[var(--border)]">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-3 font-mono text-[11px]">
              <span className="text-[var(--ok)] font-semibold">
                {report.compatible_count} compatible
              </span>
              <span className="text-[var(--danger)] font-semibold">
                {report.missing_count} incompatible / manual
              </span>
              {report.override_folders.length > 0 && (
                <span className="text-[var(--muted)]">
                  Overrides: {report.override_folders.join(", ")}
                </span>
              )}
            </div>
            <div className="inline-flex rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] overflow-hidden text-[10px] font-mono">
              {(["all", "ok", "missing"] as const).map((f) => (
                <button
                  key={f}
                  type="button"
                  onClick={() => setStatusFilter(f)}
                  className={`px-2 py-0.5 uppercase ${
                    statusFilter === f
                      ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                      : "text-[var(--muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {f}
                </button>
              ))}
            </div>
          </div>

          <div className="max-h-48 overflow-auto rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] divide-y divide-[var(--border)]">
            {visibleMods.map((m) => (
              <div
                key={m.slug}
                className="px-2.5 py-1.5 flex items-center justify-between gap-2 text-[11px]"
              >
                <div className="min-w-0">
                  <span className="font-medium text-[var(--ink)]">{m.name}</span>
                  <span className="text-[10px] text-[var(--faint)] ml-2 font-mono">
                    {m.reason}
                  </span>
                </div>
                {m.compatible ? (
                  <span className="shrink-0 font-mono text-[10px] text-[var(--ok)] inline-flex items-center gap-1">
                    <CheckCircle2 className="w-3 h-3" />
                    <span>{m.target_version}</span>
                  </span>
                ) : (
                  <span className="shrink-0 font-mono text-[10px] text-[var(--danger)] inline-flex items-center gap-1">
                    <AlertTriangle className="w-3 h-3" />
                    <span>Skip</span>
                  </span>
                )}
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Step 2: Automatic Transfer into New Instance */}
      <div className="pt-3 border-t border-[var(--border)] space-y-2.5">
        <div className="spec-label">Automatic Transfer to New Instance</div>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
          <input
            type="text"
            value={newPackName}
            onChange={(e) => setNewPackName(e.target.value)}
            placeholder={`New pack name (default: ${currentName} (${targetMc}))`}
            className="bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-xs text-[var(--ink)] placeholder:text-[var(--faint)]"
          />
          <div className="flex gap-1.5">
            <input
              type="text"
              value={targetDir}
              onChange={(e) => setTargetDir(e.target.value)}
              placeholder="Destination folder for new instance…"
              className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-xs text-[var(--ink)] placeholder:text-[var(--faint)]"
            />
            <button
              type="button"
              onClick={handlePickTargetDir}
              className="btn-tactile px-2.5 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface-2)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] shrink-0 inline-flex items-center gap-1"
            >
              <FolderOpen className="w-3.5 h-3.5" />
              <span>Browse…</span>
            </button>
          </div>
        </div>

        <div className="flex flex-wrap gap-x-4 gap-y-1.5 text-[11px] text-[var(--ink-2)]">
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={copyConfigs}
              onChange={(e) => setCopyConfigs(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            <span>config/ &amp; defaultconfigs/</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={copyKubejs}
              onChange={(e) => setCopyKubejs(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            <span>kubejs/</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={copyDatapacks}
              onChange={(e) => setCopyDatapacks(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            <span>datapacks/</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={copyResources}
              onChange={(e) => setCopyResources(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            <span>resourcepacks/ &amp; shaderpacks/</span>
          </label>
          <label className="inline-flex items-center gap-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={copyOptions}
              onChange={(e) => setCopyOptions(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            <span>options.txt &amp; servers.dat</span>
          </label>
        </div>

        <button
          type="button"
          disabled={migrating || !targetMc.trim()}
          onClick={handleExecuteMigration}
          className="btn-tactile px-4 py-2 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold text-xs inline-flex items-center gap-2 disabled:opacity-40"
        >
          <ArrowRight className="w-3.5 h-3.5" />
          <span>
            {migrating
              ? "Transferring Mods & Overrides…"
              : targetDir.trim()
                ? `Create & Transfer to MC ${targetMc} (${targetLoader})`
                : "Select Destination & Transfer Instance"}
          </span>
        </button>
      </div>

      {/* Post-Transfer Summary */}
      {execResult && (
        <div className="p-3 rounded-[3px] border border-[var(--ok-line)] bg-[var(--ok-soft)] space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="text-xs font-semibold text-[var(--ink)]">
              Created &ldquo;{execResult.pack_name}&rdquo; — {execResult.migrated_mods} mods migrated,{" "}
              {execResult.copied_files} override files transferred
            </div>
            <button
              type="button"
              onClick={() =>
                onOpenNewWorkspace(execResult.target_path, execResult.pack_name)
              }
              className="btn-tactile px-3 py-1 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold text-[11px]"
            >
              Open New Instance
            </button>
          </div>
          <div className="font-mono text-[10px] text-[var(--muted)]">
            Report saved to {execResult.report_path}
            {execResult.skipped_mods.length > 0
              ? ` · ${execResult.skipped_mods.length} mod(s) skipped (see report)`
              : ""}
          </div>
        </div>
      )}
    </div>
  );
});

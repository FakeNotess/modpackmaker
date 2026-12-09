import { useState, type MouseEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Camera, FileDiff, History, RotateCcw } from "lucide-react";
import { ContextMenu, type ContextMenuState } from "../components/ContextMenu";
import { DiffViewer, type FileDiffEntry } from "../components/DiffViewer";
import {
  formatEpoch,
  type SnapshotDiff,
  type SnapshotInfo,
  type WorkspaceSnapshot,
} from "../types";

interface BackupsPageProps {
  workspace: WorkspaceSnapshot;
  onRefreshWorkspace: () => Promise<void>;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
  onBusy: (msg: string | null) => void;
}

export function BackupsPage({
  workspace,
  onRefreshWorkspace,
  onNotify,
  onBusy,
}: BackupsPageProps) {
  const [label, setLabel] = useState("");
  const [modDiff, setModDiff] = useState<{
    id: string;
    diff: SnapshotDiff;
  } | null>(null);
  const [fileDiff, setFileDiff] = useState<{
    snapshotId: string;
    diffs: FileDiffEntry[];
  } | null>(null);
  const [menu, setMenu] = useState<ContextMenuState | null>(null);

  async function handleCreateSnapshot() {
    const clean = label.trim() || "Manual backup";
    onBusy("Creating snapshot…");
    try {
      await invoke("create_snapshot_cmd", {
        path: workspace.path,
        label: clean,
      });
      setLabel("");
      await onRefreshWorkspace();
      onNotify("success", `Created backup "${clean}".`);
    } catch (err) {
      onNotify("error", `Snapshot failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleModDiff(snapshotId: string) {
    try {
      const diff = await invoke<SnapshotDiff>("diff_snapshot_cmd", {
        path: workspace.path,
        snapshotId,
      });
      setFileDiff(null);
      setModDiff({ id: snapshotId, diff });
    } catch (err) {
      onNotify("error", `Mod diff failed: ${err}`);
    }
  }

  async function handleFileDiff(snapshotId: string) {
    try {
      const diffs = await invoke<FileDiffEntry[]>("diff_snapshot_files_cmd", {
        path: workspace.path,
        snapshotId,
      });
      setModDiff(null);
      setFileDiff({ snapshotId, diffs });
    } catch (err) {
      onNotify("error", `File diff failed: ${err}`);
    }
  }

  async function handleRollback(snapshotId: string) {
    if (
      !window.confirm(
        `Restore snapshot ${snapshotId}? Current manifests and config files will be reverted.`
      )
    ) {
      return;
    }
    onBusy(`Restoring snapshot ${snapshotId}…`);
    try {
      await invoke("rollback_snapshot_cmd", {
        path: workspace.path,
        snapshotId,
      });
      await onRefreshWorkspace();
      onNotify("success", `Restored snapshot ${snapshotId}.`);
    } catch (err) {
      onNotify("error", `Rollback failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleGenerateChangelog(snapshotId: string) {
    try {
      const out = await invoke<string>("generate_changelog_cmd", {
        path: workspace.path,
        snapshotId,
      });
      onNotify("success", `Wrote ${out}`);
    } catch (err) {
      onNotify("error", `Changelog failed: ${err}`);
    }
  }

  function openSnapshotMenu(e: MouseEvent, s: SnapshotInfo) {
    e.preventDefault();
    e.stopPropagation();
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        {
          id: "mod-diff",
          label: "Preview Mod Diff",
          onClick: () => void handleModDiff(s.id),
        },
        {
          id: "config-diff",
          label: "Preview Config & KubeJS Diff",
          onClick: () => void handleFileDiff(s.id),
        },
        {
          id: "changelog",
          label: "Generate CHANGELOG.md vs Snapshot",
          onClick: () => void handleGenerateChangelog(s.id),
        },
        {
          id: "rollback",
          label: "Restore This Snapshot…",
          danger: true,
          separatorBefore: true,
          onClick: () => void handleRollback(s.id),
        },
      ],
    });
  }

  if (fileDiff) {
    return (
      <DiffViewer
        snapshotId={fileDiff.snapshotId}
        diffs={fileDiff.diffs}
        onClose={() => setFileDiff(null)}
      />
    );
  }

  return (
    <div className="flex-1 overflow-auto p-5">
      <div className="max-w-5xl mx-auto space-y-5 text-xs">
        {/* Create snapshot card */}
        <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleCreateSnapshot();
            }}
            placeholder="Backup label (e.g. Before adding Create 6.0)…"
            className="flex-1 min-w-[220px] bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-1.5 text-[var(--ink)]"
          />
          <button
            type="button"
            onClick={() => void handleCreateSnapshot()}
            className="px-3.5 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1.5"
          >
            <Camera className="w-3.5 h-3.5" />
            <span>Create Snapshot</span>
          </button>
        </section>

        {/* Mod Diff preview card */}
        {modDiff && (
          <section className="p-4 rounded-[4px] border border-[var(--accent-line)] bg-[var(--surface)] space-y-2.5">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[var(--ink)]">
                Mod Changes Since Snapshot{" "}
                <code className="text-[var(--accent)]">{modDiff.id}</code>
              </span>
              <button
                type="button"
                onClick={() => setModDiff(null)}
                className="text-[var(--muted)] hover:text-[var(--ink)]"
              >
                Close
              </button>
            </div>
            <div className="grid grid-cols-1 md:grid-cols-3 gap-3 font-mono text-[11px]">
              <div className="p-2.5 rounded bg-[var(--bg-well)] border border-[var(--border)]">
                <div className="text-emerald-400 font-semibold mb-1">
                  Added ({modDiff.diff.added.length})
                </div>
                {modDiff.diff.added.length === 0 ? (
                  <span className="text-[var(--faint)]">None</span>
                ) : (
                  modDiff.diff.added.map((m) => <div key={m}>+ {m}</div>)
                )}
              </div>
              <div className="p-2.5 rounded bg-[var(--bg-well)] border border-[var(--border)]">
                <div className="text-rose-400 font-semibold mb-1">
                  Removed ({modDiff.diff.removed.length})
                </div>
                {modDiff.diff.removed.length === 0 ? (
                  <span className="text-[var(--faint)]">None</span>
                ) : (
                  modDiff.diff.removed.map((m) => <div key={m}>- {m}</div>)
                )}
              </div>
              <div className="p-2.5 rounded bg-[var(--bg-well)] border border-[var(--border)]">
                <div className="text-amber-400 font-semibold mb-1">
                  Changed ({modDiff.diff.changed.length})
                </div>
                {modDiff.diff.changed.length === 0 ? (
                  <span className="text-[var(--faint)]">None</span>
                ) : (
                  modDiff.diff.changed.map((m) => <div key={m}>~ {m}</div>)
                )}
              </div>
            </div>
          </section>
        )}

        {/* Snapshots list */}
        <section className="space-y-2">
          <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--muted)] flex items-center gap-1.5">
            <History className="w-3.5 h-3.5" />
            <span>Saved Snapshots ({workspace.snapshots.length})</span>
          </h2>

          {workspace.snapshots.length === 0 ? (
            <div className="p-10 text-center rounded-[4px] border border-[var(--border)] bg-[var(--surface)] text-[var(--faint)]">
              Snapshots are created automatically before mod installs, removals,
              and config edits.
            </div>
          ) : (
            <div className="space-y-2">
              {workspace.snapshots.map((s) => (
                <div
                  key={s.id}
                  onContextMenu={(e) => openSnapshotMenu(e, s)}
                  className="p-3.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-3"
                >
                  <div className="min-w-0">
                    <div className="font-semibold text-[var(--ink)]">
                      {s.label}
                    </div>
                    <div className="text-[11px] text-[var(--faint)] font-mono mt-0.5">
                      {s.id} • {formatEpoch(s.created_at_epoch)} • {s.mod_count}{" "}
                      mods
                    </div>
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                    <button
                      type="button"
                      onClick={() => void handleModDiff(s.id)}
                      className="px-2.5 py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                    >
                      Mod Diff
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleFileDiff(s.id)}
                      className="px-2.5 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] inline-flex items-center gap-1"
                    >
                      <FileDiff className="w-3 h-3" />
                      <span>Config Diff</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleGenerateChangelog(s.id)}
                      className="px-2.5 py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                    >
                      Changelog
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleRollback(s.id)}
                      className="px-2.5 py-1 rounded border border-amber-500/40 bg-amber-500/10 text-amber-400 hover:bg-amber-500/20 inline-flex items-center gap-1"
                    >
                      <RotateCcw className="w-3 h-3" />
                      <span>Restore</span>
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>
      </div>

      <ContextMenu menu={menu} onClose={() => setMenu(null)} />
    </div>
  );
}

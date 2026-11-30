import { useState } from "react";

export interface FileDiffEntry {
  relative_path: string;
  status: string; // "added" | "removed" | "modified"
  before: string;
  after: string;
}

interface DiffViewerProps {
  snapshotId: string;
  diffs: FileDiffEntry[];
  onClose: () => void;
}

export function DiffViewer({ snapshotId, diffs, onClose }: DiffViewerProps) {
  const [selectedIdx, setSelectedIdx] = useState(0);
  const current = diffs[selectedIdx] ?? null;

  return (
    <div className="flex-1 flex flex-col min-h-0 bg-[var(--bg-well)]">
      <div className="h-9 px-3 border-b border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between text-xs">
        <span className="font-semibold text-[var(--ink-2)]">
          Config &amp; KubeJS Diff vs Snapshot{" "}
          <code className="text-[var(--accent)]">{snapshotId}</code> ({diffs.length}{" "}
          changed file{diffs.length === 1 ? "" : "s"})
        </span>
        <button
          type="button"
          onClick={onClose}
          className="text-[var(--muted)] hover:text-[var(--ink-2)]"
        >
          Close Diff
        </button>
      </div>

      {diffs.length === 0 ? (
        <div className="flex-1 flex items-center justify-center text-xs text-[var(--faint)]">
          No `config/` or `kubejs/` file differences since this snapshot.
        </div>
      ) : (
        <div className="flex-1 flex min-h-0">
          {/* Changed files list */}
          <div className="w-56 shrink-0 border-r border-[var(--border)] bg-[var(--bg-well)] overflow-auto p-2 space-y-1 text-xs">
            {diffs.map((d, i) => (
              <button
                key={d.relative_path}
                type="button"
                onClick={() => setSelectedIdx(i)}
                className={`w-full text-left px-2 py-1.5 rounded flex items-center justify-between gap-2 ${
                  i === selectedIdx
                    ? "bg-[var(--accent-soft)] text-[var(--ink)]"
                    : "text-[var(--muted)] hover:bg-[var(--surface-2)]"
                }`}
              >
                <span className="truncate font-mono text-[11px]">
                  {d.relative_path}
                </span>
                <span
                  className={`text-[10px] uppercase shrink-0 ${
                    d.status === "added"
                      ? "text-[var(--accent)]"
                      : d.status === "removed"
                        ? "text-[var(--danger)]"
                        : "text-[var(--danger)]"
                  }`}
                >
                  {d.status[0]}
                </span>
              </button>
            ))}
          </div>

          {/* Side-by-side comparison */}
          {current && (
            <div className="flex-1 grid grid-cols-2 divide-x divide-[var(--border)] min-h-0 font-mono text-[11px] select-text">
              <div className="flex flex-col min-h-0">
                <div className="px-3 py-1.5 border-b border-[var(--border)] bg-red-500/5 text-[var(--danger)] text-[11px]">
                  Snapshot ({snapshotId})
                </div>
                <pre className="flex-1 overflow-auto p-3 text-[var(--ink-2)] whitespace-pre-wrap break-words">
                  {current.before || "(file did not exist)"}
                </pre>
              </div>
              <div className="flex flex-col min-h-0">
                <div className="px-3 py-1.5 border-b border-[var(--border)] bg-[var(--accent)]/5 text-[var(--accent)] text-[11px]">
                  Current Workspace
                </div>
                <pre className="flex-1 overflow-auto p-3 text-[var(--ink-2)] whitespace-pre-wrap break-words">
                  {current.after || "(file removed)"}
                </pre>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

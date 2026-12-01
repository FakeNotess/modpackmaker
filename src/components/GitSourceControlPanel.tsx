import { useState, type MouseEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ContextMenu,
  type ContextMenuItem,
  type ContextMenuState,
} from "./ContextMenu";

export interface GitFileChange {
  path: string;
  status: string;
}

export interface GitCommitEntry {
  hash: string;
  short_hash: string;
  author: string;
  date: string;
  message: string;
}

export interface GitFileDiff {
  path: string;
  before: string;
  after: string;
}

export interface GitStatusInfo {
  is_repo: boolean;
  branch: string;
  changes: string[];
  staged?: GitFileChange[];
  unstaged?: GitFileChange[];
  branches?: string[];
  ahead?: number;
  behind?: number;
  remote_url?: string | null;
  commits?: GitCommitEntry[];
}

interface GitSourceControlPanelProps {
  workspacePath: string;
  gitInfo: GitStatusInfo | null;
  onGitInfoChange: (info: GitStatusInfo) => void;
  onRefresh: () => Promise<void>;
  onInitRepo: () => Promise<void>;
  onOpenFile: (relPath: string) => void;
  onViewDiff: (diff: GitFileDiff, staged: boolean) => void;
  onStatusMessage: (msg: string) => void;
  onErrorMessage: (err: string) => void;
}

function statusBadgeClass(status: string): string {
  switch (status) {
    case "M":
      return "text-amber-400";
    case "A":
    case "?":
      return "text-emerald-400";
    case "D":
      return "text-rose-400";
    case "R":
      return "text-sky-400";
    default:
      return "text-[var(--muted)]";
  }
}

function splitPath(relPath: string): { fileName: string; dirName: string } {
  const idx = relPath.lastIndexOf("/");
  if (idx === -1) return { fileName: relPath, dirName: "" };
  return {
    fileName: relPath.slice(idx + 1),
    dirName: relPath.slice(0, idx),
  };
}

export function GitSourceControlPanel({
  workspacePath,
  gitInfo,
  onGitInfoChange,
  onRefresh,
  onInitRepo,
  onOpenFile,
  onViewDiff,
  onStatusMessage,
  onErrorMessage,
}: GitSourceControlPanelProps) {
  const [commitMsg, setCommitMsg] = useState("");
  const [amend, setAmend] = useState(false);
  const [busy, setBusy] = useState(false);

  const [showNewBranch, setShowNewBranch] = useState(false);
  const [newBranchName, setNewBranchName] = useState("");

  const [stagedOpen, setStagedOpen] = useState(true);
  const [changesOpen, setChangesOpen] = useState(true);
  const [commitsOpen, setCommitsOpen] = useState(true);

  const [menu, setMenu] = useState<ContextMenuState | null>(null);

  const staged = gitInfo?.staged ?? [];
  const unstaged = gitInfo?.unstaged ?? [];
  const branches = gitInfo?.branches ?? [];
  const commits = gitInfo?.commits ?? [];
  const ahead = gitInfo?.ahead ?? 0;
  const behind = gitInfo?.behind ?? 0;

  async function runAction(fn: () => Promise<void>) {
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      onErrorMessage(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleCommit() {
    if (!commitMsg.trim()) return;
    await runAction(async () => {
      const out = await invoke<string>("git_commit_staged_cmd", {
        path: workspacePath,
        message: commitMsg.trim(),
        amend,
      });
      setCommitMsg("");
      setAmend(false);
      onStatusMessage(out || "Committed changes.");
      await onRefresh();
    });
  }

  async function handleStageFile(relPath: string) {
    await runAction(async () => {
      const next = await invoke<GitStatusInfo>("git_stage_file_cmd", {
        path: workspacePath,
        relPath,
      });
      onGitInfoChange(next);
    });
  }

  async function handleUnstageFile(relPath: string) {
    await runAction(async () => {
      const next = await invoke<GitStatusInfo>("git_unstage_file_cmd", {
        path: workspacePath,
        relPath,
      });
      onGitInfoChange(next);
    });
  }

  async function handleStageAll() {
    await runAction(async () => {
      const next = await invoke<GitStatusInfo>("git_stage_all_cmd", {
        path: workspacePath,
      });
      onGitInfoChange(next);
    });
  }

  async function handleUnstageAll() {
    await runAction(async () => {
      const next = await invoke<GitStatusInfo>("git_unstage_all_cmd", {
        path: workspacePath,
      });
      onGitInfoChange(next);
    });
  }

  async function handleDiscardFile(relPath: string) {
    const ok = window.confirm(
      `Discard all uncommitted changes to "${relPath}"?\nThis cannot be undone.`,
    );
    if (!ok) return;
    await runAction(async () => {
      const next = await invoke<GitStatusInfo>("git_discard_file_cmd", {
        path: workspacePath,
        relPath,
      });
      onGitInfoChange(next);
      onStatusMessage(`Discarded changes to ${relPath}.`);
    });
  }

  async function handleOpenDiff(relPath: string, isStaged: boolean) {
    await runAction(async () => {
      const diff = await invoke<GitFileDiff>("git_file_diff_cmd", {
        path: workspacePath,
        relPath,
        staged: isStaged,
      });
      onViewDiff(diff, isStaged);
    });
  }

  async function handleSwitchBranch(branchName: string) {
    if (!branchName || branchName === gitInfo?.branch) return;
    await runAction(async () => {
      const next = await invoke<GitStatusInfo>("git_checkout_branch_cmd", {
        path: workspacePath,
        branchName,
        createNew: false,
      });
      onGitInfoChange(next);
      onStatusMessage(`Switched to branch ${branchName}.`);
    });
  }

  async function handleCreateBranch() {
    const name = newBranchName.trim();
    if (!name) return;
    await runAction(async () => {
      const next = await invoke<GitStatusInfo>("git_checkout_branch_cmd", {
        path: workspacePath,
        branchName: name,
        createNew: true,
      });
      onGitInfoChange(next);
      setNewBranchName("");
      setShowNewBranch(false);
      onStatusMessage(`Created and switched to branch ${name}.`);
    });
  }

  async function handlePull() {
    await runAction(async () => {
      const msg = await invoke<string>("git_pull_cmd", { path: workspacePath });
      onStatusMessage(msg);
      await onRefresh();
    });
  }

  async function handlePush() {
    await runAction(async () => {
      const msg = await invoke<string>("git_push_cmd", { path: workspacePath });
      onStatusMessage(msg);
      await onRefresh();
    });
  }

  async function handleStashPush() {
    await runAction(async () => {
      const msg = await invoke<string>("git_stash_push_cmd", {
        path: workspacePath,
        message: null,
      });
      onStatusMessage(msg || "Stashed changes.");
      await onRefresh();
    });
  }

  async function handleStashPop() {
    await runAction(async () => {
      const msg = await invoke<string>("git_stash_pop_cmd", {
        path: workspacePath,
      });
      onStatusMessage(msg || "Popped stash.");
      await onRefresh();
    });
  }

  function openFileMenu(
    e: MouseEvent,
    file: GitFileChange,
    isStaged: boolean,
  ) {
    e.preventDefault();
    e.stopPropagation();
    const items: ContextMenuItem[] = [
      {
        id: "diff",
        label: isStaged ? "Open Staged Diff" : "Open Working Diff",
        onClick: () => void handleOpenDiff(file.path, isStaged),
      },
      {
        id: "open",
        label: "Open File in Editor",
        onClick: () => onOpenFile(file.path),
      },
      isStaged
        ? {
            id: "unstage",
            label: "Unstage Changes",
            separatorBefore: true,
            onClick: () => void handleUnstageFile(file.path),
          }
        : {
            id: "stage",
            label: "Stage Changes",
            separatorBefore: true,
            onClick: () => void handleStageFile(file.path),
          },
      ...(!isStaged
        ? [
            {
              id: "discard",
              label: "Discard Changes…",
              danger: true,
              onClick: () => void handleDiscardFile(file.path),
            },
          ]
        : []),
      {
        id: "copy-path",
        label: "Copy Relative Path",
        separatorBefore: true,
        onClick: () => {
          void navigator.clipboard.writeText(file.path);
          onStatusMessage(`Copied ${file.path}`);
        },
      },
    ];
    setMenu({ x: e.clientX, y: e.clientY, items });
  }

  function openCommitMenu(e: MouseEvent, c: GitCommitEntry) {
    e.preventDefault();
    e.stopPropagation();
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        {
          id: "copy-hash",
          label: `Copy Hash (${c.short_hash})`,
          onClick: () => {
            void navigator.clipboard.writeText(c.hash);
            onStatusMessage(`Copied ${c.short_hash}`);
          },
        },
        {
          id: "copy-msg",
          label: "Copy Commit Message",
          onClick: () => {
            void navigator.clipboard.writeText(c.message);
            onStatusMessage("Copied commit message.");
          },
        },
      ],
    });
  }

  if (!gitInfo?.is_repo) {
    return (
      <div className="p-2 space-y-2.5 text-xs">
        <p className="text-[var(--muted)] leading-relaxed">
          Track <code className="text-[var(--ink-2)]">pack.toml</code>,{" "}
          <code className="text-[var(--ink-2)]">mods/*.pw.toml</code>,{" "}
          <code className="text-[var(--ink-2)]">config/</code>, and{" "}
          <code className="text-[var(--ink-2)]">kubejs/</code> with a
          modpack-ready <code className="text-[var(--ink-2)]">.gitignore</code>.
        </p>
        <button
          type="button"
          onClick={() => void onInitRepo()}
          className="w-full py-1.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
        >
          Initialize Git Repository
        </button>
      </div>
    );
  }

  const branchOptions =
    branches.length > 0
      ? branches
      : gitInfo.branch
        ? [gitInfo.branch]
        : ["HEAD"];

  return (
    <div className="space-y-3 text-xs select-none">
      {/* Branch bar + Sync/Stash toolbar */}
      <div className="space-y-1.5">
        <div className="flex items-center gap-1">
          <select
            aria-label="Active Git branch"
            value={gitInfo.branch || branchOptions[0]}
            disabled={busy}
            onChange={(e) => void handleSwitchBranch(e.target.value)}
            className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded px-1.5 py-1 text-[11px] font-mono text-[var(--ink)]"
          >
            {branchOptions.map((b) => (
              <option key={b} value={b}>
                ⎇ {b}
              </option>
            ))}
          </select>
          <button
            type="button"
            disabled={busy}
            onClick={() => setShowNewBranch((v) => !v)}
            title="Create new branch"
            className="px-1.5 py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[11px]"
          >
            +
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void runAction(onRefresh)}
            title="Refresh Git status"
            className="px-1.5 py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[11px]"
          >
            ↻
          </button>
        </div>

        {showNewBranch && (
          <div className="flex items-center gap-1">
            <input
              type="text"
              value={newBranchName}
              onChange={(e) => setNewBranchName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleCreateBranch();
                if (e.key === "Escape") setShowNewBranch(false);
              }}
              placeholder="feature/new-branch"
              className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--accent-line)] rounded px-1.5 py-1 text-[11px] font-mono text-[var(--ink)]"
              autoFocus
            />
            <button
              type="button"
              disabled={busy || !newBranchName.trim()}
              onClick={() => void handleCreateBranch()}
              className="px-2 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold text-[11px] disabled:opacity-40"
            >
              Create
            </button>
          </div>
        )}

        <div className="grid grid-cols-4 gap-1">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handlePull()}
            title={
              gitInfo.remote_url
                ? `Pull from ${gitInfo.remote_url}`
                : "Pull from remote"
            }
            className="py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[10px] text-[var(--ink-2)] disabled:opacity-40"
          >
            ↓ Pull{behind > 0 ? ` ${behind}` : ""}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handlePush()}
            title={
              gitInfo.remote_url
                ? `Push to ${gitInfo.remote_url}`
                : "Push to remote"
            }
            className="py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[10px] text-[var(--ink-2)] disabled:opacity-40"
          >
            ↑ Push{ahead > 0 ? ` ${ahead}` : ""}
          </button>
          <button
            type="button"
            disabled={busy || (staged.length === 0 && unstaged.length === 0)}
            onClick={() => void handleStashPush()}
            title="Stash all uncommitted changes"
            className="py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[10px] text-[var(--ink-2)] disabled:opacity-40"
          >
            Stash
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleStashPop()}
            title="Pop latest stash"
            className="py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[10px] text-[var(--ink-2)] disabled:opacity-40"
          >
            Pop
          </button>
        </div>
      </div>

      {/* Commit Box */}
      <div className="space-y-1.5">
        <textarea
          rows={2}
          value={commitMsg}
          onChange={(e) => setCommitMsg(e.target.value)}
          onKeyDown={(e) => {
            if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
              e.preventDefault();
              void handleCommit();
            }
          }}
          placeholder="Message (Ctrl+Enter to commit)"
          className="w-full resize-y bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 text-[11px] text-[var(--ink)] placeholder:text-[var(--faint)] focus:outline-none focus:border-[var(--accent-line)]"
        />
        <div className="flex items-center justify-between gap-2">
          <label className="flex items-center gap-1.5 text-[11px] text-[var(--muted)] cursor-pointer">
            <input
              type="checkbox"
              checked={amend}
              onChange={(e) => setAmend(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            Amend
          </label>
          <button
            type="button"
            disabled={busy || !commitMsg.trim()}
            onClick={() => void handleCommit()}
            className="flex-1 py-1.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] disabled:opacity-40 text-[var(--accent-ink)] font-semibold text-[11px]"
          >
            {amend
              ? "Commit (Amend)"
              : staged.length > 0
                ? `Commit (${staged.length} staged)`
                : "Commit All"}
          </button>
        </div>
      </div>

      {/* Staged Changes */}
      <div className="space-y-1">
        <div className="flex items-center justify-between px-1 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <button
            type="button"
            onClick={() => setStagedOpen((v) => !v)}
            className="flex items-center gap-1 hover:text-[var(--ink)]"
          >
            <span>{stagedOpen ? "▾" : "▸"}</span>
            <span>Staged Changes</span>
            <span className="px-1 rounded bg-[var(--surface-2)] text-[var(--ink-2)]">
              {staged.length}
            </span>
          </button>
          {staged.length > 0 && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleUnstageAll()}
              title="Unstage All Changes"
              className="px-1 rounded hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
            >
              −
            </button>
          )}
        </div>

        {stagedOpen &&
          staged.map((f) => {
            const { fileName, dirName } = splitPath(f.path);
            return (
              <div
                key={`staged:${f.path}`}
                onClick={() => void handleOpenDiff(f.path, true)}
                onContextMenu={(e) => openFileMenu(e, f, true)}
                title={`${f.path} — click to view staged diff, right-click for actions`}
                className="group flex items-center justify-between gap-1.5 px-1.5 py-1 rounded hover:bg-[var(--surface-2)] cursor-pointer"
              >
                <div className="min-w-0 flex items-baseline gap-1.5 truncate">
                  <span className="text-[11px] text-[var(--ink)] truncate">
                    {fileName}
                  </span>
                  {dirName && (
                    <span className="text-[10px] text-[var(--faint)] truncate">
                      {dirName}
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleUnstageFile(f.path);
                    }}
                    title="Unstage"
                    className="opacity-0 group-hover:opacity-100 px-1 rounded hover:bg-[var(--bg-well)] text-[var(--ink-2)]"
                  >
                    −
                  </button>
                  <span
                    className={`font-mono text-[10px] font-bold w-3 text-center ${statusBadgeClass(f.status)}`}
                  >
                    {f.status}
                  </span>
                </div>
              </div>
            );
          })}
      </div>

      {/* Unstaged Changes */}
      <div className="space-y-1">
        <div className="flex items-center justify-between px-1 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <button
            type="button"
            onClick={() => setChangesOpen((v) => !v)}
            className="flex items-center gap-1 hover:text-[var(--ink)]"
          >
            <span>{changesOpen ? "▾" : "▸"}</span>
            <span>Changes</span>
            <span className="px-1 rounded bg-[var(--surface-2)] text-[var(--ink-2)]">
              {unstaged.length}
            </span>
          </button>
          {unstaged.length > 0 && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleStageAll()}
              title="Stage All Changes"
              className="px-1 rounded hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
            >
              +
            </button>
          )}
        </div>

        {changesOpen && unstaged.length === 0 && staged.length === 0 && (
          <p className="text-[11px] text-[var(--faint)] px-2 py-1">
            Working tree clean.
          </p>
        )}

        {changesOpen &&
          unstaged.map((f) => {
            const { fileName, dirName } = splitPath(f.path);
            return (
              <div
                key={`unstaged:${f.path}`}
                onClick={() => void handleOpenDiff(f.path, false)}
                onContextMenu={(e) => openFileMenu(e, f, false)}
                title={`${f.path} — click to view diff, right-click for actions`}
                className="group flex items-center justify-between gap-1.5 px-1.5 py-1 rounded hover:bg-[var(--surface-2)] cursor-pointer"
              >
                <div className="min-w-0 flex items-baseline gap-1.5 truncate">
                  <span className="text-[11px] text-[var(--ink)] truncate">
                    {fileName}
                  </span>
                  {dirName && (
                    <span className="text-[10px] text-[var(--faint)] truncate">
                      {dirName}
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleDiscardFile(f.path);
                    }}
                    title="Discard Changes"
                    className="opacity-0 group-hover:opacity-100 px-1 rounded hover:bg-[var(--bg-well)] text-rose-400"
                  >
                    ↩
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleStageFile(f.path);
                    }}
                    title="Stage Changes"
                    className="opacity-0 group-hover:opacity-100 px-1 rounded hover:bg-[var(--bg-well)] text-emerald-400"
                  >
                    +
                  </button>
                  <span
                    className={`font-mono text-[10px] font-bold w-3 text-center ${statusBadgeClass(f.status)}`}
                  >
                    {f.status}
                  </span>
                </div>
              </div>
            );
          })}
      </div>

      {/* Commit History */}
      <div className="space-y-1 pt-1 border-t border-[var(--border)]">
        <button
          type="button"
          onClick={() => setCommitsOpen((v) => !v)}
          className="w-full flex items-center gap-1 px-1 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)] hover:text-[var(--ink)]"
        >
          <span>{commitsOpen ? "▾" : "▸"}</span>
          <span>Commits</span>
          <span className="px-1 rounded bg-[var(--surface-2)] text-[var(--ink-2)]">
            {commits.length}
          </span>
        </button>

        {commitsOpen &&
          (commits.length === 0 ? (
            <p className="text-[11px] text-[var(--faint)] px-2 py-1">
              No commits yet.
            </p>
          ) : (
            <div className="space-y-1 max-h-56 overflow-y-auto pr-0.5">
              {commits.map((c) => (
                <div
                  key={c.hash}
                  onContextMenu={(e) => openCommitMenu(e, c)}
                  title={`${c.hash}\n${c.author} • ${c.date}\n${c.message}`}
                  className="px-1.5 py-1 rounded bg-[var(--bg-well)] hover:bg-[var(--surface-2)] border border-[var(--border)]/60"
                >
                  <div className="flex items-center justify-between gap-1.5">
                    <span className="text-[11px] text-[var(--ink)] truncate font-medium">
                      {c.message}
                    </span>
                    <span className="font-mono text-[10px] text-[var(--accent)] shrink-0">
                      {c.short_hash}
                    </span>
                  </div>
                  <div className="flex items-center justify-between text-[10px] text-[var(--faint)] mt-0.5">
                    <span className="truncate">{c.author}</span>
                    <span className="shrink-0">{c.date}</span>
                  </div>
                </div>
              ))}
            </div>
          ))}
      </div>

      <ContextMenu menu={menu} onClose={() => setMenu(null)} />
    </div>
  );
}

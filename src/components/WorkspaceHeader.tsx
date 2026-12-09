import {
  Camera,
  Command,
  FlaskConical,
  FolderOpen,
  GitBranch,
  History,
  Keyboard,
  Package,
  Scale,
  Settings,
  SlidersHorizontal,
  Upload,
} from "lucide-react";
import type { StudioPage, WorkspaceSnapshot } from "../types";

interface WorkspaceHeaderProps {
  workspace: WorkspaceSnapshot;
  activePage: StudioPage;
  onChangePage: (page: StudioPage) => void;
  onSwitchPack: () => void;
  onOpenFolder: () => void;
  onQuickSnapshot: () => void;
  onGitInit: () => void;
  onOpenPalette: () => void;
  onOpenShortcuts: () => void;
  onOpenSettings: () => void;
}

const NAV_ITEMS: {
  id: StudioPage;
  label: string;
  icon: typeof Package;
}[] = [
  { id: "mods", label: "Mods", icon: Package },
  { id: "configs", label: "Configs", icon: SlidersHorizontal },
  { id: "tweaker", label: "Tweaker", icon: Scale },
  { id: "testing", label: "Testing & Crashes", icon: FlaskConical },
  { id: "backups", label: "Backups", icon: History },
  { id: "export", label: "Export & Tools", icon: Upload },
];

export function WorkspaceHeader({
  workspace,
  activePage,
  onChangePage,
  onSwitchPack,
  onOpenFolder,
  onQuickSnapshot,
  onGitInit,
  onOpenPalette,
  onOpenShortcuts,
  onOpenSettings,
}: WorkspaceHeaderProps) {
  const manifest = workspace.manifest;
  const diagErrors = workspace.diagnostics.filter(
    (d) => d.severity === "error"
  ).length;

  return (
    <header className="shrink-0 border-b border-[var(--border)] bg-[var(--surface)] select-none">
      {/* Top workspace & handoff bar */}
      <div className="h-11 px-4 flex items-center justify-between gap-3 border-b border-[var(--border)]/60">
        <div className="flex items-center gap-2.5 min-w-0">
          <button
            type="button"
            onClick={onSwitchPack}
            title="Switch modpack or launcher instance"
            className="px-2 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[11px] text-[var(--muted)] hover:text-[var(--ink)] shrink-0"
          >
            ← Packs
          </button>
          <span className="font-semibold text-sm text-[var(--ink)] truncate">
            {manifest?.name ?? workspace.path}
          </span>
          {manifest && (
            <div className="hidden sm:flex items-center gap-1.5 text-[11px] font-mono shrink-0">
              <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] border border-[var(--border)] text-[var(--accent)]">
                MC {manifest.mc_version}
              </span>
              <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] border border-[var(--border)] text-[var(--ink-2)] uppercase">
                {manifest.loader}
              </span>
              <span className="text-[var(--faint)]">
                {manifest.mods.length} mods
              </span>
            </div>
          )}
        </div>

        {/* Handoff & utility actions */}
        <div className="flex items-center gap-1.5 shrink-0 text-xs">
          <button
            type="button"
            onClick={onOpenFolder}
            title="Open pack folder in OS file manager"
            className="px-2 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
          >
            <FolderOpen className="w-3.5 h-3.5 text-[var(--accent)]" />
            <span className="hidden md:inline">Open Folder</span>
          </button>

          {!workspace.is_git_repo ? (
            <button
              type="button"
              onClick={onGitInit}
              title="Initialize Git repository with modpack .gitignore"
              className="px-2 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
            >
              <GitBranch className="w-3.5 h-3.5 text-[var(--accent)]" />
              <span className="hidden lg:inline">Init Git</span>
            </button>
          ) : (
            <span
              title="Git repository initialized in this workspace"
              className="hidden lg:inline-flex items-center gap-1 px-2 py-1 rounded-[3px] border border-[var(--border)]/70 bg-[var(--bg-well)] text-[11px] text-[var(--muted)]"
            >
              <GitBranch className="w-3 h-3 text-emerald-400" />
              <span>Git</span>
            </span>
          )}

          <button
            type="button"
            onClick={onQuickSnapshot}
            title="Create quick backup snapshot"
            className="px-2 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
          >
            <Camera className="w-3.5 h-3.5 text-[var(--accent)]" />
            <span className="hidden md:inline">Snapshot</span>
          </button>

          <button
            type="button"
            onClick={onOpenPalette}
            title="Command Palette (Ctrl+K)"
            className="p-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <Command className="w-3.5 h-3.5" />
          </button>

          <button
            type="button"
            onClick={onOpenShortcuts}
            title="Keyboard Shortcuts (Ctrl+/)"
            className="p-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <Keyboard className="w-3.5 h-3.5" />
          </button>

          <button
            type="button"
            onClick={onOpenSettings}
            title="Settings (Ctrl+,)"
            className="p-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <Settings className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Focused 6-page navigation tabs */}
      <nav
        aria-label="Studio pages"
        className="px-4 flex items-center gap-1 overflow-x-auto"
      >
        {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
          const active = activePage === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onChangePage(id)}
              className={`px-3 py-2 text-xs font-medium inline-flex items-center gap-1.5 border-b-2 transition-colors whitespace-nowrap ${
                active
                  ? "border-[var(--accent)] text-[var(--ink)]"
                  : "border-transparent text-[var(--muted)] hover:text-[var(--ink-2)]"
              }`}
            >
              <Icon
                className={`w-3.5 h-3.5 ${
                  active ? "text-[var(--accent)]" : ""
                }`}
              />
              <span>{label}</span>
              {id === "testing" && diagErrors > 0 && (
                <span className="px-1.5 py-0.2 rounded-full bg-rose-500/20 text-rose-400 text-[10px] font-mono">
                  {diagErrors}
                </span>
              )}
              {id === "backups" && workspace.snapshots.length > 0 && (
                <span className="px-1.5 py-0.2 rounded-full bg-[var(--surface-2)] text-[var(--muted)] text-[10px] font-mono">
                  {workspace.snapshots.length}
                </span>
              )}
            </button>
          );
        })}
      </nav>
    </header>
  );
}

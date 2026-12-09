import { useMemo, useState, type MouseEvent } from "react";
import {
  Clock,
  FolderOpen,
  Package,
  RefreshCw,
  Search,
  Settings,
  Upload,
  Wrench,
} from "lucide-react";
import { ContextMenu, type ContextMenuState } from "../components/ContextMenu";
import type {
  AppInfo,
  DetectedInstance,
  LauncherScanResult,
  ModLoader,
  WorkspaceSnapshot,
} from "../types";

interface WelcomePageProps {
  info: AppInfo | null;
  workspace: WorkspaceSnapshot | null;
  scanResult: LauncherScanResult;
  recentWorkspaces: { name: string; path: string }[];
  initName: string;
  initMc: string;
  initLoader: ModLoader;
  onInitNameChange: (v: string) => void;
  onInitMcChange: (v: string) => void;
  onInitLoaderChange: (v: ModLoader) => void;
  onOpenWorkspace: (
    path: string,
    hint?: { name?: string; mc?: string | null; loader?: string | null }
  ) => Promise<void>;
  onBrowseFolder: (defaultPath?: string) => Promise<void>;
  onImportArchive: () => Promise<void>;
  onRefreshScan: () => Promise<void>;
  onRevealInExplorer: (path: string) => Promise<void>;
  onInitPack: () => Promise<void>;
  onAdoptMods: () => Promise<void>;
  onCloseWorkspace: () => void;
  onOpenSettings: () => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function WelcomePage({
  info,
  workspace,
  scanResult,
  recentWorkspaces,
  initName,
  initMc,
  initLoader,
  onInitNameChange,
  onInitMcChange,
  onInitLoaderChange,
  onOpenWorkspace,
  onBrowseFolder,
  onImportArchive,
  onRefreshScan,
  onRevealInExplorer,
  onInitPack,
  onAdoptMods,
  onCloseWorkspace,
  onOpenSettings,
  onNotify,
}: WelcomePageProps) {
  const [launcherFilter, setLauncherFilter] = useState<string>("all");
  const [instanceFilter, setInstanceFilter] = useState("");
  const [customPath, setCustomPath] = useState("");
  const [menu, setMenu] = useState<ContextMenuState | null>(null);

  const filteredInstances = useMemo(() => {
    const q = instanceFilter.trim().toLowerCase();
    return scanResult.instances.filter((inst) => {
      if (launcherFilter !== "all" && inst.launcher !== launcherFilter) {
        return false;
      }
      if (!q) return true;
      return (
        inst.name.toLowerCase().includes(q) ||
        inst.launcher_label.toLowerCase().includes(q) ||
        (inst.mc_version ?? "").toLowerCase().includes(q) ||
        (inst.loader ?? "").toLowerCase().includes(q)
      );
    });
  }, [scanResult.instances, launcherFilter, instanceFilter]);

  function openInstanceMenu(e: MouseEvent, inst: DetectedInstance) {
    e.preventDefault();
    e.stopPropagation();
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        {
          id: "open",
          label: `Open "${inst.name}"`,
          onClick: () =>
            void onOpenWorkspace(inst.path, {
              name: inst.name,
              mc: inst.mc_version,
              loader: inst.loader,
            }),
        },
        {
          id: "reveal",
          label: "Reveal in File Explorer",
          onClick: () => void onRevealInExplorer(inst.path),
        },
        {
          id: "copy",
          label: "Copy Instance Path",
          separatorBefore: true,
          onClick: () => {
            void navigator.clipboard.writeText(inst.path);
            onNotify("info", "Copied instance path.");
          },
        },
      ],
    });
  }

  // Case 1: User opened a folder that doesn't have pack.toml yet -> Init or Adopt screen
  if (workspace && !workspace.manifest) {
    return (
      <div className="flex-1 overflow-auto p-6 flex items-center justify-center">
        <div className="w-full max-w-xl rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-6 space-y-5 shadow-xl">
          <div className="flex items-start justify-between gap-3">
            <div>
              <h1 className="text-lg font-semibold text-[var(--ink)]">
                Initialize or Adopt Modpack
              </h1>
              <p className="text-xs text-[var(--muted)] mt-1 font-mono break-all">
                {workspace.path}
              </p>
            </div>
            <button
              type="button"
              onClick={onCloseWorkspace}
              className="px-2.5 py-1 rounded border border-[var(--border)] text-xs text-[var(--muted)] hover:text-[var(--ink)]"
            >
              ← Back
            </button>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 text-xs">
            <label className="space-y-1 sm:col-span-3">
              <span className="text-[var(--muted)]">Pack Name</span>
              <input
                type="text"
                value={initName}
                onChange={(e) => onInitNameChange(e.target.value)}
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1 sm:col-span-2">
              <span className="text-[var(--muted)]">Minecraft Version</span>
              <input
                type="text"
                value={initMc}
                onChange={(e) => onInitMcChange(e.target.value)}
                placeholder="1.21.1"
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)] font-mono"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--muted)]">Mod Loader</span>
              <select
                value={initLoader}
                onChange={(e) => onInitLoaderChange(e.target.value as ModLoader)}
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              >
                <option value="fabric">Fabric</option>
                <option value="neoforge">NeoForge</option>
                <option value="forge">Forge</option>
                <option value="quilt">Quilt</option>
              </select>
            </label>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-2">
            <button
              type="button"
              onClick={() => void onAdoptMods()}
              className="py-2.5 px-4 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold text-xs inline-flex items-center justify-center gap-2"
            >
              <Wrench className="w-4 h-4" />
              <span>Adopt Existing mods/ (Recommended)</span>
            </button>
            <button
              type="button"
              onClick={() => void onInitPack()}
              className="py-2.5 px-4 rounded-[3px] border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink)] font-medium text-xs inline-flex items-center justify-center gap-2"
            >
              <Package className="w-4 h-4 text-[var(--accent)]" />
              <span>Create Fresh pack.toml</span>
            </button>
          </div>
          <p className="text-[11px] text-[var(--faint)] leading-relaxed">
            Non-destructive: Modpack Studio creates <code>pack.toml</code>,{" "}
            <code>index.toml</code>, and <code>mods/*.pw.toml</code> without removing
            existing JARs or launcher configs.
          </p>
        </div>
      </div>
    );
  }

  // Case 2: Landing & Launcher Instance Picker
  return (
    <div className="flex-1 flex flex-col min-h-0">
      <header className="h-12 px-5 border-b border-[var(--border)] bg-[var(--surface)] flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <Package className="w-5 h-5 text-[var(--accent)]" />
          <span className="font-semibold text-sm text-[var(--ink)]">
            {info?.name ?? "Modpack Studio"}
          </span>
          {info && (
            <span className="text-[11px] font-mono text-[var(--faint)]">
              v{info.version}
            </span>
          )}
        </div>
        <button
          type="button"
          onClick={onOpenSettings}
          className="px-2.5 py-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-xs text-[var(--ink-2)] inline-flex items-center gap-1.5"
        >
          <Settings className="w-3.5 h-3.5" />
          <span>Settings</span>
        </button>
      </header>

      <div className="flex-1 overflow-auto p-6">
        <div className="max-w-5xl mx-auto space-y-6">
          {/* Quick Actions */}
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            <button
              type="button"
              onClick={() => void onBrowseFolder()}
              className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] text-left space-y-1.5 transition-colors"
            >
              <div className="flex items-center gap-2 text-sm font-semibold text-[var(--ink)]">
                <FolderOpen className="w-4 h-4 text-[var(--accent)]" />
                <span>Open / Create Folder</span>
              </div>
              <p className="text-xs text-[var(--muted)]">
                Open any packwiz workspace, launcher instance, or empty folder.
              </p>
            </button>

            <button
              type="button"
              onClick={() => void onImportArchive()}
              className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] text-left space-y-1.5 transition-colors"
            >
              <div className="flex items-center gap-2 text-sm font-semibold text-[var(--ink)]">
                <Upload className="w-4 h-4 text-[var(--accent)]" />
                <span>Import Archive</span>
              </div>
              <p className="text-xs text-[var(--muted)]">
                Import Modrinth (.mrpack), CurseForge (.zip), or MultiMC (.zip).
              </p>
            </button>

            <div className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2">
              <div className="text-xs font-semibold text-[var(--ink-2)]">
                Open Direct Path
              </div>
              <div className="flex gap-1.5">
                <input
                  type="text"
                  value={customPath}
                  onChange={(e) => setCustomPath(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && customPath.trim()) {
                      void onOpenWorkspace(customPath.trim());
                    }
                  }}
                  placeholder="C:\path\to\modpack"
                  className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-xs font-mono text-[var(--ink)]"
                />
                <button
                  type="button"
                  disabled={!customPath.trim()}
                  onClick={() => void onOpenWorkspace(customPath.trim())}
                  className="px-2.5 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold text-xs disabled:opacity-40"
                >
                  Open
                </button>
              </div>
            </div>
          </div>

          {/* Recent Workspaces */}
          {recentWorkspaces.length > 0 && (
            <section className="space-y-2">
              <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--muted)] flex items-center gap-1.5">
                <Clock className="w-3.5 h-3.5" />
                <span>Recent Workspaces</span>
              </h2>
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
                {recentWorkspaces.map((r) => (
                  <button
                    key={r.path}
                    type="button"
                    onClick={() => void onOpenWorkspace(r.path, { name: r.name })}
                    className="p-3 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:bg-[var(--surface-2)] text-left min-w-0"
                  >
                    <div className="text-xs font-semibold text-[var(--ink)] truncate">
                      {r.name}
                    </div>
                    <div className="text-[11px] font-mono text-[var(--faint)] truncate mt-0.5">
                      {r.path}
                    </div>
                  </button>
                ))}
              </div>
            </section>
          )}

          {/* Detected Launcher Instances */}
          <section className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--muted)]">
                Detected Launcher Instances ({filteredInstances.length})
              </h2>
              <div className="flex items-center gap-2">
                <div className="relative">
                  <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                  <input
                    type="search"
                    value={instanceFilter}
                    onChange={(e) => setInstanceFilter(e.target.value)}
                    placeholder="Filter instances…"
                    className="pl-8 pr-2.5 py-1 rounded-[3px] bg-[var(--bg-well)] border border-[var(--border)] text-xs text-[var(--ink)]"
                  />
                </div>
                <button
                  type="button"
                  onClick={() => void onRefreshScan()}
                  className="px-2.5 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-xs text-[var(--ink-2)] inline-flex items-center gap-1"
                >
                  <RefreshCw className="w-3 h-3" />
                  <span>Rescan</span>
                </button>
              </div>
            </div>

            {scanResult.locations.length > 0 && (
              <div className="flex flex-wrap gap-1.5 text-[11px]">
                <button
                  type="button"
                  onClick={() => setLauncherFilter("all")}
                  className={`px-2 py-1 rounded border ${
                    launcherFilter === "all"
                      ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)]"
                  }`}
                >
                  All ({scanResult.instances.length})
                </button>
                {scanResult.locations
                  .filter((loc) => loc.exists)
                  .map((loc) => (
                    <button
                      key={loc.root_path}
                      type="button"
                      onClick={() => setLauncherFilter(loc.launcher)}
                      className={`px-2 py-1 rounded border ${
                        launcherFilter === loc.launcher
                          ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)]"
                          : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)]"
                      }`}
                    >
                      {loc.label} ({loc.instance_count})
                    </button>
                  ))}
              </div>
            )}

            {filteredInstances.length === 0 ? (
              <div className="p-8 text-center rounded-[4px] border border-[var(--border)] bg-[var(--surface)] text-xs text-[var(--faint)]">
                No matching launcher instances found. Use &ldquo;Open / Create Folder&rdquo; above.
              </div>
            ) : (
              <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2.5">
                {filteredInstances.map((inst) => (
                  <div
                    key={inst.path}
                    onClick={() =>
                      void onOpenWorkspace(inst.path, {
                        name: inst.name,
                        mc: inst.mc_version,
                        loader: inst.loader,
                      })
                    }
                    onContextMenu={(e) => openInstanceMenu(e, inst)}
                    className="p-3.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] cursor-pointer space-y-2 transition-colors"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <span className="font-semibold text-xs text-[var(--ink)] truncate">
                        {inst.name}
                      </span>
                      <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] text-[10px] text-[var(--muted)] shrink-0">
                        {inst.launcher_label}
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center gap-1.5 text-[10px] font-mono">
                      {inst.mc_version && (
                        <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] text-[var(--accent)]">
                          MC {inst.mc_version}
                        </span>
                      )}
                      {inst.loader && (
                        <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] text-[var(--ink-2)] uppercase">
                          {inst.loader}
                        </span>
                      )}
                      <span className="text-[var(--faint)]">
                        {inst.mod_count} mods
                      </span>
                      {inst.has_pack_toml && (
                        <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-400">
                          packwiz
                        </span>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      </div>

      <ContextMenu menu={menu} onClose={() => setMenu(null)} />
    </div>
  );
}

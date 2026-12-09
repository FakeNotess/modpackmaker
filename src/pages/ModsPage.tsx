import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Download,
  ExternalLink,
  Layers,
  Package,
  Pin,
  PlusCircle,
  RefreshCw,
  Search,
  Sparkles,
  Tag,
  Trash2,
} from "lucide-react";
import {
  ContextMenu,
  type ContextMenuItem,
  type ContextMenuState,
} from "../components/ContextMenu";
import { ModDetailsDrawer } from "../components/ModDetailsDrawer";
import {
  formatDownloads,
  type ContentType,
  type InstanceAssetInfo,
  type MCreatorBadge,
  type ModStatusFilter,
  type ModUpdateItem,
  type PackModEntry,
  type Project,
  type Side,
  type WorkspaceSnapshot,
} from "../types";

interface ModsPageProps {
  workspace: WorkspaceSnapshot;
  defaultSide: Side;
  onRefreshWorkspace: () => Promise<void>;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
  onBusy: (msg: string | null) => void;
}

export function ModsPage({
  workspace,
  defaultSide,
  onRefreshWorkspace,
  onNotify,
  onBusy,
}: ModsPageProps) {
  const manifest = workspace.manifest!;
  const lockedMods = workspace.lock?.locked_mods ?? [];

  const [subTab, setSubTab] = useState<"installed" | "add" | "assets">(
    "installed"
  );

  // Installed mods filters & selection
  const [modFilter, setModFilter] = useState("");
  const [statusFilter, setStatusFilter] = useState<ModStatusFilter>("all");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [updatePreview, setUpdatePreview] = useState<ModUpdateItem[] | null>(
    null
  );

  // Metadata inline editor
  const [editingMetaId, setEditingMetaId] = useState<string | null>(null);
  const [metaTagsInput, setMetaTagsInput] = useState("");
  const [metaNoteInput, setMetaNoteInput] = useState("");

  // Add content search
  const [contentType, setContentType] = useState<ContentType>("mod");
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<Project[]>([]);

  // Details drawer (works for search results AND installed mods with deps!)
  const [detailsProject, setDetailsProject] = useState<Project | null>(null);
  const [detailsSlug, setDetailsSlug] = useState<string | null>(null);

  // Installed resourcepacks & shaderpacks
  const [resourcePacks, setResourcePacks] = useState<InstanceAssetInfo[]>([]);
  const [shaderPacks, setShaderPacks] = useState<InstanceAssetInfo[]>([]);
  const [mcreatorBadges, setMcreatorBadges] = useState<
    Record<string, MCreatorBadge>
  >({});

  const [menu, setMenu] = useState<ContextMenuState | null>(null);

  useEffect(() => {
    setSelectedIds([]);
    setSearchResults([]);
    setUpdatePreview(null);
    invoke<Record<string, MCreatorBadge>>("scan_mcreator_mods_cmd", {
      path: workspace.path,
    })
      .then(setMcreatorBadges)
      .catch(() => setMcreatorBadges({}));
  }, [workspace.path, manifest.mods.length]);

  async function refreshAssets() {
    try {
      const [rp, sp] = await Promise.all([
        invoke<InstanceAssetInfo[]>("list_instance_assets_cmd", {
          path: workspace.path,
          folder: "resourcepacks",
        }),
        invoke<InstanceAssetInfo[]>("list_instance_assets_cmd", {
          path: workspace.path,
          folder: "shaderpacks",
        }),
      ]);
      setResourcePacks(rp);
      setShaderPacks(sp);
    } catch {
      // ignore if folders do not exist yet
    }
  }

  useEffect(() => {
    if (subTab === "assets") {
      void refreshAssets();
    }
  }, [subTab, workspace.path]);

  const lockBySlug = useMemo(() => {
    const map = new Map<string, (typeof lockedMods)[number]>();
    for (const lm of lockedMods) {
      map.set(lm.slug, lm);
    }
    return map;
  }, [lockedMods]);

  const filteredMods = useMemo(() => {
    const q = modFilter.trim().toLowerCase();
    return manifest.mods.filter((m) => {
      if (statusFilter === "enabled" && !m.enabled) return false;
      if (statusFilter === "disabled" && m.enabled) return false;
      if (!q) return true;
      return (
        m.name.toLowerCase().includes(q) ||
        m.slug.toLowerCase().includes(q) ||
        (m.tags ?? []).some((t) => t.toLowerCase().includes(q)) ||
        (m.note ?? "").toLowerCase().includes(q)
      );
    });
  }, [manifest.mods, modFilter, statusFilter]);

  const drawerDeps = useMemo(() => {
    if (!detailsSlug) return { dependsOn: [], requiredBy: [] };
    const lm = lockBySlug.get(detailsSlug);
    const requiredBy = lm?.required_by ?? [];
    const dependsOn = lockedMods
      .filter((x) => x.required_by.includes(detailsSlug))
      .map((x) => x.name || x.slug);
    return { dependsOn, requiredBy };
  }, [detailsSlug, lockBySlug, lockedMods]);

  function openInstalledModDrawer(m: PackModEntry) {
    setDetailsSlug(m.slug);
    setDetailsProject({
      id: m.project_id,
      slug: m.slug,
      name: m.name,
      summary: m.note?.trim()
        ? m.note
        : `Installed from ${m.platform} • side: ${m.side}${
            m.version_pin ? ` • pinned: ${m.version_pin}` : ""
          }`,
      platform: m.platform,
      downloads: 0,
      icon_url: null,
      url:
        m.platform === "curseforge"
          ? `https://www.curseforge.com/minecraft/mc-mods/${m.slug}`
          : `https://modrinth.com/mod/${m.slug}`,
    });
  }

  async function handleAddMod(
    modId: string,
    platform: string = "modrinth",
    versionPin: string | null = null,
    modName: string | null = null
  ) {
    onBusy(`Installing ${modName ?? modId}…`);
    try {
      const res = await invoke<{ added: { name: string }[] }>("add_mod_cmd", {
        opts: {
          path: workspace.path,
          mod_id: modId,
          side: defaultSide,
          platform,
          version_pin: versionPin,
          mod_name: modName,
        },
      });
      await onRefreshWorkspace();
      const count = res.added.length;
      onNotify(
        "success",
        count > 0
          ? `Installed ${res.added.map((a) => a.name).join(", ")}`
          : `Updated ${modId}`
      );
    } catch (err) {
      onNotify("error", `Install failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleInstallAsset(modId: string) {
    onBusy(`Installing ${contentType} ${modId}…`);
    try {
      const file = await invoke<string>("install_asset_cmd", {
        path: workspace.path,
        modId,
        projectType: contentType,
        mcVersion: manifest.mc_version,
      });
      onNotify("success", `Installed ${file}`);
      if (contentType === "resourcepack" || contentType === "shader") {
        void refreshAssets();
      }
    } catch (err) {
      onNotify("error", `Asset install failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleSearch(overrideType?: ContentType) {
    if (!searchQuery.trim()) return;
    const kind = overrideType ?? contentType;
    onBusy(`Searching ${kind}s…`);
    try {
      const hits = await invoke<Project[]>("search_content_cmd", {
        query: searchQuery.trim(),
        projectType: kind,
        mcVersion: manifest.mc_version,
        loader: kind === "mod" ? manifest.loader : null,
      });
      setSearchResults(hits);
      if (hits.length === 0) onNotify("info", `No ${kind} results found.`);
    } catch (err) {
      onNotify("error", `Search failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleToggleMod(modId: string, enabled: boolean) {
    try {
      await invoke("toggle_mod_in_workspace", {
        path: workspace.path,
        modId,
        enabled,
      });
      await onRefreshWorkspace();
    } catch (err) {
      onNotify("error", `Toggle failed: ${err}`);
    }
  }

  async function handleSetSide(modId: string, side: Side) {
    try {
      await invoke("set_mod_side_cmd", { path: workspace.path, modId, side });
      await onRefreshWorkspace();
    } catch (err) {
      onNotify("error", `Set side failed: ${err}`);
    }
  }

  async function handleTogglePin(modId: string, currentPin: string | null) {
    try {
      const nextPin = currentPin
        ? null
        : lockBySlug.get(modId)?.version_number ?? null;
      if (!currentPin && !nextPin) {
        onNotify("info", "Sync mods first to pin a resolved version.");
        return;
      }
      await invoke("set_mod_pin_cmd", {
        path: workspace.path,
        modId,
        pin: nextPin,
      });
      await onRefreshWorkspace();
      onNotify(
        "success",
        nextPin ? `Pinned ${modId} to ${nextPin}` : `Unpinned ${modId}`
      );
    } catch (err) {
      onNotify("error", `Pin failed: ${err}`);
    }
  }

  async function handleRemoveMod(modId: string) {
    try {
      const warnings = await invoke<string[]>("check_mod_removal_warnings_cmd", {
        path: workspace.path,
        modId,
      });
      if (warnings.length > 0) {
        const proceed = window.confirm(
          `Worldgen / Dimension Safety Warning:\n\n${warnings.join("\n")}\n\nProceed with removing ${modId}?`
        );
        if (!proceed) return;
      }
    } catch {
      // ignore warning check errors
    }
    onBusy(`Removing ${modId}…`);
    try {
      await invoke("remove_mod_from_workspace", {
        path: workspace.path,
        modId,
      });
      setSelectedIds((prev) => prev.filter((id) => id !== modId));
      await onRefreshWorkspace();
      onNotify("success", `Removed ${modId} (pre-removal snapshot saved)`);
    } catch (err) {
      onNotify("error", `Remove failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleSaveMeta(modId: string) {
    const tags = metaTagsInput
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    try {
      await invoke("set_mod_meta_cmd", {
        path: workspace.path,
        modId,
        tags,
        note: metaNoteInput.trim(),
      });
      setEditingMetaId(null);
      await onRefreshWorkspace();
      onNotify("success", `Updated notes/tags for ${modId}`);
    } catch (err) {
      onNotify("error", `Save metadata failed: ${err}`);
    }
  }

  async function handleSyncMods() {
    onBusy("Syncing mods/ directory…");
    try {
      const downloaded = await invoke<number>("sync_workspace_cmd", {
        path: workspace.path,
      });
      await onRefreshWorkspace();
      onNotify("success", `Synced workspace (${downloaded} jars downloaded).`);
    } catch (err) {
      onNotify("error", `Sync failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleCheckUpdates() {
    onBusy("Checking for mod updates…");
    try {
      const items = await invoke<ModUpdateItem[]>("update_mods_cmd", {
        path: workspace.path,
        dryRun: true,
      });
      setUpdatePreview(items);
      if (items.length === 0) {
        onNotify("info", "All unpinned mods are up to date.");
      }
    } catch (err) {
      onNotify("error", `Update check failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleApplyUpdates() {
    onBusy("Applying mod updates…");
    try {
      const items = await invoke<ModUpdateItem[]>("update_mods_cmd", {
        path: workspace.path,
        dryRun: false,
      });
      setUpdatePreview(null);
      await onRefreshWorkspace();
      onNotify("success", `Updated ${items.length} mod(s).`);
    } catch (err) {
      onNotify("error", `Update failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handlePruneOrphans() {
    onBusy("Pruning orphaned dependencies…");
    try {
      const pruned = await invoke<string[]>("prune_orphans_cmd", {
        path: workspace.path,
      });
      await onRefreshWorkspace();
      onNotify(
        "success",
        pruned.length > 0
          ? `Pruned ${pruned.length} orphan(s): ${pruned.join(", ")}`
          : "No orphaned dependencies found."
      );
    } catch (err) {
      onNotify("error", `Prune failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleAdoptUntracked() {
    onBusy("Scanning mods/ for untracked JARs…");
    try {
      const res = await invoke<{
        adopted_count: number;
        unrecognized_files: string[];
      }>("adopt_workspace_cmd", {
        path: workspace.path,
        name: manifest.name,
        mcVersion: manifest.mc_version,
        loader: manifest.loader,
      });
      await onRefreshWorkspace();
      onNotify(
        "success",
        `Adopted ${res.adopted_count} mod(s) (${res.unrecognized_files.length} unrecognized)`
      );
    } catch (err) {
      onNotify("error", `Adopt failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleBulkToggle(enabled: boolean) {
    if (selectedIds.length === 0) return;
    onBusy(`${enabled ? "Enabling" : "Disabling"} ${selectedIds.length} mods…`);
    try {
      for (const id of selectedIds) {
        await invoke("toggle_mod_in_workspace", {
          path: workspace.path,
          modId: id,
          enabled,
        });
      }
      await onRefreshWorkspace();
      onNotify(
        "success",
        `${enabled ? "Enabled" : "Disabled"} ${selectedIds.length} mods.`
      );
    } catch (err) {
      onNotify("error", `Bulk toggle failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleBulkSide(side: Side) {
    if (selectedIds.length === 0) return;
    onBusy(`Setting ${selectedIds.length} mods to ${side}…`);
    try {
      for (const id of selectedIds) {
        await invoke("set_mod_side_cmd", {
          path: workspace.path,
          modId: id,
          side,
        });
      }
      await onRefreshWorkspace();
      onNotify("success", `Updated side to ${side} for ${selectedIds.length} mods.`);
    } catch (err) {
      onNotify("error", `Bulk side update failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleBulkRemove() {
    if (selectedIds.length === 0) return;
    if (!window.confirm(`Remove ${selectedIds.length} selected mod(s)?`)) return;
    onBusy(`Removing ${selectedIds.length} mods…`);
    try {
      for (const id of selectedIds) {
        await invoke("remove_mod_from_workspace", {
          path: workspace.path,
          modId: id,
        });
      }
      setSelectedIds([]);
      await onRefreshWorkspace();
      onNotify("success", `Removed selected mods.`);
    } catch (err) {
      onNotify("error", `Bulk remove failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleToggleAsset(
    folder: "resourcepacks" | "shaderpacks",
    filename: string,
    enabled: boolean
  ) {
    try {
      await invoke("toggle_instance_asset_cmd", {
        path: workspace.path,
        folder,
        filename,
        enabled,
      });
      await refreshAssets();
    } catch (err) {
      onNotify("error", `Failed to toggle ${filename}: ${err}`);
    }
  }

  function openModMenu(e: MouseEvent, m: PackModEntry) {
    e.preventDefault();
    e.stopPropagation();
    const items: ContextMenuItem[] = [
      {
        id: "details",
        label: "Details, Versions & Dependencies",
        onClick: () => openInstalledModDrawer(m),
      },
      {
        id: "toggle",
        label: m.enabled ? "Disable Mod" : "Enable Mod",
        onClick: () => void handleToggleMod(m.slug, !m.enabled),
      },
      {
        id: "pin",
        label: m.version_pin ? "Unpin Version" : "Pin Current Version",
        onClick: () => void handleTogglePin(m.slug, m.version_pin),
      },
      {
        id: "meta",
        label: "Edit Tags & Notes",
        onClick: () => {
          setEditingMetaId(m.slug);
          setMetaTagsInput((m.tags ?? []).join(", "));
          setMetaNoteInput(m.note ?? "");
        },
      },
      {
        id: "side-both",
        label: "Side: Both",
        separatorBefore: true,
        onClick: () => void handleSetSide(m.slug, "both"),
      },
      {
        id: "side-client",
        label: "Side: Client Only",
        onClick: () => void handleSetSide(m.slug, "client"),
      },
      {
        id: "side-server",
        label: "Side: Server Only",
        onClick: () => void handleSetSide(m.slug, "server"),
      },
      ...(m.platform === "curseforge"
        ? [
            {
              id: "open-cf",
              label: "Open in CurseForge App",
              separatorBefore: true,
              onClick: () => {
                void invoke("open_curseforge_mod_cmd", {
                  projectIdOrSlug: m.project_id || m.slug,
                  fileId: null,
                });
              },
            },
          ]
        : []),
      {
        id: "remove",
        label: "Remove Mod",
        danger: true,
        separatorBefore: true,
        onClick: () => void handleRemoveMod(m.slug),
      },
    ];
    setMenu({ x: e.clientX, y: e.clientY, items });
  }

  function openSearchMenu(e: MouseEvent, p: Project) {
    e.preventDefault();
    e.stopPropagation();
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        {
          id: "install",
          label: `Install ${p.name}`,
        onClick: () =>
            contentType === "mod"
              ? void handleAddMod(p.id || p.slug, p.platform, null, p.name)
              : void handleInstallAsset(p.slug || p.id),
        },
        ...(p.url
          ? [
              {
                id: "open-browser",
                label: "Open Project Page in Browser",
                onClick: () => {
                  void invoke("open_external_url_cmd", { url: p.url });
                },
              },
            ]
          : []),
        ...(contentType === "mod"
          ? [
              {
                id: "versions",
                label: "Pick Specific Version…",
                onClick: () => {
                  setDetailsSlug(p.slug);
                  setDetailsProject(p);
                },
              },
            ]
          : []),
        ...(p.platform === "curseforge"
          ? [
              {
                id: "cf-app",
                label: "Open in CurseForge App",
                onClick: () => {
                  void invoke("open_curseforge_mod_cmd", {
                    projectIdOrSlug: p.id || p.slug,
                    fileId: null,
                  });
                },
              },
            ]
          : []),
        {
          id: "copy-slug",
          label: "Copy Slug / ID",
          separatorBefore: true,
          onClick: () => {
            void navigator.clipboard.writeText(p.slug || p.id);
            onNotify("info", `Copied ${p.slug || p.id}`);
          },
        },
      ],
    });
  }

  return (
    <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
      {/* Sub-navigation bar */}
      <div className="px-5 py-2.5 border-b border-[var(--border)] bg-[var(--surface)]/70 flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="inline-flex rounded-[3px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)]">
          <button
            type="button"
            onClick={() => setSubTab("installed")}
            className={`px-3 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
              subTab === "installed"
                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                : "text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <Package className="w-3.5 h-3.5" />
            <span>Installed ({manifest.mods.length})</span>
          </button>
          <button
            type="button"
            onClick={() => setSubTab("add")}
            className={`px-3 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
              subTab === "add"
                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                : "text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <PlusCircle className="w-3.5 h-3.5" />
            <span>Add Content</span>
          </button>
          <button
            type="button"
            onClick={() => setSubTab("assets")}
            className={`px-3 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
              subTab === "assets"
                ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                : "text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <Layers className="w-3.5 h-3.5" />
            <span>Resource &amp; Shader Packs</span>
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => void handleSyncMods()}
            className="px-2.5 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1"
          >
            <RefreshCw className="w-3 h-3" />
            <span>Sync</span>
          </button>
          <button
            type="button"
            onClick={() => void handleCheckUpdates()}
            className="px-2.5 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1"
          >
            <Sparkles className="w-3 h-3 text-[var(--accent)]" />
            <span>Check Updates</span>
          </button>
          <button
            type="button"
            onClick={() => void handlePruneOrphans()}
            className="px-2.5 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
          >
            Prune Orphans
          </button>
          <button
            type="button"
            onClick={() => void handleAdoptUntracked()}
            className="px-2.5 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
          >
            Adopt JARs
          </button>
        </div>
      </div>

      {/* Installed Mods Tab */}
      {subTab === "installed" && (
        <div className="flex-1 overflow-auto p-5 space-y-4">
          {updatePreview && updatePreview.length > 0 && (
            <div className="p-3.5 rounded-[4px] border border-[var(--accent-line)] bg-[var(--accent-soft)] space-y-2 text-xs">
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-[var(--ink)]">
                  {updatePreview.length} Mod Update(s) Available
                </span>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleApplyUpdates()}
                    className="px-3 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  >
                    Apply All Updates
                  </button>
                  <button
                    type="button"
                    onClick={() => setUpdatePreview(null)}
                    className="text-[var(--muted)] hover:text-[var(--ink)]"
                  >
                    Dismiss
                  </button>
                </div>
              </div>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-1.5 font-mono text-[11px]">
                {updatePreview.map((u) => (
                  <div
                    key={u.slug}
                    className="px-2 py-1 rounded bg-[var(--surface)] border border-[var(--border)] flex justify-between gap-2"
                  >
                    <span className="truncate text-[var(--ink)]">{u.name}</span>
                    <span className="text-[var(--accent)] shrink-0">
                      {u.from_version} → {u.to_version}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Filter & Bulk bar */}
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex items-center gap-2 flex-1 min-w-[220px]">
              <div className="relative flex-1 max-w-md">
                <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                <input
                  type="search"
                  value={modFilter}
                  onChange={(e) => setModFilter(e.target.value)}
                  placeholder="Filter installed mods by name, slug, tag, or note…"
                  className="w-full pl-8 pr-2.5 py-1.5 rounded-[3px] bg-[var(--bg-well)] border border-[var(--border)] text-[var(--ink)]"
                />
              </div>
              <select
                aria-label="Filter by enabled status"
                value={statusFilter}
                onChange={(e) =>
                  setStatusFilter(e.target.value as ModStatusFilter)
                }
                className="bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2 py-1.5 text-[var(--ink-2)]"
              >
                <option value="all">All ({manifest.mods.length})</option>
                <option value="enabled">
                  Enabled ({manifest.mods.filter((m) => m.enabled).length})
                </option>
                <option value="disabled">
                  Disabled ({manifest.mods.filter((m) => !m.enabled).length})
                </option>
              </select>
            </div>

            {selectedIds.length > 0 && (
              <div className="flex items-center gap-1.5 px-2.5 py-1 rounded bg-[var(--surface)] border border-[var(--accent-line)]">
                <span className="text-[var(--accent)] font-semibold">
                  {selectedIds.length} selected
                </span>
                <button
                  type="button"
                  onClick={() => void handleBulkToggle(true)}
                  className="px-2 py-0.5 rounded bg-[var(--bg-well)] hover:bg-[var(--surface-2)]"
                >
                  Enable
                </button>
                <button
                  type="button"
                  onClick={() => void handleBulkToggle(false)}
                  className="px-2 py-0.5 rounded bg-[var(--bg-well)] hover:bg-[var(--surface-2)]"
                >
                  Disable
                </button>
                <select
                  aria-label="Bulk set side"
                  value=""
                  onChange={(e) => {
                    if (e.target.value) void handleBulkSide(e.target.value as Side);
                  }}
                  className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-1.5 py-0.5 text-[11px]"
                >
                  <option value="">Set Side…</option>
                  <option value="both">Both</option>
                  <option value="client">Client</option>
                  <option value="server">Server</option>
                </select>
                <button
                  type="button"
                  onClick={() => void handleBulkRemove()}
                  className="px-2 py-0.5 rounded bg-rose-500/20 text-rose-400 hover:bg-rose-500/30"
                >
                  Remove
                </button>
              </div>
            )}
          </div>

          {filteredMods.length === 0 ? (
            <div className="p-10 text-center rounded-[4px] border border-[var(--border)] bg-[var(--surface)] text-xs text-[var(--faint)]">
              No mods match your filter. Switch to &ldquo;Add Content&rdquo; to
              install mods from Modrinth or CurseForge.
            </div>
          ) : (
            <div className="space-y-1.5">
              {filteredMods.map((m) => {
                const lm = lockBySlug.get(m.slug);
                const mcBadge = mcreatorBadges[m.slug];
                const checked = selectedIds.includes(m.slug);
                const depCount = lockedMods.filter((x) =>
                  x.required_by.includes(m.slug)
                ).length;
                const reqByCount = lm?.required_by.length ?? 0;

                return (
                  <div
                    key={m.slug}
                    onContextMenu={(e) => openModMenu(e, m)}
                    className={`p-3 rounded-[4px] border transition-colors text-xs ${
                      m.enabled
                        ? "border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)]"
                        : "border-[var(--border)]/60 bg-[var(--bg-well)] opacity-65"
                    }`}
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2.5 min-w-0 flex-1">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) =>
                            setSelectedIds((prev) =>
                              e.target.checked
                                ? [...prev, m.slug]
                                : prev.filter((id) => id !== m.slug)
                            )
                          }
                          className="accent-[var(--accent)]"
                        />
                        <div className="min-w-0">
                          <div className="flex items-center gap-2 flex-wrap">
                            <button
                              type="button"
                              onClick={() => openInstalledModDrawer(m)}
                              className="font-semibold text-[var(--ink)] hover:text-[var(--accent)] truncate"
                            >
                              {m.name}
                            </button>
                            <span className="font-mono text-[10px] text-[var(--faint)]">
                              {lm?.version_number ?? m.version_pin ?? "unpinned"}
                            </span>
                            <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] text-[10px] uppercase text-[var(--muted)]">
                              {m.platform}
                            </span>
                            {m.version_pin && (
                              <span className="px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-400 text-[10px]">
                                pinned
                              </span>
                            )}
                            {mcBadge && (
                              <span
                                title={`MCreator mod (${mcBadge.risk} risk: ${mcBadge.signals.join(", ")})`}
                                className={`px-1.5 py-0.5 rounded text-[10px] font-medium ${
                                  mcBadge.risk === "high"
                                    ? "bg-rose-500/15 text-rose-400 border border-rose-500/30"
                                    : "bg-amber-500/15 text-amber-300 border border-amber-500/30"
                                }`}
                              >
                                MCreator{mcBadge.risk === "high" ? " • high" : ""}
                              </span>
                            )}
                            {(depCount > 0 || reqByCount > 0) && (
                              <button
                                type="button"
                                onClick={() => openInstalledModDrawer(m)}
                                className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] border border-[var(--border)] text-[10px] text-[var(--muted)] hover:text-[var(--accent)]"
                              >
                                {depCount > 0 ? `${depCount} deps` : ""}
                                {depCount > 0 && reqByCount > 0 ? " • " : ""}
                                {reqByCount > 0 ? `req by ${reqByCount}` : ""}
                              </button>
                            )}
                          </div>
                          {((m.tags && m.tags.length > 0) || m.note) && (
                            <div className="flex flex-wrap items-center gap-1.5 mt-1 text-[11px] text-[var(--muted)]">
                              {(m.tags ?? []).map((t) => (
                                <span
                                  key={t}
                                  className="px-1.5 py-0.2 rounded bg-[var(--accent-soft)] text-[var(--accent)] text-[10px]"
                                >
                                  #{t}
                                </span>
                              ))}
                              {m.note && <span className="truncate">{m.note}</span>}
                            </div>
                          )}
                        </div>
                      </div>

                      <div className="flex items-center gap-1.5 shrink-0">
                        <select
                          aria-label={`Side for ${m.name}`}
                          value={m.side}
                          onChange={(e) =>
                            void handleSetSide(m.slug, e.target.value as Side)
                          }
                          className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-1.5 py-1 text-[11px] text-[var(--ink-2)]"
                        >
                          <option value="both">Both</option>
                          <option value="client">Client</option>
                          <option value="server">Server</option>
                        </select>

                        <button
                          type="button"
                          onClick={() => void handleTogglePin(m.slug, m.version_pin)}
                          title={m.version_pin ? "Unpin version" : "Pin version"}
                          className={`p-1.5 rounded border ${
                            m.version_pin
                              ? "border-amber-500/40 bg-amber-500/10 text-amber-400"
                              : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)] hover:text-[var(--ink)]"
                          }`}
                        >
                          <Pin className="w-3.5 h-3.5" />
                        </button>

                        <button
                          type="button"
                          onClick={() => {
                            setEditingMetaId(
                              editingMetaId === m.slug ? null : m.slug
                            );
                            setMetaTagsInput((m.tags ?? []).join(", "));
                            setMetaNoteInput(m.note ?? "");
                          }}
                          title="Edit tags & notes"
                          className="p-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)] hover:text-[var(--ink)]"
                        >
                          <Tag className="w-3.5 h-3.5" />
                        </button>

                        <button
                          type="button"
                          onClick={() => void handleToggleMod(m.slug, !m.enabled)}
                          className={`px-2.5 py-1 rounded text-[11px] font-medium border ${
                            m.enabled
                              ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-400"
                              : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)]"
                          }`}
                        >
                          {m.enabled ? "Enabled" : "Disabled"}
                        </button>

                        <button
                          type="button"
                          onClick={() => void handleRemoveMod(m.slug)}
                          title="Remove mod"
                          className="p-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)] hover:text-rose-400"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>

                    {editingMetaId === m.slug && (
                      <div className="mt-2.5 pt-2.5 border-t border-[var(--border)] flex flex-wrap items-center gap-2">
                        <input
                          type="text"
                          value={metaTagsInput}
                          onChange={(e) => setMetaTagsInput(e.target.value)}
                          placeholder="Tags (comma-separated, e.g. perf, tech)"
                          className="flex-1 min-w-[160px] bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px]"
                        />
                        <input
                          type="text"
                          value={metaNoteInput}
                          onChange={(e) => setMetaNoteInput(e.target.value)}
                          placeholder="Short creator note…"
                          className="flex-1 min-w-[180px] bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px]"
                        />
                        <button
                          type="button"
                          onClick={() => void handleSaveMeta(m.slug)}
                          className="px-2.5 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold text-[11px]"
                        >
                          Save
                        </button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* Add Content Tab */}
      {subTab === "add" && (
        <div className="flex-1 overflow-auto p-5 space-y-4 text-xs">
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Content type"
              value={contentType}
              onChange={(e) => {
                const next = e.target.value as ContentType;
                setContentType(next);
                setSearchResults([]);
              }}
              className="bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-[var(--ink)]"
            >
              <option value="mod">Mods (Modrinth + CurseForge)</option>
              <option value="shader">Shaders</option>
              <option value="resourcepack">Resource Packs</option>
              <option value="datapack">Datapacks</option>
            </select>
            <input
              type="search"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleSearch();
              }}
              placeholder={`Search ${contentType}s for MC ${manifest.mc_version} (${manifest.loader})…`}
              className="flex-1 min-w-[220px] bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-1.5 text-[var(--ink)]"
            />
            <button
              type="button"
              onClick={() => void handleSearch()}
              className="px-3.5 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1.5"
            >
              <Search className="w-3.5 h-3.5" />
              <span>Search</span>
            </button>
          </div>

          {searchResults.length === 0 ? (
            <div className="p-10 text-center rounded-[4px] border border-[var(--border)] bg-[var(--surface)] text-[var(--faint)]">
              Search Modrinth &amp; CurseForge above. CurseForge installs work
              automatically via the bundled packwiz sidecar even without an API key.
            </div>
          ) : (
            <div className="space-y-2">
              {searchResults.map((p) => (
                <div
                  key={`${p.platform}:${p.id}`}
                  onContextMenu={(e) => openSearchMenu(e, p)}
                  className="p-3 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] flex items-center justify-between gap-3"
                >
                  <div className="flex items-start gap-3 min-w-0">
                    {p.icon_url ? (
                      <img
                        src={p.icon_url}
                        alt=""
                        className="w-10 h-10 rounded-[4px] object-cover bg-[var(--bg-well)] shrink-0"
                      />
                    ) : (
                      <div className="w-10 h-10 rounded-[4px] bg-[var(--bg-well)] flex items-center justify-center font-bold text-[var(--muted)] shrink-0">
                        {p.name.slice(0, 1).toUpperCase()}
                      </div>
                    )}
                    <div className="min-w-0">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="font-semibold text-[var(--ink)]">
                          {p.name}
                        </span>
                        <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] text-[10px] uppercase text-[var(--muted)]">
                          {p.platform}
                        </span>
                        <span className="text-[11px] text-[var(--faint)]">
                          {p.downloads > 0
                            ? `${formatDownloads(p.downloads)} downloads`
                            : p.platform === "curseforge"
                              ? "via packwiz"
                              : `${formatDownloads(p.downloads)} downloads`}
                        </span>
                      </div>
                      <p className="text-[11px] text-[var(--muted)] line-clamp-2 mt-0.5">
                        {p.summary}
                      </p>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5 shrink-0">
                    {contentType === "mod" && (
                      <button
                        type="button"
                        onClick={() => {
                          setDetailsSlug(p.slug);
                          setDetailsProject(p);
                        }}
                        className="px-2.5 py-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                      >
                        Versions
                      </button>
                    )}
                    {p.platform === "curseforge" && (
                      <button
                        type="button"
                        onClick={() => {
                          void invoke("open_curseforge_mod_cmd", {
                            projectIdOrSlug: p.id || p.slug,
                            fileId: null,
                          });
                        }}
                        title="Open directly in CurseForge Desktop App"
                        className="p-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--muted)]"
                      >
                        <ExternalLink className="w-3.5 h-3.5" />
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() =>
                        contentType === "mod"
                          ? void handleAddMod(p.id || p.slug, p.platform, null, p.name)
                          : void handleInstallAsset(p.slug || p.id)
                      }
                      className="px-3 py-1.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1"
                    >
                      <Download className="w-3.5 h-3.5" />
                      <span>Install</span>
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Installed Resourcepacks & Shaderpacks Tab */}
      {subTab === "assets" && (
        <div className="flex-1 overflow-auto p-5 grid grid-cols-1 lg:grid-cols-2 gap-4 text-xs">
          {(
            [
              ["resourcepacks", "Resource Packs", resourcePacks],
              ["shaderpacks", "Shader Packs", shaderPacks],
            ] as const
          ).map(([folder, label, list]) => (
            <section
              key={folder}
              className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3"
            >
              <div className="flex items-center justify-between">
                <h3 className="font-semibold text-[var(--ink)]">
                  {label} ({list.length})
                </h3>
                <button
                  type="button"
                  onClick={() => void refreshAssets()}
                  className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)]"
                >
                  Refresh
                </button>
              </div>
              {list.length === 0 ? (
                <p className="text-[var(--faint)] py-4">
                  No files in <code>{folder}/</code> yet. Install via Add Content.
                </p>
              ) : (
                <div className="space-y-1.5">
                  {list.map((a) => (
                    <div
                      key={a.filename}
                      className="p-2.5 rounded border border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between gap-2"
                    >
                      <div className="min-w-0">
                        <div className="font-mono text-[11px] text-[var(--ink)] truncate">
                          {a.filename}
                        </div>
                        <div className="text-[10px] text-[var(--faint)]">
                          {(a.size_bytes / 1024).toFixed(1)} KB
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() =>
                          void handleToggleAsset(folder, a.filename, !a.enabled)
                        }
                        className={`px-2.5 py-1 rounded text-[11px] border ${
                          a.enabled
                            ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-400"
                            : "border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]"
                        }`}
                      >
                        {a.enabled ? "Enabled" : "Disabled"}
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </section>
          ))}
        </div>
      )}

      <ModDetailsDrawer
        project={detailsProject}
        mcVersion={manifest.mc_version}
        loader={manifest.loader}
        dependsOn={drawerDeps.dependsOn}
        requiredBy={drawerDeps.requiredBy}
        onClose={() => {
          setDetailsProject(null);
          setDetailsSlug(null);
        }}
        onInstallVersion={(slug, pin) =>
          void handleAddMod(
            detailsProject?.platform === "curseforge"
              ? detailsProject.id || slug
              : slug,
            detailsProject?.platform ?? "modrinth",
            pin,
            detailsProject?.name ?? null
          )
        }
      />

      <ContextMenu menu={menu} onClose={() => setMenu(null)} />
    </div>
  );
}

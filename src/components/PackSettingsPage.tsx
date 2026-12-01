import { memo, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  Archive,
  Copy,
  Cpu,
  FileText,
  FolderOpen,
  Globe,
  Layers,
  RefreshCw,
  Save,
  Sliders,
  Trash2,
} from "lucide-react";
import { ContextMenu, ContextMenuState } from "./ContextMenu";

type ModLoader = "fabric" | "neoforge" | "forge" | "quilt";

interface InstanceLaunchSettings {
  min_memory_mb: number;
  max_memory_mb: number;
  jvm_args: string;
  pre_launch_command: string;
  post_exit_command: string;
  window_width: number;
  window_height: number;
  start_maximized: boolean;
  notes: string;
}

interface WorldSaveInfo {
  folder_name: string;
  size_bytes: number;
  modified_epoch: number;
}

interface InstanceAssetInfo {
  filename: string;
  enabled: boolean;
  size_bytes: number;
}

interface PackSettingsPageProps {
  workspacePath: string;
  manifest: {
    name: string;
    version: string;
    author: string;
    description?: string;
    mc_version: string;
    loader: ModLoader;
    loader_version?: string | null;
    mods: { enabled: boolean }[];
  };
  onSaved: () => void;
  onSyncMods: () => void;
  onPruneOrphans: () => void;
  onGenerateModlist: () => void;
  onRevealFolder: () => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

const JVM_PRESETS: { label: string; args: string }[] = [
  {
    label: "Generational ZGC (Java 21)",
    args: "-XX:+UseZGC -XX:+ZGenerational -XX:+AlwaysPreTouch",
  },
  {
    label: "Aikar's G1GC Flags",
    args: "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:+AlwaysPreTouch -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M",
  },
  {
    label: "Minimal / Clear",
    args: "",
  },
];

function formatSize(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const PackSettingsPage = memo(function PackSettingsPage({
  workspacePath,
  manifest,
  onSaved,
  onSyncMods,
  onPruneOrphans,
  onGenerateModlist,
  onRevealFolder,
  onNotify,
}: PackSettingsPageProps) {
  const [subTab, setSubTab] = useState<"general" | "jvm" | "worlds" | "clone">("general");
  const [name, setName] = useState(manifest.name);
  const [version, setVersion] = useState(manifest.version);
  const [author, setAuthor] = useState(manifest.author);
  const [description, setDescription] = useState(manifest.description ?? "");
  const [mcVersion, setMcVersion] = useState(manifest.mc_version);
  const [loader, setLoader] = useState<ModLoader>(manifest.loader);
  const [loaderVersion, setLoaderVersion] = useState(manifest.loader_version ?? "");
  const [saving, setSaving] = useState(false);

  // MultiMC-style per-instance JVM / Memory / Window / Hooks
  const [launchCfg, setLaunchCfg] = useState<InstanceLaunchSettings>({
    min_memory_mb: 1024,
    max_memory_mb: 4096,
    jvm_args: "",
    pre_launch_command: "",
    post_exit_command: "",
    window_width: 854,
    window_height: 480,
    start_maximized: false,
    notes: "",
  });

  // MultiMC-style Worlds, Resourcepacks & Shaderpacks
  const [worlds, setWorlds] = useState<WorldSaveInfo[]>([]);
  const [resourcepacks, setResourcepacks] = useState<InstanceAssetInfo[]>([]);
  const [shaderpacks, setShaderpacks] = useState<InstanceAssetInfo[]>([]);

  // MultiMC-style Clone Instance & MultiMC .zip Export
  const [cloneName, setCloneName] = useState(`${manifest.name} (Copy)`);
  const [cloneOpts, setCloneOpts] = useState({
    copy_mods: true,
    copy_configs: true,
    copy_kubejs: true,
    copy_resourcepacks: true,
    copy_shaderpacks: true,
    copy_saves: false,
    copy_screenshots: false,
  });
  const [includeSavesInMmc, setIncludeSavesInMmc] = useState(false);
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);

  useEffect(() => {
    setName(manifest.name);
    setVersion(manifest.version);
    setAuthor(manifest.author);
    setDescription(manifest.description ?? "");
    setMcVersion(manifest.mc_version);
    setLoader(manifest.loader);
    setLoaderVersion(manifest.loader_version ?? "");
    setCloneName(`${manifest.name} (Copy)`);
  }, [
    workspacePath,
    manifest.name,
    manifest.version,
    manifest.author,
    manifest.description,
    manifest.mc_version,
    manifest.loader,
    manifest.loader_version,
  ]);

  async function refreshInstanceExtras() {
    invoke<InstanceLaunchSettings>("load_instance_settings_cmd", {
      path: workspacePath,
    })
      .then(setLaunchCfg)
      .catch(() => {});
    invoke<WorldSaveInfo[]>("list_instance_worlds_cmd", { path: workspacePath })
      .then(setWorlds)
      .catch(() => setWorlds([]));
    invoke<InstanceAssetInfo[]>("list_instance_assets_cmd", {
      path: workspacePath,
      folder: "resourcepacks",
    })
      .then(setResourcepacks)
      .catch(() => setResourcepacks([]));
    invoke<InstanceAssetInfo[]>("list_instance_assets_cmd", {
      path: workspacePath,
      folder: "shaderpacks",
    })
      .then(setShaderpacks)
      .catch(() => setShaderpacks([]));
  }

  useEffect(() => {
    refreshInstanceExtras();
  }, [workspacePath]);

  async function handleSave() {
    if (!name.trim() || !mcVersion.trim()) {
      onNotify("error", "Pack name and Minecraft version are required.");
      return;
    }
    setSaving(true);
    try {
      await invoke("update_pack_manifest_cmd", {
        path: workspacePath,
        name: name.trim(),
        version: version.trim() || "0.1.0",
        author: author.trim(),
        description: description.trim(),
        mcVersion: mcVersion.trim(),
        loader,
        loaderVersion: loaderVersion.trim() || null,
      });
      await invoke("save_instance_settings_cmd", {
        path: workspacePath,
        settings: launchCfg,
      });
      onNotify("success", "Saved pack.toml & instance launch settings");
      onSaved();
    } catch (err) {
      onNotify("error", `Failed to save settings: ${err}`);
    } finally {
      setSaving(false);
    }
  }

  async function handleToggleAsset(
    folder: "resourcepacks" | "shaderpacks",
    filename: string,
    enabled: boolean
  ) {
    try {
      await invoke("toggle_instance_asset_cmd", {
        path: workspacePath,
        folder,
        filename,
        enabled,
      });
      refreshInstanceExtras();
      onNotify("info", `${enabled ? "Enabled" : "Disabled"} ${filename}`);
    } catch (err) {
      onNotify("error", `Toggle failed: ${err}`);
    }
  }

  async function handleBackupWorld(worldName: string) {
    const out = await save({
      defaultPath: `${worldName}.zip`,
      filters: [{ name: "World Backup ZIP", extensions: ["zip"] }],
    });
    if (!out || typeof out !== "string") return;
    setBusyAction(`world:${worldName}`);
    try {
      await invoke("backup_world_zip_cmd", {
        path: workspacePath,
        worldName,
        outputPath: out,
      });
      onNotify("success", `Backed up world '${worldName}' to ${out}`);
    } catch (err) {
      onNotify("error", `World backup failed: ${err}`);
    } finally {
      setBusyAction(null);
    }
  }

  async function handleCloneInstance() {
    const targetDir = await open({
      directory: true,
      multiple: false,
      title: "Select Destination Folder for Cloned Instance",
    });
    if (!targetDir || typeof targetDir !== "string") return;
    setBusyAction("clone");
    try {
      const res = await invoke<{ target_path: string; copied_files: number }>(
        "clone_instance_cmd",
        {
          sourcePath: workspacePath,
          targetPath: targetDir,
          newName: cloneName.trim() || `${manifest.name} (Copy)`,
          options: cloneOpts,
        }
      );
      onNotify(
        "success",
        `Cloned instance (${res.copied_files} files) to ${res.target_path}`
      );
    } catch (err) {
      onNotify("error", `Clone failed: ${err}`);
    } finally {
      setBusyAction(null);
    }
  }

  async function handleExportMultiMc() {
    const out = await save({
      defaultPath: `${manifest.name.replace(/\s+/g, "_")}-multimc.zip`,
      filters: [{ name: "MultiMC / Prism Instance ZIP", extensions: ["zip"] }],
    });
    if (!out || typeof out !== "string") return;
    setBusyAction("mmc");
    try {
      const res = await invoke<{
        output_path: string;
        mod_count: number;
        override_files: number;
      }>("export_multimc_zip_cmd", {
        path: workspacePath,
        outputPath: out,
        includeSaves: includeSavesInMmc,
      });
      onNotify(
        "success",
        `Exported MultiMC/Prism ZIP (${res.mod_count} mods, ${res.override_files} files)`
      );
    } catch (err) {
      onNotify("error", `MultiMC export failed: ${err}`);
    } finally {
      setBusyAction(null);
    }
  }

  return (
    <div className="max-w-3xl mx-auto space-y-5 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-3 pb-3 border-b border-[var(--border)]">
        <div className="flex items-center gap-2.5">
          <Sliders className="w-4 h-4 text-[var(--accent)]" />
          <div>
            <h2 className="font-display text-base font-semibold text-[var(--ink)]">
              Instance &amp; Pack Settings
            </h2>
            <p className="text-[11px] text-[var(--muted)]">
              Configure <code className="text-[var(--ink-2)]">pack.toml</code>, JVM/RAM, MultiMC{" "}
              <code className="text-[var(--ink-2)]">instance.cfg</code>, worlds, resource/shader packs, and cloning.
            </p>
          </div>
        </div>
        <button
          type="button"
          disabled={saving}
          onClick={handleSave}
          className="btn-tactile px-4 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold text-xs inline-flex items-center gap-1.5 disabled:opacity-50"
        >
          <Save className="w-3.5 h-3.5" />
          <span>{saving ? "Saving…" : "Save Settings"}</span>
        </button>
      </div>

      {/* Sub-Tabs */}
      <div className="flex flex-wrap gap-1.5 border-b border-[var(--border)] pb-2">
        {(
          [
            ["general", "General & Loader", Sliders],
            ["jvm", "Java, RAM & Hooks", Cpu],
            ["worlds", `Worlds & Packs (${worlds.length})`, Globe],
            ["clone", "Clone & MultiMC Export", Copy],
          ] as [typeof subTab, string, typeof Sliders][]
        ).map(([id, label, Icon]) => (
          <button
            key={id}
            type="button"
            onClick={() => setSubTab(id)}
            className={`px-3 py-1.5 rounded-[3px] text-xs font-medium inline-flex items-center gap-1.5 border transition-colors ${
              subTab === id
                ? "bg-[var(--accent-soft)] border-[var(--accent-line)] text-[var(--accent)]"
                : "bg-[var(--surface)] border-[var(--border)] text-[var(--muted)] hover:text-[var(--ink)]"
            }`}
          >
            <Icon className="w-3.5 h-3.5" />
            <span>{label}</span>
          </button>
        ))}
      </div>

      {subTab === "general" && (
        <>
          {/* Pack Identity */}
          <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3.5">
            <div className="spec-label">Identity &amp; Metadata</div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="space-y-1">
                <span className="text-[var(--ink-2)] font-medium block">Pack Name</span>
                <input
                  type="text"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-1.5 text-xs text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
                />
              </label>
              <div className="grid grid-cols-2 gap-2">
                <label className="space-y-1">
                  <span className="text-[var(--ink-2)] font-medium block">Version</span>
                  <input
                    type="text"
                    value={version}
                    onChange={(e) => setVersion(e.target.value)}
                    placeholder="0.1.0"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-xs text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </label>
                <label className="space-y-1">
                  <span className="text-[var(--ink-2)] font-medium block">Author</span>
                  <input
                    type="text"
                    value={author}
                    onChange={(e) => setAuthor(e.target.value)}
                    placeholder="Your name"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-xs text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </label>
              </div>
            </div>
            <label className="space-y-1 block">
              <span className="text-[var(--ink-2)] font-medium block">Description</span>
              <textarea
                rows={2}
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="Short summary of your modpack (used in exports and reports)…"
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-2 text-xs text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none resize-y"
              />
            </label>
          </section>

          {/* Runtime & Loader Target */}
          <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3.5">
            <div className="spec-label">Minecraft &amp; Mod Loader</div>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <label className="space-y-1">
                <span className="text-[var(--ink-2)] font-medium block">
                  Minecraft Version
                </span>
                <input
                  type="text"
                  value={mcVersion}
                  onChange={(e) => setMcVersion(e.target.value)}
                  placeholder="1.21.1"
                  className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-xs text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
                />
              </label>
              <label className="space-y-1">
                <span className="text-[var(--ink-2)] font-medium block">Mod Loader</span>
                <select
                  value={loader}
                  onChange={(e) => setLoader(e.target.value as ModLoader)}
                  className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-xs text-[var(--ink)]"
                >
                  <option value="fabric">Fabric</option>
                  <option value="neoforge">NeoForge</option>
                  <option value="forge">Forge</option>
                  <option value="quilt">Quilt</option>
                </select>
              </label>
              <label className="space-y-1">
                <span className="text-[var(--ink-2)] font-medium block">
                  Loader Version (optional)
                </span>
                <input
                  type="text"
                  value={loaderVersion}
                  onChange={(e) => setLoaderVersion(e.target.value)}
                  placeholder="e.g. 0.16.9"
                  className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-xs text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                />
              </label>
            </div>
          </section>

          {/* Workspace Location & Maintenance */}
          <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
            <div className="spec-label">Workspace &amp; Maintenance</div>
            <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-[3px] bg-[var(--bg-well)] border border-[var(--border)]">
              <span className="font-mono text-[11px] text-[var(--muted)] truncate">
                {workspacePath}
              </span>
              <button
                type="button"
                onClick={onRevealFolder}
                className="btn-tactile px-2.5 py-1 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:bg-[var(--surface-hover)] text-[11px] text-[var(--ink-2)] inline-flex items-center gap-1 shrink-0"
              >
                <FolderOpen className="w-3 h-3 text-[var(--accent)]" />
                <span>Open Folder</span>
              </button>
            </div>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={onSyncMods}
                className="btn-tactile px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
              >
                <RefreshCw className="w-3.5 h-3.5 text-[var(--accent)]" />
                <span>Sync mods/ from index.toml</span>
              </button>
              <button
                type="button"
                disabled={busyAction === "packwiz"}
                onClick={async () => {
                  setBusyAction("packwiz");
                  try {
                    const out = await invoke<string>("run_packwiz_sidecar_cmd", {
                      workspacePath,
                      args: ["refresh"],
                    });
                    onNotify("success", out || "packwiz refresh completed.");
                    onSaved();
                  } catch (err) {
                    onNotify("error", `packwiz refresh failed: ${err}`);
                  } finally {
                    setBusyAction(null);
                  }
                }}
                className="btn-tactile px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
              >
                <RefreshCw className="w-3.5 h-3.5 text-emerald-400" />
                <span>{busyAction === "packwiz" ? "Refreshing…" : "Run packwiz refresh"}</span>
              </button>
              <button
                type="button"
                onClick={onPruneOrphans}
                className="btn-tactile px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
              >
                <Trash2 className="w-3.5 h-3.5 text-[var(--danger)]" />
                <span>Prune Orphan Libs</span>
              </button>
              <button
                type="button"
                onClick={onGenerateModlist}
                className="btn-tactile px-3 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
              >
                <FileText className="w-3.5 h-3.5 text-[var(--muted)]" />
                <span>Generate MODLIST.md</span>
              </button>
            </div>
          </section>
        </>
      )}

      {subTab === "jvm" && (
        <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-4">
          <div className="spec-label">Per-Instance Memory, JVM Arguments &amp; Launch Hooks (MultiMC / Prism Compatible)</div>
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
            <label className="space-y-1">
              <span className="text-[var(--ink-2)] font-medium block">Min RAM (MB)</span>
              <input
                type="number"
                step={256}
                min={256}
                value={launchCfg.min_memory_mb}
                onChange={(e) =>
                  setLaunchCfg({
                    ...launchCfg,
                    min_memory_mb: parseInt(e.target.value, 10) || 1024,
                  })
                }
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--ink-2)] font-medium block">Max RAM (MB)</span>
              <input
                type="number"
                step={512}
                min={512}
                value={launchCfg.max_memory_mb}
                onChange={(e) =>
                  setLaunchCfg({
                    ...launchCfg,
                    max_memory_mb: parseInt(e.target.value, 10) || 4096,
                  })
                }
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--ink-2)] font-medium block">Window Width</span>
              <input
                type="number"
                value={launchCfg.window_width}
                onChange={(e) =>
                  setLaunchCfg({
                    ...launchCfg,
                    window_width: parseInt(e.target.value, 10) || 854,
                  })
                }
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--ink-2)] font-medium block">Window Height</span>
              <input
                type="number"
                value={launchCfg.window_height}
                onChange={(e) =>
                  setLaunchCfg({
                    ...launchCfg,
                    window_height: parseInt(e.target.value, 10) || 480,
                  })
                }
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
              />
            </label>
          </div>

          <div className="space-y-1.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[var(--ink-2)] font-medium">Custom JVM Arguments</span>
              <div className="flex flex-wrap gap-1">
                {JVM_PRESETS.map((p) => (
                  <button
                    key={p.label}
                    type="button"
                    onClick={() => setLaunchCfg({ ...launchCfg, jvm_args: p.args })}
                    className="px-2 py-0.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--accent)] text-[10.5px] text-[var(--ink-2)]"
                  >
                    {p.label}
                  </button>
                ))}
              </div>
            </div>
            <input
              type="text"
              value={launchCfg.jvm_args}
              onChange={(e) => setLaunchCfg({ ...launchCfg, jvm_args: e.target.value })}
              placeholder="-XX:+UseZGC -XX:+ZGenerational"
              className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
            />
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <label className="space-y-1">
              <span className="text-[var(--ink-2)] font-medium block">Pre-Launch Command</span>
              <input
                type="text"
                value={launchCfg.pre_launch_command}
                onChange={(e) =>
                  setLaunchCfg({ ...launchCfg, pre_launch_command: e.target.value })
                }
                placeholder='e.g. "$INST_JAVA" -jar packwiz-installer-bootstrap.jar ...'
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--ink-2)] font-medium block">Post-Exit Command</span>
              <input
                type="text"
                value={launchCfg.post_exit_command}
                onChange={(e) =>
                  setLaunchCfg({ ...launchCfg, post_exit_command: e.target.value })
                }
                placeholder="Optional command to run after game closes"
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
              />
            </label>
          </div>

          <label className="inline-flex items-center gap-2 text-xs text-[var(--ink-2)]">
            <input
              type="checkbox"
              checked={launchCfg.start_maximized}
              onChange={(e) =>
                setLaunchCfg({ ...launchCfg, start_maximized: e.target.checked })
              }
            />
            <span>Start Minecraft window maximized</span>
          </label>

          <label className="space-y-1 block">
            <span className="text-[var(--ink-2)] font-medium block">Instance Notes</span>
            <textarea
              rows={3}
              value={launchCfg.notes}
              onChange={(e) => setLaunchCfg({ ...launchCfg, notes: e.target.value })}
              placeholder="Changelog reminders, server IP, test notes (synced to MultiMC instance.cfg)…"
              className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-2 text-xs text-[var(--ink)]"
            />
          </label>
        </section>
      )}

      {subTab === "worlds" && (
        <div className="space-y-4">
          <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
            <div className="flex items-center justify-between">
              <div className="spec-label">World Saves ({worlds.length})</div>
              <button
                type="button"
                onClick={refreshInstanceExtras}
                className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)]"
              >
                ↻ Refresh
              </button>
            </div>
            {worlds.length === 0 ? (
              <p className="text-[11px] text-[var(--faint)]">No worlds found in saves/.</p>
            ) : (
              <div className="divide-y divide-[var(--border)] rounded border border-[var(--border)] bg-[var(--bg-well)]">
                {worlds.map((w) => (
                  <div
                    key={w.folder_name}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setCtxMenu({
                        x: e.clientX,
                        y: e.clientY,
                        items: [
                          {
                            id: "backup-world",
                            label: `Backup "${w.folder_name}" (.zip)`,
                            onClick: () => handleBackupWorld(w.folder_name),
                          },
                          {
                            id: "reveal-world",
                            label: "Reveal World Folder",
                            onClick: () =>
                              invoke("reveal_in_explorer", {
                                path: `${workspacePath}\\saves\\${w.folder_name}`,
                              }).catch(() => {}),
                          },
                          {
                            id: "copy-world",
                            label: "Copy World Name",
                            separatorBefore: true,
                            onClick: () => {
                              navigator.clipboard?.writeText(w.folder_name);
                              onNotify("info", `Copied ${w.folder_name}`);
                            },
                          },
                        ],
                      });
                    }}
                    className="px-3 py-2 flex items-center justify-between gap-3"
                  >
                    <div>
                      <div className="font-medium text-[var(--ink)]">{w.folder_name}</div>
                      <div className="text-[11px] font-mono text-[var(--muted)]">
                        {formatSize(w.size_bytes)}
                      </div>
                    </div>
                    <button
                      type="button"
                      disabled={busyAction === `world:${w.folder_name}`}
                      onClick={() => handleBackupWorld(w.folder_name)}
                      className="px-2.5 py-1 rounded border border-[var(--border-strong)] bg-[var(--surface)] hover:border-[var(--accent)] text-[11px] text-[var(--ink-2)] inline-flex items-center gap-1"
                    >
                      <Archive className="w-3 h-3 text-[var(--accent)]" />
                      <span>
                        {busyAction === `world:${w.folder_name}`
                          ? "Zipping…"
                          : "Backup .zip"}
                      </span>
                    </button>
                  </div>
                ))}
              </div>
            )}
          </section>

          {(
            [
              ["resourcepacks", "Resource Packs", resourcepacks],
              ["shaderpacks", "Shader Packs", shaderpacks],
            ] as ["resourcepacks" | "shaderpacks", string, InstanceAssetInfo[]][]
          ).map(([folder, title, list]) => (
            <section
              key={folder}
              className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-2.5"
            >
              <div className="flex items-center gap-1.5 spec-label">
                <Layers className="w-3.5 h-3.5 text-[var(--accent)]" />
                <span>
                  {title} ({list.length})
                </span>
              </div>
              {list.length === 0 ? (
                <p className="text-[11px] text-[var(--faint)]">
                  No files in {folder}/.
                </p>
              ) : (
                <div className="divide-y divide-[var(--border)] rounded border border-[var(--border)] bg-[var(--bg-well)]">
                  {list.map((item) => (
                    <div
                      key={item.filename}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        setCtxMenu({
                          x: e.clientX,
                          y: e.clientY,
                          items: [
                            {
                              id: "toggle-asset",
                              label: item.enabled
                                ? `Disable ${item.filename}`
                                : `Enable ${item.filename}`,
                              onClick: () =>
                                handleToggleAsset(folder, item.filename, !item.enabled),
                            },
                            {
                              id: "reveal-asset",
                              label: `Open ${folder}/ Folder`,
                              onClick: () =>
                                invoke("reveal_in_explorer", {
                                  path: `${workspacePath}\\${folder}`,
                                }).catch(() => {}),
                            },
                            {
                              id: "copy-asset",
                              label: "Copy Filename",
                              separatorBefore: true,
                              onClick: () => {
                                navigator.clipboard?.writeText(item.filename);
                                onNotify("info", `Copied ${item.filename}`);
                              },
                            },
                          ],
                        });
                      }}
                      className="px-3 py-2 flex items-center justify-between gap-3"
                    >
                      <div className="min-w-0">
                        <div
                          className={`font-mono text-[11px] truncate ${
                            item.enabled
                              ? "text-[var(--ink)]"
                              : "text-[var(--faint)] line-through"
                          }`}
                        >
                          {item.filename}
                        </div>
                        <div className="text-[10px] text-[var(--muted)]">
                          {formatSize(item.size_bytes)}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() =>
                          handleToggleAsset(folder, item.filename, !item.enabled)
                        }
                        className={`px-2.5 py-1 rounded border text-[11px] ${
                          item.enabled
                            ? "border-[var(--border-strong)] text-[var(--ink-2)]"
                            : "border-[var(--accent-line)] text-[var(--accent)]"
                        }`}
                      >
                        {item.enabled ? "Disable" : "Enable"}
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </section>
          ))}
        </div>
      )}

      {subTab === "clone" && (
        <div className="space-y-4">
          <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
            <div className="spec-label">Clone / Copy Instance</div>
            <p className="text-[11px] text-[var(--muted)]">
              Duplicate this workspace into a new folder with selectable components (MultiMC-style Copy Instance).
            </p>
            <label className="block space-y-1">
              <span className="text-[var(--ink-2)] font-medium">New Instance Name</span>
              <input
                type="text"
                value={cloneName}
                onChange={(e) => setCloneName(e.target.value)}
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-xs text-[var(--ink)]"
              />
            </label>
            <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
              {(
                [
                  ["copy_mods", "Mods & .pw.toml"],
                  ["copy_configs", "Configs & Datapacks"],
                  ["copy_kubejs", "KubeJS Scripts"],
                  ["copy_resourcepacks", "Resource Packs"],
                  ["copy_shaderpacks", "Shader Packs"],
                  ["copy_saves", "World Saves"],
                  ["copy_screenshots", "Screenshots"],
                ] as [keyof typeof cloneOpts, string][]
              ).map(([key, label]) => (
                <label key={key} className="inline-flex items-center gap-2 text-xs text-[var(--ink-2)]">
                  <input
                    type="checkbox"
                    checked={cloneOpts[key]}
                    onChange={(e) =>
                      setCloneOpts({ ...cloneOpts, [key]: e.target.checked })
                    }
                  />
                  <span>{label}</span>
                </label>
              ))}
            </div>
            <button
              type="button"
              disabled={busyAction === "clone"}
              onClick={handleCloneInstance}
              className="px-4 py-1.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold text-xs inline-flex items-center gap-1.5"
            >
              <Copy className="w-3.5 h-3.5" />
              <span>{busyAction === "clone" ? "Cloning…" : "Clone Instance to Folder…"}</span>
            </button>
          </section>

          <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
            <div className="spec-label">Export MultiMC / Prism Launcher Instance (.zip)</div>
            <p className="text-[11px] text-[var(--muted)]">
              Generates a drag-and-drop <code className="text-[var(--ink-2)]">.zip</code> containing{" "}
              <code className="text-[var(--ink-2)]">instance.cfg</code>,{" "}
              <code className="text-[var(--ink-2)]">mmc-pack.json</code>, and{" "}
              <code className="text-[var(--ink-2)]">.minecraft/</code>.
            </p>
            <label className="inline-flex items-center gap-2 text-xs text-[var(--ink-2)]">
              <input
                type="checkbox"
                checked={includeSavesInMmc}
                onChange={(e) => setIncludeSavesInMmc(e.target.checked)}
              />
              <span>Include world saves (`saves/`) in archive</span>
            </label>
            <div>
              <button
                type="button"
                disabled={busyAction === "mmc"}
                onClick={handleExportMultiMc}
                className="px-4 py-1.5 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] hover:bg-[var(--accent)] hover:text-[var(--accent-ink)] text-[var(--accent)] font-semibold text-xs inline-flex items-center gap-1.5"
              >
                <Archive className="w-3.5 h-3.5" />
                <span>{busyAction === "mmc" ? "Exporting…" : "Export MultiMC / Prism .zip"}</span>
              </button>
            </div>
          </section>
        </div>
      )}
      <ContextMenu menu={ctxMenu} onClose={() => setCtxMenu(null)} />
    </div>
  );
});

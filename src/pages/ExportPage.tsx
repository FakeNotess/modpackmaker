import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  FileText,
  Package,
  RefreshCw,
  Save,
  Server,
  Upload,
} from "lucide-react";
import { MigrationAssistant } from "../components/MigrationAssistant";
import type { ModLoader, Side, WorkspaceSnapshot } from "../types";

interface ExportPageProps {
  workspace: WorkspaceSnapshot;
  onRefreshWorkspace: () => Promise<void>;
  onOpenNewWorkspace: (path: string, name: string) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
  onBusy: (msg: string | null) => void;
}

export function ExportPage({
  workspace,
  onRefreshWorkspace,
  onOpenNewWorkspace,
  onNotify,
  onBusy,
}: ExportPageProps) {
  const manifest = workspace.manifest!;

  const [name, setName] = useState(manifest.name);
  const [version, setVersion] = useState(manifest.version);
  const [author, setAuthor] = useState(manifest.author);
  const [mcVersion, setMcVersion] = useState(manifest.mc_version);
  const [loader, setLoader] = useState<ModLoader>(manifest.loader);
  const [exportSide, setExportSide] = useState<Side>("both");
  const [packwizBusy, setPackwizBusy] = useState(false);

  useEffect(() => {
    setName(manifest.name);
    setVersion(manifest.version);
    setAuthor(manifest.author);
    setMcVersion(manifest.mc_version);
    setLoader(manifest.loader);
  }, [
    manifest.name,
    manifest.version,
    manifest.author,
    manifest.mc_version,
    manifest.loader,
  ]);

  async function handleSaveManifest() {
    onBusy("Saving pack.toml…");
    try {
      await invoke("update_pack_manifest_cmd", {
        path: workspace.path,
        name: name.trim() || manifest.name,
        version: version.trim() || manifest.version,
        author: author.trim(),
        mcVersion: mcVersion.trim() || manifest.mc_version,
        loader,
      });
      await onRefreshWorkspace();
      onNotify("success", "Saved pack.toml metadata.");
    } catch (err) {
      onNotify("error", `Failed to save pack.toml: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handlePackwizRefresh() {
    setPackwizBusy(true);
    try {
      const out = await invoke<string>("run_packwiz_sidecar_cmd", {
        workspacePath: workspace.path,
        args: ["refresh"],
      });
      await onRefreshWorkspace();
      onNotify("success", out.trim() || "packwiz refresh completed.");
    } catch (err) {
      onNotify("error", `packwiz refresh failed: ${err}`);
    } finally {
      setPackwizBusy(false);
    }
  }

  async function handleExportMrpack() {
    const outPath = await save({
      title: "Export Modrinth .mrpack",
      defaultPath: `${manifest.name}-${manifest.version}.mrpack`,
      filters: [{ name: "Modrinth Modpack", extensions: ["mrpack"] }],
    });
    if (!outPath) return;
    onBusy("Exporting .mrpack…");
    try {
      const res = await invoke<{
        output_path: string;
        included_mods: number;
        included_overrides: number;
      }>("export_mrpack_cmd", {
        path: workspace.path,
        outputPath: outPath,
        side: exportSide,
      });
      onNotify(
        "success",
        `Exported ${res.output_path} (${res.included_mods} mods, ${res.included_overrides} overrides).`
      );
    } catch (err) {
      onNotify("error", `Modrinth export failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleExportCurseForge() {
    const outPath = await save({
      title: "Export CurseForge .zip",
      defaultPath: `${manifest.name}-${manifest.version}-curseforge.zip`,
      filters: [{ name: "CurseForge Modpack", extensions: ["zip"] }],
    });
    if (!outPath) return;
    onBusy("Exporting CurseForge .zip…");
    try {
      const res = await invoke<{
        output_path: string;
        included_mods: number;
        included_overrides: number;
      }>("export_curseforge_zip_cmd", {
        path: workspace.path,
        outputPath: outPath,
        side: exportSide,
      });
      onNotify(
        "success",
        `Exported ${res.output_path} (${res.included_mods} mods, ${res.included_overrides} overrides).`
      );
    } catch (err) {
      onNotify("error", `CurseForge export failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleExportServerPack() {
    const targetDir = await open({
      directory: true,
      multiple: false,
      title: "Select Output Folder for Dedicated Server Pack",
    });
    if (typeof targetDir !== "string" || !targetDir.trim()) return;
    onBusy("Building Dedicated Server Pack…");
    try {
      const res = await invoke<{
        output_path: string;
        included_mods: number;
        included_overrides: number;
      }>("export_server_pack_cmd", {
        path: workspace.path,
        outputDir: targetDir,
      });
      onNotify(
        "success",
        `Exported server pack to ${res.output_path} (${res.included_mods} server mods).`
      );
    } catch (err) {
      onNotify("error", `Server pack export failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleGenerateModlist() {
    try {
      const out = await invoke<string>("generate_modlist_cmd", {
        path: workspace.path,
      });
      onNotify("success", `Generated ${out}`);
    } catch (err) {
      onNotify("error", `MODLIST.md failed: ${err}`);
    }
  }

  async function handleGenerateLatestChangelog() {
    const latest = workspace.snapshots[0];
    if (!latest) {
      onNotify("info", "Create a snapshot first to generate a changelog.");
      return;
    }
    try {
      const out = await invoke<string>("generate_changelog_cmd", {
        path: workspace.path,
        snapshotId: latest.id,
      });
      onNotify("success", `Generated ${out}`);
    } catch (err) {
      onNotify("error", `CHANGELOG.md failed: ${err}`);
    }
  }

  return (
    <div className="flex-1 overflow-auto p-5">
      <div className="max-w-5xl mx-auto space-y-6 text-xs">
        {/* Pack Metadata & Packwiz Maintenance */}
        <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-sm font-semibold text-[var(--ink)]">
                Pack Metadata (<code>pack.toml</code>)
              </h2>
              <p className="text-[11px] text-[var(--muted)]">
                Authoring details used in exports, modlists, and packwiz index.
              </p>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={packwizBusy}
                onClick={() => void handlePackwizRefresh()}
                className="px-2.5 py-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1.5 disabled:opacity-50"
              >
                <RefreshCw
                  className={`w-3.5 h-3.5 ${packwizBusy ? "animate-spin" : ""}`}
                />
                <span>packwiz refresh</span>
              </button>
              <button
                type="button"
                onClick={() => void handleSaveManifest()}
                className="px-3 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1.5"
              >
                <Save className="w-3.5 h-3.5" />
                <span>Save pack.toml</span>
              </button>
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-2.5">
            <label className="space-y-1 lg:col-span-2">
              <span className="text-[var(--muted)]">Name</span>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--muted)]">Version</span>
              <input
                type="text"
                value={version}
                onChange={(e) => setVersion(e.target.value)}
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--muted)]">MC Version</span>
              <input
                type="text"
                value={mcVersion}
                onChange={(e) => setMcVersion(e.target.value)}
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[var(--muted)]">Loader</span>
              <select
                value={loader}
                onChange={(e) => setLoader(e.target.value as ModLoader)}
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              >
                <option value="fabric">Fabric</option>
                <option value="neoforge">NeoForge</option>
                <option value="forge">Forge</option>
                <option value="quilt">Quilt</option>
              </select>
            </label>
            <label className="space-y-1 sm:col-span-2 lg:col-span-5">
              <span className="text-[var(--muted)]">Author</span>
              <input
                type="text"
                value={author}
                onChange={(e) => setAuthor(e.target.value)}
                placeholder="Your name or team"
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              />
            </label>
          </div>
        </section>

        {/* Export & Publishing */}
        <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-sm font-semibold text-[var(--ink)] flex items-center gap-1.5">
                <Upload className="w-4 h-4 text-[var(--accent)]" />
                <span>Export &amp; Docs</span>
              </h2>
              <p className="text-[11px] text-[var(--muted)]">
                Side-aware packaging for Modrinth, CurseForge, and dedicated
                servers.
              </p>
            </div>
            <label className="flex items-center gap-2">
              <span className="text-[var(--muted)]">Archive Side:</span>
              <select
                value={exportSide}
                onChange={(e) => setExportSide(e.target.value as Side)}
                className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[var(--ink)]"
              >
                <option value="both">Both (Full Pack)</option>
                <option value="client">Client Only</option>
                <option value="server">Server Only</option>
              </select>
            </label>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            <button
              type="button"
              onClick={() => void handleExportMrpack()}
              className="p-3.5 rounded-[4px] border border-[var(--accent-line)] bg-[var(--accent-soft)] hover:bg-[var(--accent)] hover:text-[var(--accent-ink)] text-left space-y-1 transition-colors"
            >
              <div className="font-semibold flex items-center gap-1.5">
                <Package className="w-4 h-4" />
                <span>Export Modrinth (.mrpack)</span>
              </div>
              <p className="text-[11px] opacity-80">
                Includes Modrinth index + overrides + cross-platform JARs.
              </p>
            </button>

            <button
              type="button"
              onClick={() => void handleExportCurseForge()}
              className="p-3.5 rounded-[4px] border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--accent-line)] text-left space-y-1 transition-colors"
            >
              <div className="font-semibold text-[var(--ink)] flex items-center gap-1.5">
                <Package className="w-4 h-4 text-[var(--accent)]" />
                <span>Export CurseForge (.zip)</span>
              </div>
              <p className="text-[11px] text-[var(--muted)]">
                CurseForge manifest.json + overrides bundle.
              </p>
            </button>

            <button
              type="button"
              onClick={() => void handleExportServerPack()}
              className="p-3.5 rounded-[4px] border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--accent-line)] text-left space-y-1 transition-colors"
            >
              <div className="font-semibold text-[var(--ink)] flex items-center gap-1.5">
                <Server className="w-4 h-4 text-[var(--accent)]" />
                <span>Export Server Pack</span>
              </div>
              <p className="text-[11px] text-[var(--muted)]">
                Excludes client-only mods; copies server configs &amp; scripts.
              </p>
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2 pt-2 border-t border-[var(--border)]">
            <button
              type="button"
              onClick={() => void handleGenerateModlist()}
              className="px-3 py-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
            >
              <FileText className="w-3.5 h-3.5 text-[var(--accent)]" />
              <span>Generate MODLIST.md</span>
            </button>
            <button
              type="button"
              onClick={() => void handleGenerateLatestChangelog()}
              className="px-3 py-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
            >
              <FileText className="w-3.5 h-3.5 text-[var(--accent)]" />
              <span>Generate CHANGELOG.md (vs latest snapshot)</span>
            </button>
          </div>
        </section>

        {/* Cross-Version & Cross-Loader Migration */}
        <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] overflow-hidden">
          <MigrationAssistant
            workspacePath={workspace.path}
            currentName={manifest.name}
            currentMc={manifest.mc_version}
            currentLoader={manifest.loader}
            onOpenNewWorkspace={onOpenNewWorkspace}
            onNotify={onNotify}
          />
        </section>
      </div>
    </div>
  );
}

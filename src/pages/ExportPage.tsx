import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  CheckCircle2,
  FileText,
  Package,
  RefreshCw,
  Save,
  Server,
  ShieldCheck,
  Upload,
} from "lucide-react";
import { MigrationAssistant } from "../components/MigrationAssistant";
import { QuestI18nPanel } from "../components/QuestI18nPanel";
import type {
  ModLoader,
  PublishComplianceReport,
  Side,
  WorkspaceSnapshot,
} from "../types";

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
  const [description, setDescription] = useState(manifest.description ?? "");
  const [mcVersion, setMcVersion] = useState(manifest.mc_version);
  const [loader, setLoader] = useState<ModLoader>(manifest.loader);
  const [exportSide, setExportSide] = useState<Side>("both");
  const [packwizBusy, setPackwizBusy] = useState(false);

  // Pre-Publish License & Modrinth Compliance Linter
  const [lintFormat, setLintFormat] = useState<"mrpack" | "curseforge" | "server">(
    "mrpack"
  );
  const [compliance, setCompliance] = useState<PublishComplianceReport | null>(
    null
  );
  const [overrideBlock, setOverrideBlock] = useState(false);
  const [linting, setLinting] = useState(false);

  useEffect(() => {
    setName(manifest.name);
    setVersion(manifest.version);
    setAuthor(manifest.author);
    setDescription(manifest.description ?? "");
    setMcVersion(manifest.mc_version);
    setLoader(manifest.loader);
  }, [
    manifest.name,
    manifest.version,
    manifest.author,
    manifest.description,
    manifest.mc_version,
    manifest.loader,
  ]);

  async function runComplianceLint(target: "mrpack" | "curseforge" | "server" = lintFormat) {
    setLinting(true);
    try {
      const report = await invoke<PublishComplianceReport>(
        "lint_publish_compliance_cmd",
        {
          path: workspace.path,
          targetFormat: target,
        }
      );
      setCompliance(report);
      return report;
    } catch (err) {
      onNotify("error", `Compliance check failed: ${err}`);
      return null;
    } finally {
      setLinting(false);
    }
  }

  useEffect(() => {
    void runComplianceLint(lintFormat);
    setOverrideBlock(false);
  }, [workspace.path, lintFormat, manifest.mods.length]);

  async function handleSaveManifest() {
    onBusy("Saving pack.toml…");
    try {
      await invoke("update_pack_manifest_cmd", {
        path: workspace.path,
        name: name.trim() || manifest.name,
        version: version.trim() || manifest.version,
        author: author.trim(),
        description: description.trim(),
        mcVersion: mcVersion.trim() || manifest.mc_version,
        loader,
        loaderVersion: manifest.loader_version ?? null,
      });
      await onRefreshWorkspace();
      onNotify("success", "Saved pack.toml metadata.");
      void runComplianceLint(lintFormat);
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
    const report = await runComplianceLint("mrpack");
    if (report && report.blocking_errors > 0 && !overrideBlock) {
      onNotify(
        "error",
        `Export blocked by ${report.blocking_errors} license compliance error(s). Review checklist or check Override.`
      );
      return;
    }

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
        mod_count: number;
        override_files: number;
      }>("export_mrpack_cmd", {
        path: workspace.path,
        outputPath: outPath,
        side: exportSide,
      });
      onNotify(
        "success",
        `Exported ${res.output_path} (${res.mod_count} mods, ${res.override_files} overrides).`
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
        mod_count: number;
        override_files: number;
      }>("export_curseforge_zip_cmd", {
        path: workspace.path,
        outputPath: outPath,
        side: exportSide,
      });
      onNotify(
        "success",
        `Exported ${res.output_path} (${res.mod_count} mods, ${res.override_files} overrides).`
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
        mod_count: number;
        override_files: number;
      }>("export_server_pack_cmd", {
        path: workspace.path,
        outputDir: targetDir,
      });
      onNotify(
        "success",
        `Exported server pack to ${res.output_path} (${res.mod_count} server mods).`
      );
    } catch (err) {
      onNotify("error", `Server pack export failed: ${err}`);
    } finally {
      onBusy(null);
    }
  }

  async function handleGenerateModlist() {
    try {
      await invoke<string>("generate_modlist_cmd", {
        path: workspace.path,
      });
      onNotify("success", "Generated MODLIST.md");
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
      await invoke<string>("generate_changelog_cmd", {
        path: workspace.path,
        snapshotId: latest.id,
      });
      onNotify("success", "Generated CHANGELOG.md");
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
            <label className="space-y-1 sm:col-span-2">
              <span className="text-[var(--muted)]">Author</span>
              <input
                type="text"
                value={author}
                onChange={(e) => setAuthor(e.target.value)}
                placeholder="Your name or team"
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              />
            </label>
            <label className="space-y-1 sm:col-span-2 lg:col-span-3">
              <span className="text-[var(--muted)]">Description</span>
              <input
                type="text"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="Short summary for Modrinth / CurseForge listings"
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              />
            </label>
          </div>
        </section>

        {/* Pre-Publish License & Modrinth Compliance Linter */}
        <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <ShieldCheck className="w-4 h-4 text-[var(--accent)]" />
              <div>
                <h2 className="text-sm font-semibold text-[var(--ink)]">
                  Pre-Publish License &amp; Modrinth Compliance Linter
                </h2>
                <p className="text-[11px] text-[var(--muted)]">
                  Checks ARR override redistribution, hashes, client-only leaks,
                  and Modrinth Markdown rules.
                </p>
              </div>
            </div>
            <div className="flex items-center gap-2">
              <select
                aria-label="Compliance target format"
                value={lintFormat}
                onChange={(e) =>
                  setLintFormat(
                    e.target.value as "mrpack" | "curseforge" | "server"
                  )
                }
                className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px]"
              >
                <option value="mrpack">Modrinth (.mrpack)</option>
                <option value="curseforge">CurseForge (.zip)</option>
                <option value="server">Dedicated Server Pack</option>
              </select>
              <button
                type="button"
                disabled={linting}
                onClick={() => void runComplianceLint(lintFormat)}
                className="px-2.5 py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[11px] inline-flex items-center gap-1"
              >
                <RefreshCw className={`w-3 h-3 ${linting ? "animate-spin" : ""}`} />
                <span>Re-check</span>
              </button>
            </div>
          </div>

          {compliance && (
            <div className="space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 rounded bg-[var(--bg-well)] border border-[var(--border)]">
                <div className="flex items-center gap-2">
                  {compliance.blocking_errors > 0 ? (
                    <AlertTriangle className="w-4 h-4 text-rose-400" />
                  ) : (
                    <CheckCircle2 className="w-4 h-4 text-emerald-400" />
                  )}
                  <span className="font-semibold text-[var(--ink)]">
                    {compliance.blocking_errors} blocking error(s) •{" "}
                    {compliance.warnings} warning(s)
                  </span>
                </div>
                {compliance.blocking_errors > 0 && (
                  <label className="flex items-center gap-1.5 text-[11px] text-rose-400 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={overrideBlock}
                      onChange={(e) => setOverrideBlock(e.target.checked)}
                      className="accent-rose-500"
                    />
                    <span>Override compliance block for local test export</span>
                  </label>
                )}
              </div>

              {compliance.issues.length > 0 && (
                <div className="max-h-52 overflow-auto space-y-1.5">
                  {compliance.issues.map((issue, i) => (
                    <div
                      key={i}
                      className="p-2.5 rounded border border-[var(--border)] bg-[var(--bg-well)] space-y-0.5"
                    >
                      <div className="flex items-center gap-2">
                        <span
                          className={`px-1.5 py-0.2 rounded text-[10px] uppercase font-bold ${
                            issue.severity === "error"
                              ? "bg-rose-500/20 text-rose-400"
                              : issue.severity === "warning"
                                ? "bg-amber-500/20 text-amber-300"
                                : "bg-sky-500/15 text-sky-400"
                          }`}
                        >
                          {issue.severity}
                        </span>
                        <span className="font-mono text-[10px] text-[var(--faint)]">
                          [{issue.category}]
                        </span>
                        {issue.file_path && (
                          <span className="font-mono text-[10px] text-[var(--muted)]">
                            {issue.file_path}
                          </span>
                        )}
                      </div>
                      <div className="text-[var(--ink-2)]">{issue.message}</div>
                      {issue.suggestion && (
                        <div className="text-[11px] text-[var(--muted)]">
                          {issue.suggestion}
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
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

        {/* FTB Quests i18n Extractor & Translation Coverage Matrix */}
        <QuestI18nPanel workspacePath={workspace.path} onNotify={onNotify} />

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

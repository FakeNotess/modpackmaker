import { memo, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FileText, FolderOpen, RefreshCw, Save, Sliders, Trash2 } from "lucide-react";

type ModLoader = "fabric" | "neoforge" | "forge" | "quilt";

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
  const [name, setName] = useState(manifest.name);
  const [version, setVersion] = useState(manifest.version);
  const [author, setAuthor] = useState(manifest.author);
  const [description, setDescription] = useState(manifest.description ?? "");
  const [mcVersion, setMcVersion] = useState(manifest.mc_version);
  const [loader, setLoader] = useState<ModLoader>(manifest.loader);
  const [loaderVersion, setLoaderVersion] = useState(manifest.loader_version ?? "");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setName(manifest.name);
    setVersion(manifest.version);
    setAuthor(manifest.author);
    setDescription(manifest.description ?? "");
    setMcVersion(manifest.mc_version);
    setLoader(manifest.loader);
    setLoaderVersion(manifest.loader_version ?? "");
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
      onNotify("success", "Saved modpack settings to pack.toml");
      onSaved();
    } catch (err) {
      onNotify("error", `Failed to save pack.toml: ${err}`);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="max-w-3xl mx-auto space-y-5 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-3 pb-3 border-b border-[var(--border)]">
        <div className="flex items-center gap-2.5">
          <Sliders className="w-4 h-4 text-[var(--accent)]" />
          <div>
            <h2 className="font-display text-base font-semibold text-[var(--ink)]">
              Modpack Settings
            </h2>
            <p className="text-[11px] text-[var(--muted)]">
              Configure metadata, target Minecraft version, and loader stored in{" "}
              <code className="text-[var(--ink-2)]">pack.toml</code>.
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
          <span>{saving ? "Saving…" : "Save Pack Settings"}</span>
        </button>
      </div>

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
        <p className="text-[11px] text-[var(--muted)]">
          To upgrade mods and configs to a different Minecraft version or loader
          automatically, use the{" "}
          <strong className="text-[var(--ink-2)]">Migration Assistant</strong> in
          Export &amp; Tools.
        </p>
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
    </div>
  );
});

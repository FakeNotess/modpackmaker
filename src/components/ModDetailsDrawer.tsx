import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download, ExternalLink, X } from "lucide-react";

interface ProjectInfo {
  id: string;
  slug: string;
  name: string;
  summary: string;
  platform: string;
  downloads: number;
  icon_url: string | null;
  url: string;
}

interface ProjectVersion {
  id: string;
  version_number: string;
  name: string;
  mc_versions: string[];
  loaders: string[];
  published: string;
}

interface ModDetailsDrawerProps {
  project: ProjectInfo | null;
  mcVersion: string;
  loader: string;
  dependsOn?: string[];
  requiredBy?: string[];
  onClose: () => void;
  onInstallVersion: (slug: string, versionNumber: string | null) => void;
}

export function ModDetailsDrawer({
  project,
  mcVersion,
  loader,
  dependsOn = [],
  requiredBy = [],
  onClose,
  onInstallVersion,
}: ModDetailsDrawerProps) {
  const [versions, setVersions] = useState<ProjectVersion[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!project || project.platform !== "modrinth") {
      setVersions([]);
      return;
    }
    setLoading(true);
    invoke<ProjectVersion[]>("get_mod_versions_cmd", {
      modId: project.id,
      mcVersion,
      loader,
    })
      .then(setVersions)
      .catch(() => setVersions([]))
      .finally(() => setLoading(false));
  }, [project, mcVersion, loader]);

  if (!project) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`${project.name} details`}
      onClick={onClose}
      className="fixed inset-0 z-50 bg-black/50 flex justify-end"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md h-full bg-[var(--surface)] border-l border-[var(--border)] shadow-2xl flex flex-col"
      >
        <div className="p-4 border-b border-[var(--border)] flex items-start justify-between gap-3">
          <div className="flex items-start gap-3 min-w-0">
            {project.icon_url ? (
              <img
                src={project.icon_url}
                alt=""
                className="w-12 h-12 rounded-[4px] object-cover bg-[var(--surface)] shrink-0"
              />
            ) : (
              <div className="w-12 h-12 rounded-[4px] bg-[var(--surface-2)] flex items-center justify-center font-bold text-[var(--muted)] shrink-0">
                {project.name.slice(0, 1).toUpperCase()}
              </div>
            )}
            <div className="min-w-0">
              <h3 className="font-semibold text-sm text-[var(--ink)] truncate">
                {project.name}
              </h3>
              <div className="flex items-center gap-2 mt-1 text-[11px] text-[var(--muted)]">
                <span className="px-1.5 py-0.5 rounded bg-[var(--surface-2)] uppercase text-[10px]">
                  {project.platform}
                </span>
                <button
                  type="button"
                  onClick={() => {
                    void invoke("open_external_url_cmd", { url: project.url });
                  }}
                  className="inline-flex items-center gap-1 text-[var(--accent)] hover:underline"
                >
                  <span>Project Page</span>
                  <ExternalLink className="w-3 h-3" />
                </button>
              </div>
            </div>
          </div>
          <button
            type="button"
            aria-label="Close details"
            onClick={onClose}
            className="text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 border-b border-[var(--border)] text-xs text-[var(--ink-2)] leading-relaxed space-y-2.5">
          {project.summary && <p>{project.summary}</p>}
          {(dependsOn.length > 0 || requiredBy.length > 0) && (
            <div className="grid grid-cols-1 gap-2 pt-1 border-t border-[var(--border)]/60">
              <div>
                <div className="text-[10px] uppercase tracking-wider text-[var(--faint)] mb-1">
                  Depends on ({dependsOn.length})
                </div>
                {dependsOn.length === 0 ? (
                  <span className="text-[11px] text-[var(--faint)]">None</span>
                ) : (
                  <div className="flex flex-wrap gap-1">
                    {dependsOn.map((dep) => (
                      <span
                        key={dep}
                        className="px-1.5 py-0.5 rounded bg-[var(--surface-2)] border border-[var(--border)] font-mono text-[10px] text-[var(--ink-2)]"
                      >
                        {dep}
                      </span>
                    ))}
                  </div>
                )}
              </div>
              <div>
                <div className="text-[10px] uppercase tracking-wider text-[var(--faint)] mb-1">
                  Required by ({requiredBy.length})
                </div>
                {requiredBy.length === 0 ? (
                  <span className="text-[11px] text-[var(--faint)]">Root mod (no dependents)</span>
                ) : (
                  <div className="flex flex-wrap gap-1">
                    {requiredBy.map((req) => (
                      <span
                        key={req}
                        className="px-1.5 py-0.5 rounded bg-[var(--accent-soft)] border border-[var(--accent-line)] font-mono text-[10px] text-[var(--accent)]"
                      >
                        {req}
                      </span>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>

        <div className="flex-1 overflow-auto p-4 space-y-2">
          <div className="flex items-center justify-between text-xs">
            <span className="font-semibold text-[var(--ink-2)]">
              Compatible Versions ({mcVersion} • {loader})
            </span>
            <button
              type="button"
              onClick={() => {
                onInstallVersion(project.slug, null);
                onClose();
              }}
              className="px-2.5 py-1 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold font-medium text-[11px]"
            >
              Install Latest
            </button>
          </div>

          {loading ? (
            <p className="text-xs text-[var(--faint)] py-4">Loading versions…</p>
          ) : versions.length === 0 ? (
            <p className="text-xs text-[var(--faint)] py-4">
              {project.platform === "modrinth"
                ? "No compatible versions found for this MC version & loader."
                : "Version picker currently supports Modrinth projects; use Install Latest above."}
            </p>
          ) : (
            <div className="space-y-1.5">
              {versions.slice(0, 20).map((v) => (
                <div
                  key={v.id}
                  className="p-2.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between gap-2 text-xs"
                >
                  <div className="min-w-0">
                    <div className="font-mono font-medium text-[var(--ink)] truncate">
                      {v.version_number}
                    </div>
                    <div className="text-[10px] text-[var(--faint)] truncate">
                      {v.name} • {v.published.slice(0, 10)}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      onInstallVersion(project.slug, v.version_number);
                      onClose();
                    }}
                    className="shrink-0 px-2.5 py-1 rounded border border-[var(--accent)]/35 bg-[var(--accent-soft)] hover:bg-[var(--accent-soft)] text-[var(--accent)] inline-flex items-center gap-1 text-[11px]"
                  >
                    <Download className="w-3 h-3" />
                    <span>Pin &amp; Install</span>
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

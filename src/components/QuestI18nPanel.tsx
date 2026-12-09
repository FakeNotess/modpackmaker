import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { Download, Languages, RefreshCw, Wand2 } from "lucide-react";

interface ExtractedQuestString {
  file_path: string;
  key: string;
  original: string;
}

interface LocaleCoverageEntry {
  locale: string;
  file_path: string;
  translated_count: number;
  total_keys: number;
  missing_count: number;
  coverage_pct: number;
  missing_keys: string[];
}

interface QuestI18nPreview {
  has_ftb_quests: boolean;
  target_lang_path: string;
  use_native_snbt: boolean;
  files_scanned: number;
  total_extractable: number;
  samples: ExtractedQuestString[];
  coverage: LocaleCoverageEntry[];
}

interface QuestI18nExtractResult {
  files_updated: number;
  keys_extracted: number;
  lang_file_written: string;
  coverage: LocaleCoverageEntry[];
}

interface QuestI18nPanelProps {
  workspacePath: string;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function QuestI18nPanel({
  workspacePath,
  onNotify,
}: QuestI18nPanelProps) {
  const [preview, setPreview] = useState<QuestI18nPreview | null>(null);
  const [busy, setBusy] = useState(false);

  async function refreshPreview() {
    try {
      const p = await invoke<QuestI18nPreview>("preview_quests_i18n_cmd", {
        path: workspacePath,
      });
      setPreview(p);
    } catch {
      setPreview(null);
    }
  }

  useEffect(() => {
    void refreshPreview();
  }, [workspacePath]);

  async function handleExtract() {
    setBusy(true);
    try {
      const res = await invoke<QuestI18nExtractResult>(
        "extract_quests_i18n_cmd",
        {
          path: workspacePath,
          skipSnapshot: false,
        }
      );
      onNotify(
        "success",
        `Extracted ${res.keys_extracted} string(s) across ${res.files_updated} file(s) → ${res.lang_file_written} (snapshot saved).`
      );
      await refreshPreview();
    } catch (err) {
      onNotify("error", `FTB Quests i18n extract failed: ${err}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleExportMissing(locale: string) {
    try {
      const outPath = await save({
        title: `Export Missing Translation Keys for ${locale}`,
        defaultPath: `missing_${locale}.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!outPath) return;
      await invoke<string>("export_missing_locale_json_cmd", {
        path: workspacePath,
        locale,
        outputPath: outPath,
      });
      onNotify("success", `Exported missing keys JSON for ${locale} → ${outPath}`);
    } catch (err) {
      onNotify("error", `Export missing keys failed: ${err}`);
    }
  }

  return (
    <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3 text-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Languages className="w-4 h-4 text-[var(--accent)]" />
          <div>
            <h2 className="text-sm font-semibold text-[var(--ink)]">
              FTB Quests Localization (<code>i18n</code>) Extractor
            </h2>
            <p className="text-[11px] text-[var(--muted)]">
              Extracts hardcoded <code>title</code>, <code>subtitle</code>, and{" "}
              <code>description</code> strings from{" "}
              <code>config/ftbquests/quests/**/*.snbt</code> into lang files.
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void refreshPreview()}
            className="px-2.5 py-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1"
          >
            <RefreshCw className="w-3 h-3" />
            <span>Scan</span>
          </button>
          <button
            type="button"
            disabled={busy || !preview || preview.total_extractable === 0}
            onClick={() => void handleExtract()}
            className="px-3 py-1.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1.5 disabled:opacity-40"
          >
            <Wand2 className="w-3.5 h-3.5" />
            <span>
              {busy
                ? "Extracting…"
                : `1-Click Extract (${preview?.total_extractable ?? 0})`}
            </span>
          </button>
        </div>
      </div>

      {!preview || !preview.has_ftb_quests ? (
        <p className="text-[var(--faint)]">
          No <code>config/ftbquests/quests/</code> directory found in this pack.
        </p>
      ) : (
        <div className="space-y-3">
          <div className="px-3 py-2 rounded bg-[var(--bg-well)] border border-[var(--border)] flex flex-wrap items-center justify-between gap-2 font-mono text-[11px]">
            <span>
              Scanned {preview.files_scanned} .snbt file(s) •{" "}
              <strong className="text-[var(--accent)]">
                {preview.total_extractable}
              </strong>{" "}
              hardcoded string(s) ready to extract
            </span>
            <span className="text-[var(--muted)]">
              Target: {preview.target_lang_path}
            </span>
          </div>

          {/* Dry-run sample mappings */}
          {preview.samples.length > 0 && (
            <div className="max-h-40 overflow-auto space-y-1 font-mono text-[11px]">
              {preview.samples.slice(0, 12).map((s) => (
                <div
                  key={s.key}
                  className="px-2.5 py-1 rounded bg-[var(--bg-well)] border border-[var(--border)]/60 flex items-center justify-between gap-3"
                >
                  <span className="text-[var(--accent)] truncate">{s.key}</span>
                  <span className="text-[var(--ink-2)] truncate max-w-md">
                    &ldquo;{s.original}&rdquo;
                  </span>
                </div>
              ))}
            </div>
          )}

          {/* Translation Coverage Matrix */}
          {preview.coverage.length > 0 && (
            <div className="space-y-1.5">
              <div className="text-[11px] font-semibold text-[var(--muted)] uppercase tracking-wider">
                Translation Coverage Matrix
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
                {preview.coverage.map((c) => (
                  <div
                    key={c.locale}
                    className="p-2.5 rounded border border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between gap-2"
                  >
                    <div className="min-w-0">
                      <div className="font-mono font-semibold text-[var(--ink)]">
                        {c.locale}{" "}
                        <span className="text-[var(--accent)]">
                          {c.coverage_pct}%
                        </span>
                      </div>
                      <div className="text-[10px] text-[var(--faint)]">
                        {c.translated_count}/{c.total_keys} translated •{" "}
                        {c.missing_count} missing
                      </div>
                    </div>
                    {c.missing_count > 0 && (
                      <button
                        type="button"
                        onClick={() => void handleExportMissing(c.locale)}
                        title="Export Missing Keys JSON for community translators"
                        className="px-2 py-1 rounded border border-[var(--border-strong)] bg-[var(--surface)] hover:bg-[var(--surface-2)] text-[10px] inline-flex items-center gap-1 shrink-0"
                      >
                        <Download className="w-3 h-3" />
                        <span>Missing JSON</span>
                      </button>
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}

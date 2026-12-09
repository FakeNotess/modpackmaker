import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ExternalLink } from "lucide-react";

export interface ExternalEditor {
  id: string;
  label: string;
}

interface ConfigFileInfo {
  relative_path: string;
  name: string;
  format: string;
}

type ConfigValue =
  | { type: "bool"; value: boolean }
  | { type: "int"; value: number }
  | { type: "float"; value: number }
  | { type: "string"; value: string }
  | { type: "list"; value: string[] };

interface ConfigConstraints {
  min?: number | null;
  max?: number | null;
  allowed_values?: string[];
}

interface ConfigEntry {
  path: string;
  section: string;
  key: string;
  value: ConfigValue;
  comment: string | null;
  constraints?: ConfigConstraints | null;
}

interface ParsedConfig {
  relative_path: string;
  format: string;
  entries: ConfigEntry[];
  raw_content: string;
}

interface ConfigEditorProps {
  workspacePath: string;
  editors: ExternalEditor[];
  initialFile?: string | null;
  onStatus: (msg: string) => void;
}

export function ConfigEditor({
  workspacePath,
  editors,
  initialFile,
  onStatus,
}: ConfigEditorProps) {
  const [files, setFiles] = useState<ConfigFileInfo[]>([]);
  const [fileQuery, setFileQuery] = useState("");
  const [selectedPath, setSelectedPath] = useState<string | null>(null);

  const [parsed, setParsed] = useState<ParsedConfig | null>(null);
  const [entries, setEntries] = useState<ConfigEntry[]>([]);
  const [rawText, setRawText] = useState("");
  const [editorView, setEditorView] = useState<"visual" | "raw">("visual");
  const [dirty, setDirty] = useState(false);

  const [itemQuery, setItemQuery] = useState("");
  const [newListItems, setNewListItems] = useState<Record<string, string>>({});

  async function refreshFiles() {
    try {
      const list = await invoke<ConfigFileInfo[]>("list_config_files_cmd", {
        path: workspacePath,
      });
      setFiles(list);
    } catch (err) {
      onStatus(`Failed to list configs: ${err}`);
    }
  }

  useEffect(() => {
    refreshFiles();
    setSelectedPath(null);
    setParsed(null);
    setEntries([]);
    setDirty(false);
  }, [workspacePath]);

  useEffect(() => {
    if (initialFile && initialFile !== selectedPath) {
      void openConfig(initialFile);
    }
  }, [initialFile]);

  async function openConfig(relPath: string) {
    try {
      const res = await invoke<ParsedConfig>("parse_config_file_cmd", {
        path: workspacePath,
        relativePath: relPath,
      });
      setSelectedPath(relPath);
      setParsed(res);
      setEntries(res.entries);
      setRawText(res.raw_content);
      setEditorView(res.entries.length > 0 ? "visual" : "raw");
      setItemQuery("");
      setDirty(false);
    } catch (err) {
      onStatus(`Failed to parse ${relPath}: ${err}`);
    }
  }

  async function handleSave() {
    if (!selectedPath || !parsed || parsed.format === "raw") return;
    try {
      await invoke("save_config_entries_cmd", {
        path: workspacePath,
        relativePath: selectedPath,
        entries,
      });
      setDirty(false);
      onStatus(`Saved ${selectedPath}`);
      await openConfig(selectedPath);
    } catch (err) {
      onStatus(`Save failed: ${err}`);
    }
  }

  async function handleOpenExternal(editorId: string) {
    if (!selectedPath || !editorId) return;
    try {
      await invoke("open_file_in_app", {
        path: workspacePath,
        relativePath: selectedPath,
        editorId,
      });
      onStatus(`Opened ${selectedPath} in external editor`);
    } catch (err) {
      onStatus(`Could not open external editor: ${err}`);
    }
  }

  function updateEntry(entryPath: string, nextValue: ConfigValue) {
    setEntries((prev) =>
      prev.map((e) => (e.path === entryPath ? { ...e, value: nextValue } : e))
    );
    setDirty(true);
  }

  const filteredFiles = useMemo(() => {
    const q = fileQuery.trim().toLowerCase();
    if (!q) return files;
    return files.filter(
      (f) =>
        f.name.toLowerCase().includes(q) ||
        f.relative_path.toLowerCase().includes(q)
    );
  }, [files, fileQuery]);

  const filteredEntries = useMemo(() => {
    const q = itemQuery.trim().toLowerCase();
    if (!q) return entries;
    return entries.filter((e) => {
      const valStr =
        e.value.type === "list"
          ? e.value.value.join(" ")
          : String(e.value.value);
      return (
        e.key.toLowerCase().includes(q) ||
        e.section.toLowerCase().includes(q) ||
        e.path.toLowerCase().includes(q) ||
        (e.comment ?? "").toLowerCase().includes(q) ||
        valStr.toLowerCase().includes(q)
      );
    });
  }, [entries, itemQuery]);

  const groupedEntries = useMemo(() => {
    const groups = new Map<string, ConfigEntry[]>();
    for (const e of filteredEntries) {
      const sec = e.section || "General";
      const list = groups.get(sec) ?? [];
      list.push(e);
      groups.set(sec, list);
    }
    return Array.from(groups.entries());
  }, [filteredEntries]);

  return (
    <div className="h-full w-full flex-1 flex min-h-0 overflow-hidden">
      {/* Left: Config File List */}
      <aside className="w-64 shrink-0 border-r border-[var(--border)] bg-[var(--bg-well)] flex flex-col min-h-0">
        <div className="p-3 border-b border-[var(--border)] space-y-2">
          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold uppercase tracking-wider text-[var(--muted)]">
              Config Files ({files.length})
            </span>
            <button
              type="button"
              onClick={refreshFiles}
              className="text-[11px] text-[var(--muted)] hover:text-[var(--ink-2)]"
            >
              ↻
            </button>
          </div>
          <input
            type="search"
            aria-label="Filter config files"
            value={fileQuery}
            onChange={(e) => setFileQuery(e.target.value)}
            placeholder="Find config file…"
            className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-xs text-[var(--ink-2)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>
        <div className="flex-1 overflow-auto p-2 space-y-0.5">
          {filteredFiles.length === 0 ? (
            <p className="text-xs text-[var(--faint)] p-2">
              {files.length === 0
                ? "No config files found in config/, defaultconfigs/, or options.txt."
                : "No config files match."}
            </p>
          ) : (
            filteredFiles.map((f) => (
              <button
                key={f.relative_path}
                type="button"
                onClick={() => openConfig(f.relative_path)}
                className={`w-full text-left px-2.5 py-2 rounded-[3px] text-xs flex items-center justify-between gap-2 transition-colors ${
                  selectedPath === f.relative_path
                    ? "bg-[var(--accent-soft)] text-[var(--accent)] border border-[var(--accent-line)]"
                    : "text-[var(--ink-2)] hover:bg-[var(--surface-2)] border border-transparent"
                }`}
              >
                <div className="min-w-0">
                  <div className="truncate font-medium">{f.name}</div>
                  <div className="text-[10px] text-[var(--faint)] truncate">
                    {f.relative_path}
                  </div>
                </div>
                <span className="shrink-0 text-[9px] px-1.5 py-0.5 rounded bg-[var(--surface-2)] text-[var(--muted)] uppercase">
                  {f.format}
                </span>
              </button>
            ))
          )}
        </div>
      </aside>

      {/* Right: Save-File-Editor Style Config Editor */}
      <section className="flex-1 flex flex-col min-w-0 bg-[var(--bg-well)]">
        {!selectedPath || !parsed ? (
          <div className="flex-1 flex flex-col items-center justify-center p-8 text-center space-y-2">
            <h3 className="text-sm font-semibold text-[var(--ink-2)]">
              Easy Config Editor
            </h3>
            <p className="text-xs text-[var(--faint)] max-w-md">
              Select a config file on the left to edit toggles, numbers, text,
              and lists with auto-detected controls — or open it in Notepad,
              Notepad++, or VS Code.
            </p>
          </div>
        ) : (
          <>
            {/* Top Toolbar */}
            <div className="px-4 py-3 border-b border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-2">
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span className="text-sm font-semibold text-[var(--ink)] truncate">
                    {selectedPath}
                  </span>
                  {dirty && (
                    <span className="text-[11px] text-[var(--danger)] font-medium">
                      • Unsaved
                    </span>
                  )}
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                {parsed.entries.length > 0 && (
                  <div className="inline-flex rounded-[3px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)] text-xs">
                    <button
                      type="button"
                      onClick={() => setEditorView("visual")}
                      className={`px-2.5 py-1 rounded ${
                        editorView === "visual"
                          ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold font-medium"
                          : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                      }`}
                    >
                      Visual
                    </button>
                    <button
                      type="button"
                      onClick={() => setEditorView("raw")}
                      className={`px-2.5 py-1 rounded ${
                        editorView === "raw"
                          ? "bg-[var(--surface-hover)] text-white font-medium"
                          : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                      }`}
                    >
                      Raw
                    </button>
                  </div>
                )}

                <select
                  aria-label="Open file in external app"
                  value=""
                  onChange={(e) => {
                    if (e.target.value) handleOpenExternal(e.target.value);
                  }}
                  className="bg-[var(--bg-well)] border border-[var(--border-strong)] rounded-[3px] px-2.5 py-1.5 text-xs text-[var(--ink-2)]"
                >
                  <option value="">Open in App…</option>
                  {editors.map((ed) => (
                    <option key={ed.id} value={ed.id}>
                      {ed.label}
                    </option>
                  ))}
                </select>

                <button
                  type="button"
                  onClick={handleSave}
                  disabled={!dirty}
                  className={`px-3.5 py-1.5 text-xs font-semibold rounded-[3px] transition-colors ${
                    dirty
                      ? "bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                      : "bg-[var(--surface-2)] text-[var(--faint)] cursor-not-allowed"
                  }`}
                >
                  Save Changes
                </button>
              </div>
            </div>

            {editorView === "visual" && parsed.entries.length > 0 ? (
              <div className="flex-1 flex flex-col min-h-0">
                {/* In-Config Item Search Bar */}
                <div className="px-4 py-2.5 border-b border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between gap-3">
                  <input
                    type="search"
                    aria-label="Search settings inside config file"
                    value={itemQuery}
                    onChange={(e) => setItemQuery(e.target.value)}
                    placeholder="Search settings by name, section, comment, or value…"
                    className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-1.5 text-xs text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                  />
                  <span className="text-[11px] text-[var(--faint)] shrink-0">
                    {filteredEntries.length} / {entries.length} settings
                  </span>
                </div>

                {/* Grouped Form Fields */}
                <div className="flex-1 overflow-auto p-4 space-y-5">
                  {groupedEntries.length === 0 ? (
                    <p className="text-xs text-[var(--faint)] text-center py-8">
                      No settings match &ldquo;{itemQuery}&rdquo;.
                    </p>
                  ) : (
                    groupedEntries.map(([section, secEntries]) => (
                      <div
                        key={section}
                        className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] overflow-hidden"
                      >
                        <div className="px-4 py-2 border-b border-[var(--border)] bg-[var(--surface-2)] text-xs font-semibold text-[var(--ink-2)]">
                          {section}
                        </div>
                        <div className="divide-y divide-[var(--border)]">
                          {secEntries.map((entry) => (
                            <div
                              key={entry.path}
                              className="px-4 py-3 flex flex-wrap items-center justify-between gap-4"
                            >
                              <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-2">
                                  <span className="text-xs font-medium text-[var(--ink)] font-mono">
                                    {entry.key}
                                  </span>
                                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-[var(--surface-2)] text-[var(--muted)] uppercase">
                                    {entry.value.type}
                                  </span>
                                </div>
                                {entry.comment && (
                                  <p className="text-[11px] text-[var(--muted)] mt-0.5">
                                    {entry.comment}
                                  </p>
                                )}
                              </div>

                              <div className="shrink-0">
                                {entry.value.type === "bool" && (
                                  <button
                                    type="button"
                                    role="switch"
                                    aria-checked={entry.value.value}
                                    aria-label={entry.key}
                                    onClick={() =>
                                      updateEntry(entry.path, {
                                        type: "bool",
                                        value: !entry.value.value,
                                      })
                                    }
                                    className={`relative inline-flex h-5 w-9 cursor-pointer rounded-full border-2 border-transparent transition-colors ${
                                      entry.value.value
                                        ? "bg-[var(--accent)]"
                                        : "bg-[var(--surface-hover)]"
                                    }`}
                                  >
                                    <span
                                      className={`pointer-events-none inline-block h-4 w-4 transform rounded-full bg-white shadow transition ${
                                        entry.value.value
                                          ? "translate-x-4"
                                          : "translate-x-0"
                                      }`}
                                    />
                                  </button>
                                )}

                                {(entry.value.type === "int" ||
                                  entry.value.type === "float") && (
                                  <div className="flex items-center gap-2">
                                    {(entry.constraints?.min != null ||
                                      entry.constraints?.max != null) && (
                                      <span className="text-[10px] text-[var(--faint)] font-mono">
                                        {entry.constraints?.min ?? "−∞"}..
                                        {entry.constraints?.max ?? "∞"}
                                      </span>
                                    )}
                                    <input
                                      type="number"
                                      step={
                                        entry.value.type === "float" ? "any" : 1
                                      }
                                      min={entry.constraints?.min ?? undefined}
                                      max={entry.constraints?.max ?? undefined}
                                      aria-label={entry.key}
                                      value={entry.value.value}
                                      onChange={(e) => {
                                        const parsedNum =
                                          entry.value.type === "int"
                                            ? parseInt(e.target.value, 10)
                                            : parseFloat(e.target.value);
                                        if (!Number.isNaN(parsedNum)) {
                                          updateEntry(
                                            entry.path,
                                            entry.value.type === "int"
                                              ? { type: "int", value: parsedNum }
                                              : {
                                                  type: "float",
                                                  value: parsedNum,
                                                }
                                          );
                                        }
                                      }}
                                      className="w-32 bg-[var(--bg-well)] border border-[var(--border-strong)] rounded px-2.5 py-1 text-xs font-mono text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
                                    />
                                  </div>
                                )}

                                {entry.value.type === "string" &&
                                  (entry.constraints?.allowed_values &&
                                  entry.constraints.allowed_values.length > 0 ? (
                                    <select
                                      aria-label={entry.key}
                                      value={entry.value.value}
                                      onChange={(e) =>
                                        updateEntry(entry.path, {
                                          type: "string",
                                          value: e.target.value,
                                        })
                                      }
                                      className="w-56 bg-[var(--bg-well)] border border-[var(--border-strong)] rounded px-2.5 py-1 text-xs font-mono text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
                                    >
                                      {entry.constraints.allowed_values.map(
                                        (opt) => (
                                          <option key={opt} value={opt}>
                                            {opt}
                                          </option>
                                        )
                                      )}
                                    </select>
                                  ) : (
                                    <input
                                      type="text"
                                      aria-label={entry.key}
                                      value={entry.value.value}
                                      onChange={(e) =>
                                        updateEntry(entry.path, {
                                          type: "string",
                                          value: e.target.value,
                                        })
                                      }
                                      className="w-56 bg-[var(--bg-well)] border border-[var(--border-strong)] rounded px-2.5 py-1 text-xs font-mono text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
                                    />
                                  ))}

                                {entry.value.type === "list" && (
                                  <div className="w-64 space-y-1.5">
                                    <div className="flex flex-wrap gap-1">
                                      {entry.value.value.map((item, idx) => (
                                        <span
                                          key={`${item}-${idx}`}
                                          className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-[var(--surface-2)] text-[11px] text-[var(--ink-2)] font-mono"
                                        >
                                          {item}
                                          <button
                                            type="button"
                                            aria-label={`Remove ${item}`}
                                            onClick={() => {
                                              if (entry.value.type !== "list")
                                                return;
                                              const next =
                                                entry.value.value.filter(
                                                  (_, i) => i !== idx
                                                );
                                              updateEntry(entry.path, {
                                                type: "list",
                                                value: next,
                                              });
                                            }}
                                            className="text-[var(--muted)] hover:text-[var(--danger)]"
                                          >
                                            ×
                                          </button>
                                        </span>
                                      ))}
                                    </div>
                                    <div className="flex gap-1">
                                      <input
                                        type="text"
                                        value={newListItems[entry.path] ?? ""}
                                        onChange={(e) =>
                                          setNewListItems((prev) => ({
                                            ...prev,
                                            [entry.path]: e.target.value,
                                          }))
                                        }
                                        onKeyDown={(e) => {
                                          if (e.key === "Enter") {
                                            const val = (
                                              newListItems[entry.path] ?? ""
                                            ).trim();
                                            if (
                                              val &&
                                              entry.value.type === "list"
                                            ) {
                                              updateEntry(entry.path, {
                                                type: "list",
                                                value: [
                                                  ...entry.value.value,
                                                  val,
                                                ],
                                              });
                                              setNewListItems((prev) => ({
                                                ...prev,
                                                [entry.path]: "",
                                              }));
                                            }
                                          }
                                        }}
                                        placeholder="Add item + Enter…"
                                        className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px] font-mono text-[var(--ink-2)]"
                                      />
                                    </div>
                                  </div>
                                )}
                              </div>
                            </div>
                          ))}
                        </div>
                      </div>
                    ))
                  )}
                </div>
              </div>
            ) : (
              <div className="flex-1 flex flex-col min-h-0 bg-[var(--bg-well)]">
                <div className="px-4 py-2 border-b border-[var(--border)] flex items-center justify-between gap-2 text-xs">
                  <span className="text-[var(--muted)]">
                    Read-only raw preview. Edit raw text in your preferred external code editor.
                  </span>
                  <button
                    type="button"
                    onClick={() => handleOpenExternal(editors[0]?.id ?? "default")}
                    className="px-2.5 py-1 rounded-[3px] border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] hover:bg-[var(--accent)] hover:text-[var(--accent-ink)] font-medium inline-flex items-center gap-1.5"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                    <span>Open in {editors[0]?.label ?? "External Editor"}</span>
                  </button>
                </div>
                <pre className="flex-1 overflow-auto p-4 font-mono text-[12px] leading-relaxed text-[var(--ink-2)] whitespace-pre select-text">
                  {rawText}
                </pre>
              </div>
            )}
          </>
        )}
      </section>
    </div>
  );
}

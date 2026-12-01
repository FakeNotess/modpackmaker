import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PanelRightClose, Plus, SlidersHorizontal, Sparkles, Trash2 } from "lucide-react";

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

export function isContextualDrawerSupported(relativePath: string | null): boolean {
  if (!relativePath) return false;
  const lower = relativePath.toLowerCase();
  if (lower === "options.txt") return true;
  if (lower.includes("item_obliterator.json")) return true;
  if (
    (lower.startsWith("config/") ||
      lower.startsWith("defaultconfigs/") ||
      lower.startsWith("serverconfig/")) &&
    (lower.endsWith(".toml") ||
      lower.endsWith(".json") ||
      lower.endsWith(".json5") ||
      lower.endsWith(".properties") ||
      lower.endsWith(".cfg"))
  ) {
    return true;
  }
  if (lower.startsWith("kubejs/server_scripts/") && lower.endsWith(".js")) {
    return true;
  }
  return false;
}

interface ContextualDrawerProps {
  workspacePath: string;
  relativePath: string;
  bufferContent: string;
  onApplyBuffer: (nextContent: string) => void;
  onClose: () => void;
}

export function ContextualDrawer({
  workspacePath,
  relativePath,
  bufferContent,
  onApplyBuffer,
  onClose,
}: ContextualDrawerProps) {
  const lower = relativePath.toLowerCase();
  const isKubeJs = lower.startsWith("kubejs/server_scripts/") && lower.endsWith(".js");
  const isObliterator = lower.includes("item_obliterator.json");

  const [entries, setEntries] = useState<ConfigEntry[]>([]);
  const [filter, setFilter] = useState("");
  const [newRule, setNewRule] = useState("");
  const [obliterateItems, setObliterateItems] = useState<string[]>([]);

  // 150ms debounced two-way sync from disk/CodeMirror buffer into drawer
  useEffect(() => {
    const timer = window.setTimeout(() => {
      if (isObliterator) {
        try {
          const stripped = bufferContent
            .replace(/\/\/.*$/gm, "")
            .replace(/\/\*[\s\S]*?\*\//g, "")
            .replace(/,\s*([}\]])/g, "$1");
          const parsed = JSON.parse(stripped);
          if (Array.isArray(parsed?.blacklisted_items)) {
            setObliterateItems(parsed.blacklisted_items.map(String));
          }
        } catch {
          // ignore mid-edit JSON syntax error
        }
        return;
      }
      if (!isKubeJs) {
        invoke<ParsedConfig>("parse_config_file_cmd", {
          path: workspacePath,
          relativePath,
        })
          .then((res) => setEntries(res.entries))
          .catch(() => setEntries([]));
      }
    }, 150);
    return () => window.clearTimeout(timer);
  }, [workspacePath, relativePath, bufferContent, isKubeJs, isObliterator]);

  async function applyConfigEntryChange(entryPath: string, nextValue: ConfigValue) {
    const nextEntries = entries.map((e) =>
      e.path === entryPath ? { ...e, value: nextValue } : e
    );
    setEntries(nextEntries);
    try {
      await invoke("save_config_entries_cmd", {
        path: workspacePath,
        relativePath,
        entries: nextEntries,
      });
      const updatedRaw = await invoke<string>("read_workspace_file_cmd", {
        path: workspacePath,
        relativePath,
      });
      onApplyBuffer(updatedRaw);
    } catch {
      // ignore
    }
  }

  function applyObliteratorList(nextList: string[]) {
    setObliterateItems(nextList);
    try {
      const stripped = bufferContent
        .replace(/\/\/.*$/gm, "")
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .replace(/,\s*([}\]])/g, "$1");
      const parsed = JSON.parse(stripped);
      parsed.blacklisted_items = nextList;
      onApplyBuffer(
        "// Managed by Modpack Studio — Item Obliterator\n" +
          JSON.stringify(parsed, null, 2) +
          "\n"
      );
    } catch {
      onApplyBuffer(
        "// Managed by Modpack Studio — Item Obliterator\n" +
          JSON.stringify(
            { configVersion: 2, blacklisted_items: nextList },
            null,
            2
          ) +
          "\n"
      );
    }
  }

  function insertKubeJsSnippet(snippet: string) {
    const next = bufferContent.trim()
      ? `${bufferContent.trimEnd()}\n\n${snippet}`
      : snippet;
    onApplyBuffer(next);
  }

  const filteredEntries = filter.trim()
    ? entries.filter(
        (e) =>
          e.key.toLowerCase().includes(filter.toLowerCase()) ||
          e.section.toLowerCase().includes(filter.toLowerCase()) ||
          (e.comment ?? "").toLowerCase().includes(filter.toLowerCase())
      )
    : entries;

  return (
    <aside className="w-80 shrink-0 border-l border-[var(--border)] bg-[var(--surface)] flex flex-col min-h-0">
      <div className="px-3 py-2 border-b border-[var(--border)] flex items-center justify-between gap-2 bg-[var(--surface-2)]">
        <div className="flex items-center gap-1.5 min-w-0">
          {isKubeJs ? (
            <Sparkles className="w-3.5 h-3.5 text-[var(--accent)] shrink-0" />
          ) : (
            <SlidersHorizontal className="w-3.5 h-3.5 text-[var(--accent)] shrink-0" />
          )}
          <span className="text-[11px] font-semibold uppercase tracking-wider text-[var(--ink-2)] truncate">
            {isObliterator
              ? "Obliterator Rules"
              : isKubeJs
                ? "KubeJS Snippets"
                : "Contextual Form"}
          </span>
        </div>
        <button
          type="button"
          onClick={onClose}
          title="Hide Contextual Drawer for this session"
          className="text-[var(--muted)] hover:text-[var(--ink)] p-0.5 rounded"
        >
          <PanelRightClose className="w-3.5 h-3.5" />
        </button>
      </div>

      {isObliterator ? (
        <div className="flex-1 overflow-auto p-3 space-y-3 text-xs">
          <p className="text-[11px] text-[var(--muted)]">
            Two-way synced with CodeMirror buffer. Add item IDs, `#tags`, or `!modid:*`.
          </p>
          <div className="flex gap-1.5">
            <input
              value={newRule}
              onChange={(e) => setNewRule(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && newRule.trim()) {
                  applyObliteratorList([...obliterateItems, newRule.trim()]);
                  setNewRule("");
                }
              }}
              placeholder="modid:item_id"
              className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
            />
            <button
              type="button"
              onClick={() => {
                if (!newRule.trim()) return;
                applyObliteratorList([...obliterateItems, newRule.trim()]);
                setNewRule("");
              }}
              className="px-2 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
            >
              <Plus className="w-3.5 h-3.5" />
            </button>
          </div>
          <div className="divide-y divide-[var(--border)] rounded border border-[var(--border)] bg-[var(--bg-well)]">
            {obliterateItems.length === 0 ? (
              <div className="p-2.5 text-[11px] text-[var(--faint)]">
                No blacklisted entries.
              </div>
            ) : (
              obliterateItems.map((item) => (
                <div
                  key={item}
                  className="px-2.5 py-1.5 flex items-center justify-between gap-2 font-mono text-[11px] text-[var(--ink-2)]"
                >
                  <span className="truncate">{item}</span>
                  <button
                    type="button"
                    onClick={() =>
                      applyObliteratorList(
                        obliterateItems.filter((x) => x !== item)
                      )
                    }
                    className="text-[var(--muted)] hover:text-[var(--danger)]"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                </div>
              ))
            )}
          </div>
        </div>
      ) : isKubeJs ? (
        <div className="flex-1 overflow-auto p-3 space-y-2 text-xs">
          <p className="text-[11px] text-[var(--muted)] mb-2">
            Insert idiomatic ES6 KubeJS blocks directly into the active buffer:
          </p>
          {[
            {
              label: "+ Shaped Crafting Recipe",
              code: `ServerEvents.recipes(event => {\n  event.shaped('minecraft:diamond', [\n    'AAA',\n    'ABA',\n    'AAA'\n  ], {\n    A: 'minecraft:coal',\n    B: 'minecraft:iron_ingot'\n  });\n});\n`,
            },
            {
              label: "+ Smelting Recipe",
              code: `ServerEvents.recipes(event => {\n  event.smelting('minecraft:iron_ingot', 'minecraft:raw_iron');\n});\n`,
            },
            {
              label: "+ Remove Recipe by Output",
              code: `ServerEvents.recipes(event => {\n  event.remove({ output: 'modid:overpowered_item' });\n});\n`,
            },
            {
              label: "+ Item Tag Injection",
              code: `ServerEvents.tags('item', event => {\n  event.add('c:gems/custom', 'minecraft:emerald');\n});\n`,
            },
            {
              label: "+ Game Stage Item Gate",
              code: `AStages.addRestrictionForItem('studio_gate', 'nether_tier', 'minecraft:netherite_sword');\n`,
            },
          ].map((item) => (
            <button
              key={item.label}
              type="button"
              onClick={() => insertKubeJsSnippet(item.code)}
              className="w-full text-left px-2.5 py-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--accent)] text-[11px] font-medium text-[var(--ink-2)] hover:text-[var(--ink)] transition-colors"
            >
              {item.label}
            </button>
          ))}
        </div>
      ) : (
        <div className="flex-1 flex flex-col min-h-0">
          <div className="p-2 border-b border-[var(--border)]">
            <input
              type="search"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              placeholder={`Filter ${entries.length} keys…`}
              className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px] text-[var(--ink)] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
          <div className="flex-1 overflow-auto divide-y divide-[var(--border)]">
            {filteredEntries.length === 0 ? (
              <p className="p-3 text-[11px] text-[var(--faint)]">
                Save file or fix syntax errors to populate typed fields.
              </p>
            ) : (
              filteredEntries.map((entry) => (
                <div key={entry.path} className="p-2.5 space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span
                      className="text-[11px] font-mono text-[var(--ink)] truncate"
                      title={entry.path}
                    >
                      {entry.key}
                    </span>
                    {entry.value.type === "bool" && (
                      <button
                        type="button"
                        role="switch"
                        aria-checked={entry.value.value}
                        onClick={() =>
                          applyConfigEntryChange(entry.path, {
                            type: "bool",
                            value: !entry.value.value,
                          })
                        }
                        className={`relative inline-flex h-4 w-7 shrink-0 cursor-pointer rounded-full border border-transparent transition-colors ${
                          entry.value.value
                            ? "bg-[var(--accent)]"
                            : "bg-[var(--surface-hover)]"
                        }`}
                      >
                        <span
                          className={`pointer-events-none inline-block h-3.5 w-3.5 transform rounded-full bg-white transition ${
                            entry.value.value ? "translate-x-3" : "translate-x-0"
                          }`}
                        />
                      </button>
                    )}
                  </div>
                  {entry.comment && (
                    <p className="text-[10px] text-[var(--muted)] leading-snug">
                      {entry.comment}
                    </p>
                  )}
                  {(entry.value.type === "int" || entry.value.type === "float") && (
                    <input
                      type="number"
                      step={entry.value.type === "float" ? "any" : 1}
                      min={entry.constraints?.min ?? undefined}
                      max={entry.constraints?.max ?? undefined}
                      value={entry.value.value}
                      onChange={(e) => {
                        const n =
                          entry.value.type === "int"
                            ? parseInt(e.target.value, 10)
                            : parseFloat(e.target.value);
                        if (!Number.isNaN(n)) {
                          applyConfigEntryChange(
                            entry.path,
                            entry.value.type === "int"
                              ? { type: "int", value: n }
                              : { type: "float", value: n }
                          );
                        }
                      }}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
                    />
                  )}
                  {entry.value.type === "string" &&
                    (entry.constraints?.allowed_values &&
                    entry.constraints.allowed_values.length > 0 ? (
                      <select
                        value={entry.value.value}
                        onChange={(e) =>
                          applyConfigEntryChange(entry.path, {
                            type: "string",
                            value: e.target.value,
                          })
                        }
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
                      >
                        {entry.constraints.allowed_values.map((v) => (
                          <option key={v} value={v}>
                            {v}
                          </option>
                        ))}
                      </select>
                    ) : (
                      <input
                        type="text"
                        value={entry.value.value}
                        onChange={(e) =>
                          applyConfigEntryChange(entry.path, {
                            type: "string",
                            value: e.target.value,
                          })
                        }
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
                      />
                    ))}
                </div>
              ))
            )}
          </div>
        </div>
      )}
    </aside>
  );
}

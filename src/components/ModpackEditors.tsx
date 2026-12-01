import { memo, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import CodeMirror from "@uiw/react-codemirror";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { StreamLanguage } from "@codemirror/language";
import { toml as tomlMode } from "@codemirror/legacy-modes/mode/toml";
import { properties as propertiesMode } from "@codemirror/legacy-modes/mode/properties";
import { oneDark } from "@codemirror/theme-one-dark";
import {
  AlertTriangle,
  CheckCircle2,
  Code2,
  ExternalLink,
  FileCode2,
  Plus,
  RefreshCw,
  Save,
  ShieldBan,
  SlidersHorizontal,
  Sparkles,
  Trash2,
} from "lucide-react";
import { ConfigEditor, ExternalEditor } from "./ConfigEditor";

export type StudioGroup = "configs" | "scripting" | "ui_menus" | "ftb" | "odyssey" | "guides";
export type StudioSubEditor =
  | "kubejs"
  | "other_scripting"
  | "fancymenu"
  | "other_ui"
  | "ftbquests"
  | "ftbchunks"
  | "ftbranks"
  | "ftbteams"
  | "heracles"
  | "argonauts"
  | "cadmus"
  | "prometheus"
  | "other_progression";

interface StudioAssetsSummary {
  kubejs_scripts: string[];
  other_scripting: string[];
  fancymenu_layouts: string[];
  other_ui_configs: string[];
  ftbquests_chapters: string[];
  ftbchunks_configs: string[];
  ftbranks_configs: string[];
  ftbteams_essentials_configs: string[];
  heracles_quests: string[];
  argonauts_configs: string[];
  cadmus_configs: string[];
  prometheus_configs: string[];
  other_progression: string[];
}

export interface InspectorDiagnostic {
  line: number;
  severity: "error" | "warning";
  message: string;
}

interface ModpackEditorsProps {
  workspacePath: string;
  defaultMode: "easy" | "advanced";
  initialGroup?: StudioGroup;
  initialSub?: StudioSubEditor;
  editorFontSize?: number;
  externalEditors?: ExternalEditor[];
  onStatus: (msg: string) => void;
  onClose?: () => void;
}

const IN_GAME_WYSIWYG_HINTS: Record<string, { label: string; tip: string }> = {
  fancymenu: {
    label: "FancyMenu In-Game Layout Editor",
    tip: "Press the FancyMenu editor button on the title screen in-game for WYSIWYG layout editing.",
  },
  ftbquests: {
    label: "FTB Quests In-Game Editor",
    tip: "Run `/ftbquests editing_mode` in-game to edit quest trees visually.",
  },
  heracles: {
    label: "Heracles In-Game Quest Editor",
    tip: "Open the Heracles quest book with OP permissions to edit quests in-game.",
  },
  patchouli: {
    label: "Patchouli In-Game Book Reload",
    tip: "Use `/reload` in-game after editing Patchouli book JSON to preview changes live.",
  },
};

function stripJson5Comments(raw: string): string {
  let out = "";
  let inStr = false;
  let quote = '"';
  let esc = false;
  for (let i = 0; i < raw.length; i++) {
    const c = raw[i];
    if (inStr) {
      out += c;
      if (esc) esc = false;
      else if (c === "\\") esc = true;
      else if (c === quote) inStr = false;
      continue;
    }
    if (c === '"' || c === "'") {
      inStr = true;
      quote = c;
      out += c;
    } else if (c === "/" && raw[i + 1] === "/") {
      while (i < raw.length && raw[i] !== "\n") i++;
      out += "\n";
    } else if (c === "/" && raw[i + 1] === "*") {
      i += 2;
      while (i + 1 < raw.length && !(raw[i] === "*" && raw[i + 1] === "/")) {
        if (raw[i] === "\n") out += "\n";
        i++;
      }
      i++;
    } else {
      out += c;
    }
  }
  return out.replace(/,\s*([}\]])/g, "$1");
}

/** Lightweight schema & syntax validator for SNBT, JSON/JSON5, and FancyMenu layouts. */
function validateInspectorContent(
  filePath: string,
  content: string
): InspectorDiagnostic[] {
  const diags: InspectorDiagnostic[] = [];
  const lower = filePath.toLowerCase();

  // 1. SNBT validator (FTB Quests / Chunks / Ranks / Teams)
  if (lower.endsWith(".snbt")) {
    const stack: { ch: string; line: number }[] = [];
    const lines = content.split("\n");
    for (let li = 0; li < lines.length; li++) {
      const line = lines[li];
      let inStr = false;
      let strCh = '"';
      let esc = false;
      for (let ci = 0; ci < line.length; ci++) {
        const ch = line[ci];
        if (inStr) {
          if (esc) esc = false;
          else if (ch === "\\") esc = true;
          else if (ch === strCh) inStr = false;
          continue;
        }
        if (ch === "#") break;
        if (ch === '"' || ch === "'") {
          inStr = true;
          strCh = ch;
        } else if (ch === "{" || ch === "[") {
          stack.push({ ch, line: li + 1 });
        } else if (ch === "}" || ch === "]") {
          const expected = ch === "}" ? "{" : "[";
          const top = stack.pop();
          if (!top || top.ch !== expected) {
            diags.push({
              line: li + 1,
              severity: "error",
              message: `SNBT unmatched closing '${ch}'`,
            });
          }
        }
      }
      if (inStr) {
        diags.push({
          line: li + 1,
          severity: "error",
          message: "SNBT unterminated string literal",
        });
      }
    }
    for (const unclosed of stack) {
      diags.push({
        line: unclosed.line,
        severity: "error",
        message: `SNBT unclosed '${unclosed.ch}'`,
      });
    }
    return diags;
  }

  // 2. JSON / JSON5 validator (Heracles, Patchouli, Custom Machinery, Odyssey)
  if (
    lower.endsWith(".json") ||
    lower.endsWith(".json5") ||
    lower.endsWith(".jsonc")
  ) {
    try {
      const parsed = JSON.parse(stripJson5Comments(content));
      if (lower.includes("patchouli_books") && parsed && typeof parsed === "object") {
        if (lower.endsWith("book.json") && !parsed.name) {
          diags.push({
            line: 1,
            severity: "warning",
            message: "Patchouli book.json is missing required field `name`.",
          });
        }
      }
      if (lower.includes("custommachinery") && parsed && typeof parsed === "object") {
        if (!parsed.name || !parsed.appearance) {
          diags.push({
            line: 1,
            severity: "warning",
            message: "Custom Machinery schema recommends `name` and `appearance` fields.",
          });
        }
      }
    } catch (err) {
      diags.push({
        line: 1,
        severity: "error",
        message: `JSON/JSON5 syntax error: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
    return diags;
  }

  // 3. FancyMenu layout & asset path validator
  if (lower.includes("fancymenu") && lower.endsWith(".txt")) {
    let braceDepth = 0;
    const lines = content.split("\n");
    lines.forEach((rawLine, idx) => {
      const trimmed = rawLine.trim();
      if (!trimmed || trimmed.startsWith("#") || trimmed.startsWith("//")) return;
      if (trimmed.endsWith("{")) {
        braceDepth++;
      } else if (trimmed === "}") {
        braceDepth--;
        if (braceDepth < 0) {
          diags.push({
            line: idx + 1,
            severity: "error",
            message: "FancyMenu unexpected closing `}`.",
          });
          braceDepth = 0;
        }
      }
      const pathMatch = trimmed.match(
        /(?:path|texture|background|image)\s*=\s*(.+)$/i
      );
      if (pathMatch) {
        const assetVal = pathMatch[1].trim().replace(/^["']|["']$/g, "");
        if (
          assetVal &&
          !assetVal.startsWith("[source:") &&
          !assetVal.startsWith("http") &&
          !assetVal.includes("kubejs/assets/") &&
          !assetVal.includes("config/fancymenu/assets/") &&
          !assetVal.includes(":")
        ) {
          diags.push({
            line: idx + 1,
            severity: "warning",
            message: `Asset path \`${assetVal}\` should reference \`config/fancymenu/assets/\`, \`kubejs/assets/\`, or a namespaced resource location.`,
          });
        }
      }
    });
    if (braceDepth > 0) {
      diags.push({
        line: lines.length,
        severity: "error",
        message: `FancyMenu has ${braceDepth} unclosed '{' block(s).`,
      });
    }
  }

  return diags;
}

export const ModpackEditors = memo(function ModpackEditors({
  workspacePath,
  defaultMode,
  initialGroup = "configs",
  initialSub = "kubejs",
  editorFontSize = 12,
  externalEditors = [],
  onStatus,
  onClose,
}: ModpackEditorsProps) {
  const [mode, setMode] = useState<"easy" | "advanced">(defaultMode);
  const [group, setGroup] = useState<StudioGroup>(initialGroup);
  const [sub, setSub] = useState<StudioSubEditor>(initialSub);
  const [assets, setAssets] = useState<StudioAssetsSummary>({
    kubejs_scripts: [],
    other_scripting: [],
    fancymenu_layouts: [],
    other_ui_configs: [],
    ftbquests_chapters: [],
    ftbchunks_configs: [],
    ftbranks_configs: [],
    ftbteams_essentials_configs: [],
    heracles_quests: [],
    argonauts_configs: [],
    cadmus_configs: [],
    prometheus_configs: [],
    other_progression: [],
  });

  // Unified CodeMirror 6 Inspector state
  const [activeFile, setActiveFile] = useState<string | null>(null);
  const [fileContent, setFileContent] = useState("");
  const [fileDirty, setFileDirty] = useState(false);

  // High-ROI Visual Builder 1: KubeJS & Custom Machinery
  const [kjsAction, setKjsAction] = useState<
    "shaped" | "shapeless" | "smelting" | "remove" | "tag" | "custom_machinery"
  >("shaped");
  const [kjsFile, setKjsFile] = useState("kubejs/server_scripts/custom_recipes.js");
  const [kjsOutput, setKjsOutput] = useState("minecraft:diamond");
  const [kjsCount, setKjsCount] = useState(1);
  const [kjsGrid, setKjsGrid] = useState<string[]>(Array(9).fill(""));
  const [kjsSmeltInput, setKjsSmeltInput] = useState("minecraft:raw_iron");
  const [kjsTagName, setKjsTagName] = useState("c:gems/custom");
  const [cmMachineId, setCmMachineId] = useState("alloy_smelter");
  const [cmMachineName, setCmMachineName] = useState("Alloy Smelter");

  // High-ROI Visual Builder 2: Item Obliterator (`config/item_obliterator.json5`)
  const [obliterateRuleType, setObliterateRuleType] = useState<"item" | "tag" | "mod">("item");
  const [obliterateInput, setObliterateInput] = useState("");
  const [obliterateList, setObliterateList] = useState<string[]>([]);

  // High-ROI Visual Builder 3: Game Stages (`kubejs/server_scripts/game_stages.js`)
  const [gsStageName, setGsStageName] = useState("nether_tier");
  const [gsTargetId, setGsTargetId] = useState("minecraft:netherite_sword");
  const [gsRuleKind, setGsRuleKind] = useState<"item" | "recipe" | "dimension">("item");

  async function refreshAssets() {
    try {
      const summary = await invoke<StudioAssetsSummary>("scan_studio_assets_cmd", {
        path: workspacePath,
      });
      setAssets(summary);
    } catch (err) {
      onStatus(`Failed to scan studio assets: ${err}`);
    }
  }

  useEffect(() => {
    refreshAssets();
    setActiveFile(null);
    setFileContent("");
    setFileDirty(false);
  }, [workspacePath]);

  useEffect(() => {
    setGroup(initialGroup);
  }, [initialGroup]);

  useEffect(() => {
    setSub(initialSub);
  }, [initialSub]);

  // Load existing Item Obliterator list when opening Item Obliterator builder
  useEffect(() => {
    if (group === "ui_menus" && sub === "other_ui") {
      invoke<string>("read_workspace_file_cmd", {
        path: workspacePath,
        relativePath: "config/item_obliterator.json5",
      })
        .then((raw) => {
          const parsed = JSON.parse(stripJson5Comments(raw));
          if (Array.isArray(parsed?.blacklisted_items)) {
            setObliterateList(parsed.blacklisted_items.map(String));
          }
        })
        .catch(() => {});
    }
  }, [workspacePath, group, sub]);

  async function openInspectorFile(relPath: string) {
    try {
      const content = await invoke<string>("read_workspace_file_cmd", {
        path: workspacePath,
        relativePath: relPath,
      });
      setActiveFile(relPath);
      setFileContent(content);
      setFileDirty(false);
    } catch (err) {
      onStatus(`Could not open ${relPath}: ${err}`);
    }
  }

  async function saveInspectorFile() {
    if (!activeFile) return;
    try {
      await invoke("write_workspace_file_cmd", {
        path: workspacePath,
        relativePath: activeFile,
        content: fileContent,
      });
      setFileDirty(false);
      onStatus(`Saved ${activeFile}`);
      refreshAssets();
    } catch (err) {
      onStatus(`Failed to save ${activeFile}: ${err}`);
    }
  }

  async function openInExternalEditor(editorId?: string) {
    if (!activeFile) return;
    try {
      if (editorId) {
        await invoke("open_file_in_app", {
          path: workspacePath,
          relativePath: activeFile,
          editorId,
        });
      } else {
        await invoke("reveal_in_explorer", {
          path: `${workspacePath}/${activeFile}`,
        });
      }
      onStatus(`Opened ${activeFile} externally.`);
    } catch (err) {
      onStatus(`Could not open externally: ${err}`);
    }
  }

  // Does the active sub-editor have a retained High-ROI visual builder?
  const hasHighRoiBuilder =
    (group === "scripting" && (sub === "kubejs" || sub === "other_scripting")) ||
    (group === "ui_menus" && sub === "other_ui") ||
    (group === "guides" && sub === "other_progression");

  // Consolidated list of files for the unified CodeMirror 6 Schema Inspector
  const inspectorFiles = useMemo(() => {
    if (group === "scripting") {
      return sub === "kubejs" ? assets.kubejs_scripts : assets.other_scripting;
    }
    if (group === "ui_menus") {
      return sub === "fancymenu" ? assets.fancymenu_layouts : assets.other_ui_configs;
    }
    if (group === "ftb") {
      if (sub === "ftbquests") return assets.ftbquests_chapters;
      if (sub === "ftbchunks") return assets.ftbchunks_configs;
      if (sub === "ftbranks") return assets.ftbranks_configs;
      return assets.ftbteams_essentials_configs;
    }
    if (group === "odyssey") {
      if (sub === "heracles") return assets.heracles_quests;
      if (sub === "argonauts") return assets.argonauts_configs;
      if (sub === "cadmus") return assets.cadmus_configs;
      return assets.prometheus_configs;
    }
    return assets.other_progression;
  }, [group, sub, assets]);

  const inspectorDiagnostics = useMemo(() => {
    if (!activeFile) return [];
    return validateInspectorContent(activeFile, fileContent);
  }, [activeFile, fileContent]);

  const cmExtensions = useMemo(() => {
    if (!activeFile) return [];
    const lower = activeFile.toLowerCase();
    if (lower.endsWith(".js") || lower.endsWith(".ts")) return [javascript()];
    if (
      lower.endsWith(".json") ||
      lower.endsWith(".json5") ||
      lower.endsWith(".jsonc")
    ) {
      return [json()];
    }
    if (lower.endsWith(".toml")) return [StreamLanguage.define(tomlMode)];
    if (
      lower.endsWith(".txt") ||
      lower.endsWith(".properties") ||
      lower.endsWith(".cfg")
    ) {
      return [StreamLanguage.define(propertiesMode)];
    }
    return [];
  }, [activeFile]);

  const wysiwygHint = useMemo(() => {
    if (sub === "fancymenu") return IN_GAME_WYSIWYG_HINTS.fancymenu;
    if (sub === "ftbquests") return IN_GAME_WYSIWYG_HINTS.ftbquests;
    if (sub === "heracles") return IN_GAME_WYSIWYG_HINTS.heracles;
    if (activeFile?.toLowerCase().includes("patchouli")) {
      return IN_GAME_WYSIWYG_HINTS.patchouli;
    }
    return null;
  }, [sub, activeFile]);

  // --- High-ROI Builder Actions ---

  async function saveKubeJsBuilder() {
    if (kjsAction === "custom_machinery") {
      const slug = cmMachineId.trim().toLowerCase().replace(/[^a-z0-9_]/g, "_") || "custom_machine";
      const rel = `kubejs/data/custommachinery/machines/${slug}.json`;
      const schema = {
        name: cmMachineName.trim() || slug,
        appearance: {
          block: "minecraft:iron_block",
          light: 0,
        },
        components: [
          {
            type: "custommachinery:item",
            id: "input_1",
            mode: "input",
          },
          {
            type: "custommachinery:item",
            id: "output_1",
            mode: "output",
          },
          {
            type: "custommachinery:energy",
            capacity: 10000,
            maxInput: 250,
            maxOutput: 0,
          },
        ],
      };
      try {
        await invoke("write_workspace_file_cmd", {
          path: workspacePath,
          relativePath: rel,
          content: JSON.stringify(schema, null, 2) + "\n",
        });
        onStatus(`Created Custom Machinery schema: ${rel}`);
        refreshAssets();
        openInspectorFile(rel);
      } catch (err) {
        onStatus(`Failed writing Custom Machinery JSON: ${err}`);
      }
      return;
    }

    let snippet = "";
    const outSpec = kjsCount > 1 ? `'${kjsCount}x ${kjsOutput.trim()}'` : `'${kjsOutput.trim()}'`;

    if (kjsAction === "shaped") {
      const letters = ["A", "B", "C", "D", "E", "F", "G", "H", "I"];
      const keyMap = new Map<string, string>();
      const rows = ["", "", ""];
      let nextIdx = 0;
      for (let i = 0; i < 9; i++) {
        const val = kjsGrid[i].trim();
        const r = Math.floor(i / 3);
        if (!val) {
          rows[r] += " ";
        } else {
          if (!keyMap.has(val)) keyMap.set(val, letters[nextIdx++]);
          rows[r] += keyMap.get(val);
        }
      }
      const keyEntries = Array.from(keyMap.entries())
        .map(([item, sym]) => `    ${sym}: '${item}'`)
        .join(",\n");
      snippet = `ServerEvents.recipes(event => {\n  event.shaped(${outSpec}, [\n    '${rows[0]}',\n    '${rows[1]}',\n    '${rows[2]}'\n  ], {\n${keyEntries}\n  });\n});\n`;
    } else if (kjsAction === "shapeless") {
      const inputs = kjsGrid.map((s) => s.trim()).filter(Boolean);
      snippet = `ServerEvents.recipes(event => {\n  event.shapeless(${outSpec}, [${inputs.map((i) => `'${i}'`).join(", ")}]);\n});\n`;
    } else if (kjsAction === "smelting") {
      snippet = `ServerEvents.recipes(event => {\n  event.smelting(${outSpec}, '${kjsSmeltInput.trim()}');\n});\n`;
    } else if (kjsAction === "remove") {
      snippet = `ServerEvents.recipes(event => {\n  event.remove({ output: '${kjsOutput.trim()}' });\n});\n`;
    } else {
      snippet = `ServerEvents.tags('item', event => {\n  event.add('${kjsTagName.trim()}', '${kjsOutput.trim()}');\n});\n`;
    }

    try {
      let existing = "";
      try {
        existing = await invoke<string>("read_workspace_file_cmd", {
          path: workspacePath,
          relativePath: kjsFile,
        });
      } catch {}
      const next = existing.trim() ? `${existing.trimEnd()}\n\n${snippet}` : snippet;
      await invoke("write_workspace_file_cmd", {
        path: workspacePath,
        relativePath: kjsFile,
        content: next,
      });
      onStatus(`Appended KubeJS script to ${kjsFile}`);
      refreshAssets();
    } catch (err) {
      onStatus(`Failed writing KubeJS script: ${err}`);
    }
  }

  async function saveItemObliteratorRules(nextList: string[]) {
    const rel = "config/item_obliterator.json5";
    const payload = {
      configVersion: 2,
      blacklisted_items: nextList,
      only_disable_interactions: [],
      only_disable_attacks: [],
      only_disable_recipes: [],
      use_hashmap_optimizations: true,
    };
    try {
      await invoke("write_workspace_file_cmd", {
        path: workspacePath,
        relativePath: rel,
        content:
          "// Managed by Modpack Studio — Item Obliterator Builder\n" +
          JSON.stringify(payload, null, 2) +
          "\n",
      });
      setObliterateList(nextList);
      onStatus(`Saved ${nextList.length} rule(s) to ${rel}`);
      refreshAssets();
    } catch (err) {
      onStatus(`Failed saving Item Obliterator config: ${err}`);
    }
  }

  function addObliterateRule() {
    const raw = obliterateInput.trim();
    if (!raw) return;
    const formatted =
      obliterateRuleType === "mod"
        ? `!${raw.replace(/^!+/, "").replace(/:.*$/, "")}:*`
        : obliterateRuleType === "tag"
          ? `#${raw.replace(/^#+/, "")}`
          : raw;
    if (obliterateList.includes(formatted)) return;
    const next = [...obliterateList, formatted];
    setObliterateInput("");
    saveItemObliteratorRules(next);
  }

  async function appendGameStageRule() {
    const stage = gsStageName.trim();
    const target = gsTargetId.trim();
    if (!stage || !target) return;
    const rel = "kubejs/server_scripts/game_stages.js";
    const snippet =
      gsRuleKind === "item"
        ? `// Gate item '${target}' behind stage '${stage}'\nAStages.addRestrictionForItem('studio_${stage}', '${stage}', '${target}');\n`
        : gsRuleKind === "recipe"
          ? `// Gate recipe output '${target}' behind stage '${stage}'\nAStages.addRestrictionForRecipe('studio_recipe_${stage}', '${stage}', '${target}');\n`
          : `// Gate dimension '${target}' behind stage '${stage}'\nAStages.addRestrictionForDimension('studio_dim_${stage}', '${stage}', '${target}');\n`;
    try {
      let existing = "";
      try {
        existing = await invoke<string>("read_workspace_file_cmd", {
          path: workspacePath,
          relativePath: rel,
        });
      } catch {}
      const next = existing.trim() ? `${existing.trimEnd()}\n\n${snippet}` : snippet;
      await invoke("write_workspace_file_cmd", {
        path: workspacePath,
        relativePath: rel,
        content: next,
      });
      onStatus(`Added Game Stage rule (${stage} -> ${target}) to ${rel}`);
      refreshAssets();
    } catch (err) {
      onStatus(`Failed writing Game Stages script: ${err}`);
    }
  }

  const effectiveView: "visual" | "inspector" =
    hasHighRoiBuilder && mode === "easy" ? "visual" : "inspector";

  return (
    <div className="h-full flex flex-col min-h-0 bg-[var(--bg-well)]">
      {/* Top Group Navigation Bar */}
      <div className="px-4 py-2.5 border-b border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1.5">
          <GroupTab
            active={group === "configs"}
            onClick={() => setGroup("configs")}
            label="Visual Configs"
            icon={<SlidersHorizontal className="w-3.5 h-3.5" />}
          />
          <GroupTab
            active={group === "scripting"}
            onClick={() => {
              setGroup("scripting");
              setSub("kubejs");
            }}
            label="KubeJS & Machinery"
            icon={<Sparkles className="w-3.5 h-3.5" />}
          />
          <GroupTab
            active={group === "ui_menus"}
            onClick={() => {
              setGroup("ui_menus");
              setSub("other_ui");
            }}
            label="Item Obliterator & UI"
            icon={<ShieldBan className="w-3.5 h-3.5" />}
          />
          <GroupTab
            active={group === "ftb"}
            onClick={() => {
              setGroup("ftb");
              setSub("ftbquests");
            }}
            label="FTB Inspector (SNBT)"
            icon={<FileCode2 className="w-3.5 h-3.5" />}
          />
          <GroupTab
            active={group === "odyssey"}
            onClick={() => {
              setGroup("odyssey");
              setSub("heracles");
            }}
            label="Odyssey / Heracles"
            icon={<Code2 className="w-3.5 h-3.5" />}
          />
          <GroupTab
            active={group === "guides"}
            onClick={() => {
              setGroup("guides");
              setSub("other_progression");
            }}
            label="Stages & Patchouli"
            icon={<Code2 className="w-3.5 h-3.5" />}
          />
        </div>

        <div className="flex items-center gap-2">
          {group !== "configs" && hasHighRoiBuilder && (
            <div className="inline-flex rounded-[3px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)] text-xs">
              <button
                type="button"
                onClick={() => setMode("easy")}
                className={`px-2.5 py-1 rounded ${
                  mode === "easy"
                    ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                    : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                }`}
              >
                Visual Builder
              </button>
              <button
                type="button"
                onClick={() => setMode("advanced")}
                className={`px-2.5 py-1 rounded ${
                  mode === "advanced"
                    ? "bg-[var(--surface-hover)] text-white font-medium"
                    : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                }`}
              >
                Schema Inspector
              </button>
            </div>
          )}

          <button
            type="button"
            onClick={refreshAssets}
            className="px-2 py-1 text-xs rounded border border-[var(--border)] bg-[var(--surface-2)] text-[var(--ink-2)] hover:text-white flex items-center gap-1"
            title="Rescan workspace files"
          >
            <RefreshCw className="w-3 h-3" />
          </button>

          {onClose && (
            <button
              type="button"
              onClick={onClose}
              className="px-2.5 py-1 text-xs rounded border border-[var(--border)] text-[var(--muted)] hover:text-white"
            >
              Close
            </button>
          )}
        </div>
      </div>

      {/* Sub-navigation bar when not on Configs */}
      {group !== "configs" && (
        <div className="px-4 py-1.5 border-b border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center gap-1.5">
          {group === "scripting" && (
            <>
              <SubPill
                active={sub === "kubejs"}
                onClick={() => setSub("kubejs")}
                label={`KubeJS (${assets.kubejs_scripts.length})`}
              />
              <SubPill
                active={sub === "other_scripting"}
                onClick={() => setSub("other_scripting")}
                label={`Custom Machinery / Scripts (${assets.other_scripting.length})`}
              />
            </>
          )}
          {group === "ui_menus" && (
            <>
              <SubPill
                active={sub === "other_ui"}
                onClick={() => setSub("other_ui")}
                label={`Item Obliterator & UI (${assets.other_ui_configs.length})`}
              />
              <SubPill
                active={sub === "fancymenu"}
                onClick={() => setSub("fancymenu")}
                label={`FancyMenu Inspector (${assets.fancymenu_layouts.length})`}
              />
            </>
          )}
          {group === "ftb" && (
            <>
              <SubPill
                active={sub === "ftbquests"}
                onClick={() => setSub("ftbquests")}
                label={`FTB Quests (${assets.ftbquests_chapters.length})`}
              />
              <SubPill
                active={sub === "ftbchunks"}
                onClick={() => setSub("ftbchunks")}
                label={`FTB Chunks (${assets.ftbchunks_configs.length})`}
              />
              <SubPill
                active={sub === "ftbranks"}
                onClick={() => setSub("ftbranks")}
                label={`FTB Ranks (${assets.ftbranks_configs.length})`}
              />
              <SubPill
                active={sub === "ftbteams"}
                onClick={() => setSub("ftbteams")}
                label={`FTB Teams & Essentials (${assets.ftbteams_essentials_configs.length})`}
              />
            </>
          )}
          {group === "odyssey" && (
            <>
              <SubPill
                active={sub === "heracles"}
                onClick={() => setSub("heracles")}
                label={`Heracles (${assets.heracles_quests.length})`}
              />
              <SubPill
                active={sub === "argonauts"}
                onClick={() => setSub("argonauts")}
                label={`Argonauts (${assets.argonauts_configs.length})`}
              />
              <SubPill
                active={sub === "cadmus"}
                onClick={() => setSub("cadmus")}
                label={`Cadmus (${assets.cadmus_configs.length})`}
              />
              <SubPill
                active={sub === "prometheus"}
                onClick={() => setSub("prometheus")}
                label={`Prometheus (${assets.prometheus_configs.length})`}
              />
            </>
          )}
          {group === "guides" && (
            <SubPill
              active={sub === "other_progression"}
              onClick={() => setSub("other_progression")}
              label={`Game Stages & Patchouli (${assets.other_progression.length})`}
            />
          )}
        </div>
      )}

      {/* Main Content Area */}
      {group === "configs" ? (
        <div className="flex-1 min-h-0 p-6">
          <ConfigEditor
            workspacePath={workspacePath}
            editors={externalEditors}
            onStatus={onStatus}
          />
        </div>
      ) : effectiveView === "visual" ? (
        <div className="flex-1 overflow-auto p-6">
          {/* High-ROI Builder 1: KubeJS & Custom Machinery */}
          {group === "scripting" && (
            <div className="max-w-3xl space-y-5">
              <div>
                <h2 className="text-sm font-semibold text-[var(--ink)]">
                  KubeJS Recipe, Tag & Custom Machinery Builder
                </h2>
                <p className="text-xs text-[var(--muted)] mt-1">
                  Generates clean ES6 KubeJS server scripts (`ServerEvents.recipes` / `ServerEvents.tags`) or Custom Machinery machine schemas.
                </p>
              </div>

              <div className="flex flex-wrap gap-1.5">
                {(
                  [
                    ["shaped", "Shaped Crafting"],
                    ["shapeless", "Shapeless"],
                    ["smelting", "Smelting"],
                    ["remove", "Remove Recipe"],
                    ["tag", "Tag Injection"],
                    ["custom_machinery", "Custom Machinery JSON"],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    onClick={() => setKjsAction(id)}
                    className={`px-3 py-1.5 rounded text-xs font-medium border ${
                      kjsAction === id
                        ? "bg-[var(--accent-soft)] border-[var(--accent)] text-[var(--accent)]"
                        : "bg-[var(--surface)] border-[var(--border)] text-[var(--ink-2)]"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

              {kjsAction === "custom_machinery" ? (
                <div className="rounded border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
                  <div className="grid grid-cols-2 gap-3">
                    <label className="text-xs space-y-1">
                      <span className="text-[var(--muted)]">Machine ID (slug)</span>
                      <input
                        value={cmMachineId}
                        onChange={(e) => setCmMachineId(e.target.value)}
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                      />
                    </label>
                    <label className="text-xs space-y-1">
                      <span className="text-[var(--muted)]">Display Name</span>
                      <input
                        value={cmMachineName}
                        onChange={(e) => setCmMachineName(e.target.value)}
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-xs text-[var(--ink)]"
                      />
                    </label>
                  </div>
                </div>
              ) : (
                <div className="rounded border border-[var(--border)] bg-[var(--surface)] p-4 space-y-4">
                  <div className="grid grid-cols-3 gap-3">
                    <label className="col-span-2 text-xs space-y-1">
                      <span className="text-[var(--muted)]">Target KubeJS Script</span>
                      <input
                        value={kjsFile}
                        onChange={(e) => setKjsFile(e.target.value)}
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                      />
                    </label>
                    <label className="text-xs space-y-1">
                      <span className="text-[var(--muted)]">Count</span>
                      <input
                        type="number"
                        min={1}
                        max={64}
                        value={kjsCount}
                        onChange={(e) => setKjsCount(Number(e.target.value) || 1)}
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                      />
                    </label>
                  </div>

                  <label className="block text-xs space-y-1">
                    <span className="text-[var(--muted)]">
                      {kjsAction === "remove" ? "Output Item ID to Remove" : "Output / Target Item ID"}
                    </span>
                    <input
                      value={kjsOutput}
                      onChange={(e) => setKjsOutput(e.target.value)}
                      placeholder="minecraft:diamond"
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                    />
                  </label>

                  {kjsAction === "smelting" && (
                    <label className="block text-xs space-y-1">
                      <span className="text-[var(--muted)]">Smelting Input Item/Tag</span>
                      <input
                        value={kjsSmeltInput}
                        onChange={(e) => setKjsSmeltInput(e.target.value)}
                        placeholder="minecraft:raw_iron"
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                      />
                    </label>
                  )}

                  {kjsAction === "tag" && (
                    <label className="block text-xs space-y-1">
                      <span className="text-[var(--muted)]">Item Tag ID</span>
                      <input
                        value={kjsTagName}
                        onChange={(e) => setKjsTagName(e.target.value)}
                        placeholder="c:gems/custom"
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                      />
                    </label>
                  )}

                  {(kjsAction === "shaped" || kjsAction === "shapeless") && (
                    <div className="space-y-1.5">
                      <span className="text-xs text-[var(--muted)]">
                        3×3 Crafting Grid (item IDs or `#tags`)
                      </span>
                      <div className="grid grid-cols-3 gap-2">
                        {kjsGrid.map((cell, idx) => (
                          <input
                            key={idx}
                            value={cell}
                            onChange={(e) => {
                              const next = [...kjsGrid];
                              next[idx] = e.target.value;
                              setKjsGrid(next);
                            }}
                            placeholder={`Slot ${idx + 1}`}
                            className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono text-[11px] text-[var(--ink)]"
                          />
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              )}

              <button
                type="button"
                onClick={saveKubeJsBuilder}
                className="px-4 py-2 rounded text-xs font-semibold bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] inline-flex items-center gap-1.5"
              >
                <Plus className="w-3.5 h-3.5" />
                {kjsAction === "custom_machinery" ? "Generate Machine Schema" : "Append to KubeJS Script"}
              </button>
            </div>
          )}

          {/* High-ROI Builder 2: Item Obliterator */}
          {group === "ui_menus" && sub === "other_ui" && (
            <div className="max-w-3xl space-y-5">
              <div>
                <h2 className="text-sm font-semibold text-[var(--ink)]">
                  Item Obliterator Rule Builder
                </h2>
                <p className="text-xs text-[var(--muted)] mt-1">
                  Manage blacklisted items, item tags, and mod-wide bans in `config/item_obliterator.json5`.
                </p>
              </div>

              <div className="rounded border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
                <div className="flex gap-2">
                  <select
                    value={obliterateRuleType}
                    onChange={(e) =>
                      setObliterateRuleType(e.target.value as "item" | "tag" | "mod")
                    }
                    className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-xs text-[var(--ink)]"
                  >
                    <option value="item">Item ID</option>
                    <option value="tag">Item Tag (#)</option>
                    <option value="mod">Mod-Wide Ban (!mod:*)</option>
                  </select>
                  <input
                    value={obliterateInput}
                    onChange={(e) => setObliterateInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") addObliterateRule();
                    }}
                    placeholder={
                      obliterateRuleType === "mod"
                        ? "e.g. overpowered_mod"
                        : obliterateRuleType === "tag"
                          ? "e.g. c:ores/uranium"
                          : "e.g. modid:broken_sword"
                    }
                    className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                  />
                  <button
                    type="button"
                    onClick={addObliterateRule}
                    className="px-3 py-1.5 rounded text-xs font-semibold bg-[var(--accent)] text-[var(--accent-ink)]"
                  >
                    Add Rule
                  </button>
                </div>

                {obliterateList.length === 0 ? (
                  <p className="text-xs text-[var(--faint)] py-3">
                    No blacklisted items yet. Add an item ID, tag, or mod ID above.
                  </p>
                ) : (
                  <div className="divide-y divide-[var(--border)] rounded border border-[var(--border)] bg-[var(--bg-well)]">
                    {obliterateList.map((rule) => (
                      <div
                        key={rule}
                        className="px-3 py-2 flex items-center justify-between text-xs font-mono text-[var(--ink-2)]"
                      >
                        <span>{rule}</span>
                        <button
                          type="button"
                          onClick={() =>
                            saveItemObliteratorRules(
                              obliterateList.filter((r) => r !== rule)
                            )
                          }
                          className="text-[var(--muted)] hover:text-[var(--danger)]"
                          title="Remove rule"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* High-ROI Builder 3: Game Stages */}
          {group === "guides" && sub === "other_progression" && (
            <div className="max-w-3xl space-y-5">
              <div>
                <h2 className="text-sm font-semibold text-[var(--ink)]">
                  Game Stages Progression Builder
                </h2>
                <p className="text-xs text-[var(--muted)] mt-1">
                  Gate items, recipes, and dimensions behind progression stages in `kubejs/server_scripts/game_stages.js`.
                  Switch to <strong>Schema Inspector</strong> to edit Patchouli book JSON directly.
                </p>
              </div>

              <div className="rounded border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
                <div className="grid grid-cols-3 gap-3">
                  <label className="text-xs space-y-1">
                    <span className="text-[var(--muted)]">Restriction Kind</span>
                    <select
                      value={gsRuleKind}
                      onChange={(e) =>
                        setGsRuleKind(e.target.value as "item" | "recipe" | "dimension")
                      }
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-xs text-[var(--ink)]"
                    >
                      <option value="item">Item</option>
                      <option value="recipe">Recipe</option>
                      <option value="dimension">Dimension</option>
                    </select>
                  </label>
                  <label className="text-xs space-y-1">
                    <span className="text-[var(--muted)]">Stage Name</span>
                    <input
                      value={gsStageName}
                      onChange={(e) => setGsStageName(e.target.value)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                    />
                  </label>
                  <label className="text-xs space-y-1">
                    <span className="text-[var(--muted)]">Target ID</span>
                    <input
                      value={gsTargetId}
                      onChange={(e) => setGsTargetId(e.target.value)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
                    />
                  </label>
                </div>

                <button
                  type="button"
                  onClick={appendGameStageRule}
                  className="px-4 py-1.5 rounded text-xs font-semibold bg-[var(--accent)] text-[var(--accent-ink)] inline-flex items-center gap-1.5"
                >
                  <Plus className="w-3.5 h-3.5" />
                  Add Stage Restriction
                </button>
              </div>
            </div>
          )}
        </div>
      ) : (
        /* Unified Structured Code & Schema Inspector (CodeMirror 6) */
        <div className="flex-1 flex min-h-0">
          <aside className="w-64 shrink-0 border-r border-[var(--border)] bg-[var(--bg-well)] flex flex-col min-h-0">
            <div className="px-3 py-2 border-b border-[var(--border)] text-[11px] font-semibold uppercase tracking-wider text-[var(--muted)]">
              Files ({inspectorFiles.length})
            </div>
            <div className="flex-1 overflow-auto p-2 space-y-0.5">
              {inspectorFiles.length === 0 ? (
                <p className="text-xs text-[var(--faint)] p-2">
                  No files discovered in this category yet.
                </p>
              ) : (
                inspectorFiles.map((file) => (
                  <button
                    key={file}
                    type="button"
                    onClick={() => openInspectorFile(file)}
                    className={`w-full text-left px-2.5 py-1.5 rounded text-xs truncate font-mono ${
                      activeFile === file
                        ? "bg-[var(--accent-soft)] text-[var(--accent)] border border-[var(--accent-line)]"
                        : "text-[var(--ink-2)] hover:bg-[var(--surface-2)] border border-transparent"
                    }`}
                    title={file}
                  >
                    {file.split("/").pop()}
                    <div className="text-[10px] text-[var(--faint)] truncate">
                      {file}
                    </div>
                  </button>
                ))
              )}
            </div>
          </aside>

          <section className="flex-1 flex flex-col min-w-0">
            {!activeFile ? (
              <div className="flex-1 flex flex-col items-center justify-center p-8 text-center space-y-2">
                <FileCode2 className="w-7 h-7 text-[var(--faint)]" />
                <h3 className="text-sm font-semibold text-[var(--ink-2)]">
                  Structured Code & Schema Inspector
                </h3>
                <p className="text-xs text-[var(--faint)] max-w-md">
                  Select an SNBT, JSON/JSON5, KubeJS, or FancyMenu file on the left to inspect with live syntax & schema validation.
                </p>
                {wysiwygHint && (
                  <p className="text-[11px] text-[var(--muted)] max-w-md pt-2">
                    <strong>{wysiwygHint.label}:</strong> {wysiwygHint.tip}
                  </p>
                )}
              </div>
            ) : (
              <>
                <div className="px-4 py-2 border-b border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <span className="text-xs font-mono text-[var(--ink)] truncate">
                      {activeFile}
                    </span>
                    {fileDirty && (
                      <span className="text-[11px] text-[var(--danger)] font-medium">
                        • Unsaved
                      </span>
                    )}
                    {inspectorDiagnostics.length === 0 ? (
                      <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400">
                        <CheckCircle2 className="w-3 h-3" /> Valid
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1 text-[11px] text-amber-400">
                        <AlertTriangle className="w-3 h-3" />{" "}
                        {inspectorDiagnostics.length} issue(s)
                      </span>
                    )}
                  </div>

                  <div className="flex items-center gap-2">
                    {wysiwygHint && (
                      <button
                        type="button"
                        onClick={() => onStatus(wysiwygHint.tip)}
                        className="px-2.5 py-1 text-xs rounded border border-[var(--border)] bg-[var(--surface-2)] text-[var(--ink-2)] hover:text-white inline-flex items-center gap-1"
                        title={wysiwygHint.tip}
                      >
                        <ExternalLink className="w-3 h-3" />
                        In-Game Editor
                      </button>
                    )}

                    <select
                      aria-label="Launch in external editor"
                      value=""
                      onChange={(e) => {
                        if (e.target.value === "__reveal") openInExternalEditor();
                        else if (e.target.value) openInExternalEditor(e.target.value);
                      }}
                      className="bg-[var(--bg-well)] border border-[var(--border-strong)] rounded px-2 py-1 text-xs text-[var(--ink-2)]"
                    >
                      <option value="">Open External…</option>
                      <option value="__reveal">Reveal in Explorer</option>
                      {externalEditors.map((ed) => (
                        <option key={ed.id} value={ed.id}>
                          {ed.label}
                        </option>
                      ))}
                    </select>

                    <button
                      type="button"
                      onClick={saveInspectorFile}
                      disabled={!fileDirty}
                      className={`px-3 py-1 text-xs font-semibold rounded inline-flex items-center gap-1 ${
                        fileDirty
                          ? "bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)]"
                          : "bg-[var(--surface-2)] text-[var(--faint)] cursor-not-allowed"
                      }`}
                    >
                      <Save className="w-3 h-3" />
                      Save
                    </button>
                  </div>
                </div>

                {inspectorDiagnostics.length > 0 && (
                  <div className="px-4 py-2 border-b border-[var(--border)] bg-amber-950/30 space-y-1 max-h-28 overflow-auto">
                    {inspectorDiagnostics.map((d, idx) => (
                      <div
                        key={idx}
                        className={`text-[11px] font-mono ${
                          d.severity === "error" ? "text-red-400" : "text-amber-300"
                        }`}
                      >
                        Line {d.line}: [{d.severity.toUpperCase()}] {d.message}
                      </div>
                    ))}
                  </div>
                )}

                <div className="flex-1 min-h-0 overflow-hidden">
                  <CodeMirror
                    value={fileContent}
                    height="100%"
                    theme={oneDark}
                    extensions={cmExtensions}
                    onChange={(val) => {
                      setFileContent(val);
                      setFileDirty(true);
                    }}
                    style={{ height: "100%", fontSize: `${editorFontSize}px` }}
                  />
                </div>
              </>
            )}
          </section>
        </div>
      )}
    </div>
  );
});

function GroupTab({
  active,
  onClick,
  label,
  icon,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
  icon: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`px-2.5 py-1.5 rounded text-xs font-medium inline-flex items-center gap-1.5 transition-colors ${
        active
          ? "bg-[var(--accent-soft)] text-[var(--accent)] border border-[var(--accent-line)]"
          : "text-[var(--muted)] hover:text-[var(--ink)] hover:bg-[var(--surface-2)] border border-transparent"
      }`}
    >
      {icon}
      {label}
    </button>
  );
}

function SubPill({
  active,
  onClick,
  label,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`px-2.5 py-1 rounded text-[11px] font-medium transition-colors ${
        active
          ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--border-strong)]"
          : "text-[var(--muted)] hover:text-[var(--ink-2)] border border-transparent"
      }`}
    >
      {label}
    </button>
  );
}

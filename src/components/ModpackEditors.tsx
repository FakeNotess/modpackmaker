import { memo, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import CodeMirror from "@uiw/react-codemirror";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { oneDark } from "@codemirror/theme-one-dark";
import {
  BookOpen,
  Code2,
  Compass,
  FilePlus,
  Layout,
  Plus,
  RefreshCw,
  Save,
  Shield,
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

  // Shared Advanced CodeMirror state
  const [activeFile, setActiveFile] = useState<string | null>(null);
  const [fileContent, setFileContent] = useState("");
  const [fileDirty, setFileDirty] = useState(false);

  // KubeJS Easy Builder state
  const [kjsAction, setKjsAction] = useState<"shaped" | "shapeless" | "remove" | "tag">("shaped");
  const [kjsFile, setKjsFile] = useState("kubejs/server_scripts/custom_recipes.js");
  const [kjsOutput, setKjsOutput] = useState("minecraft:diamond");
  const [kjsCount, setKjsCount] = useState(1);
  const [kjsGrid, setKjsGrid] = useState<string[]>(Array(9).fill(""));
  const [kjsTagName, setKjsTagName] = useState("forge:gems/custom");

  // FancyMenu Easy Builder state
  const [fmScreen, setFmScreen] = useState("title_screen");
  const [fmFile, setFmFile] = useState("config/fancymenu/customization/custom_title.txt");
  const [fmBgImage, setFmBgImage] = useState("");
  const [fmButtons, setFmButtons] = useState<
    { label: string; action: string; value: string; x: number; y: number }[]
  >([
    {
      label: "Discord",
      action: "openlink",
      value: "https://discord.gg/example",
      x: 10,
      y: 10,
    },
  ]);
  const [obliterateItem, setObliterateItem] = useState("");

  // FTB Quests Easy Builder state
  const [ftbFile, setFtbFile] = useState("config/ftbquests/quests/chapters/getting_started.snbt");
  const [ftbChapterTitle, setFtbChapterTitle] = useState("Getting Started");
  const [ftbQuestTitle, setFtbQuestTitle] = useState("Gather Wood");
  const [ftbQuestSub, setFtbQuestSub] = useState("Punch a tree to begin your journey");
  const [ftbIcon, setFtbIcon] = useState("minecraft:oak_log");
  const [ftbTaskItem, setFtbTaskItem] = useState("minecraft:oak_log");
  const [ftbTaskCount, setFtbTaskCount] = useState(16);
  const [ftbRewardItem, setFtbRewardItem] = useState("minecraft:wooden_pickaxe");
  const [ftbRewardXp, setFtbRewardXp] = useState(50);

  // FTB Chunks Easy Builder state
  const [ftbcMaxClaims, setFtbcMaxClaims] = useState(500);
  const [ftbcMaxForceLoad, setFtbcMaxForceLoad] = useState(25);
  const [ftbcDisableProtection, setFtbcDisableProtection] = useState(false);
  const [ftbcFakePlayers, setFtbcFakePlayers] = useState(true);

  // FTB Ranks Easy Builder state
  const [ftbrId, setFtbrId] = useState("vip");
  const [ftbrName, setFtbrName] = useState("VIP");
  const [ftbrPower, setFtbrPower] = useState(50);
  const [ftbrFormat, setFtbrFormat] = useState("&a[VIP] &r{name}");
  const [ftbrMaxClaims, setFtbrMaxClaims] = useState(1000);
  const [ftbrMaxHomes, setFtbrMaxHomes] = useState(5);

  // FTB Teams & Essentials Easy Builder state
  const [ftbeHome, setFtbeHome] = useState(true);
  const [ftbeBack, setFtbeBack] = useState(true);
  const [ftbeTpa, setFtbeTpa] = useState(true);
  const [ftbeRtp, setFtbeRtp] = useState(true);
  const [ftbeCooldown, setFtbeCooldown] = useState(30);

  // Heracles Easy Builder state
  const [herGroup, setHerGroup] = useState("Getting Started");
  const [herId, setHerId] = useState("first_wood");
  const [herTitle, setHerTitle] = useState("First Wood");
  const [herSub, setHerSub] = useState("Collect oak logs to craft basic tools");
  const [herIcon, setHerIcon] = useState("minecraft:oak_log");
  const [herTaskItem, setHerTaskItem] = useState("minecraft:oak_log");
  const [herTaskCount, setHerTaskCount] = useState(8);
  const [herRewardItem, setHerRewardItem] = useState("minecraft:torch");
  const [herRewardCount, setHerRewardCount] = useState(8);

  // Argonauts (Odyssey Parties & Guilds) Easy Builder state
  const [argMaxParty, setArgMaxParty] = useState(8);
  const [argMaxGuild, setArgMaxGuild] = useState(32);
  const [argFriendlyFire, setArgFriendlyFire] = useState(false);
  const [argEnableChat, setArgEnableChat] = useState(true);

  // Cadmus (Odyssey Chunk Claiming) Easy Builder state
  const [cadMaxClaims, setCadMaxClaims] = useState(100);
  const [cadMaxChunkLoad, setCadMaxChunkLoad] = useState(16);
  const [cadPreventExplosions, setCadPreventExplosions] = useState(true);
  const [cadPreventMobGriefing, setCadPreventMobGriefing] = useState(true);
  const [cadOfflineProtection, setCadOfflineProtection] = useState(true);

  // Prometheus (Odyssey Permissions & Ranks) Easy Builder state
  const [promRoleId, setPromRoleId] = useState("vip");
  const [promRoleName, setPromRoleName] = useState("VIP");
  const [promPrefix, setPromPrefix] = useState("[VIP] ");
  const [promColor, setPromColor] = useState("#d4f36a");
  const [promHomeLimit, setPromHomeLimit] = useState(5);
  const [promPerms, setPromPerms] = useState("prometheus.home, prometheus.tpa, cadmus.claim");

  async function refreshAssets() {
    try {
      const res = await invoke<StudioAssetsSummary>("scan_studio_assets_cmd", {
        path: workspacePath,
      });
      setAssets(res);
    } catch (err) {
      onStatus(`Failed to scan studio assets: ${err}`);
    }
  }

  useEffect(() => {
    refreshAssets();
  }, [workspacePath]);

  useEffect(() => {
    setMode(defaultMode);
  }, [defaultMode]);

  function selectGroup(g: StudioGroup) {
    setGroup(g);
    if (g === "scripting") setSub("kubejs");
    else if (g === "ui_menus") setSub("fancymenu");
    else if (g === "ftb") setSub("ftbquests");
    else if (g === "odyssey") setSub("heracles");
    else setSub("other_progression");
    setActiveFile(null);
    setFileDirty(false);
  }

  const currentFileList = useMemo(() => {
    switch (sub) {
      case "kubejs":
        return assets.kubejs_scripts;
      case "other_scripting":
        return assets.other_scripting;
      case "fancymenu":
        return assets.fancymenu_layouts;
      case "other_ui":
        return assets.other_ui_configs;
      case "ftbquests":
        return assets.ftbquests_chapters;
      case "ftbchunks":
        return assets.ftbchunks_configs;
      case "ftbranks":
        return assets.ftbranks_configs;
      case "ftbteams":
        return assets.ftbteams_essentials_configs;
      case "heracles":
        return assets.heracles_quests;
      case "argonauts":
        return assets.argonauts_configs;
      case "cadmus":
        return assets.cadmus_configs;
      case "prometheus":
        return assets.prometheus_configs;
      case "other_progression":
        return assets.other_progression;
    }
  }, [sub, assets]);

  async function openFile(relPath: string) {
    try {
      const txt = await invoke<string>("read_workspace_file_cmd", {
        path: workspacePath,
        relativePath: relPath,
      });
      setActiveFile(relPath);
      setFileContent(txt);
      setFileDirty(false);
    } catch (err) {
      onStatus(`Cannot open ${relPath}: ${err}`);
    }
  }

  async function saveActiveFile() {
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
      onStatus(`Save failed: ${err}`);
    }
  }

  // --- Generators for Easy Mode Builders ---

  const generatedKubeJs = useMemo(() => {
    if (kjsAction === "remove") {
      return `ServerEvents.recipes(event => {\n  event.remove({ output: '${kjsOutput.trim()}' })\n})\n`;
    }
    if (kjsAction === "tag") {
      return `ServerEvents.tags('item', event => {\n  event.add('${kjsTagName.trim()}', '${kjsOutput.trim()}')\n})\n`;
    }
    if (kjsAction === "shapeless") {
      const inputs = kjsGrid.map((s) => s.trim()).filter(Boolean);
      const list = inputs.length > 0 ? inputs.map((i) => `'${i}'`).join(", ") : "'minecraft:dirt'";
      return `ServerEvents.recipes(event => {\n  event.shapeless(Item.of('${kjsOutput.trim()}', ${kjsCount}), [${list}])\n})\n`;
    }
    // Shaped 3x3 grid
    const symbols = ["A", "B", "C", "D", "E", "F", "G", "H", "I"];
    const itemToSym = new Map<string, string>();
    const rows = ["", "", ""];
    for (let i = 0; i < 9; i++) {
      const item = kjsGrid[i].trim();
      const r = Math.floor(i / 3);
      if (!item) {
        rows[r] += " ";
      } else {
        if (!itemToSym.has(item)) {
          itemToSym.set(item, symbols[itemToSym.size]);
        }
        rows[r] += itemToSym.get(item);
      }
    }
    const keyLines = Array.from(itemToSym.entries())
      .map(([item, sym]) => `    ${sym}: '${item}'`)
      .join(",\n");
    return `ServerEvents.recipes(event => {\n  event.shaped(Item.of('${kjsOutput.trim()}', ${kjsCount}), [\n    '${rows[0]}',\n    '${rows[1]}',\n    '${rows[2]}'\n  ], {\n${keyLines || "    A: 'minecraft:cobblestone'"}\n  })\n})\n`;
  }, [kjsAction, kjsOutput, kjsCount, kjsGrid, kjsTagName]);

  const generatedFancyMenu = useMemo(() => {
    let out = `type = fancymenu_layout\n\nlayout-meta {\n  identifier = ${fmScreen}\n  render_custom_elements_behind_vanilla = false\n}\n`;
    if (fmBgImage.trim()) {
      out += `\ncustomization {\n  action = setbackgroundoptions\n  background_path = ${fmBgImage.trim()}\n}\n`;
    }
    for (const btn of fmButtons) {
      out += `\nelement {\n  element_type = custom_button\n  label = ${btn.label}\n  x = ${btn.x}\n  y = ${btn.y}\n  width = 120\n  height = 20\n  button_action = ${btn.action}\n  button_value = ${btn.value}\n}\n`;
    }
    return out;
  }, [fmScreen, fmBgImage, fmButtons]);

  const generatedFtbQuest = useMemo(() => {
    const idHex = Math.floor(Math.random() * 0xffff_ffff)
      .toString(16)
      .toUpperCase()
      .padStart(8, "0");
    return `{\n  id: "${idHex}"\n  group: ""\n  order_index: 0\n  filename: "${ftbFile.split("/").pop()?.replace(".snbt", "") ?? "chapter"}"\n  title: "${ftbChapterTitle}"\n  default_quest_shape: ""\n  quests: [\n    {\n      title: "${ftbQuestTitle}"\n      subtitle: "${ftbQuestSub}"\n      icon: "${ftbIcon}"\n      x: 0.0d\n      y: 0.0d\n      tasks: [{\n        id: "T${idHex}"\n        type: "item"\n        item: "${ftbTaskItem}"\n        count: ${ftbTaskCount}L\n      }]\n      rewards: [\n        {\n          id: "R${idHex}"\n          type: "item"\n          item: "${ftbRewardItem}"\n        }\n        {\n          id: "X${idHex}"\n          type: "xp"\n          xp: ${ftbRewardXp}\n        }\n      ]\n    }\n  ]\n}\n`;
  }, [ftbFile, ftbChapterTitle, ftbQuestTitle, ftbQuestSub, ftbIcon, ftbTaskItem, ftbTaskCount, ftbRewardItem, ftbRewardXp]);

  const generatedHeracles = useMemo(() => {
    return JSON.stringify(
      {
        dependencies: [],
        tasks: {
          collect_item: {
            type: "heracles:item",
            item: herTaskItem,
            amount: herTaskCount,
            collection: "AUTOMATIC",
          },
        },
        rewards: {
          give_reward: {
            type: "heracles:item",
            item: { id: herRewardItem, count: herRewardCount },
          },
        },
        display: {
          title: herTitle,
          subtitle: { text: herSub },
          icon: { item: { id: herIcon, count: 1 }, type: "heracles:item" },
          groups: {
            [herGroup]: { position: [0, 0] },
          },
        },
        settings: {
          showDependencyArrow: true,
          repeatable: false,
          autoClaimRewards: false,
        },
      },
      null,
      2
    );
  }, [herGroup, herTitle, herSub, herIcon, herTaskItem, herTaskCount, herRewardItem, herRewardCount]);

  const generatedFtbChunks = useMemo(
    () =>
      `{\n  max_claimed_chunks: ${ftbcMaxClaims}\n  max_force_loaded_chunks: ${ftbcMaxForceLoad}\n  disable_protection: ${ftbcDisableProtection}\n  fake_players: ${ftbcFakePlayers}\n}\n`,
    [ftbcMaxClaims, ftbcMaxForceLoad, ftbcDisableProtection, ftbcFakePlayers]
  );

  const generatedFtbRanks = useMemo(
    () =>
      `{\n  ${ftbrId.toLowerCase().replace(/[^a-z0-9_]+/g, "_") || "rank"}: {\n    name: "${ftbrName}"\n    power: ${ftbrPower}\n    ftbranks.name_format: "${ftbrFormat}"\n    ftbchunks.max_claimed: ${ftbrMaxClaims}\n    ftbessentials.home.max: ${ftbrMaxHomes}\n  }\n}\n`,
    [ftbrId, ftbrName, ftbrPower, ftbrFormat, ftbrMaxClaims, ftbrMaxHomes]
  );

  const generatedFtbEssentials = useMemo(
    () =>
      `{\n  teleportation: {\n    home: { enabled: ${ftbeHome}, cooldown: ${ftbeCooldown} }\n    back: { enabled: ${ftbeBack}, cooldown: ${ftbeCooldown} }\n    tpa: { enabled: ${ftbeTpa}, cooldown: ${ftbeCooldown} }\n    rtp: { enabled: ${ftbeRtp}, cooldown: ${ftbeCooldown * 2} }\n  }\n}\n`,
    [ftbeHome, ftbeBack, ftbeTpa, ftbeRtp, ftbeCooldown]
  );

  async function handleSaveFtbChunks() {
    const path = "config/ftbchunks-world.snbt";
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: path,
      content: generatedFtbChunks,
    });
    onStatus(`Saved FTB Chunks config to ${path}`);
    refreshAssets();
  }

  async function handleSaveFtbRanks() {
    const path = "config/ftbranks/ranks.snbt";
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: path,
      content: generatedFtbRanks,
    });
    onStatus(`Saved FTB Ranks config to ${path}`);
    refreshAssets();
  }

  async function handleSaveFtbEssentials() {
    const path = "config/ftbessentials.snbt";
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: path,
      content: generatedFtbEssentials,
    });
    onStatus(`Saved FTB Essentials config to ${path}`);
    refreshAssets();
  }

  const generatedArgonauts = useMemo(
    () =>
      JSON.stringify(
        {
          parties: {
            maxMembers: argMaxParty,
            friendlyFire: argFriendlyFire,
            enableChat: argEnableChat,
          },
          guilds: {
            maxMembers: argMaxGuild,
            friendlyFire: argFriendlyFire,
            enableChat: argEnableChat,
          },
        },
        null,
        2
      ),
    [argMaxParty, argMaxGuild, argFriendlyFire, argEnableChat]
  );

  const generatedCadmus = useMemo(
    () =>
      JSON.stringify(
        {
          maxClaims: cadMaxClaims,
          maxChunkLoaded: cadMaxChunkLoad,
          preventExplosionsInClaims: cadPreventExplosions,
          preventMobGriefingInClaims: cadPreventMobGriefing,
          offlineProtection: cadOfflineProtection,
        },
        null,
        2
      ),
    [
      cadMaxClaims,
      cadMaxChunkLoad,
      cadPreventExplosions,
      cadPreventMobGriefing,
      cadOfflineProtection,
    ]
  );

  const generatedPrometheus = useMemo(() => {
    const permsObj: Record<string, boolean> = {};
    for (const p of promPerms
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean)) {
      permsObj[p] = true;
    }
    return JSON.stringify(
      {
        id: promRoleId,
        display: {
          name: promRoleName,
          prefix: promPrefix,
          color: promColor,
        },
        options: {
          homeLimit: promHomeLimit,
        },
        permissions: permsObj,
      },
      null,
      2
    );
  }, [promRoleId, promRoleName, promPrefix, promColor, promHomeLimit, promPerms]);

  async function handleSaveArgonauts() {
    const path = "config/argonauts.json";
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: path,
      content: generatedArgonauts,
    });
    onStatus(`Saved Argonauts config to ${path}`);
    refreshAssets();
  }

  async function handleSaveCadmus() {
    const path = "config/cadmus.json";
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: path,
      content: generatedCadmus,
    });
    onStatus(`Saved Cadmus config to ${path}`);
    refreshAssets();
  }

  async function handleSavePrometheus() {
    const safeId = promRoleId.toLowerCase().replace(/[^a-z0-9_-]+/g, "_") || "role";
    const path = `config/prometheus/roles/${safeId}.json`;
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: path,
      content: generatedPrometheus,
    });
    onStatus(`Saved Prometheus role to ${path}`);
    refreshAssets();
  }

  async function handleAppendKubeJs() {
    let existing = "";
    try {
      existing = await invoke<string>("read_workspace_file_cmd", {
        path: workspacePath,
        relativePath: kjsFile,
      });
    } catch {
      // new file
    }
    const next = existing.trim() ? `${existing.trimEnd()}\n\n${generatedKubeJs}` : generatedKubeJs;
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: kjsFile,
      content: next,
    });
    onStatus(`Wrote KubeJS snippet to ${kjsFile}`);
    refreshAssets();
  }

  async function handleSaveFancyMenu() {
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: fmFile,
      content: generatedFancyMenu,
    });
    onStatus(`Saved FancyMenu layout to ${fmFile}`);
    refreshAssets();
  }

  async function handleObliterateItem() {
    const id = obliterateItem.trim();
    if (!id) return;
    const path = "config/item_obliterator.json5";
    let raw = "";
    try {
      raw = await invoke<string>("read_workspace_file_cmd", {
        path: workspacePath,
        relativePath: path,
      });
    } catch {
      raw = `{\n  "blacklisted_items": [\n  ]\n}\n`;
    }
    const updated = raw.includes('"blacklisted_items"')
      ? raw.replace(/"blacklisted_items"\s*:\s*\[/, `"blacklisted_items": [\n    "${id}",`)
      : `${raw}\n// Obliterated: ${id}\n`;
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: path,
      content: updated,
    });
    setObliterateItem("");
    onStatus(`Added ${id} to ${path}`);
    refreshAssets();
  }

  async function handleSaveFtbQuest() {
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: ftbFile,
      content: generatedFtbQuest,
    });
    onStatus(`Saved FTB Quests chapter to ${ftbFile}`);
    refreshAssets();
  }

  async function handleSaveHeracles() {
    const safeGroup = herGroup.toLowerCase().replace(/[^a-z0-9_-]+/g, "_");
    const safeId = herId.toLowerCase().replace(/[^a-z0-9_-]+/g, "_");
    const questPath = `config/heracles/quests/${safeGroup}/${safeId}.json`;
    await invoke("write_workspace_file_cmd", {
      path: workspacePath,
      relativePath: questPath,
      content: generatedHeracles,
    });
    // Ensure group is listed in config/heracles/groups.txt
    let groupsTxt = "";
    try {
      groupsTxt = await invoke<string>("read_workspace_file_cmd", {
        path: workspacePath,
        relativePath: "config/heracles/groups.txt",
      });
    } catch {
      // new file
    }
    if (!groupsTxt.split("\n").map((l) => l.trim()).includes(herGroup)) {
      const nextGroups = groupsTxt.trim() ? `${groupsTxt.trimEnd()}\n${herGroup}\n` : `${herGroup}\n`;
      await invoke("write_workspace_file_cmd", {
        path: workspacePath,
        relativePath: "config/heracles/groups.txt",
        content: nextGroups,
      });
    }
    onStatus(`Saved Heracles quest to ${questPath}`);
    refreshAssets();
  }

  return (
    <div className="h-full flex flex-col min-h-0 bg-[var(--bg-well)] text-[var(--ink)]">
      {/* Top Studio Header */}
      <div className="px-4 py-3 border-b border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          {(
            [
              ["configs", "Config Editor", SlidersHorizontal],
              ["scripting", "Scripting & Recipes", Code2],
              ["ui_menus", "UI & Menus", Layout],
              ["ftb", "FTB Suite", Shield],
              ["odyssey", "Odyssey Suite", Compass],
              ["guides", "Guides & Stages", BookOpen],
            ] as [StudioGroup, string, typeof Code2][]
          ).map(([g, label, Icon]) => (
            <button
              key={g}
              type="button"
              onClick={() => selectGroup(g)}
              className={`px-3 py-1.5 rounded-[4px] text-xs font-medium inline-flex items-center gap-2 transition-colors ${
                group === g
                  ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  : "bg-[var(--surface-2)] text-[var(--muted)] hover:text-[var(--ink)] border border-[var(--border)]"
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              <span>{label}</span>
            </button>
          ))}
        </div>

        <div className="flex items-center gap-2">
          <div className="inline-flex rounded-[4px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)] text-xs">
            <button
              type="button"
              onClick={() => setMode("easy")}
              className={`px-2.5 py-1 rounded-[3px] inline-flex items-center gap-1 ${
                mode === "easy"
                  ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  : "text-[var(--muted)] hover:text-[var(--ink)]"
              }`}
            >
              <Sparkles className="w-3 h-3" />
              <span>Easy Builder</span>
            </button>
            <button
              type="button"
              onClick={() => setMode("advanced")}
              className={`px-2.5 py-1 rounded-[3px] ${
                mode === "advanced"
                  ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  : "text-[var(--muted)] hover:text-[var(--ink)]"
              }`}
            >
              Advanced Code
            </button>
          </div>
          {onClose && (
            <button
              type="button"
              onClick={onClose}
              className="text-xs text-[var(--muted)] hover:text-[var(--ink)] px-2"
            >
              Close
            </button>
          )}
        </div>
      </div>

      {/* Sub-Editor Pill Bar */}
      {group !== "configs" && (
      <div className="px-4 py-2 border-b border-[var(--border)] bg-[var(--surface)] flex items-center justify-between gap-2 text-xs">
        <div className="flex flex-wrap items-center gap-1.5">
          {group === "scripting" && (
            <>
              <SubPill active={sub === "kubejs"} onClick={() => setSub("kubejs")} label={`KubeJS (${assets.kubejs_scripts.length})`} />
              <SubPill active={sub === "other_scripting"} onClick={() => setSub("other_scripting")} label={`Custom Machinery / Scripts (${assets.other_scripting.length})`} />
            </>
          )}
          {group === "ui_menus" && (
            <>
              <SubPill active={sub === "fancymenu"} onClick={() => setSub("fancymenu")} label={`FancyMenu (${assets.fancymenu_layouts.length})`} />
              <SubPill active={sub === "other_ui"} onClick={() => setSub("other_ui")} label={`Drippy / Item Obliterator / Controlling (${assets.other_ui_configs.length})`} />
            </>
          )}
          {group === "ftb" && (
            <>
              <SubPill active={sub === "ftbquests"} onClick={() => setSub("ftbquests")} label={`FTB Quests (${assets.ftbquests_chapters.length})`} />
              <SubPill active={sub === "ftbchunks"} onClick={() => setSub("ftbchunks")} label={`FTB Chunks (${assets.ftbchunks_configs.length})`} />
              <SubPill active={sub === "ftbranks"} onClick={() => setSub("ftbranks")} label={`FTB Ranks (${assets.ftbranks_configs.length})`} />
              <SubPill active={sub === "ftbteams"} onClick={() => setSub("ftbteams")} label={`FTB Teams & Essentials (${assets.ftbteams_essentials_configs.length})`} />
            </>
          )}
          {group === "odyssey" && (
            <>
              <SubPill active={sub === "heracles"} onClick={() => setSub("heracles")} label={`Heracles Quests (${assets.heracles_quests.length})`} />
              <SubPill active={sub === "argonauts"} onClick={() => setSub("argonauts")} label={`Argonauts Teams (${assets.argonauts_configs.length})`} />
              <SubPill active={sub === "cadmus"} onClick={() => setSub("cadmus")} label={`Cadmus Claims (${assets.cadmus_configs.length})`} />
              <SubPill active={sub === "prometheus"} onClick={() => setSub("prometheus")} label={`Prometheus Ranks (${assets.prometheus_configs.length})`} />
            </>
          )}
          {group === "guides" && (
            <SubPill active={sub === "other_progression"} onClick={() => setSub("other_progression")} label={`Patchouli & Game Stages (${assets.other_progression.length})`} />
          )}
        </div>
        <button
          type="button"
          onClick={refreshAssets}
          className="text-[11px] text-[var(--muted)] hover:text-[var(--accent)] inline-flex items-center gap-1"
        >
          <RefreshCw className="w-3 h-3" />
          <span>Rescan</span>
        </button>
      </div>
      )}

      {/* BODY: CONFIG EDITOR OR EASY BUILDER vs ADVANCED CODE EDITOR */}
      {group === "configs" ? (
        <div className="flex-1 flex flex-col min-h-0 p-5 overflow-hidden">
          <ConfigEditor
            workspacePath={workspacePath}
            editors={externalEditors}
            onStatus={onStatus}
          />
        </div>
      ) : mode === "easy" ? (
        <div className="flex-1 overflow-auto p-6">
          {/* 1. KUBEJS EASY SUB-EDITOR */}
          {sub === "kubejs" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-4 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  KubeJS Visual Recipe &amp; Tag Builder
                </h3>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Action</span>
                    <select
                      value={kjsAction}
                      onChange={(e) => setKjsAction(e.target.value as typeof kjsAction)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-[var(--ink)]"
                    >
                      <option value="shaped">Shaped 3×3 Recipe</option>
                      <option value="shapeless">Shapeless Recipe</option>
                      <option value="remove">Remove Recipe</option>
                      <option value="tag">Add Item Tag</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Target Script File</span>
                    <input
                      type="text"
                      value={kjsFile}
                      onChange={(e) => setKjsFile(e.target.value)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-[var(--ink)]"
                    />
                  </label>
                </div>

                <div className="grid grid-cols-3 gap-2">
                  <label className="col-span-2 space-y-1">
                    <span className="text-[var(--muted)]">
                      {kjsAction === "remove" ? "Item ID to Remove" : "Output Item ID"}
                    </span>
                    <input
                      type="text"
                      value={kjsOutput}
                      onChange={(e) => setKjsOutput(e.target.value)}
                      placeholder="minecraft:diamond"
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-[var(--ink)]"
                    />
                  </label>
                  {(kjsAction === "shaped" || kjsAction === "shapeless") && (
                    <label className="space-y-1">
                      <span className="text-[var(--muted)]">Count</span>
                      <input
                        type="number"
                        min={1}
                        max={64}
                        value={kjsCount}
                        onChange={(e) => setKjsCount(Math.max(1, parseInt(e.target.value, 10) || 1))}
                        className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-[var(--ink)]"
                      />
                    </label>
                  )}
                </div>

                {kjsAction === "tag" && (
                  <label className="block space-y-1">
                    <span className="text-[var(--muted)]">Tag ID</span>
                    <input
                      type="text"
                      value={kjsTagName}
                      onChange={(e) => setKjsTagName(e.target.value)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-[var(--ink)]"
                    />
                  </label>
                )}

                {(kjsAction === "shaped" || kjsAction === "shapeless") && (
                  <div className="space-y-1.5">
                    <span className="text-[var(--muted)]">
                      3×3 Crafting Grid (enter item IDs like <code>minecraft:iron_ingot</code>)
                    </span>
                    <div className="grid grid-cols-3 gap-1.5">
                      {kjsGrid.map((cell, idx) => (
                        <input
                          key={idx}
                          type="text"
                          value={cell}
                          onChange={(e) =>
                            setKjsGrid((prev) =>
                              prev.map((v, i) => (i === idx ? e.target.value : v))
                            )
                          }
                          placeholder={`Slot ${idx + 1}`}
                          className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-2 font-mono text-[10px] text-[var(--ink)] placeholder:text-[var(--faint)]"
                        />
                      ))}
                    </div>
                  </div>
                )}

                <button
                  type="button"
                  onClick={handleAppendKubeJs}
                  className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                >
                  Append &amp; Save to KubeJS Script
                </button>
              </div>

              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated KubeJS Preview</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto whitespace-pre-wrap">
                  {generatedKubeJs}
                </pre>
              </div>
            </div>
          )}

          {/* 2. FANCYMENU EASY SUB-EDITOR */}
          {sub === "fancymenu" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-4 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  FancyMenu Visual Layout Builder
                </h3>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Target Screen</span>
                    <select
                      value={fmScreen}
                      onChange={(e) => setFmScreen(e.target.value)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 text-[var(--ink)]"
                    >
                      <option value="title_screen">Title Screen</option>
                      <option value="pause_screen">Pause Screen</option>
                      <option value="select_world_screen">World Select</option>
                      <option value="join_multiplayer_screen">Multiplayer</option>
                    </select>
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Layout File</span>
                    <input
                      type="text"
                      value={fmFile}
                      onChange={(e) => setFmFile(e.target.value)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-[var(--ink)]"
                    />
                  </label>
                </div>

                <label className="block space-y-1">
                  <span className="text-[var(--muted)]">Custom Background Image Path (optional)</span>
                  <input
                    type="text"
                    value={fmBgImage}
                    onChange={(e) => setFmBgImage(e.target.value)}
                    placeholder="config/fancymenu/assets/bg.png"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-[var(--ink)]"
                  />
                </label>

                <div className="space-y-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[var(--muted)]">Custom Buttons</span>
                    <button
                      type="button"
                      onClick={() =>
                        setFmButtons((prev) => [
                          ...prev,
                          { label: "New Button", action: "openlink", value: "https://", x: 10, y: 10 + prev.length * 26 },
                        ])
                      }
                      className="text-[var(--accent)] inline-flex items-center gap-1"
                    >
                      <Plus className="w-3 h-3" /> Add Button
                    </button>
                  </div>
                  {fmButtons.map((b, i) => (
                    <div key={i} className="p-2.5 rounded-[4px] bg-[var(--bg-well)] border border-[var(--border)] space-y-1.5">
                      <div className="flex gap-1.5">
                        <input
                          type="text"
                          value={b.label}
                          onChange={(e) =>
                            setFmButtons((prev) =>
                              prev.map((x, idx) => (idx === i ? { ...x, label: e.target.value } : x))
                            )
                          }
                          placeholder="Label"
                          className="flex-1 bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1"
                        />
                        <select
                          value={b.action}
                          onChange={(e) =>
                            setFmButtons((prev) =>
                              prev.map((x, idx) => (idx === i ? { ...x, action: e.target.value } : x))
                            )
                          }
                          className="bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1"
                        >
                          <option value="openlink">Open Link</option>
                          <option value="joingame">Join Server</option>
                          <option value="opencustomgui">Open GUI</option>
                        </select>
                        <button
                          type="button"
                          onClick={() => setFmButtons((prev) => prev.filter((_, idx) => idx !== i))}
                          className="text-[var(--danger)] px-1"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                      <input
                        type="text"
                        value={b.value}
                        onChange={(e) =>
                          setFmButtons((prev) =>
                            prev.map((x, idx) => (idx === i ? { ...x, value: e.target.value } : x))
                          )
                        }
                        placeholder="URL / Server IP / GUI ID"
                        className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 font-mono text-[11px]"
                      />
                    </div>
                  ))}
                </div>

                <button
                  type="button"
                  onClick={handleSaveFancyMenu}
                  className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                >
                  Save FancyMenu Layout (.txt)
                </button>
              </div>

              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated FancyMenu Layout</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto whitespace-pre-wrap">
                  {generatedFancyMenu}
                </pre>
              </div>
            </div>
          )}

          {/* OTHER UI (Item Obliterator Quick-Ban + Drippy/Controlling) */}
          {sub === "other_ui" && (
            <div className="max-w-2xl mx-auto studio-card rounded-[4px] p-5 space-y-4 text-xs">
              <h3 className="text-sm font-semibold text-[var(--ink)]">
                Item Obliterator Quick-Ban &amp; UI Configs
              </h3>
              <p className="text-[var(--muted)]">
                Quickly blacklist overpowered or duplicate items in <code>config/item_obliterator.json5</code>, or switch to Advanced Code mode to edit Drippy Loading Screen &amp; Controlling configs.
              </p>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={obliterateItem}
                  onChange={(e) => setObliterateItem(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && handleObliterateItem()}
                  placeholder="Item ID to obliterate (e.g. minecraft:elytra)…"
                  className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-2 font-mono text-[var(--ink)]"
                />
                <button
                  type="button"
                  onClick={handleObliterateItem}
                  className="px-4 py-2 rounded-[3px] bg-[var(--danger)] text-[var(--accent-ink)] font-semibold"
                >
                  Obliterate Item
                </button>
              </div>
            </div>
          )}

          {/* 3. FTB QUESTS EASY SUB-EDITOR */}
          {sub === "ftbquests" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-3 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  FTB Quests Chapter &amp; Quest Builder
                </h3>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Chapter SNBT File</span>
                    <input type="text" value={ftbFile} onChange={(e) => setFtbFile(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Chapter Title</span>
                    <input type="text" value={ftbChapterTitle} onChange={(e) => setFtbChapterTitle(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Quest Title</span>
                    <input type="text" value={ftbQuestTitle} onChange={(e) => setFtbQuestTitle(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Icon Item ID</span>
                    <input type="text" value={ftbIcon} onChange={(e) => setFtbIcon(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <label className="block space-y-1">
                  <span className="text-[var(--muted)]">Subtitle</span>
                  <input type="text" value={ftbQuestSub} onChange={(e) => setFtbQuestSub(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                </label>
                <div className="grid grid-cols-3 gap-2">
                  <label className="col-span-2 space-y-1">
                    <span className="text-[var(--muted)]">Task Item ID</span>
                    <input type="text" value={ftbTaskItem} onChange={(e) => setFtbTaskItem(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Count</span>
                    <input type="number" min={1} value={ftbTaskCount} onChange={(e) => setFtbTaskCount(Math.max(1, parseInt(e.target.value, 10) || 1))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <div className="grid grid-cols-3 gap-2">
                  <label className="col-span-2 space-y-1">
                    <span className="text-[var(--muted)]">Reward Item ID</span>
                    <input type="text" value={ftbRewardItem} onChange={(e) => setFtbRewardItem(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">XP Reward</span>
                    <input type="number" min={0} value={ftbRewardXp} onChange={(e) => setFtbRewardXp(Math.max(0, parseInt(e.target.value, 10) || 0))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <button
                  type="button"
                  onClick={handleSaveFtbQuest}
                  className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                >
                  Save FTB Quests Chapter (.snbt)
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated SNBT Preview</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto whitespace-pre-wrap">
                  {generatedFtbQuest}
                </pre>
              </div>
            </div>
          )}

          {/* 4. HERACLES EASY SUB-EDITOR */}
          {sub === "heracles" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-3 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  Heracles Quest JSON Builder
                </h3>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Quest Group</span>
                    <input type="text" value={herGroup} onChange={(e) => setHerGroup(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Quest File ID</span>
                    <input type="text" value={herId} onChange={(e) => setHerId(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Title</span>
                    <input type="text" value={herTitle} onChange={(e) => setHerTitle(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Icon Item ID</span>
                    <input type="text" value={herIcon} onChange={(e) => setHerIcon(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <label className="block space-y-1">
                  <span className="text-[var(--muted)]">Subtitle</span>
                  <input type="text" value={herSub} onChange={(e) => setHerSub(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                </label>
                <div className="grid grid-cols-3 gap-2">
                  <label className="col-span-2 space-y-1">
                    <span className="text-[var(--muted)]">Task Item ID</span>
                    <input type="text" value={herTaskItem} onChange={(e) => setHerTaskItem(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Amount</span>
                    <input type="number" min={1} value={herTaskCount} onChange={(e) => setHerTaskCount(Math.max(1, parseInt(e.target.value, 10) || 1))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <div className="grid grid-cols-3 gap-2">
                  <label className="col-span-2 space-y-1">
                    <span className="text-[var(--muted)]">Reward Item ID</span>
                    <input type="text" value={herRewardItem} onChange={(e) => setHerRewardItem(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Count</span>
                    <input type="number" min={1} value={herRewardCount} onChange={(e) => setHerRewardCount(Math.max(1, parseInt(e.target.value, 10) || 1))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <button
                  type="button"
                  onClick={handleSaveHeracles}
                  className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                >
                  Save Heracles Quest (.json)
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated Heracles JSON</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto whitespace-pre-wrap">
                  {generatedHeracles}
                </pre>
              </div>
            </div>
          )}

          {/* FTB CHUNKS EASY SUB-EDITOR */}
          {sub === "ftbchunks" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-4 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  FTB Chunks — Claiming &amp; Force-Load Builder
                </h3>
                <div className="grid grid-cols-2 gap-3">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Max Claimed Chunks</span>
                    <input type="number" min={1} value={ftbcMaxClaims} onChange={(e) => setFtbcMaxClaims(Math.max(1, parseInt(e.target.value, 10) || 1))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Max Force-Loaded</span>
                    <input type="number" min={0} value={ftbcMaxForceLoad} onChange={(e) => setFtbcMaxForceLoad(Math.max(0, parseInt(e.target.value, 10) || 0))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono" />
                  </label>
                </div>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Allow Fake Players (Deployers, Quarries)</span>
                  <input type="checkbox" checked={ftbcFakePlayers} onChange={(e) => setFtbcFakePlayers(e.target.checked)} className="accent-[var(--accent)]" />
                </label>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Disable Chunk Protection Globally</span>
                  <input type="checkbox" checked={ftbcDisableProtection} onChange={(e) => setFtbcDisableProtection(e.target.checked)} className="accent-[var(--accent)]" />
                </label>
                <button type="button" onClick={handleSaveFtbChunks} className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold">
                  Save config/ftbchunks-world.snbt
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated FTB Chunks SNBT</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto">
                  {generatedFtbChunks}
                </pre>
              </div>
            </div>
          )}

          {/* FTB RANKS EASY SUB-EDITOR */}
          {sub === "ftbranks" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-3 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  FTB Ranks — Rank &amp; Permission Builder
                </h3>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Rank ID</span>
                    <input type="text" value={ftbrId} onChange={(e) => setFtbrId(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Display Name</span>
                    <input type="text" value={ftbrName} onChange={(e) => setFtbrName(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Power Level</span>
                    <input type="number" value={ftbrPower} onChange={(e) => setFtbrPower(parseInt(e.target.value, 10) || 0)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Max Homes</span>
                    <input type="number" min={0} value={ftbrMaxHomes} onChange={(e) => setFtbrMaxHomes(Math.max(0, parseInt(e.target.value, 10) || 0))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Chat Format</span>
                    <input type="text" value={ftbrFormat} onChange={(e) => setFtbrFormat(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">FTB Chunks Max Claims</span>
                    <input type="number" min={0} value={ftbrMaxClaims} onChange={(e) => setFtbrMaxClaims(Math.max(0, parseInt(e.target.value, 10) || 0))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <button type="button" onClick={handleSaveFtbRanks} className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold">
                  Save config/ftbranks/ranks.snbt
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated FTB Ranks SNBT</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto">
                  {generatedFtbRanks}
                </pre>
              </div>
            </div>
          )}

          {/* FTB TEAMS & ESSENTIALS EASY SUB-EDITOR */}
          {sub === "ftbteams" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-3 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  FTB Essentials &amp; Teams Config Builder
                </h3>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Enable /home &amp; /sethome</span>
                  <input type="checkbox" checked={ftbeHome} onChange={(e) => setFtbeHome(e.target.checked)} className="accent-[var(--accent)]" />
                </label>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Enable /back</span>
                  <input type="checkbox" checked={ftbeBack} onChange={(e) => setFtbeBack(e.target.checked)} className="accent-[var(--accent)]" />
                </label>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Enable /tpa</span>
                  <input type="checkbox" checked={ftbeTpa} onChange={(e) => setFtbeTpa(e.target.checked)} className="accent-[var(--accent)]" />
                </label>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Enable /rtp (Random Teleport)</span>
                  <input type="checkbox" checked={ftbeRtp} onChange={(e) => setFtbeRtp(e.target.checked)} className="accent-[var(--accent)]" />
                </label>
                <label className="block space-y-1">
                  <span className="text-[var(--muted)]">Command Cooldown (seconds)</span>
                  <input type="number" min={0} value={ftbeCooldown} onChange={(e) => setFtbeCooldown(Math.max(0, parseInt(e.target.value, 10) || 0))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono" />
                </label>
                <button type="button" onClick={handleSaveFtbEssentials} className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold">
                  Save config/ftbessentials.snbt
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated FTB Essentials SNBT</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto">
                  {generatedFtbEssentials}
                </pre>
              </div>
            </div>
          )}

          {/* 5. ARGONAUTS (ODYSSEY TEAMS & GUILDS) EASY SUB-EDITOR */}
          {sub === "argonauts" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-4 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  Argonauts — Parties &amp; Guilds Config Builder
                </h3>
                <div className="grid grid-cols-2 gap-3">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Max Party Members</span>
                    <input
                      type="number"
                      min={1}
                      value={argMaxParty}
                      onChange={(e) => setArgMaxParty(Math.max(1, parseInt(e.target.value, 10) || 1))}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Max Guild Members</span>
                    <input
                      type="number"
                      min={1}
                      value={argMaxGuild}
                      onChange={(e) => setArgMaxGuild(Math.max(1, parseInt(e.target.value, 10) || 1))}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono"
                    />
                  </label>
                </div>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Allow Friendly Fire in Parties/Guilds</span>
                  <input
                    type="checkbox"
                    checked={argFriendlyFire}
                    onChange={(e) => setArgFriendlyFire(e.target.checked)}
                    className="accent-[var(--accent)]"
                  />
                </label>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Enable Party &amp; Guild Chat</span>
                  <input
                    type="checkbox"
                    checked={argEnableChat}
                    onChange={(e) => setArgEnableChat(e.target.checked)}
                    className="accent-[var(--accent)]"
                  />
                </label>
                <button
                  type="button"
                  onClick={handleSaveArgonauts}
                  className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                >
                  Save config/argonauts.json
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated Argonauts JSON</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto">
                  {generatedArgonauts}
                </pre>
              </div>
            </div>
          )}

          {/* 6. CADMUS (ODYSSEY CHUNK CLAIMING) EASY SUB-EDITOR */}
          {sub === "cadmus" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-4 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  Cadmus — Land Claiming &amp; Protection Builder
                </h3>
                <div className="grid grid-cols-2 gap-3">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Max Claims / Player</span>
                    <input
                      type="number"
                      min={1}
                      value={cadMaxClaims}
                      onChange={(e) => setCadMaxClaims(Math.max(1, parseInt(e.target.value, 10) || 1))}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono"
                    />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Max Chunk-Loaded</span>
                    <input
                      type="number"
                      min={0}
                      value={cadMaxChunkLoad}
                      onChange={(e) => setCadMaxChunkLoad(Math.max(0, parseInt(e.target.value, 10) || 0))}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono"
                    />
                  </label>
                </div>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Prevent Explosions in Claims</span>
                  <input
                    type="checkbox"
                    checked={cadPreventExplosions}
                    onChange={(e) => setCadPreventExplosions(e.target.checked)}
                    className="accent-[var(--accent)]"
                  />
                </label>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Prevent Mob Griefing in Claims</span>
                  <input
                    type="checkbox"
                    checked={cadPreventMobGriefing}
                    onChange={(e) => setCadPreventMobGriefing(e.target.checked)}
                    className="accent-[var(--accent)]"
                  />
                </label>
                <label className="flex items-center justify-between py-1">
                  <span className="text-[var(--ink-2)]">Offline Raid Protection</span>
                  <input
                    type="checkbox"
                    checked={cadOfflineProtection}
                    onChange={(e) => setCadOfflineProtection(e.target.checked)}
                    className="accent-[var(--accent)]"
                  />
                </label>
                <button
                  type="button"
                  onClick={handleSaveCadmus}
                  className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                >
                  Save config/cadmus.json
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated Cadmus JSON</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto">
                  {generatedCadmus}
                </pre>
              </div>
            </div>
          )}

          {/* 7. PROMETHEUS (ODYSSEY RANKS & PERMISSIONS) EASY SUB-EDITOR */}
          {sub === "prometheus" && (
            <div className="max-w-4xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-6">
              <div className="studio-card rounded-[4px] p-5 space-y-3 text-xs">
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  Prometheus — Role &amp; Permission Builder
                </h3>
                <div className="grid grid-cols-2 gap-2">
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Role ID</span>
                    <input type="text" value={promRoleId} onChange={(e) => setPromRoleId(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Display Name</span>
                    <input type="text" value={promRoleName} onChange={(e) => setPromRoleName(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Chat Prefix</span>
                    <input type="text" value={promPrefix} onChange={(e) => setPromPrefix(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                  <label className="space-y-1">
                    <span className="text-[var(--muted)]">Home Limit</span>
                    <input type="number" min={0} value={promHomeLimit} onChange={(e) => setPromHomeLimit(Math.max(0, parseInt(e.target.value, 10) || 0))} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                  </label>
                </div>
                <label className="block space-y-1">
                  <span className="text-[var(--muted)]">Role Color</span>
                  <input type="text" value={promColor} onChange={(e) => setPromColor(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                </label>
                <label className="block space-y-1">
                  <span className="text-[var(--muted)]">Permission Nodes (comma-separated)</span>
                  <input type="text" value={promPerms} onChange={(e) => setPromPerms(e.target.value)} className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono" />
                </label>
                <button
                  type="button"
                  onClick={handleSavePrometheus}
                  className="w-full py-2 rounded-[4px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                >
                  Save Prometheus Role (.json)
                </button>
              </div>
              <div className="studio-card rounded-[4px] p-5 flex flex-col space-y-2 text-xs">
                <span className="font-semibold text-[var(--muted)]">Generated Prometheus Role JSON</span>
                <pre className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded-[4px] p-3 font-mono text-[11px] text-[var(--accent)] overflow-auto">
                  {generatedPrometheus}
                </pre>
              </div>
            </div>
          )}

          {(sub === "other_scripting" || sub === "other_progression") && (
            <div className="max-w-2xl mx-auto studio-card rounded-[4px] p-6 text-center space-y-3 text-xs">
              <p className="text-[var(--muted)]">
                {sub === "other_scripting"
                  ? "Custom Machinery, CraftTweaker, and MultiblockTweaker files are edited directly in Advanced Code mode."
                  : "Patchouli Books and Game Stages files are edited directly in Advanced Code mode."}
              </p>
              <button
                type="button"
                onClick={() => setMode("advanced")}
                className="px-4 py-2 rounded-[4px] bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
              >
                Switch to Advanced Code Editor ({currentFileList.length} files)
              </button>
            </div>
          )}
        </div>
      ) : (
        /* ADVANCED CODE MODE FOR ALL SUB-EDITORS */
        <div className="flex-1 flex min-h-0">
          <aside className="w-64 shrink-0 border-r border-[var(--border)] bg-[var(--surface)] flex flex-col min-h-0">
            <div className="px-3 py-2 border-b border-[var(--border)] flex items-center justify-between text-xs text-[var(--muted)]">
              <span className="font-semibold uppercase tracking-wider">
                Files ({currentFileList.length})
              </span>
              <button
                type="button"
                title="Create new template file"
                onClick={() => setMode("easy")}
                className="text-[var(--accent)] hover:underline inline-flex items-center gap-1"
              >
                <FilePlus className="w-3.5 h-3.5" /> New
              </button>
            </div>
            <div className="flex-1 overflow-auto p-2 space-y-1 text-xs">
              {currentFileList.length === 0 ? (
                <p className="text-[var(--faint)] p-2">
                  No files found for this editor yet. Use Easy Builder to create
                  your first one!
                </p>
              ) : (
                currentFileList.map((rel) => (
                  <button
                    key={rel}
                    type="button"
                    onClick={() => openFile(rel)}
                    className={`w-full text-left px-2.5 py-1.5 rounded-[3px] font-mono text-[11px] truncate ${
                      activeFile === rel
                        ? "bg-[var(--accent-soft)] text-[var(--accent)] border border-[var(--accent-line)]"
                        : "text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
                    }`}
                  >
                    {rel}
                  </button>
                ))
              )}
            </div>
          </aside>

          <div className="flex-1 flex flex-col min-w-0">
            {activeFile ? (
              <>
                <div className="h-9 px-3 border-b border-[var(--border)] bg-[var(--surface)] flex items-center justify-between text-xs">
                  <span className="font-mono text-[var(--ink)] truncate">
                    {activeFile} {fileDirty ? "•" : ""}
                  </span>
                  <button
                    type="button"
                    onClick={saveActiveFile}
                    disabled={!fileDirty}
                    className="px-3 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold disabled:opacity-40 inline-flex items-center gap-1"
                  >
                    <Save className="w-3 h-3" /> Save (Ctrl+S)
                  </button>
                </div>
                <div
                  className="flex-1 min-h-0 overflow-auto select-text"
                  onKeyDown={(e) => {
                    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
                      e.preventDefault();
                      saveActiveFile();
                    }
                  }}
                >
                  <CodeMirror
                    value={fileContent}
                    height="100%"
                    theme={oneDark}
                    extensions={
                      activeFile.endsWith(".js") || activeFile.endsWith(".ts")
                        ? [javascript()]
                        : activeFile.endsWith(".json") || activeFile.endsWith(".json5")
                          ? [json()]
                          : []
                    }
                    onChange={(val) => {
                      setFileContent(val);
                      setFileDirty(true);
                    }}
                    style={{ fontSize: `${editorFontSize}px` }}
                    className="h-full"
                  />
                </div>
              </>
            ) : (
              <div className="flex-1 flex items-center justify-center text-xs text-[var(--faint)]">
                Select a file on the left to edit, or switch to Easy Builder to
                generate a new one visually.
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
});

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
      className={`px-2.5 py-1 rounded-full text-[11px] font-medium transition-colors ${
        active
          ? "bg-[var(--accent-soft)] text-[var(--accent)] border border-[var(--accent)]/35"
          : "bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--ink)] border border-[var(--border)]"
      }`}
    >
      {label}
    </button>
  );
}

import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Ban,
  Box,
  ExternalLink,
  FileJson,
  Flame,
  Hammer,
  Mountain,
  Plus,
  RefreshCw,
  Search,
  Shield,
  Sliders,
  Sparkles,
  Swords,
  Tag,
  Trash2,
  X,
} from "lucide-react";
import type { WorkspaceSnapshot } from "../types";

interface McDataLayout {
  mc_version: string;
  is_1_21_plus: boolean;
  pack_format: number;
  recipe_dir: string;
  loot_table_dir: string;
  item_tags_dir: string;
  block_tags_dir: string;
  damage_type_tags_dir: string;
  common_tag_ns: string;
}

interface RecipeSummary {
  id: string;
  recipe_type: string;
  result: string;
  source: string;
  mod_id: string;
  rel_path: string;
  is_override: boolean;
}

interface RecipeCollision {
  signature: string;
  recipe_ids: string[];
  outputs: string[];
  sources: string[];
}

interface MaterialUnifyGroup {
  material: string;
  tag_id: string;
  items: string[];
  mods: string[];
}

interface TagSummary {
  category: string;
  tag_id: string;
  values: string[];
  sources: string[];
  has_override: boolean;
}

interface StructureSetInfo {
  id: string;
  source: string;
  rel_path: string;
  is_override: boolean;
  salt: number | null;
  spacing: number | null;
  separation: number | null;
  structures: string[];
  duplicate_salt: boolean;
  crowded_warning: boolean;
}

interface PlacedFeatureInfo {
  id: string;
  mod_id: string;
  source: string;
  rel_path: string;
  is_override: boolean;
  feature: string;
  placement_count: number;
  is_ore_like: boolean;
}

interface LootDropEntry {
  pool: number;
  item: string;
  weight: number;
  rolls: unknown;
}

interface LootTableSummary {
  id: string;
  mod_id: string;
  table_kind: string;
  source: string;
  rel_path: string;
  is_override: boolean;
  drops: LootDropEntry[];
}

interface RpgGearEntry {
  item_id: string;
  display_name: string;
  mod_id: string;
  kind: string;
  attack_damage: number | null;
  attack_speed: number | null;
  dps: number | null;
  armor: number | null;
  toughness: number | null;
  durability: number | null;
  z_score: number | null;
  pct_vs_netherite: number | null;
  outlier_level: string;
}

interface DamageTypeSummary {
  id: string;
  mod_id: string;
  source: string;
  family: string;
  scaling: string;
  exhaustion: number;
  effects: string | null;
  rel_path: string;
  is_override: boolean;
}

interface DamageFamilyOverlap {
  family: string;
  damage_type_ids: string[];
  mod_count: number;
  overlap_warning: boolean;
}

interface RawDatapackNode {
  source: string;
  mod_id: string;
  category: string;
  resource_id: string;
  rel_path: string;
  is_override: boolean;
}

interface TweakerReport {
  layout: McDataLayout;
  scanned_jars: number;
  cache_hits: number;
  override_entries: number;
  vanilla_indexed: boolean;
  recipes: {
    total_recipes: number;
    items: RecipeSummary[];
    collisions: RecipeCollision[];
    unification_groups: MaterialUnifyGroup[];
  };
  tags: TagSummary[];
  worldgen: {
    structure_sets: StructureSetInfo[];
    placed_features: PlacedFeatureInfo[];
    duplicate_salt_count: number;
  };
  loot_tables: LootTableSummary[];
  rpg: {
    gear: RpgGearEntry[];
    damage_types: DamageTypeSummary[];
    damage_families: DamageFamilyOverlap[];
    outlier_count: number;
    overlapping_families: number;
    has_runtime_dump: boolean;
  };
  raw_entries: RawDatapackNode[];
}

interface PatchPreview {
  relative_path: string;
  before: string;
  after: string;
  is_new: boolean;
  unified_diff: string;
  applied: boolean;
}

type LensId = "recipes" | "tags" | "worldgen" | "loot" | "rpg" | "raw";
type SourceScope = "all" | "mods" | "minecraft" | "overrides";

interface TweakingWorkbenchPageProps {
  workspace: WorkspaceSnapshot;
  onOpenExternalFile: (relativePath: string, line?: number) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

function shortRecipeType(rtype: string): string {
  if (!rtype) return "custom";
  const stripped = rtype.includes(":") ? rtype.split(":")[1] : rtype;
  return stripped.replace("crafting_", "");
}

function formatTagCategory(cat: string): string {
  switch (cat) {
    case "tag_item":
      return "Item Tag";
    case "tag_block":
      return "Block Tag";
    case "tag_entity_type":
      return "Entity Tag";
    case "tag_biome":
      return "Biome Tag";
    case "tag_damage_type":
      return "Damage Tag";
    default:
      return cat;
  }
}

function matchesSourceScope(
  scope: SourceScope,
  modId: string,
  isOverride: boolean
): boolean {
  if (scope === "all") return true;
  if (scope === "overrides") return isOverride;
  if (scope === "minecraft") return modId === "minecraft" && !isOverride;
  return modId !== "minecraft" || isOverride;
}

export function TweakingWorkbenchPage({
  workspace,
  onOpenExternalFile,
  onNotify,
}: TweakingWorkbenchPageProps) {
  const [lens, setLens] = useState<LensId>("recipes");
  const [report, setReport] = useState<TweakerReport | null>(null);
  const [loading, setLoading] = useState(false);

  // Patch preview modal state
  const [pendingAction, setPendingAction] = useState<Record<
    string,
    unknown
  > | null>(null);
  const [previews, setPreviews] = useState<PatchPreview[] | null>(null);

  // Lens 1: Recipes & Unification
  const [recipeView, setRecipeView] = useState<
    "all" | "collisions" | "unify" | "tools"
  >("all");
  const [recipeSourceScope, setRecipeSourceScope] =
    useState<SourceScope>("all");
  const [recipeQuery, setRecipeQuery] = useState("");
  const [recipeLimit, setRecipeLimit] = useState(120);
  const [banItemId, setBanItemId] = useState("");
  const [replaceFrom, setReplaceFrom] = useState("");
  const [replaceTo, setReplaceTo] = useState("");
  const [unifyTargetMode, setUnifyTargetMode] = useState<
    "kubejs" | "almost_unified"
  >("kubejs");

  // Lens 2: Tags
  const [tagCategoryFilter, setTagCategoryFilter] = useState<string>("all");
  const [tagNamespaceFilter, setTagNamespaceFilter] = useState<
    "all" | "minecraft" | "common" | "mods"
  >("all");
  const [tagQuery, setTagQuery] = useState("");
  const [tagLimit, setTagLimit] = useState(150);
  const [selectedTag, setSelectedTag] = useState<TagSummary | null>(null);
  const [tagValuesList, setTagValuesList] = useState<string[]>([]);
  const [newTagEntry, setNewTagEntry] = useState("");
  const [tagReplaceAll, setTagReplaceAll] = useState(false);

  // Lens 3: Worldgen
  const [worldgenTab, setWorldgenTab] = useState<
    "all" | "structures" | "features" | "ores" | "alerts"
  >("all");
  const [worldgenSourceScope, setWorldgenSourceScope] =
    useState<SourceScope>("all");
  const [worldgenQuery, setWorldgenQuery] = useState("");
  const [featureLimit, setFeatureLimit] = useState(120);
  const [editingSet, setEditingSet] = useState<StructureSetInfo | null>(null);
  const [draftSpacing, setDraftSpacing] = useState(24);
  const [draftSeparation, setDraftSeparation] = useState(8);

  // Lens 4: Loot Tables
  const [lootKindFilter, setLootKindFilter] = useState<string>("all");
  const [lootSourceScope, setLootSourceScope] = useState<SourceScope>("all");
  const [lootQuery, setLootQuery] = useState("");
  const [lootScale, setLootScale] = useState(0.5);
  const [lootLimit, setLootLimit] = useState(80);
  const [expandedLootIds, setExpandedLootIds] = useState<
    Record<string, boolean>
  >({});

  // Lens 5: Combat & RPG
  const [rpgSubTab, setRpgSubTab] = useState<
    "gear" | "damage_types" | "unify"
  >("gear");
  const [gearKindFilter, setGearKindFilter] = useState<string>("all");
  const [gearSourceScope, setGearSourceScope] = useState<SourceScope>("all");
  const [gearQuery, setGearQuery] = useState("");
  const [patchItemId, setPatchItemId] = useState("");
  const [patchDmg, setPatchDmg] = useState("");
  const [patchSpeed, setPatchSpeed] = useState("");
  const [patchArmor, setPatchArmor] = useState("");
  const [patchToughness, setPatchToughness] = useState("");
  const [patchDurability, setPatchDurability] = useState("");
  const [damageQuery, setDamageQuery] = useState("");

  // Lens 6: Raw Datapack Explorer
  const [rawSourceFilter, setRawSourceFilter] = useState<string>("all");
  const [rawCategoryFilter, setRawCategoryFilter] = useState<string>("all");
  const [rawQuery, setRawQuery] = useState("");
  const [rawLimit, setRawLimit] = useState(150);
  const [rawSelected, setRawSelected] = useState<RawDatapackNode | null>(null);
  const [rawContent, setRawContent] = useState("");

  async function runScan() {
    setLoading(true);
    try {
      const r = await invoke<TweakerReport>("tweaker_scan_cmd", {
        path: workspace.path,
      });
      setReport(r);
    } catch (err) {
      onNotify("error", `Tweaker index scan failed: ${err}`);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void runScan();
  }, [workspace.path]);

  function selectTagForEdit(tag: TagSummary) {
    setSelectedTag(tag);
    setTagValuesList([...tag.values]);
    setNewTagEntry("");
    setTagReplaceAll(false);
  }

  async function loadRawEntry(node: RawDatapackNode) {
    setRawSelected(node);
    try {
      const raw = await invoke<string>("tweaker_read_raw_cmd", {
        path: workspace.path,
        source: node.source,
        relPath: node.rel_path,
        isOverride: node.is_override,
      });
      setRawContent(raw);
    } catch (err) {
      setRawContent(`// Failed to read entry: ${err}`);
    }
  }

  // Auto-populate Tag inspector and Raw Datapack preview when report loads
  useEffect(() => {
    if (!report) return;
    if (report.tags.length > 0 && !selectedTag) {
      selectTagForEdit(report.tags[0]);
    }
    if (report.raw_entries.length > 0 && !rawSelected) {
      void loadRawEntry(report.raw_entries[0]);
    }
  }, [report]);

  async function previewAndApply(action: Record<string, unknown>) {
    try {
      const p = await invoke<PatchPreview[]>("tweaker_apply_cmd", {
        path: workspace.path,
        action,
        dryRun: true,
        skipSnapshot: false,
      });
      setPendingAction(action);
      setPreviews(p);
    } catch (err) {
      onNotify("error", `Patch preview failed: ${err}`);
    }
  }

  async function commitPendingPatch(openAfter = false) {
    if (!pendingAction) return;
    try {
      const applied = await invoke<PatchPreview[]>("tweaker_apply_cmd", {
        path: workspace.path,
        action: pendingAction,
        dryRun: false,
        skipSnapshot: false,
      });
      setPendingAction(null);
      setPreviews(null);
      const firstPath = applied[0]?.relative_path;
      onNotify(
        "success",
        `Applied ${applied.length} override file(s) with pre-edit snapshot (${firstPath ?? ""}).`
      );
      if (openAfter && firstPath) {
        onOpenExternalFile(firstPath);
      }
      void runScan();
    } catch (err) {
      onNotify("error", `Apply patch failed: ${err}`);
    }
  }

  function loadGearIntoPatcher(g: RpgGearEntry) {
    setPatchItemId(g.item_id);
    setPatchDmg(g.attack_damage != null ? String(g.attack_damage) : "");
    setPatchSpeed(g.attack_speed != null ? String(g.attack_speed) : "");
    setPatchArmor(g.armor != null ? String(g.armor) : "");
    setPatchToughness(g.toughness != null ? String(g.toughness) : "");
    setPatchDurability(g.durability != null ? String(g.durability) : "");
  }

  // Filtered collections per lens
  const filteredRecipes = useMemo(() => {
    const list = report?.recipes.items ?? [];
    const q = recipeQuery.trim().toLowerCase();
    return list.filter((r) => {
      if (!matchesSourceScope(recipeSourceScope, r.mod_id, r.is_override)) {
        return false;
      }
      if (!q) return true;
      return (
        r.id.toLowerCase().includes(q) ||
        r.result.toLowerCase().includes(q) ||
        r.recipe_type.toLowerCase().includes(q) ||
        r.source.toLowerCase().includes(q)
      );
    });
  }, [report?.recipes.items, recipeSourceScope, recipeQuery]);

  const filteredTags = useMemo(() => {
    const list = report?.tags ?? [];
    const q = tagQuery.trim().toLowerCase();
    return list.filter((t) => {
      if (tagCategoryFilter !== "all" && t.category !== tagCategoryFilter) {
        return false;
      }
      const ns = t.tag_id.split(":")[0] ?? "";
      if (tagNamespaceFilter === "minecraft" && ns !== "minecraft") {
        return false;
      }
      if (
        tagNamespaceFilter === "common" &&
        ns !== "c" &&
        ns !== "forge"
      ) {
        return false;
      }
      if (
        tagNamespaceFilter === "mods" &&
        (ns === "minecraft" || ns === "c" || ns === "forge")
      ) {
        return false;
      }
      if (!q) return true;
      return (
        t.tag_id.toLowerCase().includes(q) ||
        t.values.some((v) => v.toLowerCase().includes(q)) ||
        t.sources.some((s) => s.toLowerCase().includes(q))
      );
    });
  }, [report?.tags, tagCategoryFilter, tagNamespaceFilter, tagQuery]);

  const filteredStructureSets = useMemo(() => {
    const list = report?.worldgen.structure_sets ?? [];
    const q = worldgenQuery.trim().toLowerCase();
    return list.filter((s) => {
      const modId = s.id.split(":")[0] ?? "";
      if (!matchesSourceScope(worldgenSourceScope, modId, s.is_override)) {
        return false;
      }
      if (
        worldgenTab === "alerts" &&
        !s.duplicate_salt &&
        !s.crowded_warning
      ) {
        return false;
      }
      if (!q) return true;
      return (
        s.id.toLowerCase().includes(q) ||
        s.source.toLowerCase().includes(q) ||
        s.structures.some((st) => st.toLowerCase().includes(q))
      );
    });
  }, [
    report?.worldgen.structure_sets,
    worldgenSourceScope,
    worldgenTab,
    worldgenQuery,
  ]);

  const filteredPlacedFeatures = useMemo(() => {
    const list = report?.worldgen.placed_features ?? [];
    const q = worldgenQuery.trim().toLowerCase();
    return list.filter((f) => {
      if (!matchesSourceScope(worldgenSourceScope, f.mod_id, f.is_override)) {
        return false;
      }
      if (worldgenTab === "ores" && !f.is_ore_like) {
        return false;
      }
      if (!q) return true;
      return (
        f.id.toLowerCase().includes(q) ||
        f.feature.toLowerCase().includes(q) ||
        f.source.toLowerCase().includes(q)
      );
    });
  }, [
    report?.worldgen.placed_features,
    worldgenSourceScope,
    worldgenTab,
    worldgenQuery,
  ]);

  const filteredLootTables = useMemo(() => {
    const list = report?.loot_tables ?? [];
    const q = lootQuery.trim().toLowerCase();
    return list.filter((t) => {
      if (lootKindFilter !== "all" && t.table_kind !== lootKindFilter) {
        return false;
      }
      if (!matchesSourceScope(lootSourceScope, t.mod_id, t.is_override)) {
        return false;
      }
      if (!q) return true;
      return (
        t.id.toLowerCase().includes(q) ||
        t.source.toLowerCase().includes(q) ||
        t.drops.some((d) => d.item.toLowerCase().includes(q))
      );
    });
  }, [report?.loot_tables, lootKindFilter, lootSourceScope, lootQuery]);

  const filteredGear = useMemo(() => {
    const list = report?.rpg.gear ?? [];
    const q = gearQuery.trim().toLowerCase();
    return list.filter((g) => {
      if (gearKindFilter !== "all" && g.kind !== gearKindFilter) {
        return false;
      }
      if (!matchesSourceScope(gearSourceScope, g.mod_id, false)) {
        return false;
      }
      if (!q) return true;
      return (
        g.item_id.toLowerCase().includes(q) ||
        g.display_name.toLowerCase().includes(q) ||
        g.mod_id.toLowerCase().includes(q)
      );
    });
  }, [report?.rpg.gear, gearKindFilter, gearSourceScope, gearQuery]);

  const filteredDamageTypes = useMemo(() => {
    const list = report?.rpg.damage_types ?? [];
    const q = damageQuery.trim().toLowerCase();
    if (!q) return list;
    return list.filter(
      (d) =>
        d.id.toLowerCase().includes(q) ||
        d.family.toLowerCase().includes(q) ||
        d.source.toLowerCase().includes(q)
    );
  }, [report?.rpg.damage_types, damageQuery]);

  const rawSources = useMemo(() => {
    const set = new Set<string>();
    for (const e of report?.raw_entries ?? []) {
      set.add(e.source);
    }
    return Array.from(set).sort();
  }, [report?.raw_entries]);

  const rawCategories = useMemo(() => {
    const set = new Set<string>();
    for (const e of report?.raw_entries ?? []) {
      set.add(e.category);
    }
    return Array.from(set).sort();
  }, [report?.raw_entries]);

  const filteredRaw = useMemo(() => {
    const list = report?.raw_entries ?? [];
    const q = rawQuery.trim().toLowerCase();
    return list.filter((e) => {
      if (rawSourceFilter !== "all" && e.source !== rawSourceFilter) {
        return false;
      }
      if (rawCategoryFilter !== "all" && e.category !== rawCategoryFilter) {
        return false;
      }
      if (!q) return true;
      return (
        e.resource_id.toLowerCase().includes(q) ||
        e.source.toLowerCase().includes(q) ||
        e.category.toLowerCase().includes(q) ||
        e.rel_path.toLowerCase().includes(q)
      );
    });
  }, [report?.raw_entries, rawSourceFilter, rawCategoryFilter, rawQuery]);

  const LENS_TABS: {
    id: LensId;
    label: string;
    count: number | null;
    icon: typeof Hammer;
  }[] = [
    {
      id: "recipes",
      label: "Recipes & Unify",
      count: report ? report.recipes.total_recipes : null,
      icon: Hammer,
    },
    {
      id: "tags",
      label: "Tags",
      count: report ? report.tags.length : null,
      icon: Tag,
    },
    {
      id: "worldgen",
      label: "Worldgen",
      count: report
        ? report.worldgen.structure_sets.length +
          report.worldgen.placed_features.length
        : null,
      icon: Mountain,
    },
    {
      id: "loot",
      label: "Loot Tables",
      count: report ? report.loot_tables.length : null,
      icon: Box,
    },
    {
      id: "rpg",
      label: "Combat & RPG",
      count: report
        ? report.rpg.gear.length + report.rpg.damage_types.length
        : null,
      icon: Flame,
    },
    {
      id: "raw",
      label: "Raw Datapack",
      count: report ? report.raw_entries.length : null,
      icon: FileJson,
    },
  ];

  const canApplyGearPatch =
    patchItemId.trim().length > 0 &&
    Boolean(
      patchDmg.trim() ||
        patchSpeed.trim() ||
        patchArmor.trim() ||
        patchToughness.trim() ||
        patchDurability.trim()
    );

  return (
    <div className="flex-1 flex flex-col min-h-0 overflow-hidden text-xs">
      {/* Lens Bar + Index Status */}
      <div className="px-5 py-2.5 border-b border-[var(--border)] bg-[var(--surface)]/75 flex flex-wrap items-center justify-between gap-2">
        <div className="inline-flex flex-wrap rounded-[3px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)] gap-0.5">
          {LENS_TABS.map(({ id, label, count, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => setLens(id)}
              className={`px-2.5 py-1 rounded-[2px] font-medium inline-flex items-center gap-1.5 ${
                lens === id
                  ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  : "text-[var(--muted)] hover:text-[var(--ink)]"
              }`}
            >
              <Icon className="w-3.5 h-3.5" />
              <span>{label}</span>
              {count !== null && (
                <span
                  className={`px-1.5 py-0.2 rounded text-[10px] font-mono ${
                    lens === id
                      ? "bg-black/20 text-[var(--accent-ink)]"
                      : "bg-[var(--surface-2)] text-[var(--muted)]"
                  }`}
                >
                  {count}
                </span>
              )}
            </button>
          ))}
        </div>

        <div className="flex items-center gap-2 text-[11px] text-[var(--muted)] font-mono">
          {report && (
            <>
              <span
                className={`px-2 py-0.5 rounded border text-[10px] font-sans font-medium ${
                  report.vanilla_indexed
                    ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
                    : "border-amber-500/30 bg-amber-500/10 text-amber-300"
                }`}
              >
                {report.vanilla_indexed
                  ? `Base MC ${report.layout.mc_version} + Mods`
                  : "Mods Only"}
              </span>
              <span>
                {report.scanned_jars} JARs ({report.cache_hits} cached) •{" "}
                <code>#{report.layout.common_tag_ns}:</code>
              </span>
            </>
          )}
          <button
            type="button"
            disabled={loading}
            onClick={() => void runScan()}
            className="px-2.5 py-1 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] inline-flex items-center gap-1 font-sans"
          >
            <RefreshCw className={`w-3 h-3 ${loading ? "animate-spin" : ""}`} />
            <span>{loading ? "Indexing…" : "Rescan Index"}</span>
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-auto p-5">
        {loading && !report && (
          <div className="max-w-xl mx-auto p-8 text-center rounded border border-[var(--border)] bg-[var(--surface)] space-y-2">
            <RefreshCw className="w-5 h-5 animate-spin mx-auto text-[var(--accent)]" />
            <div className="font-semibold text-[var(--ink)]">
              Indexing Base Minecraft &amp; Mod JARs…
            </div>
            <p className="text-[var(--muted)]">
              Building SHA-256 cached index for recipes, tags, worldgen, loot
              tables, combat stats, and datapacks.
            </p>
          </div>
        )}

        {/* ================================================================
            LENS 1: RECIPES & UNIFICATION
           ================================================================ */}
        {lens === "recipes" && report && (
          <div className="max-w-6xl mx-auto space-y-4">
            {/* Sub-navigation + Source Filter */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="inline-flex flex-wrap gap-1 rounded bg-[var(--bg-well)] p-1 border border-[var(--border)]">
                {(
                  [
                    ["all", `All Recipes (${report.recipes.items.length})`],
                    [
                      "collisions",
                      `Collisions (${report.recipes.collisions.length})`,
                    ],
                    [
                      "unify",
                      `Material Unification (${report.recipes.unification_groups.length})`,
                    ],
                    ["tools", "Ban Item / Global Replace"],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    onClick={() => setRecipeView(id)}
                    className={`px-2.5 py-1 rounded text-[11px] font-medium ${
                      recipeView === id
                        ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--accent-line)]"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

              {recipeView === "all" && (
                <div className="inline-flex rounded bg-[var(--bg-well)] p-0.5 border border-[var(--border)]">
                  {(
                    [
                      ["all", "All Sources"],
                      ["mods", "Mods & Overrides"],
                      ["minecraft", "Base Minecraft"],
                      ["overrides", "Overrides Only"],
                    ] as const
                  ).map(([sc, lbl]) => (
                    <button
                      key={sc}
                      type="button"
                      onClick={() => {
                        setRecipeSourceScope(sc);
                        setRecipeLimit(120);
                      }}
                      className={`px-2.5 py-1 rounded text-[11px] ${
                        recipeSourceScope === sc
                          ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                          : "text-[var(--muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {/* Quick Ban / Replace Tools (shown in "tools" tab or when prefilled) */}
            {(recipeView === "tools" || replaceFrom || banItemId) && (
              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                <div className="p-3.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2">
                  <div className="font-semibold text-[var(--ink)] flex items-center gap-1.5">
                    <Ban className="w-3.5 h-3.5 text-rose-400" />
                    <span>Ban Item (Recipes + Tags + JEI/EMI Hide)</span>
                  </div>
                  <div className="flex gap-1.5">
                    <input
                      type="text"
                      value={banItemId}
                      onChange={(e) => setBanItemId(e.target.value)}
                      placeholder="minecraft:TNT or modid:item"
                      className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1 font-mono"
                    />
                    <button
                      type="button"
                      disabled={!banItemId.trim()}
                      onClick={() =>
                        void previewAndApply({
                          kind: "ban_item",
                          item_id: banItemId.trim(),
                        })
                      }
                      className="px-3 py-1 rounded bg-rose-500/20 border border-rose-500/40 text-rose-300 font-semibold disabled:opacity-40"
                    >
                      Preview Ban
                    </button>
                  </div>
                </div>

                <div className="p-3.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2">
                  <div className="font-semibold text-[var(--ink)]">
                    Global Recipe Replace Input
                  </div>
                  <div className="flex gap-1.5">
                    <input
                      type="text"
                      value={replaceFrom}
                      onChange={(e) => setReplaceFrom(e.target.value)}
                      placeholder="from item or #tag"
                      className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono"
                    />
                    <input
                      type="text"
                      value={replaceTo}
                      onChange={(e) => setReplaceTo(e.target.value)}
                      placeholder="to item or #tag"
                      className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono"
                    />
                    <button
                      type="button"
                      disabled={!replaceFrom.trim() || !replaceTo.trim()}
                      onClick={() =>
                        void previewAndApply({
                          kind: "replace_input",
                          from_item: replaceFrom.trim(),
                          to_item: replaceTo.trim(),
                        })
                      }
                      className="px-3 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold disabled:opacity-40"
                    >
                      Preview
                    </button>
                  </div>
                </div>
              </div>
            )}

            {/* Full Browsable Recipe Browser */}
            {recipeView === "all" && (
              <section className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="relative flex-1 min-w-[260px]">
                    <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                    <input
                      type="search"
                      value={recipeQuery}
                      onChange={(e) => {
                        setRecipeQuery(e.target.value);
                        setRecipeLimit(120);
                      }}
                      placeholder="Search recipes by output item, recipe ID, type (shaped, smelting, smithing), or JAR…"
                      className="w-full pl-8 pr-3 py-1.5 bg-[var(--bg-well)] border border-[var(--border)] rounded font-mono"
                    />
                  </div>
                  <span className="text-[11px] text-[var(--muted)] font-mono">
                    Showing {Math.min(recipeLimit, filteredRecipes.length)} of{" "}
                    {filteredRecipes.length} recipes
                  </span>
                </div>

                {filteredRecipes.length === 0 ? (
                  <p className="text-[var(--faint)] py-6 text-center">
                    No recipes match your current filter.
                  </p>
                ) : (
                  <div className="space-y-1.5">
                    {filteredRecipes.slice(0, recipeLimit).map((r) => (
                      <div
                        key={`${r.source}:${r.id}`}
                        className="px-3 py-2 rounded border border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center justify-between gap-2"
                      >
                        <div className="min-w-0 space-y-0.5">
                          <div className="flex items-center gap-2 flex-wrap font-mono">
                            <span className="font-semibold text-[var(--ink)]">
                              {r.result || r.id}
                            </span>
                            <span className="px-1.5 py-0.2 rounded bg-[var(--surface-2)] text-[10px] text-[var(--accent)]">
                              {shortRecipeType(r.recipe_type)}
                            </span>
                            <span className="px-1.5 py-0.2 rounded bg-[var(--surface)] border border-[var(--border)] text-[10px] text-[var(--muted)]">
                              {r.is_override ? "override" : r.mod_id}
                            </span>
                          </div>
                          <div className="text-[10.5px] font-mono text-[var(--faint)] truncate">
                            ID: {r.id} • {r.source}
                          </div>
                        </div>

                        <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                          {r.result && (
                            <>
                              <button
                                type="button"
                                onClick={() => setReplaceFrom(r.result)}
                                className="px-2 py-1 rounded border border-[var(--border)] bg-[var(--surface)] hover:bg-[var(--surface-2)] text-[11px] text-[var(--ink-2)]"
                              >
                                Replace Input…
                              </button>
                              <button
                                type="button"
                                onClick={() =>
                                  void previewAndApply({
                                    kind: "ban_item",
                                    item_id: r.result,
                                  })
                                }
                                className="px-2 py-1 rounded border border-amber-500/30 bg-amber-500/10 text-amber-300 text-[11px]"
                              >
                                Ban Output
                              </button>
                            </>
                          )}
                          <button
                            type="button"
                            onClick={() =>
                              void previewAndApply({
                                kind: "copy_raw_override",
                                source: r.source,
                                rel_path: r.rel_path,
                                is_override: r.is_override,
                              })
                            }
                            className="px-2 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] text-[11px]"
                          >
                            Override JSON
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void previewAndApply({
                                kind: "remove_recipe",
                                recipe_id: r.id,
                              })
                            }
                            className="px-2 py-1 rounded border border-rose-500/30 bg-rose-500/10 text-rose-300 text-[11px]"
                          >
                            Remove
                          </button>
                        </div>
                      </div>
                    ))}

                    {filteredRecipes.length > recipeLimit && (
                      <button
                        type="button"
                        onClick={() => setRecipeLimit((n) => n + 200)}
                        className="w-full py-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] font-semibold"
                      >
                        Show More Recipes (
                        {filteredRecipes.length - recipeLimit} remaining)
                      </button>
                    )}
                  </div>
                )}
              </section>
            )}

            {/* Recipe Collisions View */}
            {recipeView === "collisions" && (
              <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
                <h3 className="font-semibold text-[var(--ink)]">
                  Recipe Collisions ({report.recipes.collisions.length} of{" "}
                  {report.recipes.total_recipes} indexed recipes)
                </h3>
                {report.recipes.collisions.length === 0 ? (
                  <p className="text-[var(--faint)]">
                    No duplicate crafting/smelting recipe collisions detected.
                  </p>
                ) : (
                  <div className="space-y-2">
                    {report.recipes.collisions.map((c, idx) => (
                      <div
                        key={idx}
                        className="p-3 rounded border border-amber-500/30 bg-[var(--bg-well)] space-y-2"
                      >
                        <div className="font-mono text-[11px] text-amber-300">
                          {c.recipe_ids.length} conflicting recipes share
                          identical inputs
                        </div>
                        <div className="space-y-1">
                          {c.recipe_ids.map((rid, i) => (
                            <div
                              key={rid}
                              className="flex items-center justify-between gap-2 font-mono text-[11px]"
                            >
                              <span className="truncate">
                                <span className="text-[var(--ink)]">{rid}</span>{" "}
                                →{" "}
                                <span className="text-[var(--accent)]">
                                  {c.outputs[i]}
                                </span>{" "}
                                <span className="text-[var(--faint)]">
                                  ({c.sources[i]})
                                </span>
                              </span>
                              <button
                                type="button"
                                onClick={() =>
                                  void previewAndApply({
                                    kind: "remove_recipe",
                                    recipe_id: rid,
                                  })
                                }
                                className="px-2 py-0.5 rounded border border-rose-500/30 bg-rose-500/10 text-rose-300 shrink-0 font-sans"
                              >
                                Remove This Recipe
                              </button>
                            </div>
                          ))}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            )}

            {/* Material Unification View */}
            {recipeView === "unify" && (
              <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className="font-semibold text-[var(--ink)] flex items-center gap-1.5">
                    <Sparkles className="w-3.5 h-3.5 text-[var(--accent)]" />
                    <span>
                      Duplicate Material Unification (
                      {report.recipes.unification_groups.length})
                    </span>
                  </h3>
                  <select
                    aria-label="Unification output target"
                    value={unifyTargetMode}
                    onChange={(e) =>
                      setUnifyTargetMode(
                        e.target.value as "kubejs" | "almost_unified"
                      )
                    }
                    className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-[11px]"
                  >
                    <option value="kubejs">Output: KubeJS Script</option>
                    <option value="almost_unified">
                      Output: Almost Unified config
                    </option>
                  </select>
                </div>
                {report.recipes.unification_groups.length === 0 ? (
                  <p className="text-[var(--faint)]">
                    No duplicate multi-mod ores/ingots found across common tags.
                  </p>
                ) : (
                  <div className="space-y-2">
                    {report.recipes.unification_groups.map((g) => (
                      <div
                        key={g.tag_id}
                        className="p-3 rounded border border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center justify-between gap-2"
                      >
                        <div className="space-y-0.5">
                          <div className="font-mono text-[var(--ink)] font-semibold">
                            {g.material} ({g.tag_id})
                          </div>
                          <div className="text-[11px] font-mono text-[var(--faint)]">
                            {g.items.join(", ")}
                          </div>
                        </div>
                        <div className="flex flex-wrap gap-1.5">
                          {g.mods.map((m) => (
                            <button
                              key={m}
                              type="button"
                              onClick={() =>
                                void previewAndApply({
                                  kind: "unify_material",
                                  material: g.material,
                                  canonical_mod: m,
                                  target_mode: unifyTargetMode,
                                })
                              }
                              className="px-2 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] text-[11px]"
                            >
                              Prefer {m}
                            </button>
                          ))}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            )}
          </div>
        )}

        {/* ================================================================
            LENS 2: TAGS
           ================================================================ */}
        {lens === "tags" && report && (
          <div className="max-w-6xl mx-auto space-y-3">
            {/* Category & Namespace Filter Bar */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="inline-flex flex-wrap gap-1 rounded bg-[var(--bg-well)] p-1 border border-[var(--border)]">
                {(
                  [
                    ["all", `All Tags (${report.tags.length})`],
                    ["tag_item", "Item Tags"],
                    ["tag_block", "Block Tags"],
                    ["tag_entity_type", "Entity Tags"],
                    ["tag_biome", "Biome Tags"],
                    ["tag_damage_type", "Damage Tags"],
                  ] as const
                ).map(([cat, lbl]) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => {
                      setTagCategoryFilter(cat);
                      setTagLimit(150);
                    }}
                    className={`px-2.5 py-1 rounded text-[11px] font-medium ${
                      tagCategoryFilter === cat
                        ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--accent-line)]"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>

              <div className="inline-flex rounded bg-[var(--bg-well)] p-0.5 border border-[var(--border)]">
                {(
                  [
                    ["all", "All Namespaces"],
                    ["minecraft", "#minecraft:"],
                    ["common", `#${report.layout.common_tag_ns}:`],
                    ["mods", "Mod Tags"],
                  ] as const
                ).map(([ns, lbl]) => (
                  <button
                    key={ns}
                    type="button"
                    onClick={() => {
                      setTagNamespaceFilter(ns);
                      setTagLimit(150);
                    }}
                    className={`px-2.5 py-1 rounded text-[11px] ${
                      tagNamespaceFilter === ns
                        ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
              {/* Tag List */}
              <div className="lg:col-span-5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-3 space-y-2">
                <div className="relative">
                  <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                  <input
                    type="search"
                    value={tagQuery}
                    onChange={(e) => {
                      setTagQuery(e.target.value);
                      setTagLimit(150);
                    }}
                    placeholder="Search #tag ID or member item/block ID…"
                    className="w-full pl-8 pr-2 py-1.5 bg-[var(--bg-well)] border border-[var(--border)] rounded font-mono"
                  />
                </div>
                <div className="text-[11px] text-[var(--faint)] flex justify-between px-1">
                  <span>{filteredTags.length} matching tags</span>
                  <span>Click any tag to inspect &amp; edit</span>
                </div>
                <div className="max-h-[62vh] overflow-auto space-y-1">
                  {filteredTags.slice(0, tagLimit).map((t) => (
                    <button
                      key={`${t.category}:${t.tag_id}`}
                      type="button"
                      onClick={() => selectTagForEdit(t)}
                      className={`w-full text-left px-2.5 py-2 rounded border font-mono text-[11px] ${
                        selectedTag?.tag_id === t.tag_id &&
                        selectedTag?.category === t.category
                          ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--ink)]"
                          : "border-transparent hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate font-semibold">
                          #{t.tag_id}
                        </span>
                        <span className="shrink-0 px-1.5 py-0.2 rounded bg-[var(--bg-well)] text-[9.5px] font-sans text-[var(--muted)]">
                          {formatTagCategory(t.category)}
                        </span>
                      </div>
                      <div className="text-[10px] text-[var(--faint)] mt-0.5 flex items-center gap-1.5">
                        <span>{t.values.length} entries</span>
                        <span>•</span>
                        <span className="truncate">{t.sources.join(", ")}</span>
                        {t.has_override && (
                          <span className="text-[var(--accent)] font-semibold">
                            • overridden
                          </span>
                        )}
                      </div>
                    </button>
                  ))}

                  {filteredTags.length > tagLimit && (
                    <button
                      type="button"
                      onClick={() => setTagLimit((n) => n + 200)}
                      className="w-full py-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] font-semibold"
                    >
                      Show More Tags ({filteredTags.length - tagLimit}{" "}
                      remaining)
                    </button>
                  )}
                </div>
              </div>

              {/* Visual Tag Inspector & Editor */}
              <div className="lg:col-span-7 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
                {!selectedTag ? (
                  <p className="text-[var(--faint)] py-8 text-center">
                    Select any tag on the left to view all member items/blocks
                    and write a non-destructive datapack override.
                  </p>
                ) : (
                  <>
                    <div className="flex flex-wrap items-start justify-between gap-2 border-b border-[var(--border)] pb-3">
                      <div className="space-y-0.5">
                        <div className="flex items-center gap-2">
                          <span className="font-mono font-semibold text-sm text-[var(--ink)]">
                            #{selectedTag.tag_id}
                          </span>
                          <span className="px-1.5 py-0.5 rounded bg-[var(--bg-well)] text-[10px] text-[var(--accent)]">
                            {formatTagCategory(selectedTag.category)}
                          </span>
                        </div>
                        <div className="text-[11px] text-[var(--muted)]">
                          Defined by: {selectedTag.sources.join(", ")}
                        </div>
                      </div>

                      <label className="inline-flex items-center gap-1.5 text-[11px] text-[var(--ink-2)] cursor-pointer">
                        <input
                          type="checkbox"
                          checked={tagReplaceAll}
                          onChange={(e) => setTagReplaceAll(e.target.checked)}
                          className="accent-[var(--accent)]"
                        />
                        <span>
                          Replace existing entries (<code>replace: true</code>)
                        </span>
                      </label>
                    </div>

                    {/* Add Entry Row */}
                    <div className="flex gap-1.5">
                      <input
                        type="text"
                        value={newTagEntry}
                        onChange={(e) => setNewTagEntry(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" && newTagEntry.trim()) {
                            const val = newTagEntry.trim();
                            if (!tagValuesList.includes(val)) {
                              setTagValuesList((prev) => [...prev, val]);
                            }
                            setNewTagEntry("");
                          }
                        }}
                        placeholder="Add item/block ID or nested #tag (e.g. minecraft:copper_ingot)…"
                        className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono"
                      />
                      <button
                        type="button"
                        disabled={!newTagEntry.trim()}
                        onClick={() => {
                          const val = newTagEntry.trim();
                          if (val && !tagValuesList.includes(val)) {
                            setTagValuesList((prev) => [...prev, val]);
                          }
                          setNewTagEntry("");
                        }}
                        className="px-3 py-1.5 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] font-semibold inline-flex items-center gap-1 disabled:opacity-40"
                      >
                        <Plus className="w-3.5 h-3.5" />
                        <span>Add</span>
                      </button>
                    </div>

                    {/* Tag Member Chips / List */}
                    <div className="max-h-[44vh] overflow-auto rounded border border-[var(--border)] bg-[var(--bg-well)] p-2.5 space-y-1">
                      {tagValuesList.length === 0 ? (
                        <p className="text-[var(--faint)] text-center py-4">
                          No entries in this tag.
                        </p>
                      ) : (
                        tagValuesList.map((entry) => (
                          <div
                            key={entry}
                            className="px-2.5 py-1 rounded bg-[var(--surface)] border border-[var(--border)] flex items-center justify-between gap-2 font-mono text-[11px]"
                          >
                            <span
                              className={
                                entry.startsWith("#")
                                  ? "text-[var(--accent)]"
                                  : "text-[var(--ink)]"
                              }
                            >
                              {entry}
                            </span>
                            <button
                              type="button"
                              title="Remove from tag"
                              onClick={() =>
                                setTagValuesList((prev) =>
                                  prev.filter((x) => x !== entry)
                                )
                              }
                              className="text-[var(--muted)] hover:text-rose-400 p-0.5"
                            >
                              <X className="w-3.5 h-3.5" />
                            </button>
                          </div>
                        ))
                      )}
                    </div>

                    <div className="flex items-center justify-between gap-2 pt-1">
                      <button
                        type="button"
                        onClick={() =>
                          setTagValuesList([...selectedTag.values])
                        }
                        className="px-2.5 py-1 rounded border border-[var(--border)] text-[var(--muted)] hover:text-[var(--ink)]"
                      >
                        Reset ({selectedTag.values.length})
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          void previewAndApply({
                            kind: "override_tag",
                            category: selectedTag.category,
                            tag_id: selectedTag.tag_id,
                            values: tagValuesList,
                            replace: tagReplaceAll,
                          })
                        }
                        className="px-3.5 py-1.5 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                      >
                        Preview Managed Datapack Override (
                        {tagValuesList.length} entries)
                      </button>
                    </div>
                  </>
                )}
              </div>
            </div>
          </div>
        )}

        {/* ================================================================
            LENS 3: WORLDGEN & STRUCTURES
           ================================================================ */}
        {lens === "worldgen" && report && (
          <div className="max-w-6xl mx-auto space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="inline-flex flex-wrap gap-1 rounded bg-[var(--bg-well)] p-1 border border-[var(--border)]">
                {(
                  [
                    ["all", "All Worldgen"],
                    [
                      "structures",
                      `Structure Sets (${report.worldgen.structure_sets.length})`,
                    ],
                    [
                      "features",
                      `Placed Features (${report.worldgen.placed_features.length})`,
                    ],
                    [
                      "ores",
                      `Ores (${report.worldgen.placed_features.filter((f) => f.is_ore_like).length})`,
                    ],
                    [
                      "alerts",
                      `Salt / Spacing Alerts (${report.worldgen.duplicate_salt_count})`,
                    ],
                  ] as const
                ).map(([tabId, lbl]) => (
                  <button
                    key={tabId}
                    type="button"
                    onClick={() => {
                      setWorldgenTab(tabId);
                      setFeatureLimit(120);
                    }}
                    className={`px-2.5 py-1 rounded text-[11px] font-medium ${
                      worldgenTab === tabId
                        ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--accent-line)]"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>

              <div className="inline-flex rounded bg-[var(--bg-well)] p-0.5 border border-[var(--border)]">
                {(
                  [
                    ["all", "All Sources"],
                    ["mods", "Mods & Overrides"],
                    ["minecraft", "Base Minecraft"],
                  ] as const
                ).map(([sc, lbl]) => (
                  <button
                    key={sc}
                    type="button"
                    onClick={() => setWorldgenSourceScope(sc)}
                    className={`px-2.5 py-1 rounded text-[11px] ${
                      worldgenSourceScope === sc
                        ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>

            <div className="relative max-w-lg">
              <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
              <input
                type="search"
                value={worldgenQuery}
                onChange={(e) => setWorldgenQuery(e.target.value)}
                placeholder="Search villages, trial_chambers, ore_diamond, trees, or JAR…"
                className="w-full pl-8 pr-3 py-1.5 bg-[var(--bg-well)] border border-[var(--border)] rounded font-mono"
              />
            </div>

            {/* Structure Sets */}
            {(worldgenTab === "all" ||
              worldgenTab === "structures" ||
              worldgenTab === "alerts") && (
              <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2.5">
                <h3 className="font-semibold text-[var(--ink)]">
                  Structure Sets ({filteredStructureSets.length} —{" "}
                  {report.worldgen.duplicate_salt_count} duplicate salt
                  alert(s))
                </h3>

                {editingSet && (
                  <div className="p-3 rounded border border-[var(--accent-line)] bg-[var(--bg-well)] space-y-2">
                    <div className="font-mono font-semibold text-[var(--ink)]">
                      Tune Structure Spacing: {editingSet.id}
                    </div>
                    <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                      <label className="space-y-1">
                        <span>Spacing: {draftSpacing} chunks</span>
                        <input
                          type="range"
                          min={4}
                          max={96}
                          value={draftSpacing}
                          onChange={(e) =>
                            setDraftSpacing(Number(e.target.value))
                          }
                          className="w-full accent-[var(--accent)]"
                        />
                      </label>
                      <label className="space-y-1">
                        <span>
                          Separation:{" "}
                          {Math.min(draftSeparation, draftSpacing - 1)} chunks
                        </span>
                        <input
                          type="range"
                          min={1}
                          max={Math.max(1, draftSpacing - 1)}
                          value={Math.min(draftSeparation, draftSpacing - 1)}
                          onChange={(e) =>
                            setDraftSeparation(Number(e.target.value))
                          }
                          className="w-full accent-[var(--accent)]"
                        />
                      </label>
                    </div>
                    <div className="flex gap-2">
                      <button
                        type="button"
                        onClick={() =>
                          void previewAndApply({
                            kind: "override_structure_set",
                            source: editingSet.source,
                            rel_path: editingSet.rel_path,
                            is_override: editingSet.is_override,
                            new_salt: editingSet.salt,
                            new_spacing: draftSpacing,
                            new_separation: Math.min(
                              draftSeparation,
                              draftSpacing - 1
                            ),
                          })
                        }
                        className="px-3 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                      >
                        Preview Override
                      </button>
                      <button
                        type="button"
                        onClick={() => setEditingSet(null)}
                        className="px-2 py-1 text-[var(--muted)]"
                      >
                        Cancel
                      </button>
                    </div>
                  </div>
                )}

                <div className="space-y-1.5 max-h-96 overflow-auto">
                  {filteredStructureSets.length === 0 ? (
                    <p className="text-[var(--faint)] py-3">
                      No structure sets match your filter.
                    </p>
                  ) : (
                    filteredStructureSets.map((s) => (
                      <div
                        key={`${s.source}:${s.id}`}
                        className={`p-2.5 rounded border flex flex-wrap items-center justify-between gap-2 ${
                          s.duplicate_salt
                            ? "border-rose-500/40 bg-rose-500/5"
                            : "border-[var(--border)] bg-[var(--bg-well)]"
                        }`}
                      >
                        <div className="font-mono text-[11px] min-w-0">
                          <div className="text-[var(--ink)] font-semibold">
                            {s.id}{" "}
                            <span className="text-[var(--faint)] font-normal">
                              ({s.source})
                            </span>
                          </div>
                          <div className="text-[var(--muted)]">
                            salt={s.salt ?? "default"} • spacing=
                            {s.spacing ?? "n/a"} • separation=
                            {s.separation ?? "n/a"}
                            {s.structures.length > 0 &&
                              ` • ${s.structures.length} structure(s)`}
                            {s.duplicate_salt && (
                              <span className="ml-2 text-rose-400 font-semibold">
                                DUPLICATE SALT
                              </span>
                            )}
                            {s.crowded_warning && (
                              <span className="ml-2 text-amber-300 font-semibold">
                                CROWDED
                              </span>
                            )}
                          </div>
                        </div>
                        <div className="flex items-center gap-1.5 shrink-0">
                          <button
                            type="button"
                            onClick={() => {
                              const uniqueSalt =
                                Math.floor(Math.random() * 1_900_000_000) +
                                100_000;
                              void previewAndApply({
                                kind: "override_structure_set",
                                source: s.source,
                                rel_path: s.rel_path,
                                is_override: s.is_override,
                                new_salt: uniqueSalt,
                                new_spacing: s.spacing,
                                new_separation: s.separation,
                              });
                            }}
                            className="px-2 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] text-[11px]"
                          >
                            Unique Salt
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              setEditingSet(s);
                              setDraftSpacing(s.spacing ?? 24);
                              setDraftSeparation(s.separation ?? 8);
                            }}
                            className="px-2 py-1 rounded border border-[var(--border)] bg-[var(--surface)] text-[11px]"
                          >
                            Spacing Sliders
                          </button>
                        </div>
                      </div>
                    ))
                  )}
                </div>
              </section>
            )}

            {/* All Placed Features (Ores, Trees, Vegetation, Geodes, Dungeons) */}
            {(worldgenTab === "all" ||
              worldgenTab === "features" ||
              worldgenTab === "ores") && (
              <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="font-semibold text-[var(--ink)]">
                    Placed Features ({filteredPlacedFeatures.length})
                  </h3>
                  <span className="text-[11px] text-[var(--faint)] font-mono">
                    Showing{" "}
                    {Math.min(featureLimit, filteredPlacedFeatures.length)} of{" "}
                    {filteredPlacedFeatures.length}
                  </span>
                </div>

                <div className="max-h-96 overflow-auto space-y-1">
                  {filteredPlacedFeatures.length === 0 ? (
                    <p className="text-[var(--faint)] py-3">
                      No placed features match your filter.
                    </p>
                  ) : (
                    filteredPlacedFeatures.slice(0, featureLimit).map((f) => (
                      <div
                        key={`${f.source}:${f.id}`}
                        className="px-3 py-1.5 rounded bg-[var(--bg-well)] border border-[var(--border)] flex flex-wrap items-center justify-between gap-2 font-mono text-[11px]"
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-2 flex-wrap">
                            <span className="text-[var(--ink)] font-semibold">
                              {f.id}
                            </span>
                            {f.is_ore_like && (
                              <span className="px-1.5 py-0.2 rounded bg-amber-500/15 text-amber-300 text-[9.5px] font-sans">
                                ORE
                              </span>
                            )}
                            <span className="text-[10px] text-[var(--faint)]">
                              ({f.source})
                            </span>
                          </div>
                          {f.feature && (
                            <div className="text-[10px] text-[var(--muted)] truncate">
                              feature: {f.feature} • {f.placement_count}{" "}
                              modifier(s)
                            </div>
                          )}
                        </div>
                        <div className="flex items-center gap-1.5 font-sans shrink-0">
                          <button
                            type="button"
                            onClick={() =>
                              void previewAndApply({
                                kind: "copy_raw_override",
                                source: f.source,
                                rel_path: f.rel_path,
                                is_override: f.is_override,
                              })
                            }
                            className="px-2 py-0.5 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)]"
                          >
                            Override JSON
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              void previewAndApply({
                                kind: "disable_placed_feature",
                                feature_id: f.id,
                              })
                            }
                            className="px-2 py-0.5 rounded border border-rose-500/30 bg-rose-500/10 text-rose-300"
                          >
                            Disable Feature
                          </button>
                        </div>
                      </div>
                    ))
                  )}

                  {filteredPlacedFeatures.length > featureLimit && (
                    <button
                      type="button"
                      onClick={() => setFeatureLimit((n) => n + 200)}
                      className="w-full py-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] font-semibold"
                    >
                      Show More Placed Features (
                      {filteredPlacedFeatures.length - featureLimit} remaining)
                    </button>
                  )}
                </div>
              </section>
            )}
          </div>
        )}

        {/* ================================================================
            LENS 4: LOOT TABLES
           ================================================================ */}
        {lens === "loot" && report && (
          <div className="max-w-6xl mx-auto space-y-4">
            {/* Category & Source Filter Pills */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="inline-flex flex-wrap gap-1 rounded bg-[var(--bg-well)] p-1 border border-[var(--border)]">
                {(
                  [
                    ["all", `All Tables (${report.loot_tables.length})`],
                    ["chests", "Chests"],
                    ["entities", "Entities"],
                    ["gameplay", "Gameplay"],
                    ["archaeology", "Archaeology"],
                    ["blocks", "Blocks"],
                  ] as const
                ).map(([kind, lbl]) => (
                  <button
                    key={kind}
                    type="button"
                    onClick={() => {
                      setLootKindFilter(kind);
                      setLootLimit(80);
                    }}
                    className={`px-2.5 py-1 rounded text-[11px] font-medium ${
                      lootKindFilter === kind
                        ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--accent-line)]"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>

              <div className="inline-flex rounded bg-[var(--bg-well)] p-0.5 border border-[var(--border)]">
                {(
                  [
                    ["all", "All Sources"],
                    ["mods", "Mods & Overrides"],
                    ["minecraft", "Base Minecraft"],
                  ] as const
                ).map(([sc, lbl]) => (
                  <button
                    key={sc}
                    type="button"
                    onClick={() => {
                      setLootSourceScope(sc);
                      setLootLimit(80);
                    }}
                    className={`px-2.5 py-1 rounded text-[11px] ${
                      lootSourceScope === sc
                        ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>

            {/* Search & Scale Multiplier */}
            <div className="flex flex-wrap items-center gap-2">
              <div className="relative flex-1 min-w-[260px]">
                <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                <input
                  type="search"
                  value={lootQuery}
                  onChange={(e) => {
                    setLootQuery(e.target.value);
                    setLootLimit(80);
                  }}
                  placeholder="Filter by loot table ID (chests/simple_dungeon) or dropped item (minecraft:diamond)…"
                  className="w-full pl-8 pr-3 py-1.5 bg-[var(--bg-well)] border border-[var(--border)] rounded font-mono"
                />
              </div>
              <label className="flex items-center gap-1.5">
                <span className="text-[var(--muted)]">Scale multiplier:</span>
                <input
                  type="number"
                  step={0.1}
                  min={0.1}
                  max={10}
                  value={lootScale}
                  onChange={(e) => setLootScale(Number(e.target.value))}
                  className="w-20 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono"
                />
              </label>
              <span className="text-[11px] text-[var(--faint)] font-mono">
                {filteredLootTables.length} tables
              </span>
            </div>

            <div className="space-y-2">
              {filteredLootTables.length === 0 ? (
                <p className="text-[var(--faint)] p-6 text-center rounded border border-[var(--border)] bg-[var(--surface)]">
                  No loot tables match your filter.
                </p>
              ) : (
                filteredLootTables.slice(0, lootLimit).map((table) => {
                  const key = `${table.source}:${table.id}`;
                  const q = lootQuery.trim().toLowerCase();
                  const matchingDrops = q
                    ? table.drops.filter(
                        (d) =>
                          d.item.toLowerCase().includes(q) ||
                          table.id.toLowerCase().includes(q)
                      )
                    : table.drops;
                  const isExpanded = Boolean(expandedLootIds[key]);
                  const visibleDrops = isExpanded
                    ? matchingDrops
                    : matchingDrops.slice(0, 6);

                  return (
                    <div
                      key={key}
                      className="p-3 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2 flex-wrap font-mono">
                          <span className="font-semibold text-[var(--ink)]">
                            {table.id}
                          </span>
                          <span className="px-1.5 py-0.2 rounded bg-[var(--bg-well)] text-[10px] uppercase text-[var(--accent)] font-sans">
                            {table.table_kind}
                          </span>
                          <span className="text-[10.5px] text-[var(--faint)]">
                            {table.source} • {table.drops.length} drop entry(s)
                          </span>
                        </div>
                        <button
                          type="button"
                          onClick={() =>
                            void previewAndApply({
                              kind: "copy_raw_override",
                              source: table.source,
                              rel_path: table.rel_path,
                              is_override: table.is_override,
                            })
                          }
                          className="px-2.5 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] text-[11px]"
                        >
                          Override Table JSON
                        </button>
                      </div>

                      {visibleDrops.length > 0 && (
                        <div className="grid grid-cols-1 md:grid-cols-2 gap-1.5">
                          {visibleDrops.map((drop, dIdx) => (
                            <div
                              key={`${drop.item}:${dIdx}`}
                              className="px-2.5 py-1.5 rounded bg-[var(--bg-well)] border border-[var(--border)] flex items-center justify-between gap-2 font-mono text-[11px]"
                            >
                              <div className="min-w-0">
                                <div className="text-[var(--ink)] truncate">
                                  {drop.item}
                                </div>
                                <div className="text-[10px] text-[var(--faint)]">
                                  pool #{drop.pool} • weight={drop.weight} •
                                  rolls={JSON.stringify(drop.rolls)}
                                </div>
                              </div>
                              <div className="flex items-center gap-1 font-sans shrink-0">
                                <button
                                  type="button"
                                  onClick={() =>
                                    void previewAndApply({
                                      kind: "modify_loot",
                                      table_id: table.id,
                                      item_id: drop.item,
                                      action: "scale",
                                      weight_multiplier: lootScale,
                                    })
                                  }
                                  className="px-2 py-0.5 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] text-[10.5px]"
                                >
                                  ×{lootScale}
                                </button>
                                <button
                                  type="button"
                                  title="Remove item from loot table"
                                  onClick={() =>
                                    void previewAndApply({
                                      kind: "modify_loot",
                                      table_id: table.id,
                                      item_id: drop.item,
                                      action: "remove",
                                      weight_multiplier: null,
                                    })
                                  }
                                  className="p-1 rounded border border-rose-500/30 bg-rose-500/10 text-rose-300"
                                >
                                  <Trash2 className="w-3 h-3" />
                                </button>
                              </div>
                            </div>
                          ))}
                        </div>
                      )}

                      {matchingDrops.length > 6 && (
                        <button
                          type="button"
                          onClick={() =>
                            setExpandedLootIds((prev) => ({
                              ...prev,
                              [key]: !isExpanded,
                            }))
                          }
                          className="text-[11px] text-[var(--accent)] hover:underline"
                        >
                          {isExpanded
                            ? "Show fewer drops"
                            : `Show all ${matchingDrops.length} drops`}
                        </button>
                      )}
                    </div>
                  );
                })
              )}

              {filteredLootTables.length > lootLimit && (
                <button
                  type="button"
                  onClick={() => setLootLimit((n) => n + 120)}
                  className="w-full py-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] font-semibold"
                >
                  Show More Loot Tables ({filteredLootTables.length - lootLimit}{" "}
                  remaining)
                </button>
              )}
            </div>
          </div>
        )}

        {/* ================================================================
            LENS 5: COMBAT & RPG
           ================================================================ */}
        {lens === "rpg" && report && (
          <div className="max-w-6xl mx-auto space-y-4">
            {/* Sub-tabs */}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="inline-flex flex-wrap gap-1 rounded bg-[var(--bg-well)] p-1 border border-[var(--border)]">
                <button
                  type="button"
                  onClick={() => setRpgSubTab("gear")}
                  className={`px-2.5 py-1 rounded text-[11px] font-medium inline-flex items-center gap-1.5 ${
                    rpgSubTab === "gear"
                      ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--accent-line)]"
                      : "text-[var(--muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  <Swords className="w-3.5 h-3.5" />
                  <span>Weapons, Tools &amp; Armor ({report.rpg.gear.length})</span>
                </button>
                <button
                  type="button"
                  onClick={() => setRpgSubTab("damage_types")}
                  className={`px-2.5 py-1 rounded text-[11px] font-medium inline-flex items-center gap-1.5 ${
                    rpgSubTab === "damage_types"
                      ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--accent-line)]"
                      : "text-[var(--muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  <Shield className="w-3.5 h-3.5" />
                  <span>Damage Types ({report.rpg.damage_types.length})</span>
                </button>
                <button
                  type="button"
                  onClick={() => setRpgSubTab("unify")}
                  className={`px-2.5 py-1 rounded text-[11px] font-medium inline-flex items-center gap-1.5 ${
                    rpgSubTab === "unify"
                      ? "bg-[var(--surface-2)] text-[var(--ink)] border border-[var(--accent-line)]"
                      : "text-[var(--muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  <Flame className="w-3.5 h-3.5" />
                  <span>
                    Elemental Unification ({report.rpg.damage_families.length})
                  </span>
                </button>
              </div>

              {rpgSubTab === "gear" && (
                <div className="inline-flex rounded bg-[var(--bg-well)] p-0.5 border border-[var(--border)]">
                  {(
                    [
                      ["all", "All Sources"],
                      ["mods", "Mods Only"],
                      ["minecraft", "Base Minecraft"],
                    ] as const
                  ).map(([sc, lbl]) => (
                    <button
                      key={sc}
                      type="button"
                      onClick={() => setGearSourceScope(sc)}
                      className={`px-2.5 py-1 rounded text-[11px] ${
                        gearSourceScope === sc
                          ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                          : "text-[var(--muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {rpgSubTab === "gear" && (
              <>
                {/* Visual Stat Patcher */}
                <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
                  <div className="flex items-center justify-between gap-2">
                    <div className="font-semibold text-[var(--ink)] flex items-center gap-1.5">
                      <Sliders className="w-3.5 h-3.5 text-[var(--accent)]" />
                      <span>
                        Weapon &amp; Armor Stat Patcher (KubeJS{" "}
                        <code>ItemEvents.modification</code>)
                      </span>
                    </div>
                    {patchItemId && (
                      <button
                        type="button"
                        onClick={() => {
                          setPatchItemId("");
                          setPatchDmg("");
                          setPatchSpeed("");
                          setPatchArmor("");
                          setPatchToughness("");
                          setPatchDurability("");
                        }}
                        className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)]"
                      >
                        Clear
                      </button>
                    )}
                  </div>
                  <div className="grid grid-cols-2 md:grid-cols-6 gap-2">
                    <input
                      type="text"
                      value={patchItemId}
                      onChange={(e) => setPatchItemId(e.target.value)}
                      placeholder="Item ID (click Tune below)"
                      className="col-span-2 md:col-span-2 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 font-mono"
                    />
                    <input
                      type="number"
                      step={0.5}
                      value={patchDmg}
                      onChange={(e) => setPatchDmg(e.target.value)}
                      placeholder="Attack Dmg"
                      className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono"
                    />
                    <input
                      type="number"
                      step={0.1}
                      value={patchSpeed}
                      onChange={(e) => setPatchSpeed(e.target.value)}
                      placeholder="Atk Speed"
                      className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono"
                    />
                    <input
                      type="number"
                      step={1}
                      value={patchArmor}
                      onChange={(e) => setPatchArmor(e.target.value)}
                      placeholder="Armor"
                      className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono"
                    />
                    <div className="flex gap-1.5">
                      <input
                        type="number"
                        step={10}
                        value={patchDurability}
                        onChange={(e) => setPatchDurability(e.target.value)}
                        placeholder="Durability"
                        className="w-full min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1.5 font-mono"
                      />
                      <button
                        type="button"
                        disabled={!canApplyGearPatch}
                        onClick={() =>
                          void previewAndApply({
                            kind: "patch_rpg_gear",
                            item_id: patchItemId.trim(),
                            attack_damage: patchDmg.trim()
                              ? Number(patchDmg)
                              : null,
                            attack_speed: patchSpeed.trim()
                              ? Number(patchSpeed)
                              : null,
                            armor: patchArmor.trim()
                              ? Number(patchArmor)
                              : null,
                            toughness: patchToughness.trim()
                              ? Number(patchToughness)
                              : null,
                            durability: patchDurability.trim()
                              ? Number(patchDurability)
                              : null,
                          })
                        }
                        className="px-3 py-1.5 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold shrink-0 disabled:opacity-40"
                      >
                        Patch
                      </button>
                    </div>
                  </div>
                </section>

                {/* Gear Browser */}
                <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="inline-flex flex-wrap gap-1">
                      {(
                        [
                          ["all", "All Gear"],
                          ["weapon", "Weapons"],
                          ["armor", "Armor"],
                          ["tool", "Tools"],
                          ["ranged", "Ranged"],
                          ["shield", "Shields"],
                        ] as const
                      ).map(([k, lbl]) => (
                        <button
                          key={k}
                          type="button"
                          onClick={() => setGearKindFilter(k)}
                          className={`px-2.5 py-1 rounded border text-[11px] ${
                            gearKindFilter === k
                              ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] font-semibold"
                              : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)]"
                          }`}
                        >
                          {lbl}
                        </button>
                      ))}
                    </div>

                    <div className="relative min-w-[240px]">
                      <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                      <input
                        type="search"
                        value={gearQuery}
                        onChange={(e) => setGearQuery(e.target.value)}
                        placeholder="Search sword, chestplate, netherite, mod…"
                        className="w-full pl-8 pr-3 py-1 bg-[var(--bg-well)] border border-[var(--border)] rounded font-mono"
                      />
                    </div>
                  </div>

                  {filteredGear.length === 0 ? (
                    <p className="text-[var(--faint)] py-6 text-center">
                      No weapons, tools, or armor match your filter.
                    </p>
                  ) : (
                    <div className="max-h-[54vh] overflow-auto space-y-1.5">
                      {filteredGear.map((g) => (
                        <div
                          key={g.item_id}
                          className="px-3 py-2 rounded border border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center justify-between gap-2"
                        >
                          <div className="min-w-0 space-y-0.5">
                            <div className="flex items-center gap-2 flex-wrap">
                              <span className="font-semibold text-[var(--ink)]">
                                {g.display_name}
                              </span>
                              <span className="font-mono text-[11px] text-[var(--muted)]">
                                {g.item_id}
                              </span>
                              <span className="px-1.5 py-0.2 rounded bg-[var(--surface-2)] text-[10px] uppercase text-[var(--muted)]">
                                {g.kind}
                              </span>
                              {g.outlier_level !== "normal" && (
                                <span className="px-1.5 py-0.2 rounded bg-rose-500/15 text-rose-300 text-[10px] font-semibold uppercase">
                                  {g.outlier_level} outlier
                                </span>
                              )}
                            </div>
                            <div className="text-[11px] font-mono text-[var(--faint)] flex flex-wrap gap-3">
                              {g.attack_damage != null && (
                                <span>Dmg: {g.attack_damage}</span>
                              )}
                              {g.attack_speed != null && (
                                <span>Spd: {g.attack_speed}</span>
                              )}
                              {g.dps != null && (
                                <span className="text-[var(--accent)]">
                                  DPS: {g.dps}
                                </span>
                              )}
                              {g.armor != null && (
                                <span>Armor: {g.armor}</span>
                              )}
                              {g.toughness != null && g.toughness > 0 && (
                                <span>Tough: {g.toughness}</span>
                              )}
                              {g.durability != null && (
                                <span>Durability: {g.durability}</span>
                              )}
                              {g.pct_vs_netherite != null && (
                                <span>{g.pct_vs_netherite}% vs Netherite</span>
                              )}
                            </div>
                          </div>

                          <div className="flex items-center gap-1.5 shrink-0">
                            <button
                              type="button"
                              onClick={() => loadGearIntoPatcher(g)}
                              className="px-2.5 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] font-medium text-[11px]"
                            >
                              Tune Stats
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                void previewAndApply({
                                  kind: "ban_item",
                                  item_id: g.item_id,
                                })
                              }
                              className="px-2 py-1 rounded border border-rose-500/30 bg-rose-500/10 text-rose-300 text-[11px]"
                            >
                              Ban
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </section>
              </>
            )}

            {/* All Damage Types */}
            {rpgSubTab === "damage_types" && (
              <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className="font-semibold text-[var(--ink)]">
                    Indexed Damage Types ({filteredDamageTypes.length})
                  </h3>
                  <input
                    type="search"
                    value={damageQuery}
                    onChange={(e) => setDamageQuery(e.target.value)}
                    placeholder="Filter damage types (fire, magic, fall, sonic_boom)…"
                    className="w-72 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1 font-mono"
                  />
                </div>
                <div className="max-h-[60vh] overflow-auto space-y-1.5">
                  {filteredDamageTypes.map((dt) => (
                    <div
                      key={`${dt.source}:${dt.id}`}
                      className="px-3 py-2 rounded border border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center justify-between gap-2 font-mono text-[11px]"
                    >
                      <div>
                        <div className="flex items-center gap-2">
                          <span className="font-semibold text-[var(--ink)]">
                            {dt.id}
                          </span>
                          <span className="px-1.5 py-0.2 rounded bg-[var(--surface-2)] text-[10px] uppercase text-[var(--accent)] font-sans">
                            {dt.family}
                          </span>
                          <span className="text-[10px] text-[var(--faint)]">
                            ({dt.source})
                          </span>
                        </div>
                        <div className="text-[10.5px] text-[var(--muted)]">
                          scaling={dt.scaling} • exhaustion={dt.exhaustion}
                          {dt.effects ? ` • effects=${dt.effects}` : ""}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() =>
                          void previewAndApply({
                            kind: "copy_raw_override",
                            source: dt.source,
                            rel_path: dt.rel_path,
                            is_override: dt.is_override,
                          })
                        }
                        className="px-2.5 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] font-sans"
                      >
                        Override JSON
                      </button>
                    </div>
                  ))}
                </div>
              </section>
            )}

            {/* Elemental Damage Family Unification */}
            {rpgSubTab === "unify" && (
              <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2.5">
                <h3 className="font-semibold text-[var(--ink)]">
                  Elemental DamageType Unification (
                  {report.rpg.damage_families.length} families)
                </h3>
                {report.rpg.damage_families.length === 0 ? (
                  <p className="text-[var(--faint)]">
                    No elemental damage types found.
                  </p>
                ) : (
                  <div className="space-y-1.5">
                    {report.rpg.damage_families.map((f) => (
                      <div
                        key={f.family}
                        className="p-3 rounded border border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center justify-between gap-2"
                      >
                        <div>
                          <span className="font-semibold text-[var(--ink)] uppercase">
                            {f.family}
                          </span>{" "}
                          {f.overlap_warning && (
                            <span className="px-1.5 py-0.2 rounded bg-amber-500/15 text-amber-300 text-[10px]">
                              {f.mod_count} namespaces overlap
                            </span>
                          )}
                          <div className="font-mono text-[11px] text-[var(--faint)] mt-0.5">
                            {f.damage_type_ids.join(", ")}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() =>
                            void previewAndApply({
                              kind: "unify_damage_types",
                              family: f.family,
                              damage_type_ids: f.damage_type_ids,
                              include_kubejs_hook: true,
                            })
                          }
                          className="px-2.5 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold text-[11px]"
                        >
                          Unify Tag + Hook
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            )}
          </div>
        )}

        {/* ================================================================
            LENS 6: RAW DATAPACK EXPLORER
           ================================================================ */}
        {lens === "raw" && report && (
          <div className="max-w-6xl mx-auto space-y-3">
            <div className="flex flex-wrap items-center gap-2">
              <select
                aria-label="Filter by source archive"
                value={rawSourceFilter}
                onChange={(e) => {
                  setRawSourceFilter(e.target.value);
                  setRawLimit(150);
                }}
                className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              >
                <option value="all">
                  All Sources ({rawSources.length} archives)
                </option>
                {rawSources.map((src) => (
                  <option key={src} value={src}>
                    {src}
                  </option>
                ))}
              </select>

              <select
                aria-label="Filter by datapack category"
                value={rawCategoryFilter}
                onChange={(e) => {
                  setRawCategoryFilter(e.target.value);
                  setRawLimit(150);
                }}
                className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5 text-[var(--ink)]"
              >
                <option value="all">All Categories</option>
                {rawCategories.map((cat) => (
                  <option key={cat} value={cat}>
                    {cat}
                  </option>
                ))}
              </select>

              <div className="relative flex-1 min-w-[240px]">
                <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                <input
                  type="search"
                  value={rawQuery}
                  onChange={(e) => {
                    setRawQuery(e.target.value);
                    setRawLimit(150);
                  }}
                  placeholder="Filter data/ entries by resource ID or path…"
                  className="w-full pl-8 pr-3 py-1.5 bg-[var(--bg-well)] border border-[var(--border)] rounded font-mono"
                />
              </div>

              <span className="text-[11px] text-[var(--faint)] font-mono">
                {filteredRaw.length} entries
              </span>
            </div>

            <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
              <div className="lg:col-span-5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-3">
                <div className="max-h-[64vh] overflow-auto space-y-1 font-mono text-[11px]">
                  {filteredRaw.slice(0, rawLimit).map((n, i) => (
                    <button
                      key={`${n.source}:${n.rel_path}:${i}`}
                      type="button"
                      onClick={() => void loadRawEntry(n)}
                      className={`w-full text-left px-2.5 py-1.5 rounded border ${
                        rawSelected?.rel_path === n.rel_path &&
                        rawSelected?.source === n.source
                          ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--ink)]"
                          : "border-transparent hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate font-semibold">
                          {n.resource_id}
                        </span>
                        <span className="shrink-0 px-1.5 py-0.2 rounded bg-[var(--bg-well)] text-[9.5px] text-[var(--accent)]">
                          {n.category}
                        </span>
                      </div>
                      <div className="text-[10px] text-[var(--faint)] truncate">
                        {n.source} • {n.rel_path}
                      </div>
                    </button>
                  ))}

                  {filteredRaw.length > rawLimit && (
                    <button
                      type="button"
                      onClick={() => setRawLimit((n) => n + 200)}
                      className="w-full py-1.5 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-2)] text-[var(--ink-2)] font-sans font-semibold"
                    >
                      Show More ({filteredRaw.length - rawLimit} remaining)
                    </button>
                  )}
                </div>
              </div>

              <div className="lg:col-span-7 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] flex flex-col overflow-hidden">
                {!rawSelected ? (
                  <div className="p-6 text-[var(--faint)]">
                    Select any indexed <code>data/</code> JSON entry on the left
                    to inspect read-only JSON and scaffold an override in your
                    external editor.
                  </div>
                ) : (
                  <>
                    <div className="px-3 py-2 border-b border-[var(--border)] flex items-center justify-between gap-2">
                      <span className="font-mono text-[11px] truncate text-[var(--ink)]">
                        {rawSelected.source} :: {rawSelected.rel_path}
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          void previewAndApply({
                            kind: "copy_raw_override",
                            source: rawSelected.source,
                            rel_path: rawSelected.rel_path,
                            is_override: rawSelected.is_override,
                          })
                        }
                        className="px-2.5 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1 shrink-0"
                      >
                        <ExternalLink className="w-3 h-3" />
                        <span>Copy as Override &amp; Open in Editor</span>
                      </button>
                    </div>
                    <pre className="flex-1 max-h-[64vh] overflow-auto p-3 bg-[var(--bg-well)] font-mono text-[11px] text-[var(--ink-2)] whitespace-pre select-text">
                      {rawContent}
                    </pre>
                  </>
                )}
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Read-Only Patch Preview Modal */}
      {previews && (
        <div
          role="dialog"
          aria-modal="true"
          onClick={() => {
            setPreviews(null);
            setPendingAction(null);
          }}
          className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-2xl rounded-[4px] border border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl overflow-hidden flex flex-col max-h-[80vh]"
          >
            <div className="px-4 py-3 border-b border-[var(--border)] flex items-center justify-between">
              <span className="font-semibold text-sm text-[var(--ink)]">
                Non-Destructive Patch Preview (Snapshot auto-created on apply)
              </span>
              <button
                type="button"
                onClick={() => {
                  setPreviews(null);
                  setPendingAction(null);
                }}
                className="text-[var(--muted)] hover:text-[var(--ink)]"
              >
                Cancel
              </button>
            </div>
            <div className="flex-1 overflow-auto p-4 space-y-3">
              {previews.map((p) => (
                <div
                  key={p.relative_path}
                  className="rounded border border-[var(--border)] bg-[var(--bg-well)] overflow-hidden"
                >
                  <div className="px-3 py-1.5 border-b border-[var(--border)] font-mono text-[11px] text-[var(--accent)]">
                    {p.relative_path} {p.is_new ? "(new file)" : "(update)"}
                  </div>
                  <pre className="p-3 font-mono text-[11px] text-[var(--ink-2)] whitespace-pre-wrap max-h-60 overflow-auto">
                    {p.unified_diff}
                  </pre>
                </div>
              ))}
            </div>
            <div className="px-4 py-3 border-t border-[var(--border)] flex items-center justify-end gap-2">
              <button
                type="button"
                onClick={() => void commitPendingPatch(false)}
                className="px-3 py-1.5 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
              >
                Apply Patch
              </button>
              <button
                type="button"
                onClick={() => void commitPendingPatch(true)}
                className="px-3 py-1.5 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)] font-semibold inline-flex items-center gap-1"
              >
                <ExternalLink className="w-3.5 h-3.5" />
                <span>Apply &amp; Open in External Editor</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

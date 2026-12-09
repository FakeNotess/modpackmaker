import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Ban,
  Box,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileJson,
  Flame,
  Hammer,
  Mountain,
  RefreshCw,
  Search,
  Sparkles,
  Tag,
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
  source: string;
  rel_path: string;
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
  source: string;
  rel_path: string;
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
  recipes: {
    total_recipes: number;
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

interface TweakingWorkbenchPageProps {
  workspace: WorkspaceSnapshot;
  onOpenExternalFile: (relativePath: string, line?: number) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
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
  const [banItemId, setBanItemId] = useState("");
  const [replaceFrom, setReplaceFrom] = useState("");
  const [replaceTo, setReplaceTo] = useState("");
  const [unifyTargetMode, setUnifyTargetMode] = useState<
    "kubejs" | "almost_unified"
  >("kubejs");

  // Lens 2: Tags
  const [tagQuery, setTagQuery] = useState("");
  const [selectedTag, setSelectedTag] = useState<TagSummary | null>(null);
  const [tagDraftValues, setTagDraftValues] = useState("");

  // Lens 3: Worldgen
  const [worldgenQuery, setWorldgenQuery] = useState("");
  const [editingSet, setEditingSet] = useState<StructureSetInfo | null>(null);
  const [draftSpacing, setDraftSpacing] = useState(24);
  const [draftSeparation, setDraftSeparation] = useState(8);

  // Lens 4: Loot Tables
  const [lootItemQuery, setLootItemQuery] = useState("minecraft:diamond");
  const [lootScale, setLootScale] = useState(0.5);

  // Lens 5: RPG (collapsible)
  const [rpgExpanded, setRpgExpanded] = useState(true);
  const [patchItemId, setPatchItemId] = useState("");
  const [patchDmg, setPatchDmg] = useState("");

  // Lens 6: Raw Datapack Explorer
  const [rawQuery, setRawQuery] = useState("");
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
      onNotify("error", `JAR index scan failed: ${err}`);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void runScan();
  }, [workspace.path]);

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

  const filteredTags = useMemo(() => {
    const list = report?.tags ?? [];
    const q = tagQuery.trim().toLowerCase();
    if (!q) return list.slice(0, 80);
    return list
      .filter(
        (t) =>
          t.tag_id.toLowerCase().includes(q) ||
          t.values.some((v) => v.toLowerCase().includes(q))
      )
      .slice(0, 80);
  }, [report?.tags, tagQuery]);

  const lootHits = useMemo(() => {
    const q = lootItemQuery.trim().toLowerCase();
    if (!q || !report) return [];
    const hits: {
      table: LootTableSummary;
      drop: LootDropEntry;
    }[] = [];
    for (const table of report.loot_tables) {
      for (const drop of table.drops) {
        if (drop.item.toLowerCase().includes(q)) {
          hits.push({ table, drop });
        }
      }
    }
    return hits.slice(0, 100);
  }, [report, lootItemQuery]);

  const filteredRaw = useMemo(() => {
    const list = report?.raw_entries ?? [];
    const q = rawQuery.trim().toLowerCase();
    if (!q) return list.slice(0, 120);
    return list
      .filter(
        (e) =>
          e.resource_id.toLowerCase().includes(q) ||
          e.source.toLowerCase().includes(q) ||
          e.category.toLowerCase().includes(q)
      )
      .slice(0, 120);
  }, [report?.raw_entries, rawQuery]);

  const filteredStructureSets = useMemo(() => {
    const list = report?.worldgen.structure_sets ?? [];
    const q = worldgenQuery.trim().toLowerCase();
    if (!q) return list;
    return list.filter(
      (s) =>
        s.id.toLowerCase().includes(q) || s.source.toLowerCase().includes(q)
    );
  }, [report?.worldgen.structure_sets, worldgenQuery]);

  const LENS_TABS: { id: LensId; label: string; icon: typeof Hammer }[] = [
    { id: "recipes", label: "Recipes & Unify", icon: Hammer },
    { id: "tags", label: "Tags", icon: Tag },
    { id: "worldgen", label: "Worldgen", icon: Mountain },
    { id: "loot", label: "Loot Tables", icon: Box },
    { id: "rpg", label: "Combat & RPG", icon: Flame },
    { id: "raw", label: "Raw Datapack", icon: FileJson },
  ];

  return (
    <div className="flex-1 flex flex-col min-h-0 overflow-hidden text-xs">
      {/* Lens Bar + Cache Stats */}
      <div className="px-5 py-2.5 border-b border-[var(--border)] bg-[var(--surface)]/75 flex flex-wrap items-center justify-between gap-2">
        <div className="inline-flex flex-wrap rounded-[3px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)] gap-0.5">
          {LENS_TABS.map(({ id, label, icon: Icon }) => (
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
            </button>
          ))}
        </div>

        <div className="flex items-center gap-2 text-[11px] text-[var(--muted)] font-mono">
          {report && (
            <span>
              {report.scanned_jars} JARs ({report.cache_hits} cached) •{" "}
              {report.layout.is_1_21_plus ? "1.21+ singular" : "1.20 plural"} (
              <code>#{report.layout.common_tag_ns}:</code>)
            </span>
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
        {/* LENS 1: RECIPES & UNIFICATION */}
        {lens === "recipes" && report && (
          <div className="max-w-5xl mx-auto space-y-5">
            {/* Quick Ban Item & Replace Input */}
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
                    placeholder="modid:overpowered_item"
                    className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono"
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
                    placeholder="from item/tag"
                    className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono"
                  />
                  <input
                    type="text"
                    value={replaceTo}
                    onChange={(e) => setReplaceTo(e.target.value)}
                    placeholder="to item/tag"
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

            {/* Recipe Collisions */}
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
                        {c.recipe_ids.length} conflicting recipes share the same
                        inputs
                      </div>
                      <div className="space-y-1">
                        {c.recipe_ids.map((rid, i) => (
                          <div
                            key={rid}
                            className="flex items-center justify-between gap-2 font-mono text-[11px]"
                          >
                            <span className="truncate">
                              <span className="text-[var(--ink)]">{rid}</span> →{" "}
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

            {/* Material Unification */}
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
          </div>
        )}

        {/* LENS 2: TAGS */}
        {lens === "tags" && report && (
          <div className="max-w-5xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-4">
            <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-3 space-y-2">
              <div className="relative">
                <Search className="w-3.5 h-3.5 text-[var(--faint)] absolute left-2.5 top-1/2 -translate-y-1/2" />
                <input
                  type="search"
                  value={tagQuery}
                  onChange={(e) => setTagQuery(e.target.value)}
                  placeholder="Search item, block, or damage_type tags…"
                  className="w-full pl-8 pr-2 py-1.5 bg-[var(--bg-well)] border border-[var(--border)] rounded"
                />
              </div>
              <div className="max-h-[60vh] overflow-auto space-y-1">
                {filteredTags.map((t) => (
                  <button
                    key={`${t.category}:${t.tag_id}`}
                    type="button"
                    onClick={() => {
                      setSelectedTag(t);
                      setTagDraftValues(t.values.join("\n"));
                    }}
                    className={`w-full text-left px-2.5 py-1.5 rounded border font-mono text-[11px] ${
                      selectedTag?.tag_id === t.tag_id &&
                      selectedTag?.category === t.category
                        ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--ink)]"
                        : "border-transparent hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                    }`}
                  >
                    <div className="truncate">#{t.tag_id}</div>
                    <div className="text-[10px] text-[var(--faint)]">
                      {t.category} • {t.values.length} entries •{" "}
                      {t.sources.length} source(s)
                    </div>
                  </button>
                ))}
              </div>
            </div>

            <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
              {!selectedTag ? (
                <p className="text-[var(--faint)]">
                  Select a tag on the left to inspect contributing mods and
                  write a managed datapack override (<code>replace: false</code>
                  ).
                </p>
              ) : (
                <>
                  <div>
                    <div className="font-mono font-semibold text-sm text-[var(--ink)]">
                      #{selectedTag.tag_id}
                    </div>
                    <div className="text-[11px] text-[var(--muted)]">
                      Sources: {selectedTag.sources.join(", ")}
                    </div>
                  </div>
                  <label className="block space-y-1">
                    <span className="text-[11px] text-[var(--muted)]">
                      Tag entries (one per line)
                    </span>
                    <textarea
                      rows={12}
                      value={tagDraftValues}
                      onChange={(e) => setTagDraftValues(e.target.value)}
                      className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded p-2 font-mono text-[11px]"
                    />
                  </label>
                  <button
                    type="button"
                    onClick={() =>
                      void previewAndApply({
                        kind: "override_tag",
                        category: selectedTag.category,
                        tag_id: selectedTag.tag_id,
                        values: tagDraftValues
                          .split("\n")
                          .map((s) => s.trim())
                          .filter(Boolean),
                        replace: false,
                      })
                    }
                    className="px-3 py-1.5 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  >
                    Preview Managed Datapack Override
                  </button>
                </>
              )}
            </div>
          </div>
        )}

        {/* LENS 3: WORLDGEN & STRUCTURES */}
        {lens === "worldgen" && report && (
          <div className="max-w-5xl mx-auto space-y-5">
            <input
              type="search"
              value={worldgenQuery}
              onChange={(e) => setWorldgenQuery(e.target.value)}
              placeholder="Filter structure sets & placed features…"
              className="w-full max-w-md bg-[var(--bg-well)] border border-[var(--border)] rounded px-3 py-1.5"
            />

            <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2.5">
              <h3 className="font-semibold text-[var(--ink)]">
                Structure Sets ({filteredStructureSets.length} —{" "}
                {report.worldgen.duplicate_salt_count} duplicate salt alert(s))
              </h3>
              <div className="space-y-1.5 max-h-80 overflow-auto">
                {filteredStructureSets.map((s) => (
                  <div
                    key={`${s.source}:${s.id}`}
                    className={`p-2.5 rounded border flex flex-wrap items-center justify-between gap-2 ${
                      s.duplicate_salt
                        ? "border-rose-500/40 bg-rose-500/5"
                        : "border-[var(--border)] bg-[var(--bg-well)]"
                    }`}
                  >
                    <div className="font-mono text-[11px]">
                      <div className="text-[var(--ink)] font-semibold">
                        {s.id}{" "}
                        <span className="text-[var(--faint)] font-normal">
                          ({s.source})
                        </span>
                      </div>
                      <div className="text-[var(--muted)]">
                        salt={s.salt ?? "?"} • spacing={s.spacing ?? "?"} •
                        separation={s.separation ?? "?"}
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
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => {
                          const uniqueSalt =
                            Math.floor(Math.random() * 1_900_000_000) + 100_000;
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
                        Auto-Assign Unique Salt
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
                ))}
              </div>

              {editingSet && (
                <div className="p-3 rounded border border-[var(--accent-line)] bg-[var(--bg-well)] space-y-2">
                  <div className="font-mono font-semibold text-[var(--ink)]">
                    Tune {editingSet.id}
                  </div>
                  <div className="grid grid-cols-2 gap-4">
                    <label className="space-y-1">
                      <span>Spacing: {draftSpacing} chunks</span>
                      <input
                        type="range"
                        min={4}
                        max={80}
                        value={draftSpacing}
                        onChange={(e) => setDraftSpacing(Number(e.target.value))}
                        className="w-full accent-[var(--accent)]"
                      />
                    </label>
                    <label className="space-y-1">
                      <span>Separation: {draftSeparation} chunks</span>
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
            </section>

            <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2">
              <h3 className="font-semibold text-[var(--ink)]">
                Ore Placed Features (
                {report.worldgen.placed_features.filter((f) => f.is_ore_like).length}
                )
              </h3>
              <div className="max-h-60 overflow-auto space-y-1">
                {report.worldgen.placed_features
                  .filter((f) => f.is_ore_like)
                  .slice(0, 60)
                  .map((f) => (
                    <div
                      key={`${f.source}:${f.id}`}
                      className="px-2.5 py-1.5 rounded bg-[var(--bg-well)] border border-[var(--border)] flex items-center justify-between gap-2 font-mono text-[11px]"
                    >
                      <span className="truncate">
                        {f.id}{" "}
                        <span className="text-[var(--faint)]">
                          ({f.source})
                        </span>
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          void previewAndApply({
                            kind: "disable_placed_feature",
                            feature_id: f.id,
                          })
                        }
                        className="px-2 py-0.5 rounded border border-rose-500/30 bg-rose-500/10 text-rose-300 font-sans shrink-0"
                      >
                        Disable Ore Vein
                      </button>
                    </div>
                  ))}
              </div>
            </section>
          </div>
        )}

        {/* LENS 4: LOOT TABLES */}
        {lens === "loot" && report && (
          <div className="max-w-5xl mx-auto space-y-4">
            <div className="flex flex-wrap items-center gap-2">
              <input
                type="search"
                value={lootItemQuery}
                onChange={(e) => setLootItemQuery(e.target.value)}
                placeholder="Reverse-lookup item ID (e.g. minecraft:diamond)…"
                className="flex-1 min-w-[240px] bg-[var(--bg-well)] border border-[var(--border)] rounded px-3 py-1.5 font-mono"
              />
              <label className="flex items-center gap-1.5">
                <span className="text-[var(--muted)]">Scale multiplier:</span>
                <input
                  type="number"
                  step={0.1}
                  min={0.1}
                  max={5}
                  value={lootScale}
                  onChange={(e) => setLootScale(Number(e.target.value))}
                  className="w-20 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono"
                />
              </label>
            </div>

            <div className="space-y-1.5">
              {lootHits.length === 0 ? (
                <p className="text-[var(--faint)] p-4 rounded border border-[var(--border)] bg-[var(--surface)]">
                  No loot tables match &ldquo;{lootItemQuery}&rdquo; across{" "}
                  {report.loot_tables.length} indexed loot tables.
                </p>
              ) : (
                lootHits.map(({ table, drop }, idx) => (
                  <div
                    key={`${table.id}:${idx}`}
                    className="p-2.5 rounded border border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-2 font-mono text-[11px]"
                  >
                    <div className="min-w-0">
                      <div className="text-[var(--ink)] font-semibold truncate">
                        {table.id}{" "}
                        <span className="text-[var(--faint)] font-normal">
                          ({table.source})
                        </span>
                      </div>
                      <div className="text-[var(--muted)]">
                        {drop.item} • pool #{drop.pool} • weight={drop.weight} •
                        rolls={JSON.stringify(drop.rolls)}
                      </div>
                    </div>
                    <div className="flex items-center gap-1.5 font-sans">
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
                        className="px-2 py-1 rounded border border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--accent)]"
                      >
                        Scale ×{lootScale}
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          void previewAndApply({
                            kind: "modify_loot",
                            table_id: table.id,
                            item_id: drop.item,
                            action: "remove",
                            weight_multiplier: null,
                          })
                        }
                        className="px-2 py-1 rounded border border-rose-500/30 bg-rose-500/10 text-rose-300"
                      >
                        Remove Drop
                      </button>
                    </div>
                  </div>
                ))
              )}
            </div>
          </div>
        )}

        {/* LENS 5: COMBAT & RPG BALANCE (OPTIONAL / COLLAPSIBLE) */}
        {lens === "rpg" && report && (
          <div className="max-w-5xl mx-auto space-y-4">
            <button
              type="button"
              onClick={() => setRpgExpanded((v) => !v)}
              className="flex items-center gap-1.5 font-semibold text-sm text-[var(--ink)]"
            >
              {rpgExpanded ? (
                <ChevronDown className="w-4 h-4" />
              ) : (
                <ChevronRight className="w-4 h-4" />
              )}
              <span>
                Combat &amp; RPG Balance Lens ({report.rpg.outlier_count}{" "}
                outlier(s), {report.rpg.overlapping_families} overlapping
                elemental damage families)
              </span>
            </button>

            {rpgExpanded && (
              <div className="space-y-4">
                <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-2.5">
                  <h3 className="font-semibold text-[var(--ink)]">
                    Elemental DamageType Unification (
                    {report.rpg.damage_families.length} families)
                  </h3>
                  {report.rpg.damage_families.length === 0 ? (
                    <p className="text-[var(--faint)]">
                      No custom elemental damage types found in mods/.
                    </p>
                  ) : (
                    <div className="space-y-1.5">
                      {report.rpg.damage_families.map((f) => (
                        <div
                          key={f.family}
                          className="p-2.5 rounded border border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center justify-between gap-2"
                        >
                          <div>
                            <span className="font-semibold text-[var(--ink)] uppercase">
                              {f.family}
                            </span>{" "}
                            {f.overlap_warning && (
                              <span className="px-1.5 py-0.2 rounded bg-amber-500/15 text-amber-300 text-[10px]">
                                {f.mod_count} mods overlap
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

                <section className="p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] space-y-3">
                  <h3 className="font-semibold text-[var(--ink)]">
                    Netherite Z-Score Gear Outliers &amp; Quick Stat Patch
                  </h3>
                  <div className="flex flex-wrap gap-2">
                    <input
                      type="text"
                      value={patchItemId}
                      onChange={(e) => setPatchItemId(e.target.value)}
                      placeholder="modid:op_sword"
                      className="flex-1 min-w-[200px] bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1 font-mono"
                    />
                    <input
                      type="number"
                      step={0.5}
                      value={patchDmg}
                      onChange={(e) => setPatchDmg(e.target.value)}
                      placeholder="Attack Damage (e.g. 9.0)"
                      className="w-44 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1 font-mono"
                    />
                    <button
                      type="button"
                      disabled={!patchItemId.trim() || !patchDmg.trim()}
                      onClick={() =>
                        void previewAndApply({
                          kind: "patch_rpg_gear",
                          item_id: patchItemId.trim(),
                          attack_damage: Number(patchDmg),
                          attack_speed: null,
                          armor: null,
                          toughness: null,
                          durability: null,
                        })
                      }
                      className="px-3 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold disabled:opacity-40"
                    >
                      Preview Patch
                    </button>
                  </div>
                  {report.rpg.gear.length > 0 ? (
                    <div className="max-h-60 overflow-auto space-y-1 font-mono text-[11px]">
                      {report.rpg.gear.slice(0, 50).map((g) => (
                        <div
                          key={g.item_id}
                          className="px-2.5 py-1 rounded bg-[var(--bg-well)] border border-[var(--border)] flex items-center justify-between gap-2"
                        >
                          <span>{g.item_id}</span>
                          <span className="text-[var(--muted)]">
                            {g.dps != null ? `DPS ${g.dps}` : ""}
                            {g.pct_vs_netherite != null
                              ? ` • ${g.pct_vs_netherite}% Netherite`
                              : ""}
                            {g.z_score != null ? ` (z=${g.z_score})` : ""}
                          </span>
                        </div>
                      ))}
                    </div>
                  ) : (
                    <p className="text-[var(--faint)]">
                      Place a runtime dump at{" "}
                      <code>kubejs/exported/gear_stats.json</code> to view full
                      Netherite Z-score tables, or patch any item ID directly
                      above.
                    </p>
                  )}
                </section>
              </div>
            )}
          </div>
        )}

        {/* LENS 6: RAW DATAPACK EXPLORER */}
        {lens === "raw" && report && (
          <div className="max-w-6xl mx-auto grid grid-cols-1 lg:grid-cols-2 gap-4">
            <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-3 space-y-2">
              <input
                type="search"
                value={rawQuery}
                onChange={(e) => setRawQuery(e.target.value)}
                placeholder="Filter mod data/ entries by ID, JAR, or category…"
                className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2.5 py-1.5"
              />
              <div className="max-h-[62vh] overflow-auto space-y-1 font-mono text-[11px]">
                {filteredRaw.map((n, i) => (
                  <button
                    key={`${n.source}:${n.rel_path}:${i}`}
                    type="button"
                    onClick={() => void loadRawEntry(n)}
                    className={`w-full text-left px-2 py-1.5 rounded border ${
                      rawSelected?.rel_path === n.rel_path &&
                      rawSelected?.source === n.source
                        ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--ink)]"
                        : "border-transparent hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                    }`}
                  >
                    <div className="truncate">{n.resource_id}</div>
                    <div className="text-[10px] text-[var(--faint)] truncate">
                      [{n.category}] {n.source} • {n.rel_path}
                    </div>
                  </button>
                ))}
              </div>
            </div>

            <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] flex flex-col overflow-hidden">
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
                      {rawSelected.rel_path}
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
                  <pre className="flex-1 max-h-[62vh] overflow-auto p-3 bg-[var(--bg-well)] font-mono text-[11px] text-[var(--ink-2)] whitespace-pre select-text">
                    {rawContent}
                  </pre>
                </>
              )}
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

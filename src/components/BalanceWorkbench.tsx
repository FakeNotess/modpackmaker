import { memo, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  FileCode2,
  Flame,
  Play,
  RefreshCw,
  Scale,
  Shield,
  SlidersHorizontal,
  Swords,
  Wrench,
} from "lucide-react";

export interface GearEntry {
  item_id: string;
  display_name: string;
  mod_id: string;
  source_jar: string;
  kind: string;
  slot: string;
  attack_damage: number | null;
  attack_speed: number | null;
  dps: number | null;
  armor: number | null;
  toughness: number | null;
  durability: number | null;
  stat_source: string;
  outlier_level: string;
  outlier_reason: string | null;
}

export interface DamageTypeEntry {
  id: string;
  mod_id: string;
  source: string;
  message_id: string;
  scaling: string;
  effects: string | null;
  exhaustion: number;
  tags: string[];
  family: string;
}

export interface DamageFamilySummary {
  family: string;
  count: number;
  mod_count: number;
  damage_type_ids: string[];
  overlap_warning: boolean;
}

export interface BalanceAuditReport {
  gear: GearEntry[];
  damage_types: DamageTypeEntry[];
  damage_families: DamageFamilySummary[];
  scanned_jars: number;
  scanned_datapacks: number;
  stats_with_numbers: number;
  outlier_count: number;
  overlapping_families: number;
  has_runtime_dump: boolean;
}

interface JavaRuntimeOption {
  path: string;
  version: string;
  major_version: number | null;
}

interface HeadlessDumpResult {
  success: boolean;
  duration_secs: number;
  dumped_gear_count: number;
  dumped_damage_types: number;
  reason: string;
  report: BalanceAuditReport;
}

interface BalanceWorkbenchProps {
  workspacePath: string;
  initialTab?: "gear" | "damage";
  javaRuntimes?: JavaRuntimeOption[];
  defaultServerJar?: string;
  onServerJarChange?: (jarPath: string) => void;
  onOpenFileInIde: (relPath: string) => void;
  onNotify: (kind: "success" | "error" | "info", message: string) => void;
}

export const BalanceWorkbench = memo(function BalanceWorkbench({
  workspacePath,
  initialTab = "gear",
  javaRuntimes = [],
  defaultServerJar = "",
  onServerJarChange,
  onOpenFileInIde,
  onNotify,
}: BalanceWorkbenchProps) {
  const [tab, setTab] = useState<"gear" | "damage">(initialTab);
  const [report, setReport] = useState<BalanceAuditReport | null>(null);
  const [loading, setLoading] = useState(false);

  // Automatic Headless Dump state
  const [dumpOpen, setDumpOpen] = useState(false);
  const [dumpJarPath, setDumpJarPath] = useState(defaultServerJar);
  const [dumpJavaPath, setDumpJavaPath] = useState("");
  const [dumpRunning, setDumpRunning] = useState(false);
  const [dumpElapsed, setDumpElapsed] = useState(0);

  useEffect(() => {
    if (defaultServerJar && !dumpJarPath) {
      setDumpJarPath(defaultServerJar);
    }
  }, [defaultServerJar]);

  useEffect(() => {
    if (!dumpRunning) {
      setDumpElapsed(0);
      return;
    }
    const id = window.setInterval(() => setDumpElapsed((s) => s + 1), 1000);
    return () => window.clearInterval(id);
  }, [dumpRunning]);

  // Gear filters
  const [gearSearch, setGearSearch] = useState("");
  const [kindFilter, setKindFilter] = useState<"all" | "weapon" | "armor">("all");
  const [slotFilter, setSlotFilter] = useState<string>("all");
  const [outliersOnly, setOutliersOnly] = useState(false);
  const [showBaselines, setShowBaselines] = useState(true);

  // Inline gear patch editor
  const [patchingItem, setPatchingItem] = useState<GearEntry | null>(null);
  const [patchDmg, setPatchDmg] = useState("");
  const [patchSpd, setPatchSpd] = useState("");
  const [patchArmor, setPatchArmor] = useState("");
  const [patchTough, setPatchTough] = useState("");
  const [patchDur, setPatchDur] = useState("");

  // Damage type filters & unification
  const [damageSearch, setDamageSearch] = useState("");
  const [selectedFamily, setSelectedFamily] = useState<string>("all");
  const [unifySelectedIds, setUnifySelectedIds] = useState<string[]>([]);
  const [includeKubejsHook, setIncludeKubejsHook] = useState(true);

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  async function runScan() {
    setLoading(true);
    try {
      const res = await invoke<BalanceAuditReport>("scan_balance_audit_cmd", {
        path: workspacePath,
      });
      setReport(res);
    } catch (err) {
      onNotify("error", `Balance scan failed: ${err}`);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    runScan();
  }, [workspacePath]);

  const filteredGear = useMemo(() => {
    if (!report) return [];
    const q = gearSearch.trim().toLowerCase();
    return report.gear.filter((g) => {
      if (!showBaselines && g.stat_source === "vanilla_baseline") return false;
      if (kindFilter !== "all" && g.kind !== kindFilter) return false;
      if (slotFilter !== "all" && g.slot !== slotFilter) return false;
      if (
        outliersOnly &&
        g.outlier_level !== "high" &&
        g.outlier_level !== "extreme"
      ) {
        return false;
      }
      if (q) {
        return (
          g.item_id.toLowerCase().includes(q) ||
          g.display_name.toLowerCase().includes(q) ||
          g.mod_id.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [report, gearSearch, kindFilter, slotFilter, outliersOnly, showBaselines]);

  const filteredDamageTypes = useMemo(() => {
    if (!report) return [];
    const q = damageSearch.trim().toLowerCase();
    return report.damage_types.filter((d) => {
      if (selectedFamily !== "all" && d.family !== selectedFamily) return false;
      if (q) {
        return (
          d.id.toLowerCase().includes(q) ||
          d.mod_id.toLowerCase().includes(q) ||
          d.message_id.toLowerCase().includes(q) ||
          d.tags.some((t) => t.toLowerCase().includes(q))
        );
      }
      return true;
    });
  }, [report, damageSearch, selectedFamily]);

  const activeFamilySummary = useMemo(() => {
    if (!report || selectedFamily === "all") return null;
    return report.damage_families.find((f) => f.family === selectedFamily) ?? null;
  }, [report, selectedFamily]);

  function selectFamily(family: string) {
    setSelectedFamily(family);
    if (family === "all" || !report) {
      setUnifySelectedIds([]);
      return;
    }
    const fam = report.damage_families.find((f) => f.family === family);
    setUnifySelectedIds(fam ? [...fam.damage_type_ids] : []);
  }

  function startPatch(item: GearEntry) {
    setPatchingItem(item);
    setPatchDmg(item.attack_damage !== null ? String(item.attack_damage) : "");
    setPatchSpd(item.attack_speed !== null ? String(item.attack_speed) : "");
    setPatchArmor(item.armor !== null ? String(item.armor) : "");
    setPatchTough(item.toughness !== null ? String(item.toughness) : "");
    setPatchDur(item.durability !== null ? String(item.durability) : "");
  }

  async function handleSaveGearPatch() {
    if (!patchingItem) return;
    const parseNum = (s: string) => {
      const t = s.trim();
      if (!t) return null;
      const n = Number(t);
      return Number.isFinite(n) ? n : null;
    };
    const parseIntVal = (s: string) => {
      const t = s.trim();
      if (!t) return null;
      const n = parseInt(t, 10);
      return Number.isFinite(n) && n > 0 ? n : null;
    };

    try {
      const rel = await invoke<string>("write_gear_balance_patch_cmd", {
        path: workspacePath,
        itemId: patchingItem.item_id,
        attackDamage: parseNum(patchDmg),
        attackSpeed: parseNum(patchSpd),
        armor: parseNum(patchArmor),
        toughness: parseNum(patchTough),
        durability: parseIntVal(patchDur),
      });
      onNotify("success", `Wrote balance patch for ${patchingItem.item_id} to ${rel}`);
      setPatchingItem(null);
      onOpenFileInIde(rel);
    } catch (err) {
      onNotify("error", `Failed to write gear patch: ${err}`);
    }
  }

  async function handleInstallDumper() {
    try {
      const rel = await invoke<string>("write_kubejs_gear_dumper_cmd", {
        path: workspacePath,
      });
      onNotify(
        "success",
        `Installed ${rel}. Run /modpackstudio_dump_gear in-game or use Auto-Dump Headless.`
      );
      onOpenFileInIde(rel);
    } catch (err) {
      onNotify("error", `Failed to write dumper script: ${err}`);
    }
  }

  async function handlePickDumpJar() {
    const picked = await open({
      multiple: false,
      title: "Select Minecraft Server .jar for Automatic Headless Dump",
      filters: [{ name: "Server JAR", extensions: ["jar"] }],
    });
    if (typeof picked === "string" && picked.trim()) {
      setDumpJarPath(picked);
      onServerJarChange?.(picked);
    }
  }

  async function handleRunAutoDumpOneClick() {
    setDumpRunning(true);
    onNotify(
      "info",
      "Preparing isolated server (downloading Java/server JAR/KubeJS if needed) and dumping all modded gear & damage types…"
    );
    try {
      const res = await invoke<HeadlessDumpResult>(
        "run_auto_headless_gear_dump_cmd",
        {
          path: workspacePath,
          javaBin: dumpJavaPath.trim() || null,
          timeoutSecs: 240,
        }
      );
      setReport(res.report);
      if (res.success) {
        onNotify(
          "success",
          `Auto-dump complete in ${res.duration_secs}s: ${res.dumped_gear_count} gear items, ${res.dumped_damage_types} damage types.`
        );
      } else {
        onNotify("error", `${res.reason} (${res.duration_secs}s)`);
      }
    } catch (err) {
      onNotify("error", `Auto-dump failed: ${err}`);
    } finally {
      setDumpRunning(false);
    }
  }

  async function handleRunHeadlessDump() {
    if (!dumpJarPath.trim()) {
      await handlePickDumpJar();
      return;
    }
    setDumpRunning(true);
    onNotify(
      "info",
      "Booting headless server in background to dump all modded gear & damage types…"
    );
    try {
      const res = await invoke<HeadlessDumpResult>("run_headless_gear_dump_cmd", {
        path: workspacePath,
        serverJar: dumpJarPath.trim(),
        javaBin: dumpJavaPath.trim() || null,
        timeoutSecs: 180,
      });
      setReport(res.report);
      if (res.success) {
        onNotify(
          "success",
          `Headless dump complete in ${res.duration_secs}s: ${res.dumped_gear_count} gear items, ${res.dumped_damage_types} damage types.`
        );
        setDumpOpen(false);
      } else {
        onNotify("error", `${res.reason} (${res.duration_secs}s)`);
      }
    } catch (err) {
      onNotify("error", `Headless dump failed: ${err}`);
    } finally {
      setDumpRunning(false);
    }
  }

  async function handleUnifyFamily() {
    if (!activeFamilySummary || unifySelectedIds.length === 0) return;
    try {
      const written = await invoke<string[]>("write_damage_type_unification_cmd", {
        path: workspacePath,
        family: activeFamilySummary.family,
        damageTypeIds: unifySelectedIds,
        includeKubejsHook,
      });
      onNotify(
        "success",
        `Unified ${unifySelectedIds.length} ${activeFamilySummary.family} damage types (${written.join(", ")})`
      );
      if (written[0]) {
        onOpenFileInIde(written[0]);
      }
    } catch (err) {
      onNotify("error", `Unification failed: ${err}`);
    }
  }

  return (
    <div className="flex-1 flex flex-col min-h-0 bg-[var(--bg)] text-[var(--ink)]">
      {/* Header Bar */}
      <div className="px-5 py-3.5 border-b border-[var(--border)] bg-[var(--surface)] flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <Scale className="w-4 h-4 text-[var(--accent)]" />
          <div>
            <h2 className="font-display text-sm font-semibold text-[var(--ink)]">
              Balance Workbench — Gear Outliers &amp; Damage Types
            </h2>
            <p className="text-[11px] text-[var(--muted)]">
              Audit weapons &amp; armor against Netherite baselines and unify overlapping elemental damage types across mods.
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={dumpRunning}
            onClick={handleRunAutoDumpOneClick}
            title="1-Click: automatically downloads Java + server JAR + KubeJS into an isolated runner, boots silently, dumps every modded weapon/tool/armor/damage type, and refreshes this table"
            className="btn-tactile px-3 py-1.5 text-[11px] font-semibold rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] inline-flex items-center gap-1.5 disabled:opacity-50"
          >
            <Play className="w-3 h-3" />
            <span>
              {dumpRunning
                ? `Auto-Dumping (${dumpElapsed}s)…`
                : "Auto-Dump Stats (1-Click)"}
            </span>
          </button>
          <button
            type="button"
            onClick={() => setDumpOpen((v) => !v)}
            title="Use a custom server .jar or Java runtime"
            className="btn-tactile px-2.5 py-1.5 text-[11px] font-medium rounded-[3px] border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)]"
          >
            Custom JAR
          </button>
          <button
            type="button"
            onClick={handleInstallDumper}
            title="Generates a KubeJS command (/modpackstudio_dump_gear) for manual in-game export"
            className="btn-tactile px-2.5 py-1.5 text-[11px] font-medium rounded-[3px] border border-[var(--border-strong)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center gap-1.5"
          >
            <Download className="w-3.5 h-3.5 text-[var(--muted)]" />
            <span>Script</span>
          </button>
          <button
            type="button"
            onClick={runScan}
            disabled={loading}
            className="btn-tactile px-2.5 py-1.5 text-[11px] font-medium rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface-2)] hover:bg-[var(--surface-hover)] text-[var(--ink)] inline-flex items-center gap-1.5 disabled:opacity-50"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
            <span>{loading ? "Scanning…" : "Rescan"}</span>
          </button>
        </div>
      </div>

      {/* Automatic Headless Dump Drawer */}
      {dumpOpen && (
        <div className="px-5 py-3 border-b border-[var(--accent-line)] bg-[var(--surface-2)] space-y-2.5 text-xs">
          <div className="flex items-center justify-between gap-2">
            <div>
              <span className="font-semibold text-[var(--ink)]">
                Automatic Headless Gear &amp; Damage Type Dump
              </span>
              <p className="text-[11px] text-[var(--muted)]">
                Boots your server <code className="text-[var(--ink-2)]">.jar</code> silently in background (no game window), exports exact runtime stats for every modded weapon, tool, armor piece, and damage type via KubeJS, then stops automatically.
              </p>
            </div>
            <button
              type="button"
              onClick={() => setDumpOpen(false)}
              className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)]"
            >
              Close
            </button>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={dumpJarPath}
              onChange={(e) => {
                setDumpJarPath(e.target.value);
                onServerJarChange?.(e.target.value);
              }}
              placeholder="Path to Minecraft server .jar…"
              className="flex-1 min-w-52 bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2.5 py-1.5 font-mono text-xs text-[var(--ink)]"
            />
            <button
              type="button"
              onClick={handlePickDumpJar}
              className="btn-tactile px-2.5 py-1.5 rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)]"
            >
              Browse .jar…
            </button>
            {javaRuntimes.length > 0 && (
              <select
                aria-label="Select Java runtime for headless dump"
                value={dumpJavaPath}
                onChange={(e) => setDumpJavaPath(e.target.value)}
                className="bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2 py-1.5 text-xs text-[var(--ink-2)]"
              >
                <option value="">Auto Java</option>
                {javaRuntimes.map((j) => (
                  <option key={j.path} value={j.path}>
                    Java {j.major_version ?? "?"} ({j.version})
                  </option>
                ))}
              </select>
            )}
            <button
              type="button"
              disabled={dumpRunning}
              onClick={handleRunHeadlessDump}
              className="btn-tactile px-3.5 py-1.5 rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold inline-flex items-center gap-1.5 disabled:opacity-50"
            >
              <Play className="w-3 h-3" />
              <span>
                {dumpRunning
                  ? "Running Headless Dump…"
                  : dumpJarPath.trim()
                    ? "Run Automatic Dump"
                    : "Pick Server .jar & Run"}
              </span>
            </button>
          </div>
        </div>
      )}

      {/* Summary Ledger Strip */}
      {report && (
        <div className="grid grid-cols-2 lg:grid-cols-4 border-b border-[var(--border)] bg-[var(--bg-well)] divide-x divide-[var(--border)]">
          <div className="px-4 py-2.5">
            <div className="spec-label">Scanned Sources</div>
            <div className="font-mono text-sm font-semibold text-[var(--ink)] mt-0.5">
              {report.scanned_jars} jars{" "}
              <span className="text-[var(--muted)] font-normal text-xs">
                / {report.scanned_datapacks} datapacks
              </span>
            </div>
          </div>
          <div className="px-4 py-2.5">
            <div className="spec-label">Weapons &amp; Armor</div>
            <div className="font-mono text-sm font-semibold text-[var(--ink)] mt-0.5">
              {report.gear.length}{" "}
              <span className="text-[var(--muted)] font-normal text-xs">
                ({report.stats_with_numbers} with numeric stats)
              </span>
            </div>
          </div>
          <div className="px-4 py-2.5">
            <div className="spec-label">OP Outliers</div>
            <div
              className={`font-mono text-sm font-semibold mt-0.5 ${
                report.outlier_count > 0 ? "text-[var(--danger)]" : "text-[var(--ok)]"
              }`}
            >
              {report.outlier_count} flagged
            </div>
          </div>
          <div className="px-4 py-2.5">
            <div className="spec-label">Overlapping Damage Families</div>
            <div
              className={`font-mono text-sm font-semibold mt-0.5 ${
                report.overlapping_families > 0
                  ? "text-[var(--accent)]"
                  : "text-[var(--ok)]"
              }`}
            >
              {report.overlapping_families} families{" "}
              <span className="text-[var(--muted)] font-normal text-xs">
                ({report.damage_types.length} types total)
              </span>
            </div>
          </div>
        </div>
      )}

      {/* Sub-Tabs */}
      <div className="px-5 border-b border-[var(--border)] bg-[var(--surface)] flex items-center gap-1">
        <button
          type="button"
          onClick={() => setTab("gear")}
          className={`px-3.5 py-2 text-xs font-medium border-b-2 inline-flex items-center gap-2 transition-colors ${
            tab === "gear"
              ? "border-[var(--accent)] text-[var(--ink)]"
              : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
          }`}
        >
          <Swords className="w-3.5 h-3.5" />
          <span>Weapons &amp; Armor Audit</span>
          {report && report.outlier_count > 0 && (
            <span className="font-mono text-[10px] px-1.5 py-0.5 rounded-[2px] bg-[var(--danger-soft)] text-[var(--danger)]">
              {report.outlier_count} OP
            </span>
          )}
        </button>
        <button
          type="button"
          onClick={() => setTab("damage")}
          className={`px-3.5 py-2 text-xs font-medium border-b-2 inline-flex items-center gap-2 transition-colors ${
            tab === "damage"
              ? "border-[var(--accent)] text-[var(--ink)]"
              : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
          }`}
        >
          <Flame className="w-3.5 h-3.5" />
          <span>Damage Types &amp; Unifier</span>
          {report && report.overlapping_families > 0 && (
            <span className="font-mono text-[10px] px-1.5 py-0.5 rounded-[2px] bg-[var(--accent-soft)] text-[var(--accent)]">
              {report.overlapping_families} overlap
            </span>
          )}
        </button>
      </div>

      {/* TAB 1: WEAPONS & ARMOR OUTLIER AUDIT */}
      {tab === "gear" && (
        <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
          {/* Filter Strip */}
          <div className="px-5 py-2.5 border-b border-[var(--border)] bg-[var(--bg-well)] flex flex-wrap items-center gap-2 text-xs">
            <input
              type="search"
              value={gearSearch}
              onChange={(e) => setGearSearch(e.target.value)}
              placeholder="Filter by item name, ID, or mod…"
              className="w-64 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2.5 py-1 text-xs text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
            />
            <div className="inline-flex rounded-[3px] border border-[var(--border)] bg-[var(--surface)] overflow-hidden">
              {(["all", "weapon", "armor"] as const).map((k) => (
                <button
                  key={k}
                  type="button"
                  onClick={() => setKindFilter(k)}
                  className={`px-2.5 py-1 text-[11px] capitalize ${
                    kindFilter === k
                      ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                      : "text-[var(--muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {k === "all" ? "All Gear" : `${k}s`}
                </button>
              ))}
            </div>
            <select
              aria-label="Filter by slot"
              value={slotFilter}
              onChange={(e) => setSlotFilter(e.target.value)}
              className="bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2 py-1 text-[11px] text-[var(--ink-2)]"
            >
              <option value="all">All Slots</option>
              <option value="sword">Sword</option>
              <option value="axe">Axe</option>
              <option value="heavy">Heavy / Melee</option>
              <option value="ranged">Ranged</option>
              <option value="magic">Magic / Staff</option>
              <option value="helmet">Helmet</option>
              <option value="chestplate">Chestplate</option>
              <option value="leggings">Leggings</option>
              <option value="boots">Boots</option>
            </select>
            <label className="inline-flex items-center gap-1.5 text-[11px] text-[var(--ink-2)] ml-1 cursor-pointer">
              <input
                type="checkbox"
                checked={outliersOnly}
                onChange={(e) => setOutliersOnly(e.target.checked)}
                className="accent-[var(--accent)]"
              />
              <span>OP Outliers only</span>
            </label>
            <label className="inline-flex items-center gap-1.5 text-[11px] text-[var(--muted)] cursor-pointer">
              <input
                type="checkbox"
                checked={showBaselines}
                onChange={(e) => setShowBaselines(e.target.checked)}
                className="accent-[var(--accent)]"
              />
              <span>Show Vanilla Baselines</span>
            </label>
            <span className="ml-auto font-mono text-[11px] text-[var(--faint)]">
              {filteredGear.length} shown
            </span>
          </div>

          {/* Runtime Dump Hint Banner */}
          {report && !report.has_runtime_dump && (
            <div className="px-5 py-2 border-b border-[var(--border)] bg-[var(--surface)] text-[11px] text-[var(--muted)] flex items-center justify-between gap-3">
              <span>
                Static scan reads 1.21+ recipe components, item tags, and JAR models. Click{" "}
                <strong className="text-[var(--ink)]">Auto-Dump Stats (1-Click)</strong> above to automatically download an isolated server runner and extract exact runtime stats for every modded weapon, tool, armor piece, and damage type.
              </span>
            </div>
          )}

          {/* Inline KubeJS Patch Editor */}
          {patchingItem && (
            <div className="px-5 py-3 border-b border-[var(--accent-line)] bg-[var(--surface-2)] space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Wrench className="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span className="text-xs font-semibold text-[var(--ink)]">
                    KubeJS Balance Patch: {patchingItem.display_name}
                  </span>
                  <span className="font-mono text-[11px] text-[var(--muted)]">
                    ({patchingItem.item_id})
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => setPatchingItem(null)}
                  className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)]"
                >
                  Cancel
                </button>
              </div>
              <div className="grid grid-cols-2 sm:grid-cols-5 gap-2 text-xs">
                <label className="space-y-1">
                  <span className="spec-label">Attack Damage</span>
                  <input
                    type="number"
                    step="0.5"
                    value={patchDmg}
                    onChange={(e) => setPatchDmg(e.target.value)}
                    placeholder="e.g. 9.0"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-xs text-[var(--ink)]"
                  />
                </label>
                <label className="space-y-1">
                  <span className="spec-label">Attack Speed</span>
                  <input
                    type="number"
                    step="0.1"
                    value={patchSpd}
                    onChange={(e) => setPatchSpd(e.target.value)}
                    placeholder="e.g. 1.6"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-xs text-[var(--ink)]"
                  />
                </label>
                <label className="space-y-1">
                  <span className="spec-label">Armor</span>
                  <input
                    type="number"
                    step="0.5"
                    value={patchArmor}
                    onChange={(e) => setPatchArmor(e.target.value)}
                    placeholder="e.g. 8"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-xs text-[var(--ink)]"
                  />
                </label>
                <label className="space-y-1">
                  <span className="spec-label">Toughness</span>
                  <input
                    type="number"
                    step="0.5"
                    value={patchTough}
                    onChange={(e) => setPatchTough(e.target.value)}
                    placeholder="e.g. 3"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-xs text-[var(--ink)]"
                  />
                </label>
                <label className="space-y-1">
                  <span className="spec-label">Durability</span>
                  <input
                    type="number"
                    step="50"
                    value={patchDur}
                    onChange={(e) => setPatchDur(e.target.value)}
                    placeholder="e.g. 2031"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-2 py-1 font-mono text-xs text-[var(--ink)]"
                  />
                </label>
              </div>
              <div className="flex items-center justify-end gap-2">
                <button
                  type="button"
                  onClick={handleSaveGearPatch}
                  className="btn-tactile px-3 py-1.5 text-xs font-semibold rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] inline-flex items-center gap-1.5"
                >
                  <FileCode2 className="w-3.5 h-3.5" />
                  <span>Write to kubejs/startup_scripts/balance_gear.js</span>
                </button>
              </div>
            </div>
          )}

          {/* Gear Table */}
          <div className="flex-1 overflow-auto">
            <table className="w-full text-left border-collapse text-xs">
              <thead className="sticky top-0 bg-[var(--surface)] border-b border-[var(--border)] z-10">
                <tr className="spec-label">
                  <th className="py-2 px-4 font-medium">Item</th>
                  <th className="py-2 px-2 font-medium">Mod</th>
                  <th className="py-2 px-2 font-medium">Slot</th>
                  <th className="py-2 px-2 font-medium text-right">Dmg</th>
                  <th className="py-2 px-2 font-medium text-right">Spd</th>
                  <th className="py-2 px-2 font-medium text-right">DPS</th>
                  <th className="py-2 px-2 font-medium text-right">Armor</th>
                  <th className="py-2 px-2 font-medium text-right">Tough</th>
                  <th className="py-2 px-2 font-medium text-right">Dur</th>
                  <th className="py-2 px-3 font-medium">Outlier Status</th>
                  <th className="py-2 px-3 font-medium text-right">Action</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border)]">
                {filteredGear.map((g) => (
                  <tr
                    key={g.item_id}
                    className={`hover:bg-[var(--surface-2)]/60 ${
                      g.stat_source === "vanilla_baseline"
                        ? "bg-[var(--bg-well)]/50"
                        : ""
                    }`}
                  >
                    <td className="py-2 px-4">
                      <div className="flex items-center gap-2">
                        {g.kind === "armor" ? (
                          <Shield className="w-3.5 h-3.5 text-[var(--muted)] shrink-0" />
                        ) : (
                          <Swords className="w-3.5 h-3.5 text-[var(--muted)] shrink-0" />
                        )}
                        <div className="min-w-0">
                          <div className="font-medium text-[var(--ink)] truncate max-w-xs">
                            {g.display_name}
                          </div>
                          <div className="font-mono text-[10px] text-[var(--faint)] truncate max-w-xs">
                            {g.item_id}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td className="py-2 px-2 font-mono text-[11px] text-[var(--muted)]">
                      {g.mod_id}
                    </td>
                    <td className="py-2 px-2 font-mono text-[10px] uppercase text-[var(--ink-2)]">
                      {g.slot}
                    </td>
                    <td className="py-2 px-2 font-mono text-right text-[var(--ink)]">
                      {g.attack_damage !== null ? g.attack_damage.toFixed(1) : "—"}
                    </td>
                    <td className="py-2 px-2 font-mono text-right text-[var(--muted)]">
                      {g.attack_speed !== null ? g.attack_speed.toFixed(1) : "—"}
                    </td>
                    <td className="py-2 px-2 font-mono text-right text-[var(--ink-2)]">
                      {g.dps !== null ? g.dps.toFixed(1) : "—"}
                    </td>
                    <td className="py-2 px-2 font-mono text-right text-[var(--ink)]">
                      {g.armor !== null ? g.armor.toFixed(1) : "—"}
                    </td>
                    <td className="py-2 px-2 font-mono text-right text-[var(--muted)]">
                      {g.toughness !== null ? g.toughness.toFixed(1) : "—"}
                    </td>
                    <td className="py-2 px-2 font-mono text-right text-[var(--faint)]">
                      {g.durability ?? "—"}
                    </td>
                    <td className="py-2 px-3">
                      {g.outlier_level === "extreme" ? (
                        <span
                          title={g.outlier_reason ?? ""}
                          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[2px] bg-[var(--danger-soft)] border border-[var(--danger-line)] text-[var(--danger)] font-mono text-[10px] font-semibold"
                        >
                          <AlertTriangle className="w-3 h-3" />
                          <span>EXTREME</span>
                        </span>
                      ) : g.outlier_level === "high" ? (
                        <span
                          title={g.outlier_reason ?? ""}
                          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[2px] bg-[var(--accent-soft)] border border-[var(--accent-line)] text-[var(--accent)] font-mono text-[10px] font-semibold"
                        >
                          <span>HIGH</span>
                        </span>
                      ) : g.stat_source === "vanilla_baseline" ? (
                        <span className="font-mono text-[10px] text-[var(--faint)]">
                          BASELINE
                        </span>
                      ) : g.outlier_level === "normal" ? (
                        <span className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--ok)]">
                          <CheckCircle2 className="w-3 h-3" />
                          <span>OK</span>
                        </span>
                      ) : (
                        <span className="font-mono text-[10px] text-[var(--faint)]">
                          NO STATS
                        </span>
                      )}
                      {g.outlier_reason && (
                        <div className="text-[10px] text-[var(--muted)] mt-0.5 truncate max-w-[200px]">
                          {g.outlier_reason}
                        </div>
                      )}
                    </td>
                    <td className="py-2 px-3 text-right">
                      {g.stat_source !== "vanilla_baseline" && (
                        <button
                          type="button"
                          onClick={() => startPatch(g)}
                          className="btn-tactile px-2 py-1 text-[10px] font-mono rounded-[3px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] hover:text-[var(--accent)] text-[var(--ink-2)] inline-flex items-center gap-1"
                        >
                          <SlidersHorizontal className="w-3 h-3" />
                          <span>Tune</span>
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
                {filteredGear.length === 0 && (
                  <tr>
                    <td
                      colSpan={11}
                      className="py-10 text-center text-xs text-[var(--muted)]"
                    >
                      No weapons or armor match the current filter.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* TAB 2: DAMAGE TYPES & ELEMENTAL FAMILY UNIFIER */}
      {tab === "damage" && (
        <div className="flex-1 flex flex-col min-h-0 overflow-auto p-5 space-y-5">
          {/* Elemental Family Overlap Matrix */}
          <section className="space-y-2.5">
            <div className="flex items-center justify-between gap-2">
              <span className="spec-label">
                Elemental Damage Families — click a family to inspect &amp; unify
              </span>
              {selectedFamily !== "all" && (
                <button
                  type="button"
                  onClick={() => selectFamily("all")}
                  className="text-[11px] font-mono text-[var(--accent)] hover:underline"
                >
                  Show all families
                </button>
              )}
            </div>

            {report && report.damage_families.length === 0 ? (
              <div className="rounded-[4px] border border-dashed border-[var(--border-strong)] bg-[var(--surface)] p-6 text-center text-xs text-[var(--muted)]">
                No custom <code className="text-[var(--ink)]">data/*/damage_type/*.json</code> definitions found in installed mod JARs or datapacks.
              </div>
            ) : (
              <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-2">
                {report?.damage_families.map((fam) => (
                  <button
                    key={fam.family}
                    type="button"
                    onClick={() =>
                      selectFamily(selectedFamily === fam.family ? "all" : fam.family)
                    }
                    className={`p-3 rounded-[4px] border text-left transition-colors border-l-2 ${
                      selectedFamily === fam.family
                        ? "border-[var(--accent)] border-l-[var(--accent)] bg-[var(--surface-2)]"
                        : fam.overlap_warning
                          ? "border-[var(--border)] border-l-[var(--danger)] bg-[var(--surface)] hover:border-[var(--border-strong)]"
                          : "border-[var(--border)] border-l-transparent bg-[var(--surface)] hover:border-[var(--border-strong)]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1">
                      <span className="font-mono text-xs font-semibold uppercase text-[var(--ink)]">
                        {fam.family}
                      </span>
                      {fam.overlap_warning && (
                        <span className="font-mono text-[9px] px-1 py-0.5 rounded-[2px] bg-[var(--danger-soft)] text-[var(--danger)] font-semibold">
                          OVERLAP
                        </span>
                      )}
                    </div>
                    <div className="font-mono text-[11px] text-[var(--muted)] mt-1">
                      {fam.count} type{fam.count === 1 ? "" : "s"} · {fam.mod_count} mod
                      {fam.mod_count === 1 ? "" : "s"}
                    </div>
                  </button>
                ))}
              </div>
            )}
          </section>

          {/* Unification Action Panel when a family is selected */}
          {activeFamilySummary && (
            <section className="rounded-[4px] border border-[var(--accent-line)] bg-[var(--surface)] p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <div className="flex items-center gap-2">
                    <span className="font-display text-sm font-semibold text-[var(--ink)] capitalize">
                      Unify &ldquo;{activeFamilySummary.family}&rdquo; Damage Types
                    </span>
                    <span className="font-mono text-[11px] text-[var(--accent)]">
                      #modpack_studio:is_{activeFamilySummary.family}
                    </span>
                  </div>
                  <p className="text-[11px] text-[var(--muted)] mt-0.5">
                    Select which damage types belong to this unified family. Generates a datapack tag JSON so resistances, enchants, and scripts treat them as one element.
                  </p>
                </div>
                <button
                  type="button"
                  onClick={handleUnifyFamily}
                  disabled={unifySelectedIds.length === 0}
                  className="btn-tactile px-3.5 py-1.5 text-xs font-semibold rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] disabled:opacity-40 inline-flex items-center gap-1.5"
                >
                  <FileCode2 className="w-3.5 h-3.5" />
                  <span>
                    Generate Unified Tag ({unifySelectedIds.length})
                  </span>
                </button>
              </div>

              <div className="flex flex-wrap gap-1.5">
                {activeFamilySummary.damage_type_ids.map((id) => {
                  const checked = unifySelectedIds.includes(id);
                  return (
                    <label
                      key={id}
                      className={`inline-flex items-center gap-1.5 px-2 py-1 rounded-[3px] border text-[11px] font-mono cursor-pointer ${
                        checked
                          ? "border-[var(--accent-line)] bg-[var(--accent-soft)] text-[var(--ink)]"
                          : "border-[var(--border)] bg-[var(--bg-well)] text-[var(--muted)]"
                      }`}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={(e) => {
                          if (e.target.checked) {
                            setUnifySelectedIds((prev) => [...prev, id]);
                          } else {
                            setUnifySelectedIds((prev) =>
                              prev.filter((x) => x !== id)
                            );
                          }
                        }}
                        className="accent-[var(--accent)]"
                      />
                      <span>{id}</span>
                    </label>
                  );
                })}
              </div>

              <label className="inline-flex items-center gap-2 text-xs text-[var(--ink-2)] cursor-pointer">
                <input
                  type="checkbox"
                  checked={includeKubejsHook}
                  onChange={(e) => setIncludeKubejsHook(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>
                  Also generate KubeJS damage hook (
                  <code className="text-[var(--accent)]">
                    kubejs/server_scripts/unify_damage_{activeFamilySummary.family}.js
                  </code>
                  )
                </span>
              </label>
            </section>
          )}

          {/* Damage Types Table */}
          <section className="space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="spec-label">
                Registered Damage Types ({filteredDamageTypes.length})
              </span>
              <input
                type="search"
                value={damageSearch}
                onChange={(e) => setDamageSearch(e.target.value)}
                placeholder="Search damage type ID, mod, or tag…"
                className="w-64 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2.5 py-1 text-xs text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>

            <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] overflow-hidden">
              <table className="w-full text-left border-collapse text-xs">
                <thead className="bg-[var(--bg-well)] border-b border-[var(--border)]">
                  <tr className="spec-label">
                    <th className="py-2 px-3 font-medium">Damage Type ID</th>
                    <th className="py-2 px-2 font-medium">Mod</th>
                    <th className="py-2 px-2 font-medium">Family</th>
                    <th className="py-2 px-2 font-medium">Scaling</th>
                    <th className="py-2 px-2 font-medium">Effects</th>
                    <th className="py-2 px-2 font-medium">Tags</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border)]">
                  {filteredDamageTypes.map((dt) => (
                    <tr key={dt.id} className="hover:bg-[var(--surface-2)]/60">
                      <td className="py-2 px-3 font-mono text-[11px] text-[var(--ink)]">
                        {dt.id}
                      </td>
                      <td className="py-2 px-2 font-mono text-[11px] text-[var(--muted)]">
                        {dt.mod_id}
                      </td>
                      <td className="py-2 px-2">
                        <button
                          type="button"
                          onClick={() => selectFamily(dt.family)}
                          className="font-mono text-[10px] uppercase px-1.5 py-0.5 rounded-[2px] border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--accent-line)] text-[var(--ink-2)]"
                        >
                          {dt.family}
                        </button>
                      </td>
                      <td className="py-2 px-2 font-mono text-[10px] text-[var(--muted)]">
                        {dt.scaling}
                      </td>
                      <td className="py-2 px-2 font-mono text-[10px] text-[var(--muted)]">
                        {dt.effects ?? "hurt"}
                      </td>
                      <td className="py-2 px-2">
                        <div className="flex flex-wrap gap-1">
                          {dt.tags.length === 0 ? (
                            <span className="font-mono text-[10px] text-[var(--faint)]">
                              —
                            </span>
                          ) : (
                            dt.tags.map((tag) => (
                              <span
                                key={tag}
                                className="font-mono text-[10px] px-1.5 py-0.5 rounded-[2px] bg-[var(--bg-well)] border border-[var(--border)] text-[var(--ink-2)]"
                              >
                                {tag}
                              </span>
                            ))
                          )}
                        </div>
                      </td>
                    </tr>
                  ))}
                  {filteredDamageTypes.length === 0 && (
                    <tr>
                      <td
                        colSpan={6}
                        className="py-8 text-center text-xs text-[var(--muted)]"
                      >
                        No damage types match the current filter.
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </section>
        </div>
      )}
    </div>
  );
});

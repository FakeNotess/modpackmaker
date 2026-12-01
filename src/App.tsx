import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import CodeMirror from "@uiw/react-codemirror";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { StreamLanguage } from "@codemirror/language";
import { toml as tomlMode } from "@codemirror/legacy-modes/mode/toml";
import { properties as propertiesMode } from "@codemirror/legacy-modes/mode/properties";
import { oneDark } from "@codemirror/theme-one-dark";
import {
  AlertTriangle,
  ArrowLeftRight,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Clock,
  Command,
  Download,
  FileCode2,
  FilePlus,
  FileSearch,
  FlaskConical,
  Folder,
  FolderOpen,
  FolderPlus,
  FolderTree,
  GitBranch,
  GitFork,
  History,
  Keyboard,
  Layers,
  Package,
  PlusCircle,
  RefreshCw,
  Scale,
  Search,
  Settings,
  SlidersHorizontal,
  Tag,
  Trash2,
  Upload,
  Wrench,
} from "lucide-react";
import { ConfigEditor, ExternalEditor } from "./components/ConfigEditor";
import { BalanceWorkbench } from "./components/BalanceWorkbench";
import { BottomPanel, BottomTab, DiagnosticItem } from "./components/BottomPanel";
import { MigrationAssistant } from "./components/MigrationAssistant";
import { PackSettingsPage } from "./components/PackSettingsPage";
import { TestingAutomationPanel } from "./components/TestingAutomationPanel";
import { Tier1CrashForensicsCard } from "./components/Tier1CrashForensicsCard";
import { CommandPalette, PaletteCommand } from "./components/CommandPalette";
import {
  ContextMenu,
  ContextMenuItem,
  ContextMenuState,
} from "./components/ContextMenu";
import { DependencyGraph } from "./components/DependencyGraph";
import { DiffViewer, FileDiffEntry } from "./components/DiffViewer";
import {
  GitSourceControlPanel,
  type GitStatusInfo,
} from "./components/GitSourceControlPanel";
import { ModDetailsDrawer } from "./components/ModDetailsDrawer";
import {
  ModpackEditors,
  StudioGroup,
  StudioSubEditor,
} from "./components/ModpackEditors";
import {
  ContextualDrawer,
  isContextualDrawerSupported,
} from "./components/ContextualDrawer";
import {
  StudioFinish,
  useUiPreferencesStore,
} from "./store/useUiPreferencesStore";
import { AppSettings, SettingsModal } from "./components/SettingsModal";
import { ShortcutsModal } from "./components/ShortcutsModal";
import { ToastContainer, ToastItem } from "./components/Toasts";

const tomlLang = StreamLanguage.define(tomlMode);
const propertiesLang = StreamLanguage.define(propertiesMode);

const KUBEJS_SNIPPETS: [string, string][] = [
  [
    "Remove Recipe",
    "\nServerEvents.recipes(event => {\n  event.remove({ output: 'minecraft:diamond_sword' })\n})\n",
  ],
  [
    "Shaped Crafting Recipe",
    "\nServerEvents.recipes(event => {\n  event.shaped('minecraft:cobblestone', [\n    'AA ',\n    'AA ',\n    '   '\n  ], {\n    A: 'minecraft:dirt'\n  })\n})\n",
  ],
  [
    "Add Item Tag",
    "\nServerEvents.tags('item', event => {\n  event.add('forge:ingots/custom', 'minecraft:iron_ingot')\n})\n",
  ],
];

type StudioTheme = "workbench" | "paper" | "moss";
type EasyTab =
  | "mods"
  | "studio"
  | "balance"
  | "testing"
  | "backups"
  | "export"
  | "settings";
type IdeTab = "explorer" | "find" | "search" | "mods" | "graph" | "git" | "snapshots" | "tools";
type ContentType = "mod" | "shader" | "resourcepack" | "datapack";
type ModLoader = "fabric" | "neoforge" | "forge" | "quilt";
type Side = "client" | "server" | "both";
type ModStatusFilter = "all" | "enabled" | "disabled";

interface AppInfo {
  name: string;
  version: string;
  core_status: string;
}

interface JavaInstallation {
  path: string;
  version: string;
  major_version: number | null;
}

interface CacheStats {
  cached_jars: number;
  total_bytes: number;
  db_path: string;
}

interface ModUpdateItem {
  name: string;
  slug: string;
  from_version: string;
  to_version: string;
  pinned: boolean;
}

interface TextMatch {
  relative_path: string;
  line_number: number;
  line_text: string;
}

interface LauncherLocation {
  launcher: string;
  label: string;
  root_path: string;
  exists: boolean;
  instance_count: number;
}

interface DetectedInstance {
  name: string;
  path: string;
  launcher: string;
  launcher_label: string;
  has_pack_toml: boolean;
  mod_count: number;
  mc_version: string | null;
  loader: string | null;
}

interface LauncherScanResult {
  locations: LauncherLocation[];
  instances: DetectedInstance[];
}

interface PackModEntry {
  name: string;
  slug: string;
  platform: string;
  project_id: string;
  version_pin: string | null;
  side: Side;
  enabled: boolean;
  tags?: string[];
  note?: string;
}

interface PackManifest {
  name: string;
  version: string;
  author: string;
  mc_version: string;
  loader: ModLoader;
  mods: PackModEntry[];
}

interface LockedMod {
  name: string;
  slug: string;
  platform: string;
  project_id: string;
  version_id: string;
  version_number: string;
  side: Side;
  enabled: boolean;
  filename: string;
  required_by: string[];
}

interface PackLock {
  mc_version: string;
  loader: ModLoader;
  locked_mods: LockedMod[];
}

interface WorkspaceNode {
  name: string;
  relative_path: string;
  is_dir: boolean;
  children: WorkspaceNode[];
}

interface SnapshotInfo {
  id: string;
  label: string;
  created_at_epoch: number;
  mod_count: number;
}

interface SnapshotDiff {
  added: string[];
  removed: string[];
  changed: string[];
}

interface WorkspaceSnapshot {
  path: string;
  manifest: PackManifest | null;
  lock: PackLock | null;
  tree: WorkspaceNode[];
  snapshots: SnapshotInfo[];
  diagnostics: DiagnosticItem[];
}

interface Project {
  id: string;
  slug: string;
  name: string;
  summary: string;
  platform: string;
  downloads: number;
  icon_url: string | null;
  url: string;
  categories: string[];
}

interface OpenFileTab {
  relativePath: string;
  content: string;
  dirty: boolean;
}

function formatDownloads(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

function formatEpoch(epoch: number): string {
  if (!epoch) return "Just now";
  return new Date(epoch * 1000).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const {
    uiMode: viewMode,
    setUiMode: setViewMode,
    ideContextualDrawer,
    studioFinish,
    setStudioFinish,
  } = useUiPreferencesStore();
  const [sessionDrawerDismissed, setSessionDrawerDismissed] = useState(false);

  const studioTheme: StudioTheme =
    studioFinish === "studio-paper"
      ? "paper"
      : studioFinish === "forest-ink"
        ? "moss"
        : "workbench";
  const setStudioTheme = (next: StudioTheme) => {
    const mapped: StudioFinish =
      next === "paper"
        ? "studio-paper"
        : next === "moss"
          ? "forest-ink"
          : "graphite-copper";
    setStudioFinish(mapped);
  };
  const [easyTab, setEasyTab] = useState<EasyTab>("mods");
  const [contentSubTab, setContentSubTab] = useState<"installed" | "add">("installed");
  const [settingsTab, setSettingsTab] = useState<"general" | "java" | "storage">("general");
  const [ideTab, setIdeTab] = useState<IdeTab>("explorer");
  const lastFocusRefreshRef = useRef<number>(0);

  useEffect(() => {
    document.documentElement.dataset.theme = studioFinish;
    document.documentElement.dataset.density =
      viewMode === "easy" ? "studio" : "ide";
  }, [studioFinish, viewMode]);

  const [scanResult, setScanResult] = useState<LauncherScanResult>({
    locations: [],
    instances: [],
  });
  const [launcherFilter, setLauncherFilter] = useState<string>("all");
  const [instanceFilter, setInstanceFilter] = useState("");
  const [customPath, setCustomPath] = useState("");
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot | null>(null);

  const [initName, setInitName] = useState("My Modpack");
  const [initMc, setInitMc] = useState("1.21.1");
  const [initLoader, setInitLoader] = useState<ModLoader>("fabric");

  const [modFilter, setModFilter] = useState("");
  const [modStatusFilter, setModStatusFilter] = useState<ModStatusFilter>("all");
  const [contentType, setContentType] = useState<ContentType>("mod");
  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<Project[]>([]);
  const [detailsProject, setDetailsProject] = useState<Project | null>(null);
  const [globalFindQuery, setGlobalFindQuery] = useState("");
  const [globalFindHits, setGlobalFindHits] = useState<TextMatch[]>([]);
  const [backupLabel, setBackupLabel] = useState("");

  const [busyMsg, setBusyMsg] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [runtimeProgress, setRuntimeProgress] = useState<{
    percent: number;
    message: string;
    active: boolean;
  } | null>(null);

  const [openTabs, setOpenTabs] = useState<OpenFileTab[]>([]);
  const [activeTabPath, setActiveTabPath] = useState<string | null>(null);
  const [bottomPanelOpen, setBottomPanelOpen] = useState(false);
  const [bottomTab, setBottomTab] = useState<BottomTab>("terminal");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [gitInfo, setGitInfo] = useState<GitStatusInfo | null>(null);
  const [serverJarPath, setServerJarPath] = useState("");
  const [selectedJava, setSelectedJava] = useState("");
  const [testOutput, setTestOutput] = useState<string | null>(null);
  const [editingMetaModId, setEditingMetaModId] = useState<string | null>(null);
  const [metaTagsInput, setMetaTagsInput] = useState("");
  const [metaNoteInput, setMetaNoteInput] = useState("");
  const [settings, setSettings] = useState<AppSettings>({
    curseforge_api_key: "",
    default_side: "both",
    editor_font_size: 12,
  });
  const [externalEditors, setExternalEditors] = useState<ExternalEditor[]>([
    { id: "default", label: "Default App" },
  ]);
  const [javaRuntimes, setJavaRuntimes] = useState<JavaInstallation[]>([]);
  const [cacheStats, setCacheStats] = useState<CacheStats | null>(null);
  const [centerCanvas, setCenterCanvas] = useState<
    "editor" | "graph" | "diff" | "configs" | "studio" | "balance"
  >("editor");
  const [balanceTab, setBalanceTab] = useState<"gear" | "damage">("gear");
  const [studioTarget, setStudioTarget] = useState<{
    group: StudioGroup;
    sub: StudioSubEditor;
  }>({ group: "scripting", sub: "kubejs" });
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [newPathMode, setNewPathMode] = useState<"file" | "folder" | null>(null);
  const [newPathInput, setNewPathInput] = useState("");
  const [ideModFilter, setIdeModFilter] = useState("");
  const [configDiffState, setConfigDiffState] = useState<{
    snapshotId: string;
    diffs: FileDiffEntry[];
  } | null>(null);
  const [updatePreview, setUpdatePreview] = useState<ModUpdateItem[] | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastIdRef = useRef(1);
  const [selectedModIds, setSelectedModIds] = useState<string[]>([]);
  const [recentWorkspaces, setRecentWorkspaces] = useState<
    { name: string; path: string }[]
  >(() => {
    try {
      const raw = localStorage.getItem("modpack_studio_recent");
      return raw ? JSON.parse(raw) : [];
    } catch {
      return [];
    }
  });
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    const saved = Number(localStorage.getItem("modpack_studio_sidebar_w"));
    return saved >= 200 && saved <= 480 ? saved : 288;
  });
  const [bottomHeight, setBottomHeight] = useState<number>(() => {
    const saved = Number(localStorage.getItem("modpack_studio_bottom_h"));
    return saved >= 150 && saved <= 520 ? saved : 256;
  });

  const toastTimersRef = useRef<Set<number>>(new Set());

  useEffect(() => {
    return () => {
      for (const timer of toastTimersRef.current) {
        window.clearTimeout(timer);
      }
      toastTimersRef.current.clear();
    };
  }, []);

  // Release workspace-scoped buffers when switching or closing a workspace
  useEffect(() => {
    setOpenTabs([]);
    setActiveTabPath(null);
    setSearchResults([]);
    setGlobalFindHits([]);
    setConfigDiffState(null);
    setDiffPreview(null);
    setTestOutput(null);
    setSelectedModIds([]);
  }, [workspace?.path]);

  function pushToast(
    kind: ToastItem["kind"],
    message: string,
    actionLabel?: string,
    onAction?: () => void
  ) {
    const id = toastIdRef.current++;
    setStatusMsg(message);
    setToasts((prev) => [...prev.slice(-3), { id, kind, message, actionLabel, onAction }]);
    const timer = window.setTimeout(() => {
      toastTimersRef.current.delete(timer);
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4500);
    toastTimersRef.current.add(timer);
  }

  function startSidebarResize(e: React.MouseEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startW = sidebarWidth;
    let latestW = startW;
    function onMove(ev: MouseEvent) {
      latestW = Math.min(480, Math.max(200, startW + (ev.clientX - startX)));
      setSidebarWidth(latestW);
    }
    function onUp() {
      localStorage.setItem("modpack_studio_sidebar_w", String(latestW));
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("blur", onUp);
    }
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    window.addEventListener("blur", onUp);
  }

  function startBottomResize(e: React.MouseEvent) {
    e.preventDefault();
    const startY = e.clientY;
    const startH = bottomHeight;
    let latestH = startH;
    function onMove(ev: MouseEvent) {
      latestH = Math.min(520, Math.max(150, startH + (startY - ev.clientY)));
      setBottomHeight(latestH);
    }
    function onUp() {
      localStorage.setItem("modpack_studio_bottom_h", String(latestH));
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("blur", onUp);
    }
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    window.addEventListener("blur", onUp);
  }
  const [diffPreview, setDiffPreview] = useState<{
    id: string;
    diff: SnapshotDiff;
  } | null>(null);

  async function refreshLauncherScan() {
    try {
      const scan = await invoke<LauncherScanResult>("scan_launcher_locations");
      setScanResult(scan);
    } catch {
      // ignore in browser preview
    }
  }

  useEffect(() => {
    invoke<AppInfo>("get_app_info").then(setInfo).catch(() => {});
    invoke<ExternalEditor[]>("list_external_editors")
      .then(setExternalEditors)
      .catch(() => {});
    invoke<AppSettings>("get_settings_cmd")
      .then(setSettings)
      .catch(() => {});

    // Silent first-run bootstrap: SQLite dual-hash cache, launcher scan, and Java detection
    invoke<{
      cache: CacheStats | null;
      launchers: LauncherScanResult;
      java_runtimes: JavaInstallation[];
    }>("bootstrap_environment")
      .then((res) => {
        setCacheStats(res.cache);
        setScanResult(res.launchers);
        setJavaRuntimes(res.java_runtimes);
      })
      .catch(() => {
        refreshLauncherScan();
      });

    let unlisten: (() => void) | undefined;
    listen<{ percent: number; message: string; active: boolean }>(
      "runtime:download-progress",
      (ev) => {
        setRuntimeProgress(ev.payload.active ? ev.payload : null);
      }
    )
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (
        ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "p") ||
        ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k")
      ) {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        setSettingsOpen((v) => !v);
      } else if (
        (e.ctrlKey || e.metaKey) &&
        e.shiftKey &&
        e.key.toLowerCase() === "f"
      ) {
        e.preventDefault();
        setViewMode("ide");
        setIdeTab("find");
      } else if ((e.ctrlKey || e.metaKey) && e.key === "/") {
        e.preventDefault();
        setShortcutsOpen((v) => !v);
      } else if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        setViewMode("ide");
        setPaletteOpen(true);
      } else if ((e.ctrlKey || e.metaKey) && e.key === "`") {
        e.preventDefault();
        setViewMode("ide");
        setBottomTab("terminal");
        setBottomPanelOpen((v) => !v);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setSidebarOpen((v) => !v);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  // Auto-refresh workspace metadata when returning focus (throttled to avoid UI stutter)
  useEffect(() => {
    function onFocus() {
      if (!workspace) return;
      const now = Date.now();
      if (now - lastFocusRefreshRef.current < 10_000) return;
      lastFocusRefreshRef.current = now;
      invoke<WorkspaceSnapshot>("open_workspace", { path: workspace.path })
        .then((snap) => setWorkspace(snap))
        .catch(() => {});
      invoke<GitStatusInfo>("git_status_cmd", { path: workspace.path })
        .then(setGitInfo)
        .catch(() => {});
    }
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [workspace?.path]);

  async function handleOpenWorkspace(
    path: string,
    hint?: { name?: string; mc?: string | null; loader?: string | null }
  ) {
    if (!path.trim()) return;
    setBusyMsg("Opening workspace...");
    setStatusMsg(null);
    try {
      const snap = await invoke<WorkspaceSnapshot>("open_workspace", { path });
      setWorkspace(snap);
      setCustomPath(snap.path);
      setSelectedModIds([]);
      const label =
        snap.manifest?.name ??
        hint?.name ??
        snap.path.split(/[\\/]/).filter(Boolean).pop() ??
        snap.path;
      setRecentWorkspaces((prev) => {
        const next = [
          { name: label, path: snap.path },
          ...prev.filter((r) => r.path !== snap.path),
        ].slice(0, 6);
        localStorage.setItem("modpack_studio_recent", JSON.stringify(next));
        return next;
      });
      if (!snap.manifest) {
        if (hint?.name) setInitName(hint.name);
        if (hint?.mc) setInitMc(hint.mc);
        if (
          hint?.loader &&
          ["fabric", "neoforge", "forge", "quilt"].includes(hint.loader)
        ) {
          setInitLoader(hint.loader as ModLoader);
        }
      }
      setOpenTabs([]);
      setActiveTabPath(null);
      setDiffPreview(null);
      invoke<GitStatusInfo>("git_status_cmd", { path: snap.path })
        .then(setGitInfo)
        .catch(() => setGitInfo(null));
    } catch (err) {
      setStatusMsg(`Failed to open workspace: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleBrowseFolder(defaultPath?: string) {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        defaultPath,
        title: "Select Modpack or Launcher Instance Folder",
      });
      if (typeof selected === "string" && selected.trim()) {
        await handleOpenWorkspace(selected);
      }
    } catch (err) {
      setStatusMsg(`Folder picker failed: ${err}`);
    }
  }

  async function handleRevealInExplorer(path: string) {
    try {
      await invoke("reveal_in_explorer", { path });
    } catch (err) {
      setStatusMsg(`Could not open Explorer: ${err}`);
    }
  }

  async function handleInitPack() {
    if (!workspace) return;
    setBusyMsg("Initializing pack.toml...");
    try {
      await invoke("init_workspace", {
        path: workspace.path,
        name: initName,
        mcVersion: initMc,
        loader: initLoader,
      });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg("Initialized packwiz pack.toml & index.toml.");
    } catch (err) {
      setStatusMsg(`Init failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleAdoptMods() {
    if (!workspace) return;
    setBusyMsg("Scanning mods/ via Modrinth hashes...");
    try {
      const res = await invoke<{
        adopted_count: number;
        unrecognized_files: string[];
      }>("adopt_workspace_cmd", {
        path: workspace.path,
        name: workspace.manifest?.name ?? initName,
        mcVersion: workspace.manifest?.mc_version ?? initMc,
        loader: workspace.manifest?.loader ?? initLoader,
      });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(
        `Adopted ${res.adopted_count} mods (${res.unrecognized_files.length} unrecognized)`
      );
    } catch (err) {
      setStatusMsg(`Adopt failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleSearch(overrideType?: ContentType) {
    if (!searchQuery.trim()) return;
    const kind = overrideType ?? contentType;
    setBusyMsg(`Searching ${kind}s...`);
    try {
      const hits = await invoke<Project[]>("search_content_cmd", {
        query: searchQuery,
        projectType: kind,
        mcVersion: workspace?.manifest?.mc_version ?? null,
        loader: workspace?.manifest?.loader ?? null,
      });
      setSearchResults(hits);
    } catch (err) {
      pushToast("error", `Search failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleInstallAsset(modId: string) {
    if (!workspace) return;
    setBusyMsg(`Downloading ${contentType}...`);
    try {
      const savedRel = await invoke<string>("install_asset_cmd", {
        path: workspace.path,
        modId,
        projectType: contentType,
        mcVersion: workspace.manifest?.mc_version ?? null,
      });
      await handleOpenWorkspace(workspace.path);
      pushToast("success", `Installed ${savedRel}`);
    } catch (err) {
      pushToast("error", `Install failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleInstallPinnedVersion(
    slug: string,
    versionNumber: string | null
  ) {
    if (!workspace) return;
    setBusyMsg(`Installing ${slug}${versionNumber ? ` (${versionNumber})` : ""}...`);
    try {
      await invoke("add_mod_pinned_cmd", {
        path: workspace.path,
        modId: slug,
        side: settings.default_side,
        versionPin: versionNumber,
      });
      await handleOpenWorkspace(workspace.path);
      pushToast(
        "success",
        `Installed ${slug}${versionNumber ? ` pinned at ${versionNumber}` : ""}`
      );
    } catch (err) {
      pushToast("error", `Install failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleGlobalFind() {
    if (!workspace || !globalFindQuery.trim()) return;
    try {
      const hits = await invoke<TextMatch[]>("search_workspace_text_cmd", {
        path: workspace.path,
        query: globalFindQuery,
      });
      setGlobalFindHits(hits);
    } catch (err) {
      pushToast("error", `Search failed: ${err}`);
    }
  }

  async function handleImportArchive() {
    const archive = await open({
      multiple: false,
      title: "Select .mrpack or CurseForge .zip Modpack",
      filters: [{ name: "Modpack Archive", extensions: ["mrpack", "zip"] }],
    });
    if (typeof archive !== "string" || !archive.trim()) return;

    const targetDir = await open({
      directory: true,
      multiple: false,
      title: "Select Destination Folder for Imported Workspace",
    });
    if (typeof targetDir !== "string" || !targetDir.trim()) return;

    setBusyMsg("Importing modpack archive...");
    try {
      const res = await invoke<{
        workspace_path: string;
        pack_name: string;
        mod_count: number;
        override_files: number;
      }>("import_modpack_cmd", {
        archivePath: archive,
        targetDir,
      });
      await handleOpenWorkspace(res.workspace_path);
      pushToast(
        "success",
        `Imported "${res.pack_name}" (${res.mod_count} mods, ${res.override_files} overrides)`
      );
    } catch (err) {
      pushToast("error", `Import failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleGenerateModlist() {
    if (!workspace) return;
    try {
      await invoke<string>("generate_modlist_cmd", { path: workspace.path });
      await handleOpenWorkspace(workspace.path);
      pushToast("success", "Generated MODLIST.md in workspace");
    } catch (err) {
      pushToast("error", `MODLIST.md failed: ${err}`);
    }
  }

  async function handleGenerateChangelog(snapshotId: string) {
    if (!workspace) return;
    try {
      await invoke<string>("generate_changelog_cmd", {
        path: workspace.path,
        snapshotId,
      });
      await handleOpenWorkspace(workspace.path);
      pushToast("success", `Generated CHANGELOG.md vs ${snapshotId}`);
    } catch (err) {
      pushToast("error", `CHANGELOG.md failed: ${err}`);
    }
  }

  async function handleSaveModMeta(modId: string) {
    if (!workspace) return;
    const tags = metaTagsInput
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    try {
      await invoke("set_mod_meta_cmd", {
        path: workspace.path,
        modId,
        tags,
        note: metaNoteInput.trim(),
      });
      setEditingMetaModId(null);
      await handleOpenWorkspace(workspace.path);
      pushToast("success", "Saved mod tags & note");
    } catch (err) {
      pushToast("error", `Failed to save mod metadata: ${err}`);
    }
  }

  async function handleGitInit() {
    if (!workspace) return;
    try {
      const info = await invoke<GitStatusInfo>("git_init_cmd", {
        path: workspace.path,
      });
      setGitInfo(info);
      pushToast("success", "Initialized Git repo with smart modpack .gitignore");
    } catch (err) {
      pushToast("error", `Git init failed: ${err}`);
    }
  }

  async function refreshGitStatus() {
    if (!workspace) return;
    try {
      const info = await invoke<GitStatusInfo>("git_status_cmd", {
        path: workspace.path,
      });
      setGitInfo(info);
    } catch (err) {
      pushToast("error", `Git status failed: ${err}`);
    }
  }

  async function handlePickServerJar() {
    const picked = await open({
      multiple: false,
      title: "Select Minecraft Server .jar",
      filters: [{ name: "Java Archive", extensions: ["jar"] }],
    });
    if (typeof picked === "string") setServerJarPath(picked);
  }

  async function handleRunSmokeTest() {
    if (!workspace || !serverJarPath.trim()) return;
    setBusyMsg("Running headless server smoke test...");
    setTestOutput(null);
    try {
      const res = await invoke<{
        passed: boolean;
        duration_secs: number;
        reason: string;
      }>("run_smoke_test_cmd", {
        path: workspace.path,
        serverJar: serverJarPath,
        javaBin: selectedJava || null,
        timeoutSecs: 120,
      });
      setTestOutput(
        `${res.passed ? "PASSED" : "FAILED"} (${res.duration_secs}s): ${res.reason}`
      );
      await handleOpenWorkspace(workspace.path);
      pushToast(res.passed ? "success" : "error", res.reason);
    } catch (err) {
      setTestOutput(`Error: ${err}`);
      pushToast("error", `Smoke test error: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleRunBisect() {
    if (!workspace || !serverJarPath.trim()) return;
    setBusyMsg("Running automated binary-search bisect...");
    setTestOutput(null);
    try {
      const res = await invoke<{
        culprit: string | null;
        steps_taken: number;
        summary: string;
      }>("run_bisect_cmd", {
        path: workspace.path,
        serverJar: serverJarPath,
        javaBin: selectedJava || null,
        timeoutSecs: 120,
      });
      setTestOutput(`${res.summary} (${res.steps_taken} steps)`);
      await handleOpenWorkspace(workspace.path);
      pushToast("info", res.summary);
    } catch (err) {
      setTestOutput(`Bisect error: ${err}`);
      pushToast("error", `Bisect failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleAddMod(modId: string, platform: string = "modrinth") {
    if (!workspace) return;
    setBusyMsg(`Installing ${modId} + dependencies...`);
    try {
      const cmd =
        platform === "curseforge"
          ? "add_curseforge_mod_cmd"
          : "add_mod_to_workspace";
      await invoke(cmd, {
        path: workspace.path,
        modId,
        side: settings.default_side,
      });
      await handleOpenWorkspace(workspace.path);
      pushToast("success", `Installed ${modId} into mods/`);
    } catch (err) {
      pushToast("error", `Add failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleToggleMod(modId: string, enabled: boolean) {
    if (!workspace) return;
    try {
      await invoke("toggle_mod_in_workspace", {
        path: workspace.path,
        modId,
        enabled,
      });
      await handleOpenWorkspace(workspace.path);
    } catch (err) {
      setStatusMsg(`Toggle failed: ${err}`);
    }
  }

  async function handleSetSide(modId: string, side: Side) {
    if (!workspace) return;
    try {
      await invoke("set_mod_side_cmd", { path: workspace.path, modId, side });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(`Updated side for ${modId} -> ${side}`);
    } catch (err) {
      setStatusMsg(`Set side failed: ${err}`);
    }
  }

  async function handleTogglePin(modId: string, currentPin: string | null) {
    if (!workspace) return;
    const locked = workspace.lock?.locked_mods.find(
      (m) => m.project_id === modId || m.slug === modId
    );
    const nextPin = currentPin ? null : (locked?.version_number ?? null);
    try {
      await invoke("set_mod_pin_cmd", {
        path: workspace.path,
        modId,
        pin: nextPin,
      });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(
        nextPin ? `Pinned ${modId} at ${nextPin}` : `Unpinned ${modId}`
      );
    } catch (err) {
      setStatusMsg(`Pin failed: ${err}`);
    }
  }

  async function handlePreviewDiff(snapshotId: string) {
    if (!workspace) return;
    try {
      const diff = await invoke<SnapshotDiff>("diff_snapshot_cmd", {
        path: workspace.path,
        snapshotId,
      });
      setDiffPreview({ id: snapshotId, diff });
    } catch (err) {
      setStatusMsg(`Diff failed: ${err}`);
    }
  }

  async function handleRemoveMod(modId: string) {
    if (!workspace) return;
    try {
      await invoke("remove_mod_from_workspace", {
        path: workspace.path,
        modId,
      });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(`Removed ${modId}`);
    } catch (err) {
      setStatusMsg(`Remove failed: ${err}`);
    }
  }

  async function handleSyncMods() {
    if (!workspace) return;
    setBusyMsg("Syncing mods/ from index.toml...");
    try {
      const downloaded = await invoke<number>("sync_workspace_cmd", {
        path: workspace.path,
      });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(
        downloaded > 0
          ? `Downloaded ${downloaded} missing mod(s)`
          : "All locked mods are synced in mods/"
      );
    } catch (err) {
      setStatusMsg(`Sync failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handlePreviewConfigDiff(snapshotId: string) {
    if (!workspace) return;
    try {
      const diffs = await invoke<FileDiffEntry[]>("diff_snapshot_files_cmd", {
        path: workspace.path,
        snapshotId,
      });
      setConfigDiffState({ snapshotId, diffs });
      setCenterCanvas("diff");
    } catch (err) {
      setStatusMsg(`Config diff failed: ${err}`);
    }
  }

  async function handlePreviewUpdates() {
    if (!workspace) return;
    setBusyMsg("Checking available updates (dry-run)...");
    try {
      const items = await invoke<ModUpdateItem[]>("update_mods_cmd", {
        path: workspace.path,
        dryRun: true,
      });
      setUpdatePreview(items);
      if (items.length === 0) {
        setStatusMsg("All mods are up to date.");
      }
    } catch (err) {
      setStatusMsg(`Update preview failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleExportServerPack() {
    if (!workspace?.manifest) return;
    const safeName = workspace.manifest.name
      .replace(/\s+/g, "-")
      .toLowerCase();
    const picked = await open({
      directory: true,
      multiple: false,
      defaultPath: workspace.path,
      title: "Choose Folder for Standalone Server Pack",
    });
    if (typeof picked !== "string" || !picked.trim()) return;
    const outDir = `${picked}\\${safeName}-server`;
    setBusyMsg("Exporting standalone server pack folder...");
    try {
      const res = await invoke<{
        output_path: string;
        mod_count: number;
        override_files: number;
      }>("export_server_pack_cmd", {
        path: workspace.path,
        outputDir: outDir,
      });
      pushToast(
        "success",
        `Exported server pack (${res.mod_count} mods, ${res.override_files} configs)`,
        "Reveal Folder",
        () => handleRevealInExplorer(res.output_path)
      );
    } catch (err) {
      pushToast("error", `Server pack export failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleBulkToggle(enabled: boolean) {
    if (!workspace || selectedModIds.length === 0) return;
    setBusyMsg(`${enabled ? "Enabling" : "Disabling"} ${selectedModIds.length} mods...`);
    try {
      for (const id of selectedModIds) {
        await invoke("toggle_mod_in_workspace", {
          path: workspace.path,
          modId: id,
          enabled,
        });
      }
      await handleOpenWorkspace(workspace.path);
      pushToast(
        "success",
        `${enabled ? "Enabled" : "Disabled"} ${selectedModIds.length} mod(s)`
      );
    } catch (err) {
      pushToast("error", `Bulk toggle failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleBulkSide(side: Side) {
    if (!workspace || selectedModIds.length === 0) return;
    try {
      for (const id of selectedModIds) {
        await invoke("set_mod_side_cmd", {
          path: workspace.path,
          modId: id,
          side,
        });
      }
      await handleOpenWorkspace(workspace.path);
      pushToast("success", `Updated side -> ${side} for ${selectedModIds.length} mod(s)`);
    } catch (err) {
      pushToast("error", `Bulk side update failed: ${err}`);
    }
  }

  async function handleBulkRemove() {
    if (!workspace || selectedModIds.length === 0) return;
    setBusyMsg(`Removing ${selectedModIds.length} mods...`);
    try {
      for (const id of selectedModIds) {
        await invoke("remove_mod_from_workspace", {
          path: workspace.path,
          modId: id,
        });
      }
      await handleOpenWorkspace(workspace.path);
      pushToast("success", `Removed ${selectedModIds.length} mod(s)`);
    } catch (err) {
      pushToast("error", `Bulk remove failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleUpdateAll() {
    if (!workspace) return;
    setBusyMsg("Checking & updating mods...");
    try {
      const items = await invoke<
        { name: string; to_version: string; pinned: boolean }[]
      >("update_mods_cmd", { path: workspace.path, dryRun: false });
      await handleOpenWorkspace(workspace.path);
      const updatedCount = items.filter((i) => !i.pinned).length;
      setStatusMsg(
        updatedCount > 0
          ? `Updated ${updatedCount} mod(s) (backup saved)`
          : "All unpinned mods are up to date"
      );
    } catch (err) {
      setStatusMsg(`Update failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handlePruneOrphans() {
    if (!workspace) return;
    setBusyMsg("Pruning orphaned libraries...");
    try {
      const removed = await invoke<string[]>("prune_orphans_cmd", {
        path: workspace.path,
      });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(
        removed.length > 0
          ? `Pruned ${removed.length} orphaned library mod(s)`
          : "No orphaned library mods found"
      );
    } catch (err) {
      setStatusMsg(`Prune failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleExportMrpack(
    side: Side = "both",
    format: "mrpack" | "curseforge" = "mrpack"
  ) {
    if (!workspace?.manifest) return;
    const suffix = side === "both" ? "" : `-${side}`;
    const safeName = workspace.manifest.name
      .replace(/\s+/g, "-")
      .toLowerCase();
    const ext = format === "curseforge" ? "zip" : "mrpack";
    const defaultName =
      format === "curseforge"
        ? `${safeName}${suffix}-curseforge.zip`
        : `${safeName}${suffix}.mrpack`;

    const chosenPath = await save({
      defaultPath: `${workspace.path}\\${defaultName}`,
      title:
        format === "curseforge"
          ? "Save CurseForge Modpack (.zip)"
          : "Save Modrinth Modpack (.mrpack)",
      filters: [
        {
          name: format === "curseforge" ? "CurseForge Zip" : "Modrinth Pack",
          extensions: [ext],
        },
      ],
    });
    if (!chosenPath) return;

    setBusyMsg(`Exporting ${defaultName}...`);
    try {
      const cmd =
        format === "curseforge"
          ? "export_curseforge_zip_cmd"
          : "export_mrpack_cmd";
      const res = await invoke<{
        output_path: string;
        mod_count: number;
        override_files: number;
      }>(cmd, {
        path: workspace.path,
        outputPath: chosenPath,
        side,
      });
      const parentDir = chosenPath.replace(/[\\/][^\\/]+$/, "");
      pushToast(
        "success",
        `Exported ${defaultName} (${res.mod_count} mods, ${res.override_files} overrides)`,
        "Reveal in Explorer",
        () => handleRevealInExplorer(parentDir)
      );
    } catch (err) {
      pushToast("error", `Export failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleCreateSnapshot(customLabel?: string) {
    if (!workspace) return;
    const label = customLabel?.trim() || "manual";
    try {
      const s = await invoke<SnapshotInfo>("create_snapshot_cmd", {
        path: workspace.path,
        label,
      });
      setBackupLabel("");
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(`Saved backup "${s.label}"`);
    } catch (err) {
      setStatusMsg(`Backup failed: ${err}`);
    }
  }

  async function handleRollback(snapshotId: string) {
    if (!workspace) return;
    setBusyMsg(`Restoring ${snapshotId}...`);
    try {
      await invoke("rollback_snapshot_cmd", {
        path: workspace.path,
        snapshotId,
      });
      await handleOpenWorkspace(workspace.path);
      setStatusMsg(`Restored backup ${snapshotId}`);
    } catch (err) {
      setStatusMsg(`Restore failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleOpenFile(relativePath: string) {
    if (!workspace) return;
    setCenterCanvas("editor");
    const existing = openTabs.find((t) => t.relativePath === relativePath);
    if (existing) {
      setActiveTabPath(relativePath);
      return;
    }
    try {
      const content = await invoke<string>("read_workspace_file_cmd", {
        path: workspace.path,
        relativePath,
      });
      setOpenTabs((prev) => [...prev, { relativePath, content, dirty: false }]);
      setActiveTabPath(relativePath);
    } catch (err) {
      setStatusMsg(`Cannot open ${relativePath}: ${err}`);
    }
  }

  function openContextMenu(e: React.MouseEvent, items: ContextMenuItem[]) {
    e.preventDefault();
    e.stopPropagation();
    setContextMenu({ x: e.clientX, y: e.clientY, items });
  }

  function openNodeContextMenu(e: React.MouseEvent, node: WorkspaceNode) {
    if (!workspace) return;
    if (node.is_dir) {
      openContextMenu(e, [
        {
          id: "new-file",
          label: `New File in ${node.name}/…`,
          onClick: () => {
            setIdeTab("explorer");
            setSidebarOpen(true);
            setNewPathMode("file");
            setNewPathInput(`${node.relative_path}/new_file.toml`);
          },
        },
        {
          id: "new-folder",
          label: `New Folder in ${node.name}/…`,
          onClick: () => {
            setIdeTab("explorer");
            setSidebarOpen(true);
            setNewPathMode("folder");
            setNewPathInput(`${node.relative_path}/new_folder`);
          },
        },
        {
          id: "copy-path",
          label: "Copy Relative Path",
          separatorBefore: true,
          onClick: () => {
            navigator.clipboard?.writeText(node.relative_path);
            pushToast("info", `Copied ${node.relative_path}`);
          },
        },
        {
          id: "reveal",
          label: "Reveal in File Explorer",
          onClick: () =>
            handleRevealInExplorer(
              `${workspace.path}\\${node.relative_path.replace(/\//g, "\\")}`
            ),
        },
        {
          id: "delete",
          label: `Delete ${node.name}`,
          danger: true,
          separatorBefore: true,
          onClick: () => handleDeletePath(node.relative_path),
        },
      ]);
    } else {
      const isConfig = /\.(toml|json|json5|properties|cfg)$/i.test(node.name) || node.name === "options.txt";
      const items: ContextMenuItem[] = [
        {
          id: "open-code",
          label: "Open in Code Editor",
          onClick: () => handleOpenFile(node.relative_path),
        },
      ];
      if (isConfig) {
        items.push({
          id: "open-visual",
          label: "Open Visual Config Editor",
          onClick: () => setCenterCanvas("configs"),
        });
      }
      externalEditors.slice(0, 4).forEach((ed, idx) => {
        items.push({
          id: `ext-${ed.id}`,
          label: `Open in ${ed.label}`,
          separatorBefore: idx === 0,
          onClick: () => {
            invoke("open_file_in_app", {
              path: workspace.path,
              relativePath: node.relative_path,
              editorId: ed.id,
            }).catch((err) => pushToast("error", `Open failed: ${err}`));
          },
        });
      });
      items.push(
        {
          id: "copy-path",
          label: "Copy Relative Path",
          separatorBefore: true,
          onClick: () => {
            navigator.clipboard?.writeText(node.relative_path);
            pushToast("info", `Copied ${node.relative_path}`);
          },
        },
        {
          id: "delete",
          label: `Delete ${node.name}`,
          danger: true,
          separatorBefore: true,
          onClick: () => handleDeletePath(node.relative_path),
        }
      );
      openContextMenu(e, items);
    }
  }

  function openModContextMenu(e: React.MouseEvent, m: PackModEntry) {
    const items: ContextMenuItem[] = [
      {
        id: "toggle",
        label: m.enabled ? "Disable Mod (.disabled)" : "Enable Mod (.jar)",
        onClick: () => handleToggleMod(m.project_id, !m.enabled),
      },
      {
        id: "pin",
        label: m.version_pin ? `Unpin (${m.version_pin})` : "Pin Current Version",
        onClick: () => handleTogglePin(m.project_id, m.version_pin),
      },
      {
        id: "side-both",
        label: "Set Side: Client & Server",
        separatorBefore: true,
        onClick: () => handleSetSide(m.project_id, "both"),
      },
      {
        id: "side-client",
        label: "Set Side: Client Only",
        onClick: () => handleSetSide(m.project_id, "client"),
      },
      {
        id: "side-server",
        label: "Set Side: Server Only",
        onClick: () => handleSetSide(m.project_id, "server"),
      },
      {
        id: "edit-meta",
        label: "Edit Tags & Note",
        separatorBefore: true,
        onClick: () => {
          setViewMode("easy");
          setEasyTab("mods");
          setEditingMetaModId(m.project_id);
          setMetaTagsInput((m.tags ?? []).join(", "));
          setMetaNoteInput(m.note ?? "");
        },
      },
      {
        id: "open-pw",
        label: `Open mods/${m.slug}.pw.toml`,
        onClick: () => {
          setViewMode("ide");
          handleOpenFile(`mods/${m.slug}.pw.toml`);
        },
      },
      {
        id: "copy-slug",
        label: `Copy Slug (${m.slug})`,
        onClick: () => {
          navigator.clipboard?.writeText(m.slug);
          pushToast("info", `Copied ${m.slug}`);
        },
      },
    ];
    if (m.platform === "curseforge") {
      items.push({
        id: "open-cf-app",
        label: "Open in CurseForge App",
        onClick: () => {
          invoke("open_curseforge_mod_cmd", {
            projectIdOrSlug: m.project_id || m.slug,
            fileId: null,
          }).catch((err) => pushToast("error", `CurseForge launch failed: ${err}`));
        },
      });
    }
    items.push({
      id: "remove",
      label: `Remove ${m.name}`,
      danger: true,
      separatorBefore: true,
      onClick: () => handleRemoveMod(m.project_id),
    });
    openContextMenu(e, items);
  }

  function openInstanceContextMenu(e: React.MouseEvent, inst: DetectedInstance) {
    openContextMenu(e, [
      {
        id: "open-inst",
        label: `Open "${inst.name}"`,
        onClick: () =>
          handleOpenWorkspace(inst.path, {
            name: inst.name,
            mc: inst.mc_version,
            loader: inst.loader,
          }),
      },
      {
        id: "reveal-inst",
        label: "Reveal in File Explorer",
        separatorBefore: true,
        onClick: () => handleRevealInExplorer(inst.path),
      },
      {
        id: "copy-inst-path",
        label: "Copy Folder Path",
        onClick: () => {
          navigator.clipboard?.writeText(inst.path);
          pushToast("info", `Copied ${inst.path}`);
        },
      },
    ]);
  }

  function openSearchResultContextMenu(e: React.MouseEvent, p: Project) {
    const items: ContextMenuItem[] = [
      {
        id: "install",
        label: `Install ${p.name}`,
        onClick: () =>
          contentType === "mod"
            ? handleAddMod(p.slug, p.platform)
            : handleInstallAsset(p.slug),
      },
    ];
    if (contentType === "mod") {
      items.push({
        id: "details",
        label: "Inspect Details & Versions",
        onClick: () => setDetailsProject(p),
      });
    }
    if (p.platform === "curseforge") {
      items.push({
        id: "open-cf",
        label: "Open in CurseForge App",
        separatorBefore: true,
        onClick: () => {
          invoke("open_curseforge_mod_cmd", {
            projectIdOrSlug: p.id || p.slug,
            fileId: null,
          }).catch((err) => pushToast("error", `CurseForge launch failed: ${err}`));
        },
      });
    }
    items.push(
      {
        id: "copy-slug",
        label: `Copy Slug (${p.slug})`,
        separatorBefore: p.platform !== "curseforge",
        onClick: () => {
          navigator.clipboard?.writeText(p.slug);
          pushToast("info", `Copied ${p.slug}`);
        },
      },
      {
        id: "copy-url",
        label: "Copy Project URL",
        onClick: () => {
          navigator.clipboard?.writeText(p.url);
          pushToast("info", `Copied ${p.url}`);
        },
      }
    );
    openContextMenu(e, items);
  }

  function openTabContextMenu(e: React.MouseEvent, tab: OpenFileTab) {
    if (!workspace) return;
    openContextMenu(e, [
      {
        id: "save",
        label: "Save File",
        shortcut: "Ctrl+S",
        onClick: () => {
          setActiveTabPath(tab.relativePath);
          handleSaveActiveFile();
        },
      },
      {
        id: "copy-path",
        label: "Copy Relative Path",
        onClick: () => {
          navigator.clipboard?.writeText(tab.relativePath);
          pushToast("info", `Copied ${tab.relativePath}`);
        },
      },
      {
        id: "ext-default",
        label: "Open in Default App",
        separatorBefore: true,
        onClick: () => {
          invoke("open_file_in_app", {
            path: workspace.path,
            relativePath: tab.relativePath,
            editorId: "default",
          }).catch((err) => pushToast("error", `Open failed: ${err}`));
        },
      },
      {
        id: "reveal-tab",
        label: "Reveal in File Explorer",
        onClick: () =>
          handleRevealInExplorer(
            `${workspace.path}\\${tab.relativePath.replace(/\//g, "\\")}`
          ),
      },
      ...(isContextualDrawerSupported(tab.relativePath)
        ? [
            {
              id: "toggle-split",
              label: "Toggle Contextual Split Form",
              onClick: () => {
                setActiveTabPath(tab.relativePath);
                setSessionDrawerDismissed((prev) => !prev);
              },
            },
          ]
        : []),
      {
        id: "close",
        label: "Close Tab",
        separatorBefore: true,
        onClick: () => handleCloseTab(tab.relativePath),
      },
      {
        id: "close-others",
        label: "Close Other Tabs",
        onClick: () => {
          setOpenTabs((prev) =>
            prev.filter((t) => t.relativePath === tab.relativePath)
          );
          setActiveTabPath(tab.relativePath);
        },
      },
      {
        id: "close-all",
        label: "Close All Tabs",
        danger: true,
        onClick: () => {
          setOpenTabs([]);
          setActiveTabPath(null);
        },
      },
    ]);
  }

  function openSnapshotContextMenu(e: React.MouseEvent, s: SnapshotInfo) {
    openContextMenu(e, [
      {
        id: "diff-mods",
        label: "Compare Mod Changes",
        onClick: () => handlePreviewDiff(s.id),
      },
      {
        id: "diff-configs",
        label: "Compare Config & KubeJS Diff",
        onClick: () => {
          setViewMode("ide");
          handlePreviewConfigDiff(s.id);
        },
      },
      {
        id: "changelog",
        label: "Generate CHANGELOG.md",
        separatorBefore: true,
        onClick: () => handleGenerateChangelog(s.id),
      },
      {
        id: "rollback",
        label: `Restore "${s.label}"`,
        danger: true,
        separatorBefore: true,
        onClick: () => handleRollback(s.id),
      },
    ]);
  }

  function handleCloseTab(relativePath: string) {
    setOpenTabs((prev) => {
      const next = prev.filter((t) => t.relativePath !== relativePath);
      if (activeTabPath === relativePath) {
        setActiveTabPath(next.length > 0 ? next[next.length - 1].relativePath : null);
      }
      return next;
    });
  }

  async function handleCreatePath() {
    if (!workspace || !newPathMode || !newPathInput.trim()) return;
    const rel = newPathInput.trim().replace(/\\/g, "/");
    try {
      if (newPathMode === "folder") {
        await invoke("create_workspace_dir_cmd", {
          path: workspace.path,
          relativePath: rel,
        });
        pushToast("success", `Created folder ${rel}`);
      } else {
        await invoke("write_workspace_file_cmd", {
          path: workspace.path,
          relativePath: rel,
          content: "",
        });
        pushToast("success", `Created ${rel}`);
      }
      setNewPathMode(null);
      setNewPathInput("");
      await handleOpenWorkspace(workspace.path);
      if (newPathMode === "file") {
        await handleOpenFile(rel);
      }
    } catch (err) {
      pushToast("error", `Create failed: ${err}`);
    }
  }

  async function handleDeletePath(relativePath: string) {
    if (!workspace) return;
    try {
      await invoke("delete_workspace_path_cmd", {
        path: workspace.path,
        relativePath,
      });
      handleCloseTab(relativePath);
      await handleOpenWorkspace(workspace.path);
      pushToast("info", `Deleted ${relativePath}`);
    } catch (err) {
      pushToast("error", `Delete failed: ${err}`);
    }
  }

  async function handleSaveActiveFile() {
    if (!workspace || !activeTabPath) return;
    const tab = openTabs.find((t) => t.relativePath === activeTabPath);
    if (!tab) return;
    try {
      await invoke("write_workspace_file_cmd", {
        path: workspace.path,
        relativePath: tab.relativePath,
        content: tab.content,
      });
      setOpenTabs((prev) =>
        prev.map((t) =>
          t.relativePath === tab.relativePath ? { ...t, dirty: false } : t
        )
      );
      setStatusMsg(`Saved ${tab.relativePath}`);
    } catch (err) {
      setStatusMsg(`Save failed: ${err}`);
    }
  }

  const activeTab =
    openTabs.find((t) => t.relativePath === activeTabPath) ?? null;

  const deferredInstanceFilter = useDeferredValue(instanceFilter);
  const filteredInstances = useMemo(() => {
    const q = deferredInstanceFilter.trim().toLowerCase();
    return scanResult.instances.filter((inst) => {
      if (launcherFilter !== "all" && inst.launcher !== launcherFilter) {
        return false;
      }
      if (!q) return true;
      return (
        inst.name.toLowerCase().includes(q) ||
        inst.launcher_label.toLowerCase().includes(q) ||
        (inst.mc_version ?? "").toLowerCase().includes(q)
      );
    });
  }, [scanResult.instances, launcherFilter, deferredInstanceFilter]);

  const installedIds = useMemo(() => {
    const set = new Set<string>();
    for (const m of workspace?.manifest?.mods ?? []) {
      set.add(m.project_id);
      set.add(m.slug);
    }
    return set;
  }, [workspace?.manifest?.mods]);

  const lockedByProject = useMemo(() => {
    const map = new Map<string, LockedMod>();
    for (const lm of workspace?.lock?.locked_mods ?? []) {
      map.set(lm.project_id, lm);
    }
    return map;
  }, [workspace?.lock?.locked_mods]);

  const deferredModFilter = useDeferredValue(modFilter);
  const filteredMods = useMemo(() => {
    const q = deferredModFilter.trim().toLowerCase();
    return (workspace?.manifest?.mods ?? []).filter((m) => {
      if (modStatusFilter === "enabled" && !m.enabled) return false;
      if (modStatusFilter === "disabled" && m.enabled) return false;
      if (!q) return true;
      return (
        m.name.toLowerCase().includes(q) || m.slug.toLowerCase().includes(q)
      );
    });
  }, [workspace?.manifest?.mods, deferredModFilter, modStatusFilter]);

  const untrackedWarnings = useMemo(
    () =>
      (workspace?.diagnostics ?? []).filter((d) => d.source === "mods/").length,
    [workspace?.diagnostics]
  );

  const paletteCommands = useMemo<PaletteCommand[]>(() => {
    const cmds: PaletteCommand[] = [
      {
        id: "mode-easy",
        category: "View",
        label: "Switch to Easy Mode",
        run: () => setViewMode("easy"),
      },
      {
        id: "mode-ide",
        category: "View",
        label: "Switch to Advanced IDE",
        run: () => setViewMode("ide"),
      },
      {
        id: "open-folder",
        category: "Workspace",
        label: "Open Folder…",
        run: () => handleBrowseFolder(),
      },
      {
        id: "rescan-launchers",
        category: "Workspace",
        label: "Rescan External Launchers",
        run: () => refreshLauncherScan(),
      },
    ];

    if (workspace) {
      cmds.push(
        {
          id: "reveal-explorer",
          category: "Workspace",
          label: "Reveal Active Folder in File Explorer",
          run: () => handleRevealInExplorer(workspace.path),
        },
        {
          id: "switch-pack",
          category: "Workspace",
          label: "Close / Switch Modpack Workspace",
          run: () => setWorkspace(null),
        }
      );
    }

    if (workspace?.manifest) {
      cmds.push(
        {
          id: "sync-mods",
          category: "Mods",
          label: "Sync mods/ from index.toml",
          run: () => handleSyncMods(),
        },
        {
          id: "update-mods",
          category: "Mods",
          label: "Update All Unpinned Mods",
          run: () => handleUpdateAll(),
        },
        {
          id: "prune-orphans",
          category: "Mods",
          label: "Prune Orphaned Dependency Libraries",
          run: () => handlePruneOrphans(),
        },
        {
          id: "save-snapshot",
          category: "Backups",
          label: "Save Manual Snapshot Backup",
          run: () => handleCreateSnapshot("manual"),
        },
        {
          id: "export-mrpack",
          category: "Export",
          label: "Export Universal Modrinth (.mrpack)",
          run: () => handleExportMrpack("both", "mrpack"),
        },
        {
          id: "export-cf",
          category: "Export",
          label: "Export CurseForge Modpack (.zip)",
          run: () => handleExportMrpack("both", "curseforge"),
        },
        {
          id: "open-configs",
          category: "Editor",
          label: "Open Config Editor (in Modpack Editors)",
          run: () => {
            setStudioTarget({ group: "configs", sub: "kubejs" });
            if (viewMode === "ide") {
              setCenterCanvas("studio");
            } else {
              setEasyTab("studio");
            }
          },
        },
        {
          id: "open-pack-settings",
          category: "Workspace",
          label: "Open Modpack Settings (pack.toml)",
          run: () => {
            setViewMode("easy");
            setEasyTab("settings");
          },
        },
        {
          id: "open-java-settings",
          category: "Settings",
          label: "Manage & Download Java Runtimes",
          run: () => {
            setSettingsTab("java");
            setSettingsOpen(true);
          },
        },
        {
          id: "open-graph",
          category: "IDE",
          label: "Open Interactive Dependency Graph",
          run: () => {
            setViewMode("ide");
            setIdeTab("graph");
            setCenterCanvas("graph");
          },
        },
        {
          id: "open-git",
          category: "IDE",
          label: "Open Git Source Control Panel",
          run: () => {
            setViewMode("ide");
            setIdeTab("git");
            setSidebarOpen(true);
          },
        },
        {
          id: "open-tools",
          category: "IDE",
          label: "Open IDE Tools, Test & Export Panel",
          run: () => {
            setViewMode("ide");
            setIdeTab("tools");
            setSidebarOpen(true);
          },
        },
        {
          id: "studio-kubejs",
          category: "Studio",
          label: "Open KubeJS Recipe & Script Editor",
          run: () => {
            setStudioTarget({ group: "scripting", sub: "kubejs" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-fancymenu",
          category: "Studio",
          label: "Open FancyMenu Layout Editor",
          run: () => {
            setStudioTarget({ group: "ui_menus", sub: "fancymenu" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-ftbquests",
          category: "Studio",
          label: "Open FTB Suite — FTB Quests Editor",
          run: () => {
            setStudioTarget({ group: "ftb", sub: "ftbquests" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-ftbchunks",
          category: "Studio",
          label: "Open FTB Suite — FTB Chunks Editor",
          run: () => {
            setStudioTarget({ group: "ftb", sub: "ftbchunks" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-ftbranks",
          category: "Studio",
          label: "Open FTB Suite — FTB Ranks Editor",
          run: () => {
            setStudioTarget({ group: "ftb", sub: "ftbranks" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-ftbteams",
          category: "Studio",
          label: "Open FTB Suite — FTB Teams & Essentials Editor",
          run: () => {
            setStudioTarget({ group: "ftb", sub: "ftbteams" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-heracles",
          category: "Studio",
          label: "Open Odyssey — Heracles Quest Editor",
          run: () => {
            setStudioTarget({ group: "odyssey", sub: "heracles" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-argonauts",
          category: "Studio",
          label: "Open Odyssey — Argonauts Teams & Guilds Editor",
          run: () => {
            setStudioTarget({ group: "odyssey", sub: "argonauts" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-cadmus",
          category: "Studio",
          label: "Open Odyssey — Cadmus Land Claims Editor",
          run: () => {
            setStudioTarget({ group: "odyssey", sub: "cadmus" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "studio-prometheus",
          category: "Studio",
          label: "Open Odyssey — Prometheus Ranks & Permissions Editor",
          run: () => {
            setStudioTarget({ group: "odyssey", sub: "prometheus" });
            if (viewMode === "ide") setCenterCanvas("studio");
            else setEasyTab("studio");
          },
        },
        {
          id: "balance-gear",
          category: "Balance",
          label: "Balance: Weapons & Armor OP Outliers Audit",
          run: () => {
            setBalanceTab("gear");
            if (viewMode === "ide") setCenterCanvas("balance");
            else setEasyTab("balance");
          },
        },
        {
          id: "balance-damage",
          category: "Balance",
          label: "Balance: Damage Types & Elemental Unifier",
          run: () => {
            setBalanceTab("damage");
            if (viewMode === "ide") setCenterCanvas("balance");
            else setEasyTab("balance");
          },
        },
        {
          id: "open-logs",
          category: "IDE",
          label: "Open Log Viewer (latest.log & Crash Reports)",
          run: () => {
            setViewMode("ide");
            setBottomTab("logs");
            setBottomPanelOpen(true);
          },
        },
        {
          id: "open-terminal",
          category: "IDE",
          label: "Open Integrated Terminal",
          run: () => {
            setViewMode("ide");
            setBottomTab("terminal");
            setBottomPanelOpen(true);
          },
        },
        {
          id: "open-problems",
          category: "IDE",
          label: "Open Problems & Diagnostics Panel",
          run: () => {
            setViewMode("ide");
            setBottomTab("problems");
            setBottomPanelOpen(true);
          },
        }
      );
    }

    if (workspace?.tree) {
      const walk = (nodes: WorkspaceNode[]) => {
        for (const n of nodes) {
          if (n.is_dir) {
            walk(n.children);
          } else {
            cmds.push({
              id: `file:${n.relative_path}`,
              category: "File",
              label: n.relative_path,
              run: () => {
                setViewMode("ide");
                handleOpenFile(n.relative_path);
              },
            });
          }
        }
      };
      walk(workspace.tree);
    }

    return cmds;
  }, [workspace, viewMode]);

  return (
    <div className="h-screen flex flex-col studio-canvas text-[var(--ink)] select-none">
      {/* Global Titlebar — Precision studio instrument chrome */}
      <header className="h-10 shrink-0 border-b border-[var(--border)] bg-[var(--surface)] px-3 flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="flex items-center gap-2 shrink-0">
            {/* Isometric crafted workbench block mark */}
            <svg
              width="20"
              height="20"
              viewBox="0 0 24 24"
              fill="none"
              aria-hidden="true"
              className="shrink-0"
            >
              <path
                d="M12 2.5L20.5 7.25V16.75L12 21.5L3.5 16.75V7.25L12 2.5Z"
                stroke="var(--ink)"
                strokeWidth="1.5"
                strokeLinejoin="round"
              />
              <path
                d="M12 2.5L20.5 7.25L12 12L3.5 7.25L12 2.5Z"
                fill="var(--accent)"
              />
              <path
                d="M12 12V21.5"
                stroke="var(--ink)"
                strokeWidth="1.5"
              />
            </svg>
            <span className="font-display font-semibold text-[13.5px] tracking-tight text-[var(--ink)]">
              {info?.name ?? "Modpack Studio"}
            </span>
          </div>
          {workspace && (
            <>
              <span className="text-[var(--faint)] font-mono text-xs">/</span>
              <span
                className="text-[11px] text-[var(--ink-2)] font-mono truncate max-w-md px-2 py-0.5 rounded-[3px] bg-[var(--bg-well)] border border-[var(--border)]"
                title={workspace.path}
              >
                {workspace.manifest?.name ?? workspace.path}
              </span>
            </>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          {runtimeProgress?.active && (
            <span className="text-[11px] font-mono text-emerald-300 bg-emerald-950/60 border border-emerald-700/60 px-2 py-0.5 rounded-[3px]">
              {runtimeProgress.message} ({runtimeProgress.percent}%)
            </span>
          )}
          {busyMsg && (
            <span className="text-[11px] font-mono text-[var(--accent)] bg-[var(--accent-soft)] border border-[var(--accent-line)] px-2 py-0.5 rounded-[3px]">
              {busyMsg}
            </span>
          )}
          <button
            type="button"
            onClick={() => setPaletteOpen(true)}
            title="Command Palette (Ctrl+Shift+P)"
            className="btn-tactile px-2 py-1 text-[11px] rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--border-strong)] text-[var(--muted)] hover:text-[var(--ink)] inline-flex items-center gap-1.5"
          >
            <Command className="w-3 h-3" />
            <span>Commands</span>
            <kbd className="text-[10px] text-[var(--faint)] font-mono">Ctrl+K</kbd>
          </button>

          {/* Studio Finish Swatch Switcher */}
          <div
            role="group"
            aria-label="Studio Finish"
            className="inline-flex items-center gap-1 px-1.5 py-1 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)]"
          >
            {(
              [
                ["workbench", "Graphite & Copper", "#e06d3b"],
                ["paper", "Studio Paper (Light)", "#f3efe6"],
                ["moss", "Forest Ink", "#c8e858"],
              ] as [StudioTheme, string, string][]
            ).map(([t, label, swatch]) => (
              <button
                key={t}
                type="button"
                title={`Finish: ${label}`}
                aria-label={`Switch theme to ${label}`}
                onClick={() => setStudioTheme(t)}
                className={`w-3.5 h-3.5 rounded-[2px] border transition-transform ${
                  studioTheme === t
                    ? "border-[var(--ink)] scale-110"
                    : "border-[var(--border-strong)] opacity-60 hover:opacity-100"
                }`}
                style={{ backgroundColor: swatch }}
              />
            ))}
          </div>

          <button
            type="button"
            onClick={() => setShortcutsOpen(true)}
            title="Keyboard Shortcuts (Ctrl+/)"
            aria-label="Keyboard Shortcuts"
            className="btn-tactile p-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--border-strong)] text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <Keyboard className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => setSettingsOpen(true)}
            title="Settings (Ctrl+,)"
            aria-label="Open Settings"
            className="btn-tactile p-1.5 rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--border-strong)] text-[var(--muted)] hover:text-[var(--ink)]"
          >
            <Settings className="w-3.5 h-3.5" />
          </button>
          {workspace?.manifest && viewMode === "ide" && (
            <>
              <button
                type="button"
                onClick={handleUpdateAll}
                className="btn-tactile px-2.5 py-1 text-[11px] font-medium rounded-[3px] border border-[var(--border-strong)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)]"
              >
                Update Mods
              </button>
              <button
                type="button"
                onClick={() => handleExportMrpack("both")}
                className="btn-tactile px-2.5 py-1 text-[11px] font-medium rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)]"
              >
                Export .mrpack
              </button>
            </>
          )}
          <div
            role="tablist"
            aria-label="Workspace View Mode"
            className="inline-flex rounded-[3px] bg-[var(--bg-well)] p-0.5 border border-[var(--border)]"
          >
            <button
              type="button"
              role="tab"
              aria-selected={viewMode === "easy"}
              onClick={() => setViewMode("easy")}
              className={`px-2.5 py-0.5 text-[11px] font-medium rounded-[2px] transition-colors ${
                viewMode === "easy"
                  ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  : "text-[var(--muted)] hover:text-[var(--ink)]"
              }`}
            >
              Easy Mode
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={viewMode === "ide"}
              onClick={() => setViewMode("ide")}
              className={`px-2.5 py-0.5 text-[11px] font-medium rounded-[2px] transition-colors ${
                viewMode === "ide"
                  ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold"
                  : "text-[var(--muted)] hover:text-[var(--ink)]"
              }`}
            >
              Advanced IDE
            </button>
          </div>
        </div>
      </header>

      {/* SCREEN 1: WORKBENCH INDEX / LAUNCHER HUB */}
      {!workspace ? (
        <div className="flex-1 flex min-h-0 drafting-grid">
          {/* Left Directory Rail */}
          <aside className="w-64 shrink-0 border-r border-[var(--border)] bg-[var(--surface)] flex flex-col overflow-auto">
            <div className="px-4 py-3 border-b border-[var(--border)] flex items-center justify-between">
              <span className="spec-label">Launchers</span>
              <button
                type="button"
                onClick={refreshLauncherScan}
                title="Rescan installed launchers"
                className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)] inline-flex items-center gap-1"
              >
                <RefreshCw className="w-3 h-3" />
                <span>Rescan</span>
              </button>
            </div>
            <div className="py-1.5 border-b border-[var(--border)]">
              <button
                type="button"
                onClick={() => setLauncherFilter("all")}
                className={`w-full px-4 py-1.5 text-left text-xs flex items-center justify-between border-l-2 transition-colors ${
                  launcherFilter === "all"
                    ? "border-[var(--accent)] bg-[var(--surface-2)] text-[var(--ink)] font-medium"
                    : "border-transparent text-[var(--muted)] hover:text-[var(--ink)] hover:bg-[var(--surface-2)]/60"
                }`}
              >
                <span>All Launchers</span>
                <span className="font-mono text-[11px] text-[var(--faint)]">
                  {scanResult.instances.length}
                </span>
              </button>
              {scanResult.locations.map((loc) => (
                <div
                  key={loc.root_path}
                  className={`flex items-center justify-between border-l-2 transition-colors ${
                    launcherFilter === loc.launcher
                      ? "border-[var(--accent)] bg-[var(--surface-2)]"
                      : "border-transparent hover:bg-[var(--surface-2)]/60"
                  }`}
                >
                  <button
                    type="button"
                    onClick={() =>
                      setLauncherFilter((prev) =>
                        prev === loc.launcher ? "all" : loc.launcher
                      )
                    }
                    className={`flex-1 px-4 py-1.5 text-left text-xs flex items-center justify-between min-w-0 ${
                      launcherFilter === loc.launcher
                        ? "text-[var(--ink)] font-medium"
                        : "text-[var(--muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <span className="truncate">{loc.label}</span>
                    <span className="font-mono text-[11px] text-[var(--faint)] ml-2">
                      {loc.instance_count}
                    </span>
                  </button>
                  <button
                    type="button"
                    title={`Browse inside ${loc.root_path}`}
                    aria-label={`Browse ${loc.label} folder`}
                    onClick={() => handleBrowseFolder(loc.root_path)}
                    className="px-2.5 py-1.5 text-[10px] font-mono text-[var(--faint)] hover:text-[var(--accent)] border-l border-[var(--border)]"
                  >
                    DIR
                  </button>
                </div>
              ))}
              {scanResult.locations.length === 0 && (
                <p className="px-4 py-2 text-[11px] text-[var(--faint)]">
                  No default launchers detected on disk.
                </p>
              )}
            </div>

            {recentWorkspaces.length > 0 && (
              <div className="flex-1 flex flex-col min-h-0">
                <div className="px-4 py-3 border-b border-[var(--border)] flex items-center gap-1.5">
                  <Clock className="w-3 h-3 text-[var(--muted)]" />
                  <span className="spec-label">Recent Packs</span>
                </div>
                <div className="divide-y divide-[var(--border)] overflow-auto">
                  {recentWorkspaces.map((rec) => (
                    <button
                      key={rec.path}
                      type="button"
                      onClick={() =>
                        handleOpenWorkspace(rec.path, { name: rec.name })
                      }
                      title={rec.path}
                      className="w-full px-4 py-2.5 text-left hover:bg-[var(--surface-2)] transition-colors"
                    >
                      <div className="text-xs font-medium text-[var(--ink)] truncate">
                        {rec.name}
                      </div>
                      <div className="text-[10px] text-[var(--faint)] font-mono truncate mt-0.5">
                        {rec.path}
                      </div>
                    </button>
                  ))}
                </div>
              </div>
            )}
          </aside>

          {/* Main Workbench Stage */}
          <main className="flex-1 overflow-auto p-6 lg:p-10">
            <div className="max-w-4xl mx-auto space-y-6">
              <div className="flex flex-wrap items-end justify-between gap-4 pb-4 border-b border-[var(--border)]">
                <div>
                  <div className="spec-label mb-1">Workspace Index</div>
                  <h1 className="font-display text-2xl font-semibold tracking-tight text-[var(--ink)]">
                    Open a Modpack
                  </h1>
                  <p className="text-xs text-[var(--muted)] mt-1">
                    Select an instance from your launchers, drop a folder path, or
                    import an archive.
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={handleImportArchive}
                    className="btn-tactile px-3 py-1.5 text-xs font-medium rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:bg-[var(--surface-hover)] text-[var(--ink)] inline-flex items-center gap-1.5"
                  >
                    <Upload className="w-3.5 h-3.5 text-[var(--accent)]" />
                    <span>Import .mrpack / .zip</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => handleBrowseFolder()}
                    className="btn-tactile px-3.5 py-1.5 bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-xs font-semibold rounded-[3px] text-[var(--accent-ink)] inline-flex items-center gap-1.5"
                  >
                    <FolderOpen className="w-3.5 h-3.5" />
                    <span>Open Folder…</span>
                  </button>
                </div>
              </div>

              {/* Direct Path Command Strip */}
              <div className="flex items-stretch border border-[var(--border)] bg-[var(--surface)] rounded-[4px] overflow-hidden">
                <span className="px-3 flex items-center text-[10px] font-mono uppercase tracking-wider text-[var(--faint)] bg-[var(--bg-well)] border-r border-[var(--border)]">
                  PATH
                </span>
                <input
                  type="text"
                  aria-label="Custom modpack folder path"
                  value={customPath}
                  onChange={(e) => setCustomPath(e.target.value)}
                  onKeyDown={(e) =>
                    e.key === "Enter" && handleOpenWorkspace(customPath)
                  }
                  placeholder="Paste any modpack folder path and press Enter..."
                  className="flex-1 bg-transparent px-3 py-2 text-xs font-mono text-[var(--ink)] placeholder:text-[var(--faint)] focus:outline-none"
                />
                {customPath.trim() && (
                  <button
                    type="button"
                    onClick={() => handleOpenWorkspace(customPath)}
                    className="px-3.5 border-l border-[var(--border)] bg-[var(--surface-2)] hover:bg-[var(--surface-hover)] text-xs font-medium text-[var(--ink)]"
                  >
                    Open
                  </button>
                )}
              </div>

              {/* Detected Instances Ledger */}
              <section className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <span className="spec-label">
                    Detected Instances — {filteredInstances.length}
                  </span>
                  {scanResult.instances.length > 0 && (
                    <input
                      type="search"
                      aria-label="Filter detected instances"
                      value={instanceFilter}
                      onChange={(e) => setInstanceFilter(e.target.value)}
                      placeholder="Filter by name or MC version…"
                      className="w-60 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-2.5 py-1 text-xs text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  )}
                </div>

                {filteredInstances.length === 0 ? (
                  <div className="rounded-[4px] border border-dashed border-[var(--border-strong)] bg-[var(--surface)]/60 p-8 text-center text-xs text-[var(--muted)]">
                    {scanResult.instances.length === 0
                      ? "No launcher instances found automatically — use Open Folder… above to select any modpack directory."
                      : "No instances match the current filter."}
                  </div>
                ) : (
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                    {filteredInstances.map((inst) => (
                      <div
                        key={inst.path}
                        onContextMenu={(e) => openInstanceContextMenu(e, inst)}
                        className="group rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)] transition-colors flex items-stretch overflow-hidden border-l-2 border-l-transparent hover:border-l-[var(--accent)]"
                      >
                        <button
                          type="button"
                          onClick={() =>
                            handleOpenWorkspace(inst.path, {
                              name: inst.name,
                              mc: inst.mc_version,
                              loader: inst.loader,
                            })
                          }
                          className="flex-1 text-left p-3 min-w-0"
                        >
                          <div className="flex items-center justify-between gap-2">
                            <span className="font-medium text-[13px] text-[var(--ink)] truncate">
                              {inst.name}
                            </span>
                            <span className="shrink-0 text-[10px] font-mono uppercase tracking-wider px-1.5 py-0.5 rounded-[2px] bg-[var(--surface-2)] text-[var(--muted)] border border-[var(--border)]">
                              {inst.launcher_label}
                            </span>
                          </div>
                          <div className="flex flex-wrap items-center gap-2 mt-1.5 text-[11px] text-[var(--muted)] font-mono">
                            {inst.mc_version && (
                              <span className="text-[var(--ink-2)]">
                                {inst.mc_version}
                                {inst.loader ? ` / ${inst.loader}` : ""}
                              </span>
                            )}
                            <span>{inst.mod_count} mods</span>
                            {inst.has_pack_toml && (
                              <span className="text-[var(--ok)]">managed</span>
                            )}
                          </div>
                          <p className="text-[10px] text-[var(--faint)] mt-1.5 truncate font-mono">
                            {inst.path}
                          </p>
                        </button>
                        <button
                          type="button"
                          title="Reveal folder in File Explorer"
                          aria-label={`Reveal ${inst.name} in Explorer`}
                          onClick={() => handleRevealInExplorer(inst.path)}
                          className="px-2.5 border-l border-[var(--border)] text-[10px] font-mono uppercase text-[var(--faint)] hover:text-[var(--ink)] hover:bg-[var(--surface-2)] transition-colors"
                        >
                          DIR
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            </div>
          </main>
        </div>
      ) : !workspace.manifest ? (
        /* SCREEN 2: INITIALIZE OR ADOPT UNMANAGED FOLDER */
        <div className="flex-1 flex items-center justify-center p-6">
          <div className="max-w-md w-full rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-6 space-y-4">
            <div>
              <h2 className="text-base font-semibold text-[var(--ink)]">
                Set Up This Modpack Folder
              </h2>
              <p className="text-xs text-[var(--muted)] mt-1">
                No <code className="text-[var(--ink-2)]">pack.toml</code> found yet.
                Scan existing jars in <code className="text-[var(--ink-2)]">mods/</code>{" "}
                or start a fresh manifest — your launcher files won&apos;t be
                overwritten.
              </p>
            </div>
            <div className="space-y-3">
              <label className="block space-y-1">
                <span className="text-xs text-[var(--muted)]">Pack Name</span>
                <input
                  type="text"
                  value={initName}
                  onChange={(e) => setInitName(e.target.value)}
                  className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-2 text-sm text-[var(--ink)]"
                />
              </label>
              <div className="grid grid-cols-2 gap-2">
                <label className="block space-y-1">
                  <span className="text-xs text-[var(--muted)]">
                    Minecraft Version
                  </span>
                  <input
                    type="text"
                    value={initMc}
                    onChange={(e) => setInitMc(e.target.value)}
                    placeholder="1.21.1"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-2 text-sm text-[var(--ink)]"
                  />
                </label>
                <label className="block space-y-1">
                  <span className="text-xs text-[var(--muted)]">Mod Loader</span>
                  <select
                    value={initLoader}
                    onChange={(e) => setInitLoader(e.target.value as ModLoader)}
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded-[3px] px-3 py-2 text-sm text-[var(--ink)]"
                  >
                    <option value="fabric">Fabric</option>
                    <option value="neoforge">NeoForge</option>
                    <option value="forge">Forge</option>
                    <option value="quilt">Quilt</option>
                  </select>
                </label>
              </div>
              <div className="flex items-center justify-between pt-3 border-t border-[var(--border)] gap-2">
                <button
                  type="button"
                  onClick={() => setWorkspace(null)}
                  className="text-xs text-[var(--muted)] hover:text-[var(--ink-2)]"
                >
                  ← Back
                </button>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={handleAdoptMods}
                    className="px-3.5 py-2 bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-xs font-semibold rounded-[3px] text-[var(--accent-ink)]"
                  >
                    Adopt Existing Mods
                  </button>
                  <button
                    type="button"
                    onClick={handleInitPack}
                    className="px-3.5 py-2 bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-xs font-semibold rounded-[3px] text-[var(--accent-ink)]"
                  >
                    Create Empty
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      ) : viewMode === "easy" ? (
        /* EASY MODE — TACTILE STUDIO CONSOLE */
        <div className="flex-1 flex min-h-0">
          {/* Studio Console Navigation Rail */}
          <aside className="w-60 shrink-0 border-r border-[var(--border)] bg-[var(--surface)] flex flex-col justify-between">
            <div className="flex flex-col">
              {/* Pack Spec Sheet */}
              <div className="p-3.5 border-b border-[var(--border)] space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="spec-label">Active Pack</span>
                  <span className="text-[11px] font-mono text-[var(--muted)]">
                    {workspace.manifest.mods.length} mods
                  </span>
                </div>
                <div className="font-display font-semibold text-[15px] tracking-tight text-[var(--ink)] truncate">
                  {workspace.manifest.name}
                </div>
                <div className="grid grid-cols-2 border border-[var(--border)] rounded-[3px] bg-[var(--bg-well)] divide-x divide-[var(--border)] text-[11px] font-mono">
                  <div className="px-2 py-1 text-[var(--ink-2)] truncate">
                    MC {workspace.manifest.mc_version}
                  </div>
                  <div className="px-2 py-1 text-[var(--accent)] capitalize truncate">
                    {workspace.manifest.loader}
                  </div>
                </div>
                <div className="grid grid-cols-2 gap-1.5 pt-0.5">
                  <button
                    type="button"
                    onClick={() => handleRevealInExplorer(workspace.path)}
                    className="btn-tactile py-1.5 text-[11px] font-medium rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center justify-center gap-1.5"
                  >
                    <FolderOpen className="w-3.5 h-3.5 text-[var(--accent)]" />
                    <span>Folder</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setWorkspace(null)}
                    className="btn-tactile py-1.5 text-[11px] font-medium rounded-[3px] border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)] inline-flex items-center justify-center gap-1.5"
                  >
                    <ArrowLeftRight className="w-3.5 h-3.5 text-[var(--muted)]" />
                    <span>Switch</span>
                  </button>
                </div>
              </div>

              {/* Navigation */}
              <nav aria-label="Easy Mode Navigation" className="py-2">
                {(
                  [
                    ["mods", "Installed Content", workspace.manifest.mods.length, Package],
                    ["studio", "Modpack Editors", null, Layers],
                    ["balance", "Balance & Damage", null, Scale],
                    [
                      "testing",
                      "Testing & Crashes",
                      workspace.diagnostics.length > 0
                        ? workspace.diagnostics.length
                        : null,
                      FlaskConical,
                    ],
                    ["backups", "Backups", workspace.snapshots.length, History],
                    ["export", "Export & Tools", null, Download],
                    ["settings", "Pack Settings", null, SlidersHorizontal],
                  ] as [EasyTab, string, number | null, typeof Package][]
                ).map(([tab, label, count, Icon]) => (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => setEasyTab(tab)}
                    className={`w-full px-4 py-2 text-xs font-medium flex items-center justify-between border-l-2 transition-colors ${
                      easyTab === tab
                        ? "border-[var(--accent)] bg-[var(--surface-2)] text-[var(--ink)]"
                        : "border-transparent text-[var(--muted)] hover:text-[var(--ink)] hover:bg-[var(--surface-2)]/50"
                    }`}
                  >
                    <span className="inline-flex items-center gap-2.5">
                      <Icon
                        className={`w-3.5 h-3.5 ${
                          easyTab === tab ? "text-[var(--accent)]" : ""
                        }`}
                      />
                      <span>{label}</span>
                    </span>
                    {count !== null && (
                      <span className="text-[11px] font-mono text-[var(--faint)]">
                        {count}
                      </span>
                    )}
                  </button>
                ))}
              </nav>
            </div>

            {/* Bottom Diagnostic Ledger */}
            <button
              type="button"
              onClick={() => setEasyTab("testing")}
              className={`w-full text-left px-4 py-2.5 border-t border-[var(--border)] text-[11px] font-mono transition-colors inline-flex items-center gap-2 ${
                workspace.diagnostics.length === 0
                  ? "bg-[var(--bg-well)] text-[var(--ok)] hover:bg-[var(--surface-2)]"
                  : "bg-[var(--danger-soft)] text-[var(--danger)] hover:bg-[var(--danger-soft)]"
              }`}
            >
              {workspace.diagnostics.length === 0 ? (
                <>
                  <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                  <span>0 issues — ready</span>
                </>
              ) : (
                <>
                  <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
                  <span>{workspace.diagnostics.length} issue(s) found</span>
                </>
              )}
            </button>
          </aside>

          {/* Easy Mode Main Content */}
          <main className="flex-1 overflow-auto p-6 bg-[var(--bg-well)]">
            {easyTab === "mods" && (
              <div className="max-w-4xl mx-auto space-y-4">
                {/* Sub-page tabs inside Installed Content */}
                <div className="flex items-center justify-between border-b border-[var(--border)]">
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => setContentSubTab("installed")}
                      className={`px-3.5 py-2 text-xs font-medium border-b-2 inline-flex items-center gap-1.5 transition-colors ${
                        contentSubTab === "installed"
                          ? "border-[var(--accent)] text-[var(--ink)]"
                          : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      <Package className="w-3.5 h-3.5" />
                      <span>Installed Mods ({workspace.manifest.mods.length})</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => setContentSubTab("add")}
                      className={`px-3.5 py-2 text-xs font-medium border-b-2 inline-flex items-center gap-1.5 transition-colors ${
                        contentSubTab === "add"
                          ? "border-[var(--accent)] text-[var(--ink)]"
                          : "border-transparent text-[var(--muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      <PlusCircle className="w-3.5 h-3.5" />
                      <span>Add Content</span>
                    </button>
                  </div>
                </div>

                {contentSubTab === "installed" && (
                <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <h2 className="text-base font-semibold text-[var(--ink)]">
                      Installed Mods
                    </h2>
                    <p className="text-xs text-[var(--muted)]">
                      Changes apply directly to your launcher&apos;s{" "}
                      <code className="text-[var(--ink-2)]">mods/</code> folder.
                    </p>
                  </div>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={handleSyncMods}
                      className="px-3 py-1.5 text-xs font-medium rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                    >
                      Sync mods/
                    </button>
                    <button
                      type="button"
                      onClick={handlePreviewUpdates}
                      className="px-3 py-1.5 text-xs font-medium rounded-[3px] border border-[var(--border-strong)] bg-[var(--surface)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                    >
                      Check Updates
                    </button>
                    <button
                      type="button"
                      onClick={() => setContentSubTab("add")}
                      className="px-3.5 py-1.5 text-xs font-semibold rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                    >
                      + Add Mods
                    </button>
                  </div>
                </div>

                {updatePreview && updatePreview.length > 0 && (
                  <div className="rounded-[3px] border border-[var(--accent)]/35 bg-[var(--accent-soft)] p-3 space-y-2 text-xs">
                    <div className="flex items-center justify-between">
                      <span className="font-semibold text-[var(--accent)]">
                        Update Preview ({updatePreview.filter((u) => !u.pinned).length} ready to update)
                      </span>
                      <div className="flex gap-2">
                        <button
                          type="button"
                          onClick={async () => {
                            setUpdatePreview(null);
                            await handleUpdateAll();
                          }}
                          className="px-2.5 py-1 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold font-medium"
                        >
                          Apply Updates
                        </button>
                        <button
                          type="button"
                          onClick={() => setUpdatePreview(null)}
                          className="text-[var(--muted)] hover:text-[var(--ink-2)]"
                        >
                          Dismiss
                        </button>
                      </div>
                    </div>
                    <div className="space-y-1 font-mono text-[11px]">
                      {updatePreview.map((u) => (
                        <div key={u.slug} className="text-[var(--ink-2)]">
                          {u.pinned
                            ? `= ${u.name} (pinned at ${u.from_version})`
                            : `^ ${u.name}: ${u.from_version} -> ${u.to_version}`}
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {untrackedWarnings > 0 && (
                  <div className="rounded-[3px] border border-[var(--danger-line)] bg-[var(--danger-soft)] px-4 py-2.5 flex items-center justify-between gap-3 text-xs">
                    <span className="text-[var(--danger)]">
                      Found {untrackedWarnings} untracked `.jar` file(s) in{" "}
                      <code>mods/</code> not yet in <code>pack.toml</code>.
                    </span>
                    <button
                      type="button"
                      onClick={handleAdoptMods}
                      className="shrink-0 px-3 py-1 rounded bg-amber-500/20 hover:bg-amber-500/30 text-[var(--danger)] font-medium border border-[var(--danger-line)]"
                    >
                      Adopt Now
                    </button>
                  </div>
                )}

                {/* Filter Bar */}
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <input
                    type="search"
                    aria-label="Filter installed mods"
                    value={modFilter}
                    onChange={(e) => setModFilter(e.target.value)}
                    placeholder="Filter installed mods…"
                    className="flex-1 min-w-52 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-3 py-1.5 text-xs text-[var(--ink-2)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                  />
                  <div className="inline-flex rounded-[3px] bg-[var(--surface)] p-0.5 border border-[var(--border)] text-xs">
                    {(["all", "enabled", "disabled"] as ModStatusFilter[]).map(
                      (status) => (
                        <button
                          key={status}
                          type="button"
                          onClick={() => setModStatusFilter(status)}
                          className={`px-2.5 py-1 rounded capitalize ${
                            modStatusFilter === status
                              ? "bg-[var(--surface-2)] text-[var(--ink)] font-medium"
                              : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                          }`}
                        >
                          {status}
                        </button>
                      )
                    )}
                  </div>
                </div>

                {/* Bulk Multi-Select Action Bar */}
                {selectedModIds.length > 0 && (
                  <div className="rounded-[3px] border border-[var(--accent-line)] bg-[var(--accent-soft)] px-3.5 py-2 flex flex-wrap items-center justify-between gap-2 text-xs">
                    <span className="font-semibold text-[var(--accent)]">
                      {selectedModIds.length} mod(s) selected
                    </span>
                    <div className="flex flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => handleBulkToggle(true)}
                        className="px-2.5 py-1 rounded bg-[var(--accent-soft)] hover:bg-[var(--accent)]/40 text-[var(--accent)]"
                      >
                        Enable
                      </button>
                      <button
                        type="button"
                        onClick={() => handleBulkToggle(false)}
                        className="px-2.5 py-1 rounded bg-[var(--surface-2)] hover:bg-[var(--surface-hover)] text-[var(--ink-2)]"
                      >
                        Disable
                      </button>
                      <select
                        aria-label="Bulk set side"
                        value=""
                        onChange={(e) => {
                          if (e.target.value)
                            handleBulkSide(e.target.value as Side);
                        }}
                        className="bg-[var(--surface)] border border-[var(--border-strong)] rounded px-2 py-1 text-[var(--ink-2)]"
                      >
                        <option value="">Set Side…</option>
                        <option value="both">Both</option>
                        <option value="client">Client Only</option>
                        <option value="server">Server Only</option>
                      </select>
                      <button
                        type="button"
                        onClick={handleBulkRemove}
                        className="px-2.5 py-1 rounded bg-[var(--danger)]/18 hover:bg-red-500/30 text-[var(--danger)] inline-flex items-center gap-1"
                      >
                        <Trash2 className="w-3 h-3" />
                        <span>Remove</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setSelectedModIds([])}
                        className="px-2 py-1 text-[var(--muted)] hover:text-[var(--ink)]"
                      >
                        Clear
                      </button>
                    </div>
                  </div>
                )}

                {/* Mod List Rows */}
                {filteredMods.length === 0 ? (
                  <div className="rounded-[4px] border border-dashed border-[var(--border)] p-10 text-center space-y-2">
                    <p className="text-sm text-[var(--muted)]">
                      {workspace.manifest.mods.length === 0
                        ? "No mods in this pack yet."
                        : "No installed mods match that filter."}
                    </p>
                    {workspace.manifest.mods.length === 0 && (
                      <button
                        type="button"
                        onClick={() => setContentSubTab("add")}
                        className="px-3.5 py-1.5 text-xs font-medium rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                      >
                        Browse Mods
                      </button>
                    )}
                  </div>
                ) : (
                  <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
                    <div className="px-4 py-2 bg-[var(--surface-2)] flex items-center gap-3 text-[11px] text-[var(--muted)]">
                      <input
                        type="checkbox"
                        aria-label="Select all visible mods"
                        checked={
                          filteredMods.length > 0 &&
                          filteredMods.every((m) =>
                            selectedModIds.includes(m.project_id)
                          )
                        }
                        onChange={(e) => {
                          if (e.target.checked) {
                            setSelectedModIds(
                              filteredMods.map((m) => m.project_id)
                            );
                          } else {
                            setSelectedModIds([]);
                          }
                        }}
                        className="accent-[var(--accent)] rounded"
                      />
                      <span>Select all ({filteredMods.length})</span>
                    </div>
                    {filteredMods.map((m) => {
                      const locked = lockedByProject.get(m.project_id);
                      const isSelected = selectedModIds.includes(m.project_id);
                      return (
                        <div
                          key={m.project_id}
                          onContextMenu={(e) => openModContextMenu(e, m)}
                          className={`px-4 py-3 flex items-center justify-between gap-4 transition-opacity ${
                            m.enabled ? "opacity-100" : "opacity-60"
                          } ${isSelected ? "bg-[var(--accent)]/5" : ""}`}
                        >
                          <div className="flex items-center gap-3 min-w-0">
                            <input
                              type="checkbox"
                              aria-label={`Select ${m.name}`}
                              checked={isSelected}
                              onChange={(e) => {
                                setSelectedModIds((prev) =>
                                  e.target.checked
                                    ? [...prev, m.project_id]
                                    : prev.filter((id) => id !== m.project_id)
                                );
                              }}
                              className="accent-[var(--accent)] rounded shrink-0"
                            />
                            <div className="min-w-0">
                              <div className="flex items-center gap-2">
                                <span className="font-medium text-sm text-[var(--ink)] truncate">
                                  {m.name}
                                </span>
                                {locked && (
                                  <span className="text-[11px] font-mono text-[var(--muted)]">
                                    {locked.version_number}
                                  </span>
                                )}
                                <span className="text-[10px] px-1.5 py-0.5 rounded bg-[var(--surface-2)] text-[var(--muted)] uppercase">
                                  {m.platform}
                                </span>
                              </div>
                              <div className="text-[11px] text-[var(--faint)] truncate mt-0.5 flex flex-wrap items-center gap-1.5">
                                <span>{locked?.filename ?? m.slug}</span>
                                {(m.tags ?? []).map((tag) => (
                                  <span
                                    key={tag}
                                    className="px-1.5 py-0.2 rounded bg-[var(--accent-soft)] text-[var(--accent)] border border-[var(--accent-line)] text-[10px]"
                                  >
                                    #{tag}
                                  </span>
                                ))}
                                {m.note && (
                                  <span className="text-[var(--muted)] italic">
                                    — {m.note}
                                  </span>
                                )}
                              </div>
                              {editingMetaModId === m.project_id && (
                                <div className="mt-2 flex flex-wrap gap-1.5 text-xs">
                                  <input
                                    type="text"
                                    value={metaTagsInput}
                                    onChange={(e) =>
                                      setMetaTagsInput(e.target.value)
                                    }
                                    placeholder="Tags (comma-separated)…"
                                    className="bg-[var(--bg-well)] border border-[var(--border-strong)] rounded px-2 py-1 text-[11px] text-[var(--ink)] w-44"
                                  />
                                  <input
                                    type="text"
                                    value={metaNoteInput}
                                    onChange={(e) =>
                                      setMetaNoteInput(e.target.value)
                                    }
                                    placeholder="Personal note…"
                                    className="bg-[var(--bg-well)] border border-[var(--border-strong)] rounded px-2 py-1 text-[11px] text-[var(--ink)] w-48"
                                  />
                                  <button
                                    type="button"
                                    onClick={() =>
                                      handleSaveModMeta(m.project_id)
                                    }
                                    className="px-2 py-1 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold text-[11px]"
                                  >
                                    Save
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => setEditingMetaModId(null)}
                                    className="px-2 py-1 text-[var(--muted)] text-[11px]"
                                  >
                                    Cancel
                                  </button>
                                </div>
                              )}
                            </div>
                          </div>

                          <div className="flex items-center gap-2.5 shrink-0">
                            <button
                              type="button"
                              title="Edit tags & note"
                              aria-label={`Edit tags and note for ${m.name}`}
                              onClick={() => {
                                setEditingMetaModId(m.project_id);
                                setMetaTagsInput((m.tags ?? []).join(", "));
                                setMetaNoteInput(m.note ?? "");
                              }}
                              className="p-1 rounded text-[var(--faint)] hover:text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
                            >
                              <Tag className="w-3.5 h-3.5" />
                            </button>
                            <select
                              aria-label={`Side for ${m.name}`}
                              value={m.side}
                              onChange={(e) =>
                                handleSetSide(
                                  m.project_id,
                                  e.target.value as Side
                                )
                              }
                              className="bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink-2)]"
                            >
                              <option value="both">Client &amp; Server</option>
                              <option value="client">Client Only</option>
                              <option value="server">Server Only</option>
                            </select>

                            {/* Accessible Toggle Switch */}
                            <button
                              type="button"
                              role="switch"
                              aria-checked={m.enabled}
                              aria-label={`Toggle ${m.name}`}
                              onClick={() =>
                                handleToggleMod(m.project_id, !m.enabled)
                              }
                              className={`relative inline-flex h-5 w-9 shrink-0 cursor-pointer rounded-full border-2 border-transparent transition-colors ${
                                m.enabled ? "bg-[var(--accent)]" : "bg-[var(--surface-hover)]"
                              }`}
                            >
                              <span
                                className={`pointer-events-none inline-block h-4 w-4 transform rounded-full bg-white shadow transition ${
                                  m.enabled ? "translate-x-4" : "translate-x-0"
                                }`}
                              />
                            </button>

                            <button
                              type="button"
                              aria-label={`Remove ${m.name}`}
                              onClick={() => handleRemoveMod(m.project_id)}
                              className="px-2 py-1 text-xs rounded text-[var(--muted)] hover:text-[var(--danger)] hover:bg-[var(--danger-soft)]"
                            >
                              Remove
                            </button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
                </div>
                )}

                {contentSubTab === "add" && (
              <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h2 className="text-base font-semibold text-[var(--ink)]">
                      Browse &amp; Add Content
                    </h2>
                    <p className="text-xs text-[var(--muted)]">
                      Filtered automatically for{" "}
                      <span className="text-[var(--ink-2)] font-medium">
                        MC {workspace.manifest.mc_version} •{" "}
                        {workspace.manifest.loader}
                      </span>
                    </p>
                  </div>
                  <div className="inline-flex rounded-[3px] bg-[var(--surface)] p-0.5 border border-[var(--border)] text-xs">
                    {(
                      [
                        ["mod", "Mods"],
                        ["shader", "Shaders"],
                        ["resourcepack", "Resource Packs"],
                        ["datapack", "Datapacks"],
                      ] as [ContentType, string][]
                    ).map(([ct, label]) => (
                      <button
                        key={ct}
                        type="button"
                        onClick={() => {
                          setContentType(ct);
                          setSearchResults([]);
                        }}
                        className={`px-2.5 py-1 rounded ${
                          contentType === ct
                            ? "bg-[var(--accent)] text-[var(--accent-ink)] font-semibold font-medium"
                            : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="flex gap-2">
                  <input
                    type="search"
                    aria-label="Search Modrinth and CurseForge"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && handleSearch()}
                    placeholder={
                      contentType === "mod"
                        ? "Search mods or paste CurseForge slug / URL / ID…"
                        : `Search ${contentType}s on Modrinth…`
                    }
                    className="flex-1 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-3.5 py-2 text-sm text-[var(--ink)] placeholder:text-[var(--faint)] focus:border-[var(--accent)] focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => handleSearch()}
                    className="px-5 py-2 bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-sm font-semibold rounded-[3px] text-[var(--accent-ink)]"
                  >
                    Search
                  </button>
                  {contentType === "mod" && searchQuery.trim() && (
                    <button
                      type="button"
                      onClick={() =>
                        handleAddMod(searchQuery.trim(), "curseforge")
                      }
                      title="Cross-platform download: fetch directly from CurseForge (via packwiz) into mods/ even if not on Modrinth"
                      className="px-3.5 py-2 rounded-[3px] border border-[var(--accent-line)] bg-[var(--accent-soft)] hover:bg-[var(--accent)] hover:text-[var(--accent-ink)] text-xs font-semibold text-[var(--accent)] whitespace-nowrap"
                    >
                      + From CurseForge
                    </button>
                  )}
                </div>

                {searchResults.length === 0 ? (
                  <div className="rounded-[4px] border border-dashed border-[var(--border)] p-10 text-center text-sm text-[var(--faint)]">
                    Search above to browse {contentType}s. Click any mod card to
                    inspect details &amp; pick a specific version.
                  </div>
                ) : (
                  <div className="space-y-2">
                    {searchResults.map((p) => {
                      const isInstalled =
                        contentType === "mod" &&
                        (installedIds.has(p.id) || installedIds.has(p.slug));
                      return (
                        <div
                          key={`${p.platform}-${p.id}`}
                          onContextMenu={(e) => openSearchResultContextMenu(e, p)}
                          className="p-3.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)] flex items-center justify-between gap-4"
                        >
                          <button
                            type="button"
                            onClick={() =>
                              contentType === "mod" && setDetailsProject(p)
                            }
                            className="flex items-start gap-3 min-w-0 text-left flex-1"
                          >
                            {p.icon_url ? (
                              <img
                                src={p.icon_url}
                                alt=""
                                className="w-11 h-11 rounded-[3px] object-cover bg-[var(--surface)] shrink-0"
                              />
                            ) : (
                              <div className="w-11 h-11 rounded-[3px] bg-[var(--surface-2)] flex items-center justify-center font-bold text-sm text-[var(--muted)] shrink-0">
                                {p.name.slice(0, 1).toUpperCase()}
                              </div>
                            )}
                            <div className="min-w-0">
                              <div className="flex flex-wrap items-center gap-2">
                                <span className="font-semibold text-sm text-[var(--ink)] truncate">
                                  {p.name}
                                </span>
                                <span className="text-[10px] px-1.5 py-0.5 rounded bg-[var(--surface-2)] text-[var(--ink-2)] uppercase">
                                  {p.platform}
                                </span>
                                <span className="text-[11px] text-[var(--faint)]">
                                  {formatDownloads(p.downloads)} downloads
                                </span>
                              </div>
                              <p className="text-xs text-[var(--muted)] line-clamp-2 mt-0.5">
                                {p.summary}
                              </p>
                            </div>
                          </button>

                          <div className="shrink-0">
                            {isInstalled ? (
                              <span className="inline-flex items-center px-3 py-1.5 text-xs font-medium rounded-[3px] bg-[var(--surface-2)] text-[var(--accent)]">
                                ✓ Installed
                              </span>
                            ) : contentType === "mod" ? (
                              <button
                                type="button"
                                onClick={() =>
                                  handleAddMod(
                                    p.platform === "curseforge" ? p.id : p.slug,
                                    p.platform
                                  )
                                }
                                className="px-3.5 py-1.5 text-xs font-semibold rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                              >
                                + Install
                              </button>
                            ) : (
                              <button
                                type="button"
                                onClick={() => handleInstallAsset(p.slug)}
                                className="px-3.5 py-1.5 text-xs font-semibold rounded-[3px] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold"
                              >
                                + Download
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
                )}
              </div>
            )}

            {easyTab === "studio" && (
              <div className="h-full -m-6">
                <ModpackEditors
                  key={`${studioTarget.group}-${studioTarget.sub}`}
                  workspacePath={workspace.path}
                  defaultMode="easy"
                  initialGroup={studioTarget.group}
                  initialSub={studioTarget.sub}
                  editorFontSize={settings.editor_font_size}
                  externalEditors={externalEditors}
                  onStatus={(msg) => pushToast("success", msg)}
                />
              </div>
            )}

            {easyTab === "settings" && (
              <PackSettingsPage
                workspacePath={workspace.path}
                manifest={workspace.manifest}
                onSaved={() => handleOpenWorkspace(workspace.path)}
                onSyncMods={handleSyncMods}
                onPruneOrphans={handlePruneOrphans}
                onGenerateModlist={handleGenerateModlist}
                onRevealFolder={() => handleRevealInExplorer(workspace.path)}
                onNotify={(kind, msg) => pushToast(kind, msg)}
              />
            )}

            {easyTab === "balance" && (
              <div className="h-full -m-6 flex flex-col">
                <BalanceWorkbench
                  workspacePath={workspace.path}
                  initialTab={balanceTab}
                  javaRuntimes={javaRuntimes}
                  defaultServerJar={serverJarPath}
                  onServerJarChange={setServerJarPath}
                  onOpenFileInIde={(rel) => {
                    setViewMode("ide");
                    handleOpenFile(rel);
                  }}
                  onNotify={(kind, msg) => pushToast(kind, msg)}
                />
              </div>
            )}

            {easyTab === "backups" && (
              <div className="max-w-3xl mx-auto space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <h2 className="text-base font-semibold text-[var(--ink)]">
                      Backups &amp; Rollback
                    </h2>
                    <p className="text-xs text-[var(--muted)]">
                      Backups are created automatically before adding, removing,
                      or updating mods.
                    </p>
                  </div>
                </div>

                <div className="flex gap-2">
                  <input
                    type="text"
                    aria-label="Backup label"
                    value={backupLabel}
                    onChange={(e) => setBackupLabel(e.target.value)}
                    placeholder="Optional label (e.g. before adding shaders)…"
                    className="flex-1 bg-[var(--surface)] border border-[var(--border)] rounded-[3px] px-3 py-1.5 text-xs text-[var(--ink)] placeholder:text-[var(--faint)]"
                  />
                  <button
                    type="button"
                    onClick={() => handleCreateSnapshot(backupLabel)}
                    className="px-4 py-1.5 bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-xs font-semibold rounded-[3px] text-[var(--accent-ink)]"
                  >
                    + Save Backup
                  </button>
                </div>

                {workspace.snapshots.length === 0 ? (
                  <div className="rounded-[4px] border border-dashed border-[var(--border)] p-8 text-center text-sm text-[var(--faint)]">
                    No backups saved yet.
                  </div>
                ) : (
                  <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
                    {workspace.snapshots.map((s) => (
                      <div
                        key={s.id}
                        onContextMenu={(e) => openSnapshotContextMenu(e, s)}
                        className="px-4 py-3 flex items-center justify-between gap-3"
                      >
                        <div className="min-w-0">
                          <div className="font-medium text-sm text-[var(--ink)] truncate">
                            {s.label}
                          </div>
                          <div className="text-xs text-[var(--faint)]">
                            {formatEpoch(s.created_at_epoch)} • {s.mod_count}{" "}
                            mods
                          </div>
                        </div>
                        <div className="flex gap-2 shrink-0">
                          <button
                            type="button"
                            onClick={() => handlePreviewDiff(s.id)}
                            className="px-2.5 py-1 text-xs rounded border border-[var(--border-strong)] text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
                          >
                            Compare
                          </button>
                          <button
                            type="button"
                            onClick={() => handleRollback(s.id)}
                            className="px-3 py-1 text-xs font-medium rounded bg-[var(--danger-soft)] text-[var(--danger)] border border-[var(--danger-line)] hover:bg-amber-600/30"
                          >
                            Restore
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}

                {diffPreview && (
                  <div className="p-3.5 rounded-[4px] border border-[var(--border-strong)] bg-[var(--surface)] space-y-1.5 text-xs">
                    <div className="flex justify-between font-semibold text-[var(--ink-2)]">
                      <span>Changes since {diffPreview.id}</span>
                      <button
                        type="button"
                        onClick={() => setDiffPreview(null)}
                        className="text-[var(--muted)] hover:text-[var(--ink-2)]"
                      >
                        Close
                      </button>
                    </div>
                    {diffPreview.diff.added.map((a) => (
                      <div key={a} className="text-[var(--accent)]">
                        + Added {a}
                      </div>
                    ))}
                    {diffPreview.diff.removed.map((r) => (
                      <div key={r} className="text-[var(--danger)]">
                        - Removed {r}
                      </div>
                    ))}
                    {diffPreview.diff.changed.map((c) => (
                      <div key={c} className="text-[var(--danger)]">
                        ~ Changed {c}
                      </div>
                    ))}
                    {diffPreview.diff.added.length === 0 &&
                      diffPreview.diff.removed.length === 0 &&
                      diffPreview.diff.changed.length === 0 && (
                        <div className="text-[var(--faint)]">
                          No differences from current mod list.
                        </div>
                      )}
                  </div>
                )}
              </div>
            )}

            {easyTab === "export" && (
              <div className="max-w-3xl mx-auto space-y-6">
                <div>
                  <h2 className="text-base font-semibold text-[var(--ink)]">
                    Export &amp; Pack Health
                  </h2>
                  <p className="text-xs text-[var(--muted)]">
                    Package your modpack as a `.mrpack` ready to share or import
                    into Modrinth App / Prism Launcher.
                  </p>
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  {(
                    [
                      [
                        "both",
                        "mrpack",
                        "Modrinth Universal (.mrpack)",
                        "All enabled client & server mods plus configs.",
                      ],
                      [
                        "client",
                        "mrpack",
                        "Modrinth Client-Only (.mrpack)",
                        "Excludes server-only mods; keeps resource packs.",
                      ],
                      [
                        "server",
                        "mrpack",
                        "Modrinth Server-Only (.mrpack)",
                        "Excludes client-only mods and resource packs.",
                      ],
                      [
                        "both",
                        "curseforge",
                        "CurseForge Modpack (.zip)",
                        "Standard CurseForge manifest.json + overrides/.",
                      ],
                    ] as [Side, "mrpack" | "curseforge", string, string][]
                  ).map(([side, fmt, title, desc]) => (
                    <button
                      key={`${fmt}-${side}`}
                      type="button"
                      onClick={() => handleExportMrpack(side, fmt)}
                      className="text-left p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] transition-colors space-y-1.5"
                    >
                      <div className="font-semibold text-sm text-[var(--ink)]">
                        {title}
                      </div>
                      <p className="text-xs text-[var(--muted)]">{desc}</p>
                    </button>
                  ))}
                  <button
                    type="button"
                    onClick={handleExportServerPack}
                    className="text-left p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] transition-colors space-y-1.5"
                  >
                    <div className="font-semibold text-sm text-[var(--ink)]">
                      Standalone Server Pack (Folder)
                    </div>
                    <p className="text-xs text-[var(--muted)]">
                      Copies server-compatible jars, configs, kubejs, datapacks,
                      and eula.txt.
                    </p>
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const out = await save({
                        defaultPath: `${workspace.manifest?.name.replace(/\s+/g, "_") ?? "pack"}-multimc.zip`,
                        filters: [{ name: "MultiMC / Prism Instance ZIP", extensions: ["zip"] }],
                      });
                      if (!out || typeof out !== "string") return;
                      try {
                        const res = await invoke<{
                          output_path: string;
                          mod_count: number;
                          override_files: number;
                        }>("export_multimc_zip_cmd", {
                          path: workspace.path,
                          outputPath: out,
                          includeSaves: false,
                        });
                        pushToast(
                          "success",
                          `Exported MultiMC/Prism ZIP (${res.mod_count} mods, ${res.override_files} files)`
                        );
                      } catch (err) {
                        pushToast("error", `MultiMC export failed: ${err}`);
                      }
                    }}
                    className="text-left p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] transition-colors space-y-1.5"
                  >
                    <div className="font-semibold text-sm text-[var(--ink)]">
                      MultiMC / Prism Instance (.zip)
                    </div>
                    <p className="text-xs text-[var(--muted)]">
                      Portable drag-and-drop archive with instance.cfg, mmc-pack.json, and .minecraft/.
                    </p>
                  </button>
                  <button
                    type="button"
                    onClick={handleGenerateModlist}
                    className="text-left p-4 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] transition-colors space-y-1.5"
                  >
                    <div className="font-semibold text-sm text-[var(--ink)]">
                      Generate MODLIST.md
                    </div>
                    <p className="text-xs text-[var(--muted)]">
                      Creates a Markdown table of all mods with links &amp;
                      versions for release notes.
                    </p>
                  </button>
                </div>

                {/* Robust Version & Loader Migration Assistant with Automatic Instance Transfer */}
                <MigrationAssistant
                  workspacePath={workspace.path}
                  currentName={workspace.manifest.name}
                  currentMc={workspace.manifest.mc_version}
                  currentLoader={workspace.manifest.loader}
                  onOpenNewWorkspace={(newPath, newName) =>
                    handleOpenWorkspace(newPath, { name: newName })
                  }
                  onNotify={(kind, msg) => pushToast(kind, msg)}
                />

                {workspace.snapshots.length > 0 && (
                  <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] px-4 py-3 flex items-center justify-between text-xs">
                    <span className="text-[var(--ink-2)]">
                      Generate <code className="text-[var(--ink)]">CHANGELOG.md</code>{" "}
                      diffed against latest backup ({workspace.snapshots[0].label})
                    </span>
                    <button
                      type="button"
                      onClick={() =>
                        handleGenerateChangelog(workspace.snapshots[0].id)
                      }
                      className="px-3 py-1 rounded border border-[var(--border-strong)] hover:bg-[var(--surface-2)] text-[var(--ink-2)]"
                    >
                      Generate Changelog
                    </button>
                  </div>
                )}

                {cacheStats && (
                  <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] px-4 py-3 flex items-center justify-between text-xs">
                    <span className="text-[var(--ink-2)] font-medium">
                      Global SQLite .jar Cache
                    </span>
                    <span className="text-[var(--muted)] font-mono">
                      {cacheStats.cached_jars} jars •{" "}
                      {(cacheStats.total_bytes / (1024 * 1024)).toFixed(1)} MB
                    </span>
                  </div>
                )}
              </div>
            )}

            {easyTab === "testing" && (
              <div className="max-w-4xl space-y-5">
                <div>
                  <h2 className="text-lg font-semibold">
                    Testing, Diagnostics &amp; Crash Forensics
                  </h2>
                  <p className="text-xs text-[var(--muted)] mt-0.5">
                    Analyze crash reports and logs with instant Level 1 attribution, run automated diagnostic suites, or auto-bisect crashing mods.
                  </p>
                </div>

                {/* Level 1 Deterministic Crash & Log Forensics GUI */}
                <Tier1CrashForensicsCard
                  workspacePath={workspace.path}
                  onDisableMod={(culprit) => {
                    const locked = workspace.lock?.locked_mods.find(
                      (l) =>
                        l.filename.toLowerCase() === culprit.toLowerCase() ||
                        l.slug.toLowerCase() === culprit.toLowerCase()
                    );
                    const targetSlug =
                      locked?.slug ??
                      workspace.manifest?.mods.find(
                        (m) =>
                          m.slug.toLowerCase() === culprit.toLowerCase() ||
                          m.name.toLowerCase() === culprit.toLowerCase()
                      )?.slug;
                    if (targetSlug) {
                      handleToggleMod(targetSlug, false);
                    } else {
                      pushToast(
                        "info",
                        `Disable ${culprit} manually in mods/ (not tracked in index.toml)`
                      );
                    }
                  }}
                  onOpenFileInIde={(relPath) => {
                    setViewMode("ide");
                    handleOpenFile(relPath);
                  }}
                  onNotify={(kind, msg) => pushToast(kind, msg)}
                />

                {/* Friendly Testing, Diagnostic Suites & Crash Bisection Panel */}
                <TestingAutomationPanel
                  workspacePath={workspace.path}
                  mcVersion={workspace.manifest.mc_version}
                  enabledModCount={
                    workspace.manifest.mods.filter((m) => m.enabled).length
                  }
                  detectedRootJars={workspace.tree
                    .filter(
                      (n) => !n.is_dir && n.name.toLowerCase().endsWith(".jar")
                    )
                    .map((n) => n.relative_path)}
                  javaRuntimes={javaRuntimes}
                  serverJarPath={serverJarPath}
                  onServerJarChange={setServerJarPath}
                  selectedJava={selectedJava}
                  onSelectedJavaChange={setSelectedJava}
                  onManageJava={() => {
                    setSettingsTab("java");
                    setSettingsOpen(true);
                  }}
                  onDisableCulpritMod={(culprit) => {
                    const locked = workspace.lock?.locked_mods.find(
                      (l) =>
                        l.filename.toLowerCase() === culprit.toLowerCase() ||
                        l.slug.toLowerCase() === culprit.toLowerCase()
                    );
                    const targetSlug =
                      locked?.slug ??
                      workspace.manifest?.mods.find(
                        (m) =>
                          m.slug.toLowerCase() === culprit.toLowerCase() ||
                          m.name.toLowerCase() === culprit.toLowerCase()
                      )?.slug;
                    if (targetSlug) {
                      handleToggleMod(targetSlug, false);
                    } else {
                      pushToast(
                        "info",
                        `Disable ${culprit} manually in mods/ (not tracked in index.toml)`
                      );
                    }
                  }}
                  onNotify={(kind, msg) => pushToast(kind, msg)}
                />

                {/* Workspace Health & Log Diagnostics Ledger */}
                <div className="rounded-[4px] border border-[var(--border)] bg-[var(--surface)] p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <h3 className="text-sm font-semibold text-[var(--ink-2)]">
                      Workspace Diagnostics ({workspace.diagnostics.length})
                    </h3>
                    <button
                      type="button"
                      onClick={() => handleOpenWorkspace(workspace.path)}
                      className="text-xs text-[var(--muted)] hover:text-[var(--ink-2)]"
                    >
                      Re-check
                    </button>
                  </div>
                  {workspace.diagnostics.length === 0 ? (
                    <p className="text-xs text-[var(--ok)]">
                      ✓ Everything looks clean — no missing jars or crash log
                      errors detected.
                    </p>
                  ) : (
                    <div className="space-y-2">
                      {workspace.diagnostics.map((d, idx) => (
                        <div
                          key={idx}
                          className="p-2.5 rounded border border-[var(--border)] bg-[var(--bg-well)] text-xs space-y-1"
                        >
                          <div className="flex items-center gap-2">
                            <span
                              className={`uppercase text-[10px] font-bold ${
                                d.severity === "error"
                                  ? "text-[var(--danger)]"
                                  : d.severity === "warning"
                                    ? "text-amber-400"
                                    : "text-sky-400"
                              }`}
                            >
                              {d.severity}
                            </span>
                            <span className="text-[var(--faint)] font-mono">
                              [{d.source}]
                            </span>
                            <span className="text-[var(--ink-2)]">{d.message}</span>
                          </div>
                          {d.suggestion && (
                            <p className="text-[var(--muted)]">
                              Suggestion: {d.suggestion}
                            </p>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}
          </main>
        </div>
      ) : (
        /* ADVANCED IDE VIEW */
        <div className="flex-1 flex min-h-0">
          {/* Activity Bar */}
          <aside className="w-11 shrink-0 border-r border-[var(--border)] bg-[var(--bg-well)] flex flex-col items-center py-2 gap-0.5">
            {(
              [
                ["explorer", FolderTree, "Pack Explorer"],
                ["find", FileSearch, "Search in Files (Ctrl+Shift+F)"],
                ["search", Search, "Search Mods"],
                ["mods", Package, "Installed Mods"],
                ["graph", GitFork, "Dependency Graph"],
                ["git", GitBranch, "Git Version Control"],
                ["snapshots", History, "Snapshots & Rollback"],
                ["tools", Wrench, "Export, Test, Migrate & Tools"],
              ] as [IdeTab, typeof FolderTree, string][]
            ).map(([tab, Icon, label]) => (
              <button
                key={tab}
                type="button"
                onClick={() => {
                  if (ideTab === tab && sidebarOpen) {
                    setSidebarOpen(false);
                  } else {
                    setIdeTab(tab);
                    setSidebarOpen(true);
                  }
                }}
                title={label}
                aria-label={label}
                className={`w-full h-9 border-l-2 flex items-center justify-center transition-colors ${
                  ideTab === tab && sidebarOpen
                    ? "border-[var(--accent)] bg-[var(--surface)] text-[var(--accent)]"
                    : "border-transparent text-[var(--muted)] hover:text-[var(--ink)] hover:bg-[var(--surface)]/60"
                }`}
              >
                <Icon className="w-4 h-4" />
              </button>
            ))}
              <button
                type="button"
                onClick={() => setCenterCanvas("studio")}
                title="Modpack Editors (KubeJS, FancyMenu, FTB Suite, Odyssey Suite)"
                aria-label="Modpack Editors"
                className={`w-full h-9 border-l-2 flex items-center justify-center transition-colors ${
                  centerCanvas === "studio"
                    ? "border-[var(--accent)] bg-[var(--surface)] text-[var(--accent)]"
                    : "border-transparent text-[var(--muted)] hover:text-[var(--ink)] hover:bg-[var(--surface)]/60"
                }`}
              >
                <Layers className="w-4 h-4" />
              </button>
              <button
                type="button"
                onClick={() => setCenterCanvas("balance")}
                title="Balance Workbench (Weapons/Armor OP Outliers & Damage Type Unifier)"
                aria-label="Balance Workbench"
                className={`w-full h-9 border-l-2 flex items-center justify-center transition-colors ${
                  centerCanvas === "balance"
                    ? "border-[var(--accent)] bg-[var(--surface)] text-[var(--accent)]"
                    : "border-transparent text-[var(--muted)] hover:text-[var(--ink)] hover:bg-[var(--surface)]/60"
                }`}
              >
                <Scale className="w-4 h-4" />
              </button>
          </aside>

          {/* Resizable Left Sidebar */}
          {sidebarOpen && (
          <aside
            style={{ width: sidebarWidth }}
            className="shrink-0 border-r border-[var(--border)] bg-[var(--bg-well)] flex flex-col min-h-0"
          >
            <div className="px-3 py-2 border-b border-[var(--border)] text-xs font-semibold uppercase tracking-wider text-[var(--muted)] flex items-center justify-between gap-2">
              <span className="truncate">
                {ideTab === "explorer" && "Pack Explorer"}
                {ideTab === "find" && "Search in Files"}
                {ideTab === "search" && "Content Browser"}
                {ideTab === "mods" && `Mods (${workspace.manifest.mods.length})`}
                {ideTab === "graph" && "Dependency Graph"}
                {ideTab === "git" && "Git Source Control"}
                {ideTab === "snapshots" &&
                  `Snapshots (${workspace.snapshots.length})`}
                {ideTab === "tools" && "Pack Tools & Export"}
              </span>
              {ideTab === "explorer" && (
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    title="New File"
                    aria-label="New File"
                    onClick={() => {
                      setNewPathMode("file");
                      setNewPathInput("kubejs/server_scripts/custom.js");
                    }}
                    className="p-1 rounded hover:bg-[var(--surface-hover)] text-[var(--muted)] hover:text-[var(--accent)]"
                  >
                    <FilePlus className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    title="New Folder"
                    aria-label="New Folder"
                    onClick={() => {
                      setNewPathMode("folder");
                      setNewPathInput("kubejs/server_scripts");
                    }}
                    className="p-1 rounded hover:bg-[var(--surface-hover)] text-[var(--muted)] hover:text-[var(--accent)]"
                  >
                    <FolderPlus className="w-3.5 h-3.5" />
                  </button>
                </div>
              )}
              {ideTab === "snapshots" && (
                <button
                  type="button"
                  onClick={() => handleCreateSnapshot("manual")}
                  className="text-[11px] text-[var(--accent)] hover:underline normal-case"
                >
                  + Save
                </button>
              )}
            </div>
            <div className="flex-1 overflow-auto p-2 text-xs">
              {ideTab === "explorer" && (
                <div className="space-y-2">
                  {newPathMode && (
                    <div className="p-2 rounded border border-[var(--accent-line)] bg-[var(--bg-well)] space-y-1.5">
                      <div className="text-[10px] uppercase text-[var(--accent)] font-semibold">
                        New {newPathMode} path
                      </div>
                      <input
                        type="text"
                        autoFocus
                        value={newPathInput}
                        onChange={(e) => setNewPathInput(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") handleCreatePath();
                          if (e.key === "Escape") setNewPathMode(null);
                        }}
                        className="w-full bg-[var(--surface)] border border-[var(--border)] rounded px-2 py-1 font-mono text-[11px] text-[var(--ink)]"
                      />
                      <div className="flex justify-end gap-1.5">
                        <button
                          type="button"
                          onClick={() => setNewPathMode(null)}
                          className="text-[11px] text-[var(--muted)] hover:text-[var(--ink)]"
                        >
                          Cancel
                        </button>
                        <button
                          type="button"
                          onClick={handleCreatePath}
                          className="px-2 py-0.5 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold text-[11px]"
                        >
                          Create
                        </button>
                      </div>
                    </div>
                  )}
                  <FileTree
                    nodes={workspace.tree}
                    onOpenFile={handleOpenFile}
                    onDeletePath={handleDeletePath}
                    onContextMenuNode={openNodeContextMenu}
                    depth={0}
                  />
                </div>
              )}
              {ideTab === "find" && (
                <div className="space-y-2">
                  <div className="flex gap-1">
                    <input
                      type="search"
                      value={globalFindQuery}
                      onChange={(e) => setGlobalFindQuery(e.target.value)}
                      onKeyDown={(e) => e.key === "Enter" && handleGlobalFind()}
                      placeholder="Find in config/, kubejs/, pack.toml…"
                      className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1"
                    />
                    <button
                      type="button"
                      onClick={handleGlobalFind}
                      className="px-2 py-1 bg-[var(--accent)] rounded text-[var(--accent-ink)]"
                    >
                      Find
                    </button>
                  </div>
                  <div className="space-y-1">
                    {globalFindHits.map((h, i) => (
                      <button
                        key={`${h.relative_path}-${h.line_number}-${i}`}
                        type="button"
                        onClick={() => handleOpenFile(h.relative_path)}
                        className="w-full text-left p-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:border-[var(--accent-line)] space-y-0.5"
                      >
                        <div className="text-[11px] font-medium text-[var(--accent)] truncate">
                          {h.relative_path}:{h.line_number}
                        </div>
                        <div className="text-[10px] font-mono text-[var(--muted)] truncate">
                          {h.line_text}
                        </div>
                      </button>
                    ))}
                  </div>
                </div>
              )}
              {ideTab === "search" && (
                <div className="space-y-2">
                  <select
                    aria-label="Content type"
                    value={contentType}
                    onChange={(e) => {
                      setContentType(e.target.value as ContentType);
                      setSearchResults([]);
                    }}
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink)]"
                  >
                    <option value="mod">Mods (Modrinth + CF)</option>
                    <option value="shader">Shaders</option>
                    <option value="resourcepack">Resource Packs</option>
                    <option value="datapack">Datapacks</option>
                  </select>
                  <div className="flex gap-1">
                    <input
                      type="text"
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                      onKeyDown={(e) => e.key === "Enter" && handleSearch()}
                      placeholder="Search..."
                      className="flex-1 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1"
                    />
                    <button
                      type="button"
                      onClick={() => handleSearch()}
                      className="px-2 py-1 bg-[var(--accent)] rounded text-[var(--accent-ink)] font-semibold"
                    >
                      Go
                    </button>
                  </div>
                  {searchResults.map((p) => (
                    <div
                      key={`${p.platform}-${p.id}`}
                      onContextMenu={(e) => openSearchResultContextMenu(e, p)}
                      className="p-2 rounded border border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between gap-2"
                    >
                      <button
                        type="button"
                        onClick={() =>
                          contentType === "mod" && setDetailsProject(p)
                        }
                        className="truncate text-left hover:text-[var(--accent)]"
                      >
                        {p.name}
                      </button>
                      {contentType === "mod" ? (
                        <button
                          type="button"
                          onClick={() =>
                            handleAddMod(
                              p.platform === "curseforge" ? p.id : p.slug,
                              p.platform
                            )
                          }
                          className="text-[var(--accent)] hover:underline shrink-0"
                        >
                          +Add
                        </button>
                      ) : (
                        <button
                          type="button"
                          onClick={() => handleInstallAsset(p.slug)}
                          className="text-[var(--accent)] hover:underline shrink-0"
                        >
                          +Get
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              )}
              {ideTab === "mods" && (
                <div className="space-y-1.5">
                  <input
                    type="search"
                    value={ideModFilter}
                    onChange={(e) => setIdeModFilter(e.target.value)}
                    placeholder="Filter mods…"
                    className="w-full bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 text-xs text-[var(--ink)]"
                  />
                  {workspace.manifest.mods
                    .filter(
                      (m) =>
                        !ideModFilter.trim() ||
                        m.name
                          .toLowerCase()
                          .includes(ideModFilter.toLowerCase()) ||
                        m.slug
                          .toLowerCase()
                          .includes(ideModFilter.toLowerCase())
                    )
                    .map((m) => (
                      <div
                        key={m.project_id}
                        onContextMenu={(e) => openModContextMenu(e, m)}
                        className="p-2 rounded border border-[var(--border)] bg-[var(--bg-well)] space-y-1.5"
                      >
                        <div className="flex items-center justify-between gap-1">
                          <span className="truncate font-medium">{m.name}</span>
                          <div className="flex items-center gap-1.5 shrink-0">
                            <button
                              type="button"
                              onClick={() =>
                                handleToggleMod(m.project_id, !m.enabled)
                              }
                              className={
                                m.enabled ? "text-[var(--accent)]" : "text-[var(--faint)]"
                              }
                            >
                              {m.enabled ? "ON" : "OFF"}
                            </button>
                            <button
                              type="button"
                              title={`Remove ${m.name}`}
                              onClick={() => handleRemoveMod(m.project_id)}
                              className="text-[var(--faint)] hover:text-[var(--danger)]"
                            >
                              <Trash2 className="w-3 h-3" />
                            </button>
                          </div>
                        </div>
                        <div className="flex items-center justify-between gap-1 text-[11px]">
                          <select
                            value={m.side}
                            onChange={(e) =>
                              handleSetSide(m.project_id, e.target.value as Side)
                            }
                            className="bg-[var(--surface)] border border-[var(--border)] rounded px-1 py-0.5 text-[var(--ink-2)]"
                          >
                            <option value="both">both</option>
                            <option value="client">client</option>
                            <option value="server">server</option>
                          </select>
                          <button
                            type="button"
                            onClick={() =>
                              handleTogglePin(m.project_id, m.version_pin)
                            }
                            className={`px-1.5 py-0.5 rounded border ${
                              m.version_pin
                                ? "border-[var(--danger-line)] bg-[var(--danger-soft)] text-[var(--danger)]"
                                : "border-[var(--border)] text-[var(--muted)] hover:text-[var(--ink-2)]"
                            }`}
                          >
                            {m.version_pin ? `Pinned: ${m.version_pin}` : "Pin"}
                          </button>
                        </div>
                      </div>
                    ))}
                </div>
              )}
              {ideTab === "graph" && (
                <div className="space-y-2">
                  <button
                    type="button"
                    onClick={() => setCenterCanvas("graph")}
                    className="w-full py-1.5 rounded bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--accent-ink)] font-semibold font-medium text-xs"
                  >
                    Open Interactive Graph Canvas
                  </button>
                  {(workspace.lock?.locked_mods ?? []).length === 0 ? (
                    <p className="text-[var(--faint)] p-2">
                      No locked mods yet. Add or adopt mods to inspect
                      dependencies.
                    </p>
                  ) : (
                    (workspace.lock?.locked_mods ?? []).map((lm) => (
                      <div
                        key={lm.project_id}
                        className="p-2 rounded border border-[var(--border)] bg-[var(--bg-well)] space-y-1"
                      >
                        <div className="flex items-center justify-between">
                          <span className="font-medium text-[var(--ink-2)] truncate">
                            {lm.name}
                          </span>
                          <span className="text-[10px] text-[var(--faint)]">
                            {lm.version_number}
                          </span>
                        </div>
                        <div className="text-[11px] text-[var(--muted)]">
                          {lm.required_by.length > 0
                            ? `↳ required by: ${lm.required_by.join(", ")}`
                            : "• root mod"}
                        </div>
                      </div>
                    ))
                  )}
                </div>
              )}
              {ideTab === "git" && (
                <GitSourceControlPanel
                  workspacePath={workspace.path}
                  gitInfo={gitInfo}
                  onGitInfoChange={setGitInfo}
                  onRefresh={refreshGitStatus}
                  onInitRepo={handleGitInit}
                  onOpenFile={(rel) => void handleOpenFile(rel)}
                  onViewDiff={(diff, staged) => {
                    setConfigDiffState({
                      snapshotId: `${staged ? "git-staged" : "git"}:${diff.path}`,
                      diffs: [
                        {
                          relative_path: diff.path,
                          status:
                            diff.before === ""
                              ? "added"
                              : diff.after === ""
                                ? "removed"
                                : "modified",
                          before: diff.before,
                          after: diff.after,
                        },
                      ],
                    });
                    setCenterCanvas("diff");
                  }}
                  onStatusMessage={(msg) => pushToast("success", msg)}
                  onErrorMessage={(err) => pushToast("error", err)}
                />
              )}
              {ideTab === "snapshots" && (
                <div className="space-y-2">
                  {workspace.snapshots.length === 0 ? (
                    <p className="text-[var(--faint)] p-2">
                      Snapshots are saved automatically before add, remove, and
                      update.
                    </p>
                  ) : (
                    workspace.snapshots.map((s) => (
                      <div
                        key={s.id}
                        onContextMenu={(e) => openSnapshotContextMenu(e, s)}
                        className="p-2 rounded border border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between gap-2"
                      >
                        <div className="min-w-0">
                          <div className="font-medium truncate">{s.label}</div>
                          <div className="text-[11px] text-[var(--faint)]">
                            {s.mod_count} mods
                          </div>
                        </div>
                        <div className="flex gap-1 shrink-0">
                          <button
                            type="button"
                            onClick={() => handlePreviewDiff(s.id)}
                            className="px-1.5 py-1 rounded border border-[var(--border-strong)] text-[var(--ink-2)] hover:bg-[var(--surface-2)]"
                          >
                            Mods
                          </button>
                          <button
                            type="button"
                            onClick={() => handlePreviewConfigDiff(s.id)}
                            className="px-1.5 py-1 rounded border border-[var(--accent-line)] text-[var(--accent)] hover:bg-[var(--accent-hover)]/15"
                          >
                            Configs
                          </button>
                          <button
                            type="button"
                            onClick={() => handleRollback(s.id)}
                            className="px-1.5 py-1 rounded bg-[var(--danger-soft)] text-[var(--danger)] border border-[var(--danger-line)] hover:bg-amber-600/30"
                          >
                            Restore
                          </button>
                        </div>
                      </div>
                    ))
                  )}
                  {diffPreview && (
                    <div className="p-2 rounded border border-[var(--accent-line)] bg-[var(--bg-well)] space-y-1 text-[11px]">
                      <div className="flex justify-between font-semibold text-[var(--accent)]">
                        <span>Diff vs {diffPreview.id}</span>
                        <button
                          type="button"
                          onClick={() => setDiffPreview(null)}
                        >
                          ×
                        </button>
                      </div>
                      {diffPreview.diff.added.map((a) => (
                        <div key={a} className="text-[var(--accent)]">
                          + {a}
                        </div>
                      ))}
                      {diffPreview.diff.removed.map((r) => (
                        <div key={r} className="text-[var(--danger)]">
                          - {r}
                        </div>
                      ))}
                      {diffPreview.diff.changed.map((c) => (
                        <div key={c} className="text-[var(--danger)]">
                          ~ {c}
                        </div>
                      ))}
                      {diffPreview.diff.added.length === 0 &&
                        diffPreview.diff.removed.length === 0 &&
                        diffPreview.diff.changed.length === 0 && (
                          <div className="text-[var(--faint)]">No mod changes.</div>
                        )}
                    </div>
                  )}
                </div>
              )}
              {ideTab === "tools" && (
                <div className="space-y-3">
                  <div className="space-y-1.5">
                    <div className="text-[10px] uppercase tracking-wider text-[var(--muted)] font-semibold">
                      Workspace Actions
                    </div>
                    <button
                      type="button"
                      onClick={() => setCenterCanvas("configs")}
                      className="w-full py-1.5 px-2.5 rounded bg-[var(--accent-soft)] border border-[var(--accent-line)] text-[var(--accent)] hover:bg-[var(--accent-soft)] text-left font-medium"
                    >
                      Open Visual Config Editor
                    </button>
                    <div className="grid grid-cols-2 gap-1.5">
                      <button
                        type="button"
                        onClick={handleSyncMods}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        Sync mods/
                      </button>
                      <button
                        type="button"
                        onClick={handleAdoptMods}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        Adopt Jars
                      </button>
                      <button
                        type="button"
                        onClick={handleUpdateAll}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        Update All
                      </button>
                      <button
                        type="button"
                        onClick={handlePruneOrphans}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        Prune Deps
                      </button>
                    </div>
                  </div>

                  <div className="space-y-1.5 pt-2 border-t border-[var(--border)]">
                    <div className="text-[10px] uppercase tracking-wider text-[var(--muted)] font-semibold">
                      Export &amp; Docs
                    </div>
                    <div className="grid grid-cols-2 gap-1.5">
                      <button
                        type="button"
                        onClick={() => handleExportMrpack("both", "mrpack")}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        .mrpack (All)
                      </button>
                      <button
                        type="button"
                        onClick={() => handleExportMrpack("both", "curseforge")}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        CurseForge .zip
                      </button>
                      <button
                        type="button"
                        onClick={handleExportServerPack}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        Server Folder
                      </button>
                      <button
                        type="button"
                        onClick={handleGenerateModlist}
                        className="py-1.5 px-2 rounded border border-[var(--border)] bg-[var(--bg-well)] hover:bg-[var(--surface-hover)] text-[var(--ink)]"
                      >
                        MODLIST.md
                      </button>
                    </div>
                  </div>

                  <div className="space-y-1.5 pt-2 border-t border-[var(--border)]">
                    <div className="text-[10px] uppercase tracking-wider text-[var(--muted)] font-semibold">
                      Smoke Test &amp; Bisect
                    </div>
                    <div className="flex gap-1">
                      <input
                        type="text"
                        value={serverJarPath}
                        onChange={(e) => setServerJarPath(e.target.value)}
                        placeholder="server.jar path…"
                        className="flex-1 min-w-0 bg-[var(--bg-well)] border border-[var(--border)] rounded px-2 py-1 font-mono text-[11px]"
                      />
                      <button
                        type="button"
                        onClick={handlePickServerJar}
                        className="px-2 py-1 rounded border border-[var(--border)] hover:bg-[var(--surface-hover)]"
                      >
                        …
                      </button>
                    </div>
                    <div className="grid grid-cols-2 gap-1.5">
                      <button
                        type="button"
                        disabled={!serverJarPath.trim()}
                        onClick={handleRunSmokeTest}
                        className="py-1.5 rounded bg-[var(--accent)] text-[var(--accent-ink)] font-semibold disabled:opacity-40"
                      >
                        Smoke Test
                      </button>
                      <button
                        type="button"
                        disabled={!serverJarPath.trim()}
                        onClick={handleRunBisect}
                        className="py-1.5 rounded border border-[var(--danger-line)] bg-[var(--danger-soft)] text-[var(--danger)] font-semibold disabled:opacity-40"
                      >
                        Auto-Bisect
                      </button>
                    </div>
                    {testOutput && (
                      <div className="p-2 rounded bg-[var(--bg-well)] border border-[var(--border)] font-mono text-[10px] text-[var(--ink-2)] break-words">
                        {testOutput}
                      </div>
                    )}
                  </div>

                  <div className="pt-2 border-t border-[var(--border)]">
                    <MigrationAssistant
                      compact
                      workspacePath={workspace.path}
                      currentName={workspace.manifest.name}
                      currentMc={workspace.manifest.mc_version}
                      currentLoader={workspace.manifest.loader}
                      onOpenNewWorkspace={(newPath, newName) =>
                        handleOpenWorkspace(newPath, { name: newName })
                      }
                      onNotify={(kind, msg) => pushToast(kind, msg)}
                    />
                  </div>
                </div>
              )}
            </div>
          </aside>
          )}

          {/* Sidebar Drag Resize Handle */}
          {sidebarOpen && (
          <div
            onMouseDown={startSidebarResize}
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize sidebar"
            className="w-1 shrink-0 cursor-col-resize hover:bg-[var(--accent-hover)]/60 active:bg-[var(--accent)] transition-colors"
          />
          )}

          {/* Center Editor / Visual Graph / Config Diff / Visual Configs Pane */}
          <main className="flex-1 flex flex-col min-w-0 bg-[var(--bg-well)]">
            {centerCanvas === "graph" ? (
              <DependencyGraph
                mods={workspace.lock?.locked_mods ?? []}
                onClose={() => setCenterCanvas("editor")}
              />
            ) : centerCanvas === "diff" && configDiffState ? (
              <DiffViewer
                snapshotId={configDiffState.snapshotId}
                diffs={configDiffState.diffs}
                onClose={() => setCenterCanvas("editor")}
              />
            ) : centerCanvas === "studio" ? (
              <ModpackEditors
                key={`ide-${studioTarget.group}-${studioTarget.sub}`}
                workspacePath={workspace.path}
                defaultMode="advanced"
                initialGroup={studioTarget.group}
                initialSub={studioTarget.sub}
                editorFontSize={settings.editor_font_size}
                externalEditors={externalEditors}
                onStatus={(msg) => pushToast("success", msg)}
                onClose={() => setCenterCanvas("editor")}
              />
            ) : centerCanvas === "balance" ? (
              <BalanceWorkbench
                workspacePath={workspace.path}
                initialTab={balanceTab}
                javaRuntimes={javaRuntimes}
                defaultServerJar={serverJarPath}
                onServerJarChange={setServerJarPath}
                onOpenFileInIde={(rel) => handleOpenFile(rel)}
                onNotify={(kind, msg) => pushToast(kind, msg)}
              />
            ) : centerCanvas === "configs" ? (
              <div className="flex-1 flex flex-col min-h-0 p-6">
                <div className="flex items-center justify-between pb-3 mb-3 border-b border-[var(--border)] text-xs">
                  <span className="font-semibold text-[var(--ink)]">
                    Visual Config Editor
                  </span>
                  <button
                    type="button"
                    onClick={() => setCenterCanvas("editor")}
                    className="text-[var(--muted)] hover:text-[var(--ink)]"
                  >
                    Back to Code Editor
                  </button>
                </div>
                <div className="flex-1 min-h-0">
                  <ConfigEditor
                    workspacePath={workspace.path}
                    editors={externalEditors}
                    onStatus={setStatusMsg}
                  />
                </div>
              </div>
            ) : (
              <>
                <div className="h-9 border-b border-[var(--border)] flex items-center overflow-x-auto bg-[var(--surface)]">
                  {openTabs.map((t) => (
                    <div
                      key={t.relativePath}
                      onContextMenu={(e) => openTabContextMenu(e, t)}
                      className={`h-full border-r border-[var(--border)] flex items-center ${
                        activeTabPath === t.relativePath
                          ? "bg-[var(--bg-well)] text-[var(--ink)]"
                          : "text-[var(--muted)] hover:text-[var(--ink-2)]"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => setActiveTabPath(t.relativePath)}
                        className="px-3 h-full text-xs flex items-center gap-1.5"
                      >
                        <span>{t.relativePath}</span>
                        {t.dirty && <span className="text-[var(--danger)]">●</span>}
                      </button>
                      <button
                        type="button"
                        aria-label={`Close ${t.relativePath}`}
                        onClick={() => handleCloseTab(t.relativePath)}
                        className="pr-2 text-xs text-[var(--faint)] hover:text-[var(--ink-2)]"
                      >
                        ×
                      </button>
                    </div>
                  ))}
                  {activeTab && (
                    <div className="ml-auto mr-2 flex items-center gap-1.5">
                      {activeTab.relativePath.endsWith(".js") && (
                        <select
                          aria-label="Insert KubeJS snippet"
                          value=""
                          onChange={(e) => {
                            const snippet = e.target.value;
                            if (!snippet) return;
                            setOpenTabs((prev) =>
                              prev.map((t) =>
                                t.relativePath === activeTab.relativePath
                                  ? {
                                      ...t,
                                      content: t.content + snippet,
                                      dirty: true,
                                    }
                                  : t
                              )
                            );
                          }}
                          className="bg-[var(--surface)] border border-[var(--accent-line)] rounded px-2 py-1 text-xs text-[var(--accent)]"
                        >
                          <option value="">+ KubeJS Snippet…</option>
                          {KUBEJS_SNIPPETS.map(([name, code]) => (
                            <option key={name} value={code}>
                              {name}
                            </option>
                          ))}
                        </select>
                      )}
                      <select
                        aria-label="Open file in external app"
                        value=""
                        onChange={(e) => {
                          const editorId = e.target.value;
                          if (!editorId || !workspace) return;
                          invoke("open_file_in_app", {
                            path: workspace.path,
                            relativePath: activeTab.relativePath,
                            editorId,
                          })
                            .then(() =>
                              setStatusMsg(
                                `Opened ${activeTab.relativePath} externally`
                              )
                            )
                            .catch((err) =>
                              setStatusMsg(`Open externally failed: ${err}`)
                            );
                        }}
                        className="bg-[var(--surface)] border border-[var(--border-strong)] rounded px-2 py-1 text-xs text-[var(--ink-2)]"
                      >
                        <option value="">Open in App…</option>
                        {externalEditors.map((ed) => (
                          <option key={ed.id} value={ed.id}>
                            {ed.label}
                          </option>
                        ))}
                      </select>
                      {isContextualDrawerSupported(activeTab.relativePath) && (
                        <button
                          type="button"
                          onClick={() =>
                            setSessionDrawerDismissed((prev) =>
                              ideContextualDrawer ? !prev : false
                            )
                          }
                          title="Toggle two-way Contextual Form / Rule Drawer"
                          className={`px-2 py-1 text-xs rounded border ${
                            ideContextualDrawer && !sessionDrawerDismissed
                              ? "bg-[var(--accent-soft)] border-[var(--accent-line)] text-[var(--accent)]"
                              : "bg-[var(--surface)] border-[var(--border-strong)] text-[var(--ink-2)]"
                          }`}
                        >
                          Split Form
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={handleSaveActiveFile}
                        className="px-2.5 py-1 text-xs bg-[var(--accent)] hover:bg-[var(--accent-hover)] rounded text-[var(--accent-ink)]"
                      >
                        Save (Ctrl+S)
                      </button>
                    </div>
                  )}
                </div>

                {activeTab ? (
                  <div className="flex-1 flex flex-col min-h-0">
                    {/* VS Code-style Breadcrumbs Bar */}
                    <div className="h-7 px-3 border-b border-[var(--border)] bg-[var(--bg-well)] flex items-center justify-between text-[11px] text-[var(--muted)] font-mono">
                      <div className="truncate">
                        {activeTab.relativePath.split("/").join(" › ")}
                      </div>
                      <div className="flex items-center gap-2 shrink-0">
                        <span className="px-1.5 py-0.2 rounded bg-[var(--surface-2)] text-[var(--accent)] text-[10px]">
                          {activeTab.relativePath.endsWith(".js")
                            ? "JavaScript (KubeJS)"
                            : activeTab.relativePath.endsWith(".json") ||
                                activeTab.relativePath.endsWith(".json5")
                              ? "JSON"
                              : activeTab.relativePath.endsWith(".toml") ||
                                  activeTab.relativePath.endsWith(".lock")
                                ? "TOML"
                                : activeTab.relativePath.endsWith(".properties") ||
                                    activeTab.relativePath.endsWith("options.txt")
                                  ? "Properties"
                                  : "Plain Text"}
                        </span>
                      </div>
                    </div>
                    <div className="flex-1 flex min-h-0">
                      <div
                        className="flex-1 min-w-0 min-h-0 overflow-auto select-text"
                        onKeyDown={(e) => {
                          if (
                            (e.ctrlKey || e.metaKey) &&
                            e.key.toLowerCase() === "s"
                          ) {
                            e.preventDefault();
                            handleSaveActiveFile();
                          }
                        }}
                      >
                        <CodeMirror
                          value={activeTab.content}
                          height="100%"
                          theme={studioTheme === "paper" ? "light" : oneDark}
                          extensions={
                            activeTab.relativePath.endsWith(".js") ||
                            activeTab.relativePath.endsWith(".ts")
                              ? [javascript()]
                              : activeTab.relativePath.endsWith(".json") ||
                                  activeTab.relativePath.endsWith(".json5")
                                ? [json()]
                                : activeTab.relativePath.endsWith(".toml") ||
                                    activeTab.relativePath.endsWith(".lock")
                                  ? [tomlLang]
                                  : activeTab.relativePath.endsWith(".properties") ||
                                      activeTab.relativePath.endsWith(".cfg") ||
                                      activeTab.relativePath.endsWith("options.txt")
                                    ? [propertiesLang]
                                    : []
                          }
                          onChange={(val) => {
                            setOpenTabs((prev) =>
                              prev.map((t) =>
                                t.relativePath === activeTab.relativePath
                                  ? { ...t, content: val, dirty: true }
                                  : t
                              )
                            );
                          }}
                          style={{ fontSize: `${settings.editor_font_size}px` }}
                          className="h-full"
                        />
                      </div>
                      {workspace &&
                        ideContextualDrawer &&
                        !sessionDrawerDismissed &&
                        isContextualDrawerSupported(activeTab.relativePath) && (
                          <ContextualDrawer
                            workspacePath={workspace.path}
                            relativePath={activeTab.relativePath}
                            bufferContent={activeTab.content}
                            onApplyBuffer={(nextContent) => {
                              setOpenTabs((prev) =>
                                prev.map((t) =>
                                  t.relativePath === activeTab.relativePath
                                    ? { ...t, content: nextContent, dirty: false }
                                    : t
                                )
                              );
                            }}
                            onClose={() => setSessionDrawerDismissed(true)}
                          />
                        )}
                    </div>
                  </div>
                ) : (
                  <div className="flex-1 flex flex-col items-center justify-center p-8 text-center space-y-5">
                    <div className="space-y-1">
                      <h2 className="text-base font-semibold text-[var(--ink)]">
                        {workspace.manifest.name} — Modpack IDE
                      </h2>
                      <p className="text-xs text-[var(--muted)]">
                        MC {workspace.manifest.mc_version} •{" "}
                        {workspace.manifest.loader} •{" "}
                        {workspace.manifest.mods.length} mods
                      </p>
                    </div>
                    <div className="flex flex-wrap justify-center gap-2 text-xs">
                      <button
                        type="button"
                        onClick={() => handleOpenFile("pack.toml")}
                        className="px-3 py-1.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] text-[var(--ink)]"
                      >
                        Open pack.toml
                      </button>
                      <button
                        type="button"
                        onClick={() => setCenterCanvas("configs")}
                        className="px-3 py-1.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] text-[var(--ink)]"
                      >
                        Visual Config Editor
                      </button>
                      <button
                        type="button"
                        onClick={() => setCenterCanvas("graph")}
                        className="px-3 py-1.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] text-[var(--ink)]"
                      >
                        Dependency Graph
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setBottomTab("terminal");
                          setBottomPanelOpen(true);
                        }}
                        className="px-3 py-1.5 rounded-[4px] border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--accent-line)] text-[var(--ink)]"
                      >
                        Open Terminal
                      </button>
                    </div>
                    <div className="grid grid-cols-2 gap-x-6 gap-y-1.5 text-[11px] text-[var(--muted)]">
                      <span>Quick Open File</span>
                      <kbd className="font-mono text-[var(--accent)]">Ctrl + P</kbd>
                      <span>Search in Files</span>
                      <kbd className="font-mono text-[var(--accent)]">Ctrl + Shift + F</kbd>
                      <span>Toggle Terminal</span>
                      <kbd className="font-mono text-[var(--accent)]">Ctrl + `</kbd>
                      <span>Toggle Sidebar</span>
                      <kbd className="font-mono text-[var(--accent)]">Ctrl + B</kbd>
                    </div>
                  </div>
                )}
              </>
            )}

            {/* Tabbed Bottom Panel: Problems, Log Viewer, Integrated Terminal */}
            {bottomPanelOpen && (
              <>
                <div
                  onMouseDown={startBottomResize}
                  role="separator"
                  aria-orientation="horizontal"
                  aria-label="Resize bottom panel"
                  className="h-1 shrink-0 cursor-row-resize hover:bg-[var(--accent-hover)]/60 active:bg-indigo-500 transition-colors"
                />
                <BottomPanel
                  workspacePath={workspace.path}
                  activeTab={bottomTab}
                  onChangeTab={setBottomTab}
                  onClose={() => setBottomPanelOpen(false)}
                  diagnostics={workspace.diagnostics}
                  editors={externalEditors}
                  onStatus={setStatusMsg}
                  onRefreshWorkspace={() => handleOpenWorkspace(workspace.path)}
                  onDisableMod={(slug) => handleToggleMod(slug, false)}
                  height={bottomHeight}
                />
              </>
            )}
          </main>
        </div>
      )}

      {/* Status Bar */}
      <footer className="h-6 shrink-0 border-t border-[var(--border)] bg-[var(--surface)] px-3 flex items-center justify-between text-[11px] text-[var(--muted)]">
        <div className="flex items-center gap-2">
          <span>
            {workspace?.manifest
              ? `${workspace.manifest.name} • MC ${workspace.manifest.mc_version} (${workspace.manifest.loader})`
              : info?.core_status ?? "Browser Preview"}
          </span>
          {workspace && viewMode === "ide" && (
            <div className="flex items-center gap-1 border-l border-[var(--border)] pl-2">
              <button
                type="button"
                onClick={() => {
                  if (bottomPanelOpen && bottomTab === "problems") {
                    setBottomPanelOpen(false);
                  } else {
                    setBottomTab("problems");
                    setBottomPanelOpen(true);
                  }
                }}
                className={`px-1.5 rounded ${
                  workspace.diagnostics.length > 0
                    ? "text-[var(--danger)] hover:bg-[var(--danger-soft)]"
                    : "text-[var(--muted)] hover:bg-[var(--surface-2)]"
                }`}
              >
                Problems: {workspace.diagnostics.length}
              </button>
              <button
                type="button"
                onClick={() => {
                  if (bottomPanelOpen && bottomTab === "logs") {
                    setBottomPanelOpen(false);
                  } else {
                    setBottomTab("logs");
                    setBottomPanelOpen(true);
                  }
                }}
                className={`px-1.5 rounded ${
                  bottomPanelOpen && bottomTab === "logs"
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--muted)] hover:bg-[var(--surface-2)]"
                }`}
              >
                Logs
              </button>
              <button
                type="button"
                onClick={() => {
                  if (bottomPanelOpen && bottomTab === "terminal") {
                    setBottomPanelOpen(false);
                  } else {
                    setBottomTab("terminal");
                    setBottomPanelOpen(true);
                  }
                }}
                className={`px-1.5 rounded ${
                  bottomPanelOpen && bottomTab === "terminal"
                    ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "text-[var(--muted)] hover:bg-[var(--surface-2)]"
                }`}
              >
                Terminal
              </button>
            </div>
          )}
        </div>
        <span className="truncate max-w-md">{statusMsg ?? "Ready"}</span>
      </footer>

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        commands={paletteCommands}
      />

      <SettingsModal
        open={settingsOpen}
        initialTab={settingsTab}
        workspacePath={workspace?.path ?? null}
        onClose={() => {
          setSettingsOpen(false);
          setSettingsTab("general");
        }}
        settings={settings}
        cacheStats={cacheStats}
        javaRuntimes={javaRuntimes}
        onJavaRuntimesChanged={setJavaRuntimes}
        onSaved={(next) => {
          setSettings(next);
          pushToast("success", "Settings saved");
        }}
        onCacheCleared={() => {
          invoke<CacheStats | null>("cache_stats_cmd")
            .then(setCacheStats)
            .catch(() => {});
          pushToast("info", "Cleared global .jar cache");
        }}
        onNotify={(kind, msg) => pushToast(kind, msg)}
      />

      <ModDetailsDrawer
        project={detailsProject}
        mcVersion={workspace?.manifest?.mc_version ?? "1.21.1"}
        loader={workspace?.manifest?.loader ?? "fabric"}
        onClose={() => setDetailsProject(null)}
        onInstallVersion={handleInstallPinnedVersion}
      />

      <ShortcutsModal
        open={shortcutsOpen}
        onClose={() => setShortcutsOpen(false)}
      />

      <ContextMenu
        menu={contextMenu}
        onClose={() => setContextMenu(null)}
      />

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) =>
          setToasts((prev) => prev.filter((t) => t.id !== id))
        }
      />
    </div>
  );
}

function FileTree({
  nodes,
  onOpenFile,
  onDeletePath,
  onContextMenuNode,
  depth,
}: {
  nodes: WorkspaceNode[];
  onOpenFile: (relPath: string) => void;
  onDeletePath?: (relPath: string) => void;
  onContextMenuNode?: (e: React.MouseEvent, node: WorkspaceNode) => void;
  depth: number;
}) {
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});

  return (
    <div className="space-y-0.5">
      {nodes.map((node) => {
        const isCollapsed = collapsed[node.relative_path] ?? depth > 0;
        return (
          <div key={node.relative_path}>
            {node.is_dir ? (
              <div>
                <button
                  type="button"
                  onContextMenu={(e) => onContextMenuNode?.(e, node)}
                  onClick={() =>
                    setCollapsed((prev) => ({
                      ...prev,
                      [node.relative_path]: !isCollapsed,
                    }))
                  }
                  style={{ paddingLeft: `${depth * 10 + 4}px` }}
                  className="w-full text-left py-1 rounded hover:bg-[var(--surface-2)] text-[var(--ink-2)] font-medium flex items-center gap-1.5"
                >
                  {isCollapsed ? (
                    <ChevronRight className="w-3 h-3 text-[var(--faint)] shrink-0" />
                  ) : (
                    <ChevronDown className="w-3 h-3 text-[var(--faint)] shrink-0" />
                  )}
                  <Folder className="w-3.5 h-3.5 text-[var(--danger)]/80 shrink-0" />
                  <span className="truncate">{node.name}</span>
                </button>
                {!isCollapsed && node.children.length > 0 && (
                  <FileTree
                    nodes={node.children}
                    onOpenFile={onOpenFile}
                    onDeletePath={onDeletePath}
                    onContextMenuNode={onContextMenuNode}
                    depth={depth + 1}
                  />
                )}
              </div>
            ) : (
              <div
                onContextMenu={(e) => onContextMenuNode?.(e, node)}
                style={{ paddingLeft: `${depth * 10 + 18}px` }}
                className="group flex items-center justify-between pr-1 rounded hover:bg-[var(--surface-2)]"
              >
                <button
                  type="button"
                  onClick={() => onOpenFile(node.relative_path)}
                  className="flex-1 min-w-0 text-left py-1 text-[var(--ink-2)] flex items-center gap-1.5"
                >
                  <FileCode2 className="w-3.5 h-3.5 text-[var(--faint)] shrink-0" />
                  <span className="truncate">{node.name}</span>
                </button>
                {onDeletePath && (
                  <button
                    type="button"
                    title={`Delete ${node.name}`}
                    aria-label={`Delete ${node.name}`}
                    onClick={() => onDeletePath(node.relative_path)}
                    className="opacity-0 group-hover:opacity-100 p-0.5 text-[var(--faint)] hover:text-[var(--danger)]"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                )}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}

export default App;

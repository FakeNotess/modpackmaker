import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CommandPalette,
  type PaletteCommand,
} from "./components/CommandPalette";
import type { ExternalEditor } from "./components/ConfigEditor";
import {
  type AppSettings,
  SettingsModal,
} from "./components/SettingsModal";
import { ShortcutsModal } from "./components/ShortcutsModal";
import { ToastContainer, type ToastItem } from "./components/Toasts";
import { WorkspaceHeader } from "./components/WorkspaceHeader";
import { BackupsPage } from "./pages/BackupsPage";
import { ConfigsPage } from "./pages/ConfigsPage";
import { ExportPage } from "./pages/ExportPage";
import { ModsPage } from "./pages/ModsPage";
import { TestingPage } from "./pages/TestingPage";
import { TweakingWorkbenchPage } from "./pages/TweakingWorkbenchPage";
import { WelcomePage } from "./pages/WelcomePage";
import { useUiPreferencesStore } from "./store/useUiPreferencesStore";
import type {
  AppInfo,
  CacheStats,
  JavaInstallation,
  LauncherScanResult,
  ModLoader,
  StudioPage,
  WorkspaceSnapshot,
} from "./types";

const PAGE_ORDER: StudioPage[] = [
  "mods",
  "configs",
  "tweaker",
  "testing",
  "backups",
  "export",
];

function App() {
  const { studioFinish } = useUiPreferencesStore();

  const [info, setInfo] = useState<AppInfo | null>(null);
  const [activePage, setActivePage] = useState<StudioPage>("mods");
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot | null>(null);
  const [scanResult, setScanResult] = useState<LauncherScanResult>({
    locations: [],
    instances: [],
  });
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

  // Init/Adopt defaults for uninitialized folders
  const [initName, setInitName] = useState("My Modpack");
  const [initMc, setInitMc] = useState("1.21.1");
  const [initLoader, setInitLoader] = useState<ModLoader>("fabric");

  // Environment & Preferences
  const [settings, setSettings] = useState<AppSettings>({
    curseforge_api_key: "",
    default_side: "both",
    editor_font_size: 12,
    preferred_editor: "auto",
    preferred_launcher: "auto",
    preferred_git_client: "auto",
    rcon_port: 25575,
    rcon_password: "",
  });
  const [externalEditors, setExternalEditors] = useState<ExternalEditor[]>([
    { id: "default", label: "Default App" },
  ]);
  const [javaRuntimes, setJavaRuntimes] = useState<JavaInstallation[]>([]);
  const [cacheStats, setCacheStats] = useState<CacheStats | null>(null);
  const [serverJarPath, setServerJarPath] = useState("");
  const [selectedJava, setSelectedJava] = useState("");

  // Modals & Toasts
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsTab, setSettingsTab] = useState<
    "general" | "java" | "storage" | "credits"
  >("general");
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [busyMsg, setBusyMsg] = useState<string | null>(null);
  const [runtimeProgress, setRuntimeProgress] = useState<{
    percent: number;
    message: string;
    active: boolean;
  } | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastIdRef = useRef(1);
  const toastTimersRef = useRef<Set<number>>(new Set());
  const lastFocusRefreshRef = useRef(0);

  useEffect(() => {
    document.documentElement.dataset.theme = studioFinish;
    document.documentElement.dataset.density = "studio";
  }, [studioFinish]);

  useEffect(() => {
    return () => {
      for (const timer of toastTimersRef.current) {
        window.clearTimeout(timer);
      }
      toastTimersRef.current.clear();
    };
  }, []);

  function pushToast(
    kind: ToastItem["kind"],
    message: string,
    actionLabel?: string,
    onAction?: () => void
  ) {
    const id = toastIdRef.current++;
    setToasts((prev) => [
      ...prev.slice(-3),
      { id, kind, message, actionLabel, onAction },
    ]);
    const timer = window.setTimeout(() => {
      toastTimersRef.current.delete(timer);
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4500);
    toastTimersRef.current.add(timer);
  }

  async function refreshLauncherScan() {
    try {
      const scan = await invoke<LauncherScanResult>("scan_launcher_locations");
      setScanResult(scan);
    } catch {
      // ignore outside Tauri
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
        void refreshLauncherScan();
      });

    let unlisten: (() => void) | undefined;
    listen<{ percent: number; message: string; active: boolean }>(
      "runtime:download-progress",
      (ev) => setRuntimeProgress(ev.payload.active ? ev.payload : null)
    )
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Global keyboard shortcuts
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;
      const key = e.key.toLowerCase();
      if ((e.shiftKey && key === "p") || key === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if (key === ",") {
        e.preventDefault();
        setSettingsTab("general");
        setSettingsOpen((v) => !v);
      } else if (key === "/") {
        e.preventDefault();
        setShortcutsOpen((v) => !v);
      } else if (!e.shiftKey && key >= "1" && key <= "6") {
        e.preventDefault();
        setActivePage(PAGE_ORDER[Number(key) - 1]);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  // Throttled focus refresh for active workspace
  useEffect(() => {
    function onFocus() {
      if (!workspace) return;
      const now = Date.now();
      if (now - lastFocusRefreshRef.current < 10_000) return;
      lastFocusRefreshRef.current = now;
      invoke<WorkspaceSnapshot>("open_workspace", { path: workspace.path })
        .then(setWorkspace)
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
    setBusyMsg("Opening workspace…");
    try {
      const snap = await invoke<WorkspaceSnapshot>("open_workspace", { path });
      setWorkspace(snap);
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
    } catch (err) {
      pushToast("error", `Failed to open workspace: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function refreshCurrentWorkspace() {
    if (!workspace) return;
    const snap = await invoke<WorkspaceSnapshot>("open_workspace", {
      path: workspace.path,
    });
    setWorkspace(snap);
  }

  async function handleBrowseFolder(defaultPath?: string) {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath,
      title: "Select Modpack or Launcher Instance Folder",
    });
    if (typeof selected === "string" && selected.trim()) {
      await handleOpenWorkspace(selected);
    }
  }

  async function handleImportArchive() {
    const archive = await open({
      multiple: false,
      title: "Select Modpack Archive (.mrpack or .zip)",
      filters: [{ name: "Modpack Archive", extensions: ["mrpack", "zip"] }],
    });
    if (typeof archive !== "string" || !archive.trim()) return;
    const targetDir = await open({
      directory: true,
      multiple: false,
      title: "Select Destination Folder for Imported Pack",
    });
    if (typeof targetDir !== "string" || !targetDir.trim()) return;
    setBusyMsg("Importing modpack archive…");
    try {
      const res = await invoke<{
        pack_name: string;
        imported_mods: number;
      }>("import_modpack_cmd", { archivePath: archive, targetDir });
      await handleOpenWorkspace(targetDir, { name: res.pack_name });
      pushToast(
        "success",
        `Imported ${res.pack_name} (${res.imported_mods} mods).`
      );
    } catch (err) {
      pushToast("error", `Import failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleInitPack() {
    if (!workspace) return;
    setBusyMsg("Initializing pack.toml…");
    try {
      await invoke("init_workspace", {
        path: workspace.path,
        name: initName,
        mcVersion: initMc,
        loader: initLoader,
      });
      await refreshCurrentWorkspace();
      pushToast("success", "Initialized packwiz pack.toml & index.toml.");
    } catch (err) {
      pushToast("error", `Init failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleAdoptMods() {
    if (!workspace) return;
    setBusyMsg("Adopting mods/ via Modrinth hashes…");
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
      await refreshCurrentWorkspace();
      pushToast(
        "success",
        `Adopted ${res.adopted_count} mods (${res.unrecognized_files.length} unrecognized).`
      );
    } catch (err) {
      pushToast("error", `Adopt failed: ${err}`);
    } finally {
      setBusyMsg(null);
    }
  }

  async function handleRevealInExplorer(path: string) {
    try {
      await invoke("reveal_in_explorer", { path });
    } catch (err) {
      pushToast("error", `Could not open folder: ${err}`);
    }
  }

  async function handleQuickSnapshot() {
    if (!workspace) return;
    try {
      await invoke("create_snapshot_cmd", {
        path: workspace.path,
        label: "Quick snapshot",
      });
      await refreshCurrentWorkspace();
      pushToast("success", "Created quick snapshot.");
    } catch (err) {
      pushToast("error", `Snapshot failed: ${err}`);
    }
  }

  async function handleGitInit() {
    if (!workspace) return;
    try {
      await invoke<string>("git_init_cmd", { path: workspace.path });
      await refreshCurrentWorkspace();
      pushToast("success", "Initialized Git repository with modpack .gitignore.");
    } catch (err) {
      pushToast("error", `Git init failed: ${err}`);
    }
  }

  async function handleDisableMod(modSlug: string) {
    if (!workspace) return;
    try {
      await invoke("toggle_mod_in_workspace", {
        path: workspace.path,
        modId: modSlug,
        enabled: false,
      });
      await refreshCurrentWorkspace();
      pushToast("success", `Disabled ${modSlug}.`);
    } catch (err) {
      pushToast("error", `Failed to disable ${modSlug}: ${err}`);
    }
  }

  async function handleOpenExternalFile(relativePath: string, line?: number) {
    if (!workspace) return;
    try {
      await invoke("open_in_editor_cmd", {
        path: workspace.path,
        relativePath,
        editorId: null,
        line: line ?? null,
        col: null,
      });
    } catch (err) {
      pushToast("error", `Could not open ${relativePath}: ${err}`);
    }
  }

  async function handleOpenWorkspaceInEditor() {
    if (!workspace) return;
    try {
      const used = await invoke<string>("open_in_editor_cmd", {
        path: workspace.path,
        relativePath: null,
        editorId: null,
        line: null,
        col: null,
      });
      pushToast("info", `Opened workspace in ${used}.`);
    } catch (err) {
      pushToast("error", `Open in editor failed: ${err}`);
    }
  }

  async function handleOpenInLauncher() {
    if (!workspace) return;
    try {
      const used = await invoke<string>("open_in_launcher_cmd", {
        path: workspace.path,
        launcherId: null,
      });
      pushToast("info", `Launched ${used}.`);
    } catch (err) {
      pushToast("error", `Open in launcher failed: ${err}`);
    }
  }

  async function handleOpenGitOrTerminal() {
    if (!workspace) return;
    try {
      const used = await invoke<string>("open_in_git_or_terminal_cmd", {
        path: workspace.path,
        clientId: null,
      });
      pushToast("info", `Opened workspace in ${used}.`);
    } catch (err) {
      pushToast("error", `Open Git/Terminal failed: ${err}`);
    }
  }

  const paletteCommands: PaletteCommand[] = useMemo(() => {
    const cmds: PaletteCommand[] = [
      {
        id: "open-folder",
        label: "Open or Create Modpack Folder…",
        category: "Workspace",
        run: () => void handleBrowseFolder(),
      },
      {
        id: "import-archive",
        label: "Import Modpack Archive (.mrpack / .zip)…",
        category: "Workspace",
        run: () => void handleImportArchive(),
      },
      {
        id: "settings",
        label: "Open Application Settings",
        category: "App",
        shortcut: "Ctrl+,",
        run: () => {
          setSettingsTab("general");
          setSettingsOpen(true);
        },
      },
      {
        id: "shortcuts",
        label: "Show Keyboard Shortcuts",
        category: "App",
        shortcut: "Ctrl+/",
        run: () => setShortcutsOpen(true),
      },
    ];
    if (workspace?.manifest) {
      cmds.push(
        {
          id: "nav-mods",
          label: "Go to Mods",
          category: "Navigate",
          shortcut: "Ctrl+1",
          run: () => setActivePage("mods"),
        },
        {
          id: "nav-configs",
          label: "Go to Configs",
          category: "Navigate",
          shortcut: "Ctrl+2",
          run: () => setActivePage("configs"),
        },
        {
          id: "nav-tweaker",
          label: "Go to Tweaking Workbench",
          category: "Navigate",
          shortcut: "Ctrl+3",
          run: () => setActivePage("tweaker"),
        },
        {
          id: "nav-testing",
          label: "Go to Testing & Crashes",
          category: "Navigate",
          shortcut: "Ctrl+4",
          run: () => setActivePage("testing"),
        },
        {
          id: "nav-backups",
          label: "Go to Backups",
          category: "Navigate",
          shortcut: "Ctrl+5",
          run: () => setActivePage("backups"),
        },
        {
          id: "nav-export",
          label: "Go to Export & Tools",
          category: "Navigate",
          shortcut: "Ctrl+6",
          run: () => setActivePage("export"),
        },
        {
          id: "quick-snap",
          label: "Create Quick Backup Snapshot",
          category: "Safety",
          run: () => void handleQuickSnapshot(),
        },
        {
          id: "reveal-folder",
          label: "Open Pack Folder in File Explorer",
          category: "Handoff",
          run: () => void handleRevealInExplorer(workspace.path),
        }
      );
    }
    return cmds;
  }, [workspace]);

  return (
    <div className="h-screen w-screen overflow-hidden flex flex-col bg-[var(--bg)] text-[var(--ink)]">
      {/* Runtime / Busy Progress Banner */}
      {(busyMsg || runtimeProgress?.active) && (
        <div className="h-7 px-4 bg-[var(--accent)] text-[var(--accent-ink)] text-xs font-medium flex items-center justify-between shrink-0">
          <span>{runtimeProgress?.active ? runtimeProgress.message : busyMsg}</span>
          {runtimeProgress?.active && (
            <span className="font-mono">{runtimeProgress.percent}%</span>
          )}
        </div>
      )}

      {!workspace || !workspace.manifest ? (
        <WelcomePage
          info={info}
          workspace={workspace}
          scanResult={scanResult}
          recentWorkspaces={recentWorkspaces}
          initName={initName}
          initMc={initMc}
          initLoader={initLoader}
          onInitNameChange={setInitName}
          onInitMcChange={setInitMc}
          onInitLoaderChange={setInitLoader}
          onOpenWorkspace={handleOpenWorkspace}
          onBrowseFolder={handleBrowseFolder}
          onImportArchive={handleImportArchive}
          onRefreshScan={refreshLauncherScan}
          onRevealInExplorer={handleRevealInExplorer}
          onInitPack={handleInitPack}
          onAdoptMods={handleAdoptMods}
          onCloseWorkspace={() => setWorkspace(null)}
          onOpenSettings={() => {
            setSettingsTab("general");
            setSettingsOpen(true);
          }}
          onNotify={pushToast}
        />
      ) : (
        <>
          <WorkspaceHeader
            workspace={workspace}
            activePage={activePage}
            editorLabel={
              externalEditors.find((e) => e.id === settings.preferred_editor)
                ?.label ??
              externalEditors.find((e) => e.id !== "default")?.label ??
              "Editor"
            }
            onChangePage={setActivePage}
            onSwitchPack={() => setWorkspace(null)}
            onOpenInEditor={() => void handleOpenWorkspaceInEditor()}
            onOpenInLauncher={() => void handleOpenInLauncher()}
            onOpenFolder={() => void handleRevealInExplorer(workspace.path)}
            onOpenGitOrTerminal={() => void handleOpenGitOrTerminal()}
            onQuickSnapshot={() => void handleQuickSnapshot()}
            onGitInit={() => void handleGitInit()}
            onOpenPalette={() => setPaletteOpen(true)}
            onOpenShortcuts={() => setShortcutsOpen(true)}
            onOpenSettings={() => {
              setSettingsTab("general");
              setSettingsOpen(true);
            }}
          />

          <main className="flex-1 flex flex-col min-h-0 overflow-hidden">
            {activePage === "mods" && (
              <ModsPage
                workspace={workspace}
                defaultSide={settings.default_side}
                onRefreshWorkspace={refreshCurrentWorkspace}
                onNotify={pushToast}
                onBusy={setBusyMsg}
              />
            )}
            {activePage === "configs" && (
              <ConfigsPage
                workspacePath={workspace.path}
                editors={externalEditors}
                onNotify={pushToast}
              />
            )}
            {activePage === "tweaker" && (
              <TweakingWorkbenchPage
                workspace={workspace}
                onOpenExternalFile={(rel, line) =>
                  void handleOpenExternalFile(rel, line)
                }
                onNotify={pushToast}
              />
            )}
            {activePage === "testing" && (
              <TestingPage
                workspace={workspace}
                javaRuntimes={javaRuntimes}
                editors={externalEditors}
                serverJarPath={serverJarPath}
                onServerJarChange={setServerJarPath}
                selectedJava={selectedJava}
                onSelectedJavaChange={setSelectedJava}
                onManageJava={() => {
                  setSettingsTab("java");
                  setSettingsOpen(true);
                }}
                onDisableMod={handleDisableMod}
                onOpenConfigs={() => setActivePage("configs")}
                onOpenExternalFile={(rel, line) =>
                  void handleOpenExternalFile(rel, line)
                }
                onNotify={pushToast}
              />
            )}
            {activePage === "backups" && (
              <BackupsPage
                workspace={workspace}
                onRefreshWorkspace={refreshCurrentWorkspace}
                onNotify={pushToast}
                onBusy={setBusyMsg}
              />
            )}
            {activePage === "export" && (
              <ExportPage
                workspace={workspace}
                onRefreshWorkspace={refreshCurrentWorkspace}
                onOpenNewWorkspace={(path, name) =>
                  void handleOpenWorkspace(path, { name })
                }
                onNotify={pushToast}
                onBusy={setBusyMsg}
              />
            )}
          </main>
        </>
      )}

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        commands={paletteCommands}
      />

      <SettingsModal
        open={settingsOpen}
        initialTab={settingsTab}
        workspacePath={workspace?.path ?? null}
        onClose={() => setSettingsOpen(false)}
        settings={settings}
        cacheStats={cacheStats}
        javaRuntimes={javaRuntimes}
        onJavaRuntimesChanged={setJavaRuntimes}
        onSaved={(next) => {
          setSettings(next);
          pushToast("success", "Saved application settings.");
        }}
        onCacheCleared={() => {
          invoke<CacheStats>("cache_stats_cmd")
            .then(setCacheStats)
            .catch(() => {});
        }}
        onNotify={pushToast}
      />

      <ShortcutsModal
        open={shortcutsOpen}
        onClose={() => setShortcutsOpen(false)}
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

export default App;

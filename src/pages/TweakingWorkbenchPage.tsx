import { BalanceWorkbench } from "../components/BalanceWorkbench";
import type { JavaInstallation, WorkspaceSnapshot } from "../types";

interface TweakingWorkbenchPageProps {
  workspace: WorkspaceSnapshot;
  javaRuntimes: JavaInstallation[];
  serverJarPath: string;
  onServerJarChange: (path: string) => void;
  onOpenExternalFile: (relativePath: string) => void;
  onNotify: (kind: "success" | "error" | "info", msg: string) => void;
}

export function TweakingWorkbenchPage({
  workspace,
  javaRuntimes,
  serverJarPath,
  onServerJarChange,
  onOpenExternalFile,
  onNotify,
}: TweakingWorkbenchPageProps) {
  return (
    <div className="flex-1 flex flex-col min-h-0 overflow-hidden">
      <div className="px-5 py-2 border-b border-[var(--border)] bg-[var(--surface)]/70 flex items-center justify-between text-xs">
        <span className="text-[var(--muted)]">
          Tweaking Workbench — Combat &amp; RPG Balance lens (Recipes, Tags,
          Worldgen, Loot &amp; Datapack lenses arrive in Phase 2).
        </span>
      </div>
      <div className="flex-1 min-h-0 overflow-auto">
        <BalanceWorkbench
          workspacePath={workspace.path}
          initialTab="gear"
          javaRuntimes={javaRuntimes}
          defaultServerJar={serverJarPath}
          onServerJarChange={onServerJarChange}
          onOpenFileInIde={onOpenExternalFile}
          onNotify={onNotify}
        />
      </div>
    </div>
  );
}

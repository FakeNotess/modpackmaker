export type StudioPage =
  | "mods"
  | "configs"
  | "tweaker"
  | "testing"
  | "backups"
  | "export";

export type ContentType = "mod" | "shader" | "resourcepack" | "datapack";
export type ModLoader = "fabric" | "neoforge" | "forge" | "quilt";
export type Side = "client" | "server" | "both";
export type ModStatusFilter = "all" | "enabled" | "disabled";

export interface AppInfo {
  name: string;
  version: string;
  core_status: string;
}

export interface JavaInstallation {
  path: string;
  version: string;
  major_version: number | null;
}

export interface CacheStats {
  cached_jars: number;
  total_bytes: number;
  db_path: string;
}

export interface ModUpdateItem {
  name: string;
  slug: string;
  from_version: string;
  to_version: string;
  pinned: boolean;
}

export interface TextMatch {
  relative_path: string;
  line_number: number;
  line_text: string;
}

export interface LauncherLocation {
  launcher: string;
  label: string;
  root_path: string;
  exists: boolean;
  instance_count: number;
}

export interface DetectedInstance {
  name: string;
  path: string;
  launcher: string;
  launcher_label: string;
  has_pack_toml: boolean;
  mod_count: number;
  mc_version: string | null;
  loader: string | null;
}

export interface LauncherScanResult {
  locations: LauncherLocation[];
  instances: DetectedInstance[];
}

export interface PackModEntry {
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

export interface PackManifest {
  name: string;
  version: string;
  author: string;
  description?: string;
  mc_version: string;
  loader: ModLoader;
  loader_version?: string | null;
  mods: PackModEntry[];
}

export interface LockedMod {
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

export interface PackLock {
  mc_version: string;
  loader: ModLoader;
  locked_mods: LockedMod[];
}

export interface WorkspaceNode {
  name: string;
  relative_path: string;
  is_dir: boolean;
  children: WorkspaceNode[];
}

export interface SnapshotInfo {
  id: string;
  label: string;
  created_at_epoch: number;
  mod_count: number;
}

export interface SnapshotDiff {
  added: string[];
  removed: string[];
  changed: string[];
}

export interface DiagnosticItem {
  severity: "error" | "warning" | "info";
  source: string;
  message: string;
  suggestion: string | null;
  related_mod?: string | null;
}

export interface WorkspaceSnapshot {
  path: string;
  manifest: PackManifest | null;
  lock: PackLock | null;
  tree: WorkspaceNode[];
  snapshots: SnapshotInfo[];
  diagnostics: DiagnosticItem[];
  is_git_repo: boolean;
}

export interface Project {
  id: string;
  slug: string;
  name: string;
  summary: string;
  platform: string;
  downloads: number;
  icon_url: string | null;
  url: string;
  categories?: string[];
}

export interface InstanceAssetInfo {
  filename: string;
  enabled: boolean;
  size_bytes: number;
}

export interface ExternalAppOption {
  id: string;
  label: string;
  available: boolean;
  binary_path: string | null;
}

export interface DetectedExternalApps {
  editors: ExternalAppOption[];
  launchers: ExternalAppOption[];
  git_terminals: ExternalAppOption[];
}

export interface MCreatorBadge {
  jar_name: string;
  mod_id: string;
  risk: "low" | "medium" | "high" | string;
  signals: string[];
}

export interface PublishComplianceIssue {
  severity: "error" | "warning" | "info" | string;
  category: string;
  mod_slug: string | null;
  file_path: string | null;
  message: string;
  suggestion: string | null;
}

export interface PublishComplianceReport {
  target_format: string;
  blocking_errors: number;
  warnings: number;
  issues: PublishComplianceIssue[];
}

export function formatDownloads(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return String(n);
}

export function formatEpoch(epoch: number): string {
  if (!epoch) return "Just now";
  return new Date(epoch * 1000).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

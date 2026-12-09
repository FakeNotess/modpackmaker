#!/usr/bin/env node
/**
 * Fetches or builds the `packwiz` CLI sidecar binary for the current host target triple
 * (or all supported targets with `--all`) and places it in `src-tauri/binaries/` with the
 * Rust target-triple suffix required by Tauri v2 `externalBin`.
 */
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const binDir = path.join(repoRoot, "src-tauri", "binaries");

const TARGET_MAP = {
  "win32-x64": { triple: "x86_64-pc-windows-msvc", ext: ".exe", goos: "windows", goarch: "amd64" },
  "darwin-arm64": { triple: "aarch64-apple-darwin", ext: "", goos: "darwin", goarch: "arm64" },
  "darwin-x64": { triple: "x86_64-apple-darwin", ext: "", goos: "darwin", goarch: "amd64" },
  "linux-x64": { triple: "x86_64-unknown-linux-gnu", ext: "", goos: "linux", goarch: "amd64" },
  "linux-arm64": { triple: "aarch64-unknown-linux-gnu", ext: "", goos: "linux", goarch: "arm64" },
};

function hostTarget() {
  const key = `${os.platform()}-${os.arch()}`;
  return TARGET_MAP[key] || TARGET_MAP["win32-x64"];
}

async function fetchFromGitHub(target, destPath) {
  // Check latest GitHub release assets for packwiz
  const apiUrl = "https://api.github.com/repos/packwiz/packwiz/releases/latest";
  const res = await fetch(apiUrl, {
    headers: { "User-Agent": "ModpackStudio-Build/1.0.0" },
  });
  if (!res.ok) return false;
  const release = await res.json();
  const assets = Array.isArray(release.assets) ? release.assets : [];
  const match = assets.find((a) => {
    const n = String(a.name || "").toLowerCase();
    return n.includes(target.goos) && (n.includes(target.goarch) || (target.goarch === "amd64" && n.includes("x86_64")));
  });
  if (!match || !match.browser_download_url) return false;

  const dl = await fetch(match.browser_download_url, {
    headers: { "User-Agent": "ModpackStudio-Build/1.0.0" },
  });
  if (!dl.ok) return false;
  const buf = Buffer.from(await dl.arrayBuffer());
  fs.writeFileSync(destPath, buf);
  if (target.ext === "") fs.chmodSync(destPath, 0o755);
  return true;
}

function tryBuildWithGo(target, destPath) {
  try {
    execFileSync("go", ["version"], { stdio: "ignore" });
  } catch {
    return false;
  }
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "packwiz-build-"));
  try {
    execFileSync(
      "go",
      ["install", "github.com/packwiz/packwiz@latest"],
      {
        env: {
          ...process.env,
          GOBIN: tmpDir,
          GOOS: target.goos,
          GOARCH: target.goarch,
          CGO_ENABLED: "0",
        },
        stdio: "inherit",
      }
    );
    const built = path.join(tmpDir, `packwiz${target.ext}`);
    if (fs.existsSync(built)) {
      fs.copyFileSync(built, destPath);
      if (target.ext === "") fs.chmodSync(destPath, 0o755);
      return true;
    }
  } catch {
    return false;
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
  return false;
}

async function ensureTarget(target) {
  fs.mkdirSync(binDir, { recursive: true });
  const destName = `packwiz-${target.triple}${target.ext}`;
  const destPath = path.join(binDir, destName);

  if (fs.existsSync(destPath) && fs.statSync(destPath).size > 1024) {
    console.log(`[sidecar] Already present: ${destName}`);
    return;
  }

  console.log(`[sidecar] Provisioning ${destName}...`);
  if (await fetchFromGitHub(target, destPath)) {
    console.log(`[sidecar] Downloaded from GitHub release: ${destName}`);
    return;
  }
  if (tryBuildWithGo(target, destPath)) {
    console.log(`[sidecar] Built via Go toolchain: ${destName}`);
    return;
  }

  if (strictFlag) {
    console.error(
      `[sidecar] Error: Could not download or build packwiz for ${target.triple} (--strict mode).`
    );
    process.exit(1);
  }

  // Fallback stub so local dev/test builds never block when offline without Go
  console.warn(
    `[sidecar] Warning: Could not download or build packwiz for ${target.triple}. ` +
      `Creating placeholder stub at ${destPath}; install Go or place the official packwiz binary there for release builds.`
  );
  fs.writeFileSync(destPath, "");
}

const allFlag = process.argv.includes("--all");
const strictFlag = process.argv.includes("--strict");
const targets = allFlag ? Object.values(TARGET_MAP) : [hostTarget()];

for (const t of targets) {
  await ensureTarget(t);
}

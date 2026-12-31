// Package the desktop app: Electron + the Rust web client + the game server
// (+ data/ and assets/ in the all-in-one mode).
//
//   node package.js --server <server binary> --client <trunk dist dir> [--out <dir>]
//       All-in-one (local dev packaging): out/XLQY-<platform>-<arch>/ with
//       data/ and assets/ inside the app's Resources.
//
//   node package.js --app-only --server <bin> --client <dir> --out <dir> [--no-content]
//       Launcher layout (design §4.6), the two parts xlqy-dist builds:
//         <out>/app/XLQY.app            macOS: Electron + main.js asar + bin/server + client
//         <out>/app/XLQY/XLQY.exe       Windows: the same as a directory
//         <out>/content/data            the game content, outside the code
//         <out>/content/assets
//       --platform win32 --arch x64 cross-packages the Windows layout on a Mac
//       (packager downloads that Electron build and edits the exe itself, so no
//       wine/rcedit). --server must then be the x86_64-pc-windows server.exe.
//       It is a release build: without the app icon (tools/app_icon/README.md)
//       it stops. --no-app-icon packages with Electron's own icon, for tests.
//       The app starts with `--xlqy-content <dir>` (or env XLQY_CONTENT_DIR)
//       pointing at a content dir; without it the app refuses to start.
//       <out>/content is a copy-on-write clone where the file system supports
//       it (APFS), else a plain copy; --no-content skips it.
//
// Build inputs first (from the xlqy-game root):
//   (. tools/release_rustflags.sh && xlqy_release_rustflags . &&   # no build paths
//     cd client && trunk build --release --dist dist-desktop)
//   sh desktop/electron/build_release_server.sh <dir>   # path-remapped server
//
// Set XLQY_SERVER_URL (or pass --default-server-url) to bake a custom default
// online server URL into the packaged app.
//
// Error reporting (docs/architecture/client-observability.md): XLQY_SENTRY_DSN
// (empty: off) and XLQY_SENTRY_ENVIRONMENT are baked in the same way, with the
// release xlqy@<version>+<git short sha> (XLQY_SENTRY_RELEASE overrides).
"use strict";

const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");
const { execFileSync } = require("node:child_process");

function arg(name, fallback) {
  const index = process.argv.indexOf(`--${name}`);
  if (index !== -1 && process.argv[index + 1]) return path.resolve(process.argv[index + 1]);
  if (fallback !== undefined) return fallback;
  throw new Error(`missing --${name}`);
}

const flag = (name) => process.argv.includes(`--${name}`);

function rawArg(name, fallback) {
  const index = process.argv.indexOf(`--${name}`);
  return index !== -1 && process.argv[index + 1] ? process.argv[index + 1] : fallback;
}

/** Copy a content tree, cloning files copy-on-write when possible. */
function stageContent(src, dest) {
  fs.cpSync(src, dest, {
    recursive: true,
    mode: fs.constants.COPYFILE_FICLONE,
    filter: (source) => path.basename(source) !== ".DS_Store",
  });
}

/** Values baked into build_defaults.js (read by mode.js and main.js). */
function buildDefaults({ defaultServerUrl, env, repo }) {
  const defaults = {};
  if (defaultServerUrl) defaults.DEFAULT_SERVER_URL = defaultServerUrl;
  const dsn = (env.XLQY_SENTRY_DSN || "").trim();
  if (dsn) {
    let sha = "unknown";
    try {
      sha = execFileSync("git", ["-C", repo, "rev-parse", "--short", "HEAD"], { encoding: "utf8" }).trim();
    } catch {
      // not a checkout
    }
    const version = require("./package.json").version;
    defaults.SENTRY_DSN = dsn;
    defaults.SENTRY_ENVIRONMENT = (env.XLQY_SENTRY_ENVIRONMENT || "production").trim();
    defaults.SENTRY_RELEASE = (env.XLQY_SENTRY_RELEASE || `xlqy@${version}+${sha}`).trim();
  }
  return defaults;
}

function sign(bundle) {
  execFileSync("codesign", ["--force", "--deep", "--sign", "-", bundle], { stdio: "inherit" });
  execFileSync("codesign", ["--verify", "--deep", "--strict", bundle], { stdio: "inherit" });
}

function validateClientDist(client) {
  if (!fs.readdirSync(client).some((name) => name.endsWith(".wasm"))) {
    throw new Error(`client dist has no .wasm: ${client}`);
  }
  const indexHtmlPath = path.join(client, "index.html");
  if (!fs.existsSync(indexHtmlPath)) {
    throw new Error(`client dist has no index.html: ${client}`);
  }
  const indexHtml = fs.readFileSync(indexHtmlPath, "utf8");
  if (!indexHtml.includes("/xlqy-bevy-native/")) {
    throw new Error(
      `client dist index.html does not reference /xlqy-bevy-native/ (was it built with --public-url / for web instead of desktop Trunk.toml?): ${indexHtmlPath}`
    );
  }
}

/**
 * The icon of the program, its window and its place in the taskbar or dock.
 * Only a developer's package may go without it: then Electron's own is kept.
 */
function appIcon({ repo, platform, required }) {
  const file = path.join(repo, "app-icon", "out", ...(platform === "win32" ? ["windows", "icon.ico"] : ["macos", "icon.icns"]));
  if (fs.existsSync(file)) return file;
  if (required) throw new Error(`no app icon: ${file} (make it with tools/app_icon/make.py)`);
  console.warn("no app icon: packaged with Electron's own");
  return undefined;
}

async function main() {
  const repo = path.resolve(__dirname, "..", "..");
  const appOnly = flag("app-only");
  const platform = rawArg("platform", process.platform);
  const arch = rawArg("arch", process.arch);
  if (!["darwin", "win32"].includes(platform)) throw new Error(`unsupported --platform ${platform}`);
  const server = arg("server");
  const client = arg("client");
  const out = arg("out", path.join(__dirname, "out"));
  for (const [label, p] of [["server", server], ["client", client]]) {
    if (!fs.existsSync(p)) throw new Error(`${label} not found: ${p}`);
  }
  validateClientDist(client);
  const icon = appIcon({ repo, platform, required: appOnly && !flag("no-app-icon") });

  // Resources/{bin,client[,data,assets]}: packager copies each
  // extraResource under its own basename.
  const stage = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-electron-"));
  const bin = path.join(stage, "bin");
  fs.mkdirSync(bin);
  const exe = platform === "win32" ? "server.exe" : "server";
  fs.copyFileSync(server, path.join(bin, exe));
  fs.chmodSync(path.join(bin, exe), 0o755);
  fs.cpSync(client, path.join(stage, "client"), { recursive: true });
  const extraResource = [bin, path.join(stage, "client")];
  if (!appOnly) extraResource.push(path.join(repo, "data"), path.join(repo, "assets"));

  fs.mkdirSync(out, { recursive: true });
  const packagerOut = appOnly ? fs.mkdtempSync(path.join(out, ".packager-")) : out;
  const defaultServerUrl = rawArg("default-server-url", process.env.XLQY_SERVER_URL || "");
  const defaultsFile = path.join(__dirname, "build_defaults.js");
  const defaults = buildDefaults({ defaultServerUrl, env: process.env, repo });
  const writeDefaults = Object.keys(defaults).length > 0;
  if (writeDefaults) {
    fs.writeFileSync(defaultsFile, `"use strict";\nmodule.exports = ${JSON.stringify(defaults)};\n`, "utf8");
  }
  let appPath;
  try {
    const { packager } = require("@electron/packager");
    [appPath] = await packager({
      dir: __dirname,
      name: "XLQY",
      executableName: "XLQY",
      appBundleId: "com.xlqy.desktop",
      appCategoryType: "public.app-category.role-playing-games",
      icon,
      out: packagerOut,
      platform,
      arch,
      overwrite: true,
      asar: true,
      // main.js uses only Electron and Node built-ins: ship no node_modules.
      prune: false,
      ignore: [
        /^\/node_modules($|\/)/,
        /^\/out($|\/)/,
        /^\/package\.js$/,
        /^\/build_release_server\.sh$/,
        /^\/test_package\.sh$/,
        /\.test\.js$/,
        /^\/pnpm-/,
      ],
      extraResource,
    });
  } finally {
    if (writeDefaults) fs.rmSync(defaultsFile, { force: true });
    fs.rmSync(stage, { recursive: true, force: true });
  }

  if (!appOnly) {
    if (platform === "darwin") {
      const bundle = path.join(appPath, "XLQY.app");
      sign(bundle);
      console.log(bundle);
    } else {
      console.log(appPath);
    }
    return;
  }

  // Launcher layout: <out>/app/{XLQY.app | XLQY/} and <out>/content.
  const appDir = path.join(out, "app");
  fs.rmSync(appDir, { recursive: true, force: true });
  fs.mkdirSync(appDir);
  let launch;
  let resources;
  if (platform === "darwin") {
    const bundle = path.join(appDir, "XLQY.app");
    fs.renameSync(path.join(appPath, "XLQY.app"), bundle);
    sign(bundle);
    launch = "app/XLQY.app/Contents/MacOS/XLQY";
    resources = path.join(bundle, "Contents", "Resources");
  } else {
    fs.renameSync(appPath, path.join(appDir, "XLQY"));
    launch = "app/XLQY/XLQY.exe";
    resources = path.join(appDir, "XLQY", "resources");
  }
  fs.rmSync(packagerOut, { recursive: true, force: true });
  for (const name of ["data", "assets"]) {
    if (fs.existsSync(path.join(resources, name))) throw new Error(`app-only package contains ${name}/`);
  }

  const contentDir = path.join(out, "content");
  if (!flag("no-content")) {
    fs.rmSync(contentDir, { recursive: true, force: true });
    fs.mkdirSync(contentDir);
    for (const name of ["data", "assets"]) stageContent(path.join(repo, name), path.join(contentDir, name));
  }
  console.log(`app:     ${appDir}`);
  console.log(`content: ${flag("no-content") ? "(skipped)" : contentDir}`);
  console.log(`launch:  ${launch} --xlqy-content <install>/content`);
}

module.exports = { appIcon, validateClientDist };

if (require.main === module) {
  main().catch((error) => {
    console.error(`error: ${error.message}`);
    process.exit(1);
  });
}

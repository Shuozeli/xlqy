// Content directory resolution and safe file lookup for the desktop shell.
//
// The game content (data/ for the local server, assets/ for the server and
// the web client) lives in a "content root" directory with this layout:
//
//   <content>/data/...                 server declarations (incl. tasks/task_ir.json)
//   <content>/assets/...               sprites, maps, audio, asset-registry.json
//
// The launcher installs it outside the app bundle (design §4.6) and passes
// `--xlqy-content <dir>` (or `--xlqy-content=<dir>`, or env XLQY_CONTENT_DIR).
// Without either, the shell uses the in-bundle layout (all-in-one package:
// Resources/{data,assets}; development: the xlqy-game checkout).
//
// Pure Node (no Electron) so it can be unit tested with `node --test`.
"use strict";

const fs = require("node:fs");
const fsp = require("node:fs/promises");
const path = require("node:path");

const CONTENT_FLAG = "--xlqy-content";
const CONTENT_ENV = "XLQY_CONTENT_DIR";

/** Paths that must exist (and be readable) in every content root. */
const REQUIRED_CONTENT = [
  { rel: "data", dir: true },
  { rel: "assets", dir: true },
  { rel: path.join("assets", "asset-registry.json"), dir: false },
  { rel: path.join("data", "tasks", "task_ir.json"), dir: false },
];

class ContentError extends Error {}

/**
 * The content root requested on the command line or in the environment, or
 * null when none was requested. The command line wins over the environment.
 */
function requestedContent(argv, env) {
  for (let i = 0; i < argv.length; i += 1) {
    const value = argv[i];
    if (value === CONTENT_FLAG) {
      const next = argv[i + 1];
      if (next === undefined || next === "" || next.startsWith("--")) {
        throw new ContentError(`启动参数 ${CONTENT_FLAG} 缺少内容目录。`);
      }
      return { dir: next, source: CONTENT_FLAG };
    }
    if (value.startsWith(`${CONTENT_FLAG}=`)) {
      const dir = value.slice(CONTENT_FLAG.length + 1);
      if (dir === "") throw new ContentError(`启动参数 ${CONTENT_FLAG} 缺少内容目录。`);
      return { dir, source: CONTENT_FLAG };
    }
  }
  if (env[CONTENT_ENV]) return { dir: env[CONTENT_ENV], source: CONTENT_ENV };
  return null;
}

function readable(target, dir) {
  const mode = dir && process.platform !== "win32" ? fs.constants.R_OK | fs.constants.X_OK : fs.constants.R_OK;
  try {
    fs.accessSync(target, mode);
    return true;
  } catch {
    return false;
  }
}

/**
 * Check a content root and return its canonical paths
 * `{ root, data, assets }`. Throws ContentError with a Chinese message for
 * the player when the directory is missing, incomplete or unreadable.
 */
function validateContent(dir) {
  const hint = "请在启动器中选择“验证并修复”，或用 --xlqy-content <目录> 指定完整的游戏内容目录。";
  let root;
  try {
    root = fs.realpathSync(dir);
  } catch {
    throw new ContentError(`找不到游戏内容目录：${dir}\n${hint}`);
  }
  if (!fs.statSync(root).isDirectory()) {
    throw new ContentError(`游戏内容路径不是目录：${root}\n${hint}`);
  }
  const problems = [];
  for (const { rel, dir: wantDir } of REQUIRED_CONTENT) {
    const full = path.join(root, rel);
    let stat;
    try {
      stat = fs.statSync(full);
    } catch {
      problems.push(`缺少 ${rel.split(path.sep).join("/")}`);
      continue;
    }
    if (stat.isDirectory() !== wantDir) {
      const shown = rel.split(path.sep).join("/");
      problems.push(wantDir ? `${shown} 类型不对（应为目录）` : `${shown} 类型不对（应为文件）`);
    } else if (!readable(full, wantDir)) {
      problems.push(`无法读取 ${rel.split(path.sep).join("/")}`);
    }
  }
  if (problems.length > 0) {
    throw new ContentError(`游戏内容目录不完整：${root}\n${problems.join("\n")}\n${hint}`);
  }
  return { root, data: path.join(root, "data"), assets: path.join(root, "assets") };
}

/**
 * Resolve the content root: an explicit request (resolved against `cwd`),
 * else `fallbackRoot` (the in-bundle layout). Returns
 * `{ root, data, assets, source }`; throws ContentError when invalid. An
 * invalid explicit request never falls back to the bundle.
 */
function resolveContent({ argv, env, cwd, fallbackRoot }) {
  const requested = requestedContent(argv, env);
  if (requested) {
    return { ...validateContent(path.resolve(cwd, requested.dir)), source: requested.source };
  }
  try {
    return { ...validateContent(fallbackRoot), source: "bundle" };
  } catch (error) {
    if (!(error instanceof ContentError)) throw error;
    throw new ContentError(
      `未找到游戏内容（${fallbackRoot}）。\n请通过启动器启动游戏，或用 --xlqy-content <目录> ／环境变量 ${CONTENT_ENV} 指定游戏内容目录。`,
    );
  }
}

/**
 * Resolve the URL path `relative` (still percent-encoded) inside `root`,
 * refusing traversal, absolute paths, NUL, colons (Windows drives and NTFS
 * streams) and JSON (including Windows' trailing dot/space aliases).
 * Returns the absolute path or null.
 */
function safeFile(root, relative) {
  let decoded;
  try {
    decoded = decodeURIComponent(relative);
  } catch {
    return null;
  }
  if (decoded === "" || decoded.includes("\0") || decoded.includes(":")) return null;
  const segments = decoded.split(/[\\/]/);
  if (segments.includes("..")) return null;
  const base = path.resolve(root);
  const full = path.resolve(base, decoded);
  if (!full.startsWith(base + path.sep)) return null;
  if (path.basename(full).replace(/[. ]+$/, "").toLowerCase().endsWith(".json")) return null;
  // A trailing separator names a directory, never a file.
  if (/[\\/]$/.test(decoded)) return null;
  return full;
}

const realRootCache = new Map();

async function canonicalRoot(root) {
  let cached = realRootCache.get(root);
  if (cached) return cached;
  const resolved = await fsp.realpath(root);
  realRootCache.set(root, resolved);
  return resolved;
}

/**
 * The real path of a regular file served from `root`, or null: like
 * safeFile, and the file's canonical path (after any symlinks) must also
 * stay inside the canonical root.
 */
async function servedFile(root, relative) {
  const candidate = safeFile(root, relative);
  if (!candidate) return null;
  try {
    const [realRoot, realFile] = await Promise.all([canonicalRoot(root), fsp.realpath(candidate)]);
    if (!realFile.startsWith(realRoot + path.sep)) return null;
    if (realFile.replace(/[. ]+$/, "").toLowerCase().endsWith(".json")) return null;
    const stat = await fsp.stat(realFile);
    return stat.isFile() ? realFile : null;
  } catch {
    return null;
  }
}

/** The launcher's install-time XSF sprite list (launcher-core xsf/mod.rs). */
const XSF_INDEX = path.join("xsf", "index.txt");

/**
 * Whether `assetsDir` holds the launcher's XSF sprite packs: the
 * page then gets `asset-xsf=on` and reads converted cells instead of
 * decoding the PNG sheets (client package_source/xsf.rs).
 */
function hasXsfIndex(assetsDir) {
  if (!assetsDir) return false;
  try {
    return fs.statSync(path.join(assetsDir, XSF_INDEX)).isFile();
  } catch {
    return false;
  }
}

/** The launcher's install-time map image pack list (launcher-core xsf/maps.rs). */
const XSM_INDEX = path.join("xsm", "index.txt");

/**
 * Whether `assetsDir` holds the launcher's map image packs: the page then
 * gets `asset-xsm=on` and reads pre-decoded ground tiles and map objects
 * instead of decoding PNG files (client package_source/xsm.rs).
 */
function hasXsmIndex(assetsDir) {
  if (!assetsDir) return false;
  try {
    return fs.statSync(path.join(assetsDir, XSM_INDEX)).isFile();
  } catch {
    return false;
  }
}

module.exports = {
  CONTENT_ENV,
  CONTENT_FLAG,
  ContentError,
  REQUIRED_CONTENT,
  hasXsfIndex,
  hasXsmIndex,
  requestedContent,
  resolveContent,
  safeFile,
  servedFile,
  validateContent,
};

#!/usr/bin/env node
// E2E: a minimised desktop window draws nothing and is silent, the game goes
// on, and a restored window is right at once (docs/desktop-minimised.md).
//
//   node tools/e2e/desktop_minimised.mjs
//
// Runs the real Electron shell with its own offline server and a new
// character, and really minimises and restores the window. macOS, Windows or
// Linux with a desktop session; Node 24 or later. From the environment:
//
//   XLQY_DESKTOP_APP   the packaged game (XLQY.exe, XLQY.app/Contents/MacOS/XLQY);
//                      default: this checkout's desktop/electron (pnpm install)
//   XLQY_CONTENT_DIR   data/ and assets/ (default: this checkout)
//   XLQY_CLIENT_DIST   the trunk build (default: client/dist-desktop)
//   XLQY_SERVER_BIN    the server (default: server/target/release/server)
//   MINIMISED_SECONDS  how long the window stays minimised (default 30)
//
// Somebody may be using the machine: the window stays off-screen, transparent,
// out of the taskbar and never takes the focus, and the process is muted.
// Exits 1 when a check fails and keeps its work directory then.
import { spawn } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { fileURLToPath } from "node:url";

const SHELL = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "desktop", "electron");
const SECONDS = Number(process.env.MINIMISED_SECONDS ?? 30);
const CHARACTER = "云游侠";
/** Frames and sound must be back this soon after the window is. */
const RESUME_MS = 300;
const work = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-minimised-"));
const saveFile = path.join(work, "save", "save-3.0.sqlite3");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Runs in the page: counts draws, remembers every sound that ever played. */
const PROBE = `(() => {
  if (window.__probe) return;
  const probe = (window.__probe = { draws: 0, firstDraw: 0, media: new Set() });
  for (const name of ["drawElements", "drawArrays", "drawElementsInstanced", "drawArraysInstanced"]) {
    const draw = WebGL2RenderingContext.prototype[name];
    WebGL2RenderingContext.prototype[name] = function (...args) {
      probe.draws += 1;
      probe.firstDraw ||= Date.now();
      return draw.apply(this, args);
    };
  }
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () {
    probe.media.add(this);
    return play.call(this);
  };
})()`;

/** A DevTools connection to the first target at `port` that `wanted` accepts. */
async function connect(port, wanted = () => true) {
  let target;
  for (let attempt = 0; !target; attempt += 1) {
    if (attempt > 600) throw new Error(`nothing answers on port ${port}; see ${work}`);
    const targets = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json(), () => []);
    target = targets.find(wanted);
    if (!target) await sleep(100);
  }
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => Object.assign(socket, { onopen: resolve, onerror: reject }));
  const waiting = new Map();
  const events = [];
  let id = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) waiting.get(message.id)?.(message);
    else events.push(message.method);
  };
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      waiting.set((id += 1), resolve);
      socket.send(JSON.stringify({ id, method, params }));
    });
  const evaluate = async (expression) => {
    const { result } = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
    return result.result.value;
  };
  return { send, evaluate, events, close: () => socket.close() };
}

/** The game, started and in the world. */
async function startGame(label) {
  const packaged = process.env.XLQY_DESKTOP_APP;
  const command = packaged ?? createRequire(path.join(SHELL, "package.json"))("electron");
  const logFile = path.join(work, `${label}.log`);
  const log = fs.openSync(logFile, "w");
  const [pagePort, mainPort] = [9571, 9572];
  const game = spawn(
    command,
    [`--inspect=127.0.0.1:${mainPort}`, ...(packaged ? [] : [SHELL]), `--remote-debugging-port=${pagePort}`, "--mute-audio"],
    {
      stdio: ["ignore", log, log],
      env: {
        ...process.env,
        XLQY_MODE: "offline",
        XLQY_HIDE_WINDOW: "1",
        XLQY_LOG_CONSOLE: "1",
        XLQY_LOG_DIR: path.join(work, "logs"),
        XLQY_SAVE_DIR: path.dirname(saveFile),
        XLQY_USER_DATA_DIR: path.join(work, "user-data"),
        XLQY_TEST_ACCOUNT: "minimised",
        XLQY_TEST_PASSWORD: "e2e-pass",
        XLQY_TEST_CHAR: CHARACTER,
      },
    },
  );
  const exited = new Promise((resolve) => game.once("exit", resolve));
  try {
    const page = await connect(pagePort, (t) => t.type === "page" && t.url.includes("index.html"));
    await page.send("Page.enable");
    await page.send("Network.enable");
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source: PROBE });
    await page.evaluate(PROBE);
    const main = await connect(mainPort);
    const shell = (code) =>
      main.evaluate(
        `(() => { const window = process.mainModule.require("electron").BrowserWindow.getAllWindows()[0]; return (${code}); })()`,
      );
    // Shown to the system, but not to whoever sits there.
    await shell(
      "(window.setOpacity(0), window.setFocusable(false), window.setSkipTaskbar(true), window.setPosition(-6000, 100), window.showInactive(), 0)",
    );
    for (let i = 0; !/\[map\] .*loaded/.test(fs.readFileSync(logFile, "utf8")); i += 1) {
      if (i > 480) throw new Error(`the game did not load; see ${logFile}`);
      await sleep(250);
    }
    await sleep(6000);
    /** Close the window like a player; the server saves and stops. */
    const close = async () => {
      await shell("(setTimeout(() => window.close(), 200), 0)");
      main.close();
      page.close();
      return Promise.race([exited, sleep(20_000).then(() => "still running")]);
    };
    return { page, shell, close, kill: () => game.kill("SIGKILL") };
  } catch (error) {
    game.kill("SIGKILL");
    throw error;
  }
}

/** The character as the server last saved it. */
function saved() {
  const db = new DatabaseSync(saveFile, { readOnly: true });
  try {
    return JSON.parse(db.prepare("SELECT data FROM characters WHERE name = ?").get(CHARACTER).data);
  } finally {
    db.close();
  }
}

/** Put the new character in the field with the skills to fight there. */
function armCharacter() {
  const character = saved();
  const { player } = character;
  Object.assign(player, { level: 20, strength: 200, celerity: 100, body: 300, soul: 300, life: 9000, mana: 9000 });
  Object.assign(player, { map: "天台山", x: 900, y: 900 });
  for (const skill of player.skills) if (!skill.skill_id.startsWith("生活")) skill.level = 5;
  for (const activity of player.assistant_profile.config.activities) {
    activity.enabled = ["Combat", "Pickup"].includes(activity.kind);
  }
  const db = new DatabaseSync(saveFile);
  db.prepare("UPDATE characters SET data = ? WHERE name = ?").run(JSON.stringify(character), CHARACTER);
  db.close();
}

let failed = 0;
function check(what, good, detail) {
  failed += good ? 0 : 1;
  console.log(`${good ? "ok  " : "FAIL"} ${what}: ${detail}`);
}

let game;
try {
  game = await startGame("prepare");
  await game.close();
  armCharacter();
  game = await startGame("game");
  const { page, shell } = game;
  const probe = () =>
    page.evaluate(
      "({ draws: __probe.draws, sounding: [...__probe.media].filter((sound) => !sound.paused && !sound.ended).length })",
    );
  const muted = () => shell("window.webContents.isAudioMuted()");
  const cmd = (command) => page.evaluate(`window.xlqy_cmd(${JSON.stringify(command)})`);
  /** The client's own view; the first call only switches the report on. */
  const view = async () => {
    await page.evaluate("window.xlqy_render()");
    await sleep(200);
    return JSON.parse(await page.evaluate("window.xlqy_render()"));
  };

  await cmd("autoplay");
  const visibleFrom = await probe();
  await sleep(10_000);
  const visible = await probe();
  const visibleDraws = visible.draws - visibleFrom.draws;
  check("the visible window draws and plays music", visibleDraws > 0 && visible.sounding > 0 && !(await muted()), `${visibleDraws} draws in 10 s`);

  await shell("window.minimize()");
  await sleep(1500);
  check("the window is minimised", await shell("window.isMinimized()"), "isMinimized");
  const before = await probe();
  const since = Date.now();
  page.events.length = 0;
  await sleep(SECONDS * 1000);
  const after = await probe();
  check(`frames stop for ${SECONDS} s`, after.draws === before.draws, `${after.draws - before.draws} draws`);
  const silent = await muted();
  check("no sound plays", after.sounding === 0 && silent, `${after.sounding} sounds, page ${silent ? "muted" : "not muted"}`);
  const received = page.events.filter((name) => name === "Network.webSocketFrameReceived").length;
  check("server messages keep arriving", received > SECONDS / 2, `${received} frames`);
  const countKills = () =>
    saved().player.event_log.entries.filter((entry) => entry.kind === "Kill" && entry.at >= since).length;
  // Finding the first monster may take a while.
  for (let i = 0; countKills() === 0 && i < 30; i += 1) await sleep(3000);
  const kills = countKills();
  check("自动挂机 goes on killing", kills > 0, `${kills} kills`);

  // Stop the assistant and walk by hand, still minimised.
  await cmd("autoplay");
  await sleep(1500);
  const from = (await view()).camera;
  const step = from.player_x > 1500 ? -400 : 400;
  await cmd(`walk ${Math.round(from.player_x + step)} ${Math.round(from.player_y)}`);
  await sleep(6000);
  const dropped = page.events.filter((name) => /webSocket(Closed|Created|FrameError)/.test(name)).length;
  check("the connection stays up", dropped === 0, `${dropped} closes or reconnects`);

  await page.evaluate("__probe.firstDraw = 0");
  await shell('(window.once("restore", () => { globalThis.restoredAt = Date.now(); }), window.restore())');
  await sleep(1500);
  const delay = (await page.evaluate("__probe.firstDraw")) - (await shell("globalThis.restoredAt"));
  check(`rendering resumes within ${RESUME_MS} ms`, delay < RESUME_MS && (await probe()).draws > after.draws, `${delay} ms after the restore event`);
  const restored = await probe();
  check("music resumes", restored.sounding > 0 && !(await muted()), `${restored.sounding} sounds`);
  const lit = await shell(`window.webContents.capturePage().then((image) => {
    const pixels = image.resize({ width: 160 }).toBitmap();
    let lit = 0;
    for (let i = 0; i < pixels.length; i += 4) lit += pixels[i] + pixels[i + 1] + pixels[i + 2] > 48;
    return lit / (pixels.length / 4);
  })`);
  check("the picture is there", lit > 0.5, `${Math.round(lit * 100)}% of the window is not black`);
  const now = await view();
  await sleep(1500);
  const { player } = saved();
  const moved = Math.abs(now.camera.player_x - from.player_x);
  const apart = Math.hypot(now.camera.player_x - player.x, now.camera.player_y - player.y);
  check(
    "the game state is current",
    now.map_name === player.map && apart < 1 && moved > 100 && now.entities.length > 0,
    `walked ${moved} px while minimised, ${apart} px from the server's position, ${now.entities.length} actors around`,
  );
  const exit = await game.close();
  check("the game closes normally", exit === 0, `exit ${exit}`);
} catch (error) {
  failed += 1;
  console.error(error);
} finally {
  game?.kill();
}
if (failed === 0) fs.rmSync(work, { recursive: true, force: true, maxRetries: 5 });
else console.error(`${failed} failed; logs and save kept in ${work}`);
process.exit(failed === 0 ? 0 : 1);

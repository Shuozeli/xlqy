// The bundled game server as a child process of the desktop shell.
//
// Its stdout/stderr are piped: every line is written to the log file, and
// echoed to the shell's own stdout only when XLQY_LOG_CONSOLE=1 (automated
// checks read it). A packaged shell started without a console reader must
// not echo: on Windows a full, unread stdout pipe blocks the shell. Exit is
// tracked explicitly, because a child killed by a signal has
// exitCode === null and must still count as exited. Stopping is bounded at
// every step: "shutdown" on stdin (the server saves and exits) → SIGTERM →
// SIGKILL, so a stalled or stopped server never blocks quitting.
"use strict";

const { spawn } = require("node:child_process");
const { lineSplitter } = require("./logs");

const SHUTDOWN_TIMEOUT_MS = 15000;
const KILL_GRACE_MS = 3000;
const READY_TIMEOUT_MS = 60000;
// The probe is a loopback request: poll often so startup does not idle up
// to a whole interval after the server is already listening.
const READY_POLL_MS = 20;

// Unreferenced: a pending escalation timer never keeps the process alive.
const wait = (ms) => new Promise((resolve) => setTimeout(() => resolve("timeout"), ms).unref());

// Chromium's processes must run before the server starts (chromiumStarted).
const CHROMIUM_START_TIMEOUT_MS = 5000;
const CHROMIUM_START_POLL_MS = 10;

/**
 * Resolve once Chromium's graphics and page processes run (or never came).
 *
 * On Windows a child process gets every handle that is inheritable at that
 * moment. A server started while Chromium starts one of its own processes
 * keeps the other end of that process's pipe open, and Chromium then never
 * learns that the process died: a crashed graphics process was not started
 * again and the picture stayed frozen.
 */
async function chromiumStarted(metrics, platform, timeoutMs = CHROMIUM_START_TIMEOUT_MS) {
  if (platform !== "win32") return;
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const types = new Set(metrics().map((entry) => entry.type));
    if (types.has("GPU") && types.has("Tab")) return;
    await new Promise((resolve) => setTimeout(resolve, CHROMIUM_START_POLL_MS));
  }
}

class GameServer {
  /**
   * @param {object} options
   * @param {string} options.command server executable
   * @param {string[]} options.args
   * @param {object} options.env
   * @param {(line: string) => void} [options.echo] where server lines are shown (default: nowhere)
   * @param {(line: string) => void} [options.record] where server lines are kept (log file)
   * @param {(line: string) => void} [options.notice] shell messages about the server
   */
  constructor({
    command,
    args,
    env,
    echo = () => {},
    record = () => {},
    notice = (line) => console.log(line),
    timeouts = {},
  }) {
    this.notice = notice;
    this.timeouts = { shutdown: SHUTDOWN_TIMEOUT_MS, killGrace: KILL_GRACE_MS, ...timeouts };
    this.child = spawn(command, args, { env, stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
    for (const stream of [this.child.stdout, this.child.stderr]) {
      const lines = lineSplitter((line) => {
        echo(line);
        record(`[server] ${line}`);
      });
      stream.on("data", (chunk) => lines.push(chunk));
      stream.on("end", () => lines.end());
      stream.on("error", () => {});
    }
    this.done = false;
    this.exitStatus = null;
    this.exited = new Promise((resolve) => {
      this.child.once("exit", (code, signal) => {
        this.done = true;
        this.exitStatus = code ?? signal;
        resolve(this.exitStatus);
      });
      // A child that never started (missing binary) emits only "error".
      this.child.once("error", (error) => {
        notice(`[shell] game server process error: ${error.message}`);
        this.done = true;
        this.exitStatus = error.code || "error";
        resolve(this.exitStatus);
      });
    });
    this.child.stdin.on("error", () => {}); // writing to a dead child must not throw
  }

  /** Resolve once `probe()` answers true; reject on exit or timeout. */
  async waitReady(probe, timeoutMs = READY_TIMEOUT_MS, pollMs = READY_POLL_MS) {
    const deadline = Date.now() + timeoutMs;
    while (!this.done && Date.now() < deadline) {
      try {
        if (await probe()) return;
      } catch {
        // not listening yet
      }
      await wait(pollMs);
    }
    throw new Error(this.done ? "game server exited during startup" : "game server did not become ready");
  }

  /** Ask the server to save and stop; escalate only if it does not exit. */
  async stop() {
    if (this.done) return this.exitStatus;
    try {
      this.child.stdin.end("shutdown\n");
    } catch {
      // pipe already closed
    }
    if ((await Promise.race([this.exited, wait(this.timeouts.shutdown)])) !== "timeout") return this.exitStatus;
    this.notice("[shell] game server did not stop; terminating");
    this.child.kill("SIGTERM");
    if ((await Promise.race([this.exited, wait(this.timeouts.killGrace)])) !== "timeout") return this.exitStatus;
    this.notice("[shell] game server ignored SIGTERM; killing");
    this.child.kill("SIGKILL");
    await Promise.race([this.exited, wait(this.timeouts.killGrace)]);
    return this.exitStatus;
  }
}

/**
 * Where server lines are echoed: the shell's stdout only when the
 * environment opts in with XLQY_LOG_CONSOLE=1, else nowhere (they still
 * reach the log file).
 * @param {object} env
 * @param {{ write: (text: string) => unknown }} [stdout]
 * @returns {(line: string) => void}
 */
function serverEcho(env, stdout = process.stdout) {
  if (env.XLQY_LOG_CONSOLE !== "1") return () => {};
  return (line) => stdout.write(`${line}\n`);
}

module.exports = { GameServer, chromiumStarted, serverEcho, SHUTDOWN_TIMEOUT_MS, KILL_GRACE_MS };

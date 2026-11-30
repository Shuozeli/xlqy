// Persistent log file for the desktop shell: shell lines, the game server's
// output and the page console, so a field problem (a stall, a crash, a
// reconnect) can be diagnosed after the fact.
//
// Location: XLQY_LOG_DIR when set (automated checks), else
// %LOCALAPPDATA%\XLQY\logs on Windows and Electron's logs path elsewhere
// (macOS: ~/Library/Logs/XLQY). The file is xlqy.log, rotated at 5 MB with
// 5 files kept (xlqy.log, xlqy.log.1 … xlqy.log.4). Logging never throws:
// a full disk must not take the game down.
"use strict";

const fs = require("node:fs");
const path = require("node:path");

const MAX_BYTES = 5 * 1024 * 1024;
const KEEP_FILES = 5;
const ANSI = /\x1b\[[0-9;]*[A-Za-z]/g;

/** The log directory for this platform (see the header). */
function logDirectory({ env = process.env, platform = process.platform, electronLogs }) {
  if (env.XLQY_LOG_DIR) return env.XLQY_LOG_DIR;
  if (platform === "win32" && env.LOCALAPPDATA) return path.join(env.LOCALAPPDATA, "XLQY", "logs");
  return electronLogs();
}

class RotatingLog {
  constructor(dir, { name = "xlqy.log", maxBytes = MAX_BYTES, keep = KEEP_FILES, now = () => new Date() } = {}) {
    this.file = path.join(dir, name);
    this.maxBytes = maxBytes;
    this.keep = keep;
    this.now = now;
    this.fd = null;
    try {
      fs.mkdirSync(dir, { recursive: true });
      this.open();
    } catch {
      this.fd = null; // logging disabled; the game still runs
    }
  }

  open() {
    this.fd = fs.openSync(this.file, "a");
    this.size = fs.fstatSync(this.fd).size;
  }

  /** Append one timestamped line (ANSI colours stripped). */
  write(line) {
    if (this.fd === null) return;
    try {
      const text = `${this.now().toISOString()} ${String(line).replace(ANSI, "")}\n`;
      const bytes = Buffer.byteLength(text);
      if (this.size > 0 && this.size + bytes > this.maxBytes) this.rotate();
      fs.writeSync(this.fd, text);
      this.size += bytes;
    } catch {
      // never let logging fail the shell
    }
  }

  rotate() {
    fs.closeSync(this.fd);
    this.fd = null;
    fs.rmSync(`${this.file}.${this.keep - 1}`, { force: true });
    for (let index = this.keep - 2; index >= 1; index -= 1) {
      const from = `${this.file}.${index}`;
      if (fs.existsSync(from)) fs.renameSync(from, `${this.file}.${index + 1}`);
    }
    fs.renameSync(this.file, `${this.file}.1`);
    this.open();
  }
}

/** Feed stream chunks, get whole lines (a trailing partial line waits). */
function lineSplitter(onLine) {
  let pending = "";
  return {
    push(chunk) {
      pending += chunk.toString("utf8");
      const lines = pending.split(/\r?\n/);
      pending = lines.pop();
      for (const line of lines) onLine(line);
    },
    end() {
      if (pending) onLine(pending);
      pending = "";
    },
  };
}

module.exports = { RotatingLog, lineSplitter, logDirectory, MAX_BYTES, KEEP_FILES };

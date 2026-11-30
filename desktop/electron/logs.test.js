"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { RotatingLog, lineSplitter, logDirectory } = require("./logs");

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-logs-"));
const fixedNow = () => new Date("2026-11-16T00:00:00.000Z");

test("lines are timestamped and stripped of terminal colours", () => {
  // Arrange
  const log = new RotatingLog(tmp(), { now: fixedNow });

  // Act
  log.write("\x1b[32m INFO\x1b[0m [ws] new connection");

  // Assert
  assert.equal(fs.readFileSync(log.file, "utf8"), "2026-11-16T00:00:00.000Z  INFO [ws] new connection\n");
});

test("a full file rotates and only five files are kept", () => {
  // Arrange
  const dir = tmp();
  const log = new RotatingLog(dir, { maxBytes: 100, now: fixedNow });

  // Act
  for (let index = 0; index < 40; index += 1) log.write(`line ${index} ${"x".repeat(40)}`);

  // Assert
  const files = fs.readdirSync(dir).sort();
  assert.deepEqual(files, ["xlqy.log", "xlqy.log.1", "xlqy.log.2", "xlqy.log.3", "xlqy.log.4"]);
  for (const name of files) assert.ok(fs.statSync(path.join(dir, name)).size <= 100);
  assert.match(fs.readFileSync(path.join(dir, "xlqy.log"), "utf8"), /line 39 /);
});

test("an unwritable directory disables logging instead of throwing", () => {
  // Arrange
  const blocker = path.join(tmp(), "file");
  fs.writeFileSync(blocker, "");

  // Act
  const log = new RotatingLog(path.join(blocker, "logs"));

  // Assert
  assert.doesNotThrow(() => log.write("ignored"));
  assert.equal(log.fd, null);
});

test("stream chunks become whole lines", () => {
  // Arrange
  const lines = [];
  const splitter = lineSplitter((line) => lines.push(line));

  // Act
  splitter.push(Buffer.from("[ws] new con"));
  splitter.push(Buffer.from("nection\r\nsaved\npartial"));
  splitter.end();

  // Assert
  assert.deepEqual(lines, ["[ws] new connection", "saved", "partial"]);
});

test("logs go to LOCALAPPDATA on Windows and Electron's logs path elsewhere", () => {
  // Arrange
  const electronLogs = () => "/Users/someone/Library/Logs/XLQY";

  // Act
  const windows = logDirectory({ env: { LOCALAPPDATA: "C:\\Users\\a\\AppData\\Local" }, platform: "win32", electronLogs });
  const mac = logDirectory({ env: {}, platform: "darwin", electronLogs });
  const override = logDirectory({ env: { XLQY_LOG_DIR: "/tmp/e2e" }, platform: "darwin", electronLogs });

  // Assert
  assert.equal(windows, path.join("C:\\Users\\a\\AppData\\Local", "XLQY", "logs"));
  assert.equal(mac, "/Users/someone/Library/Logs/XLQY");
  assert.equal(override, "/tmp/e2e");
});

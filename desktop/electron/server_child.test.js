"use strict";

// The shell's quit paths against a fake game server child (a small Node
// script standing in for the Rust server).

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { GameServer, chromiumStarted, serverEcho } = require("./server_child");

/** A fake server: prints "ready", then behaves as `behaviour` says. */
function fakeServer(behaviour) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-fake-server-"));
  const script = path.join(dir, "server.js");
  fs.writeFileSync(
    script,
    `
const behaviour = ${JSON.stringify(behaviour)};
if (behaviour === "stubborn") process.on("SIGTERM", () => console.log("ignoring SIGTERM"));
process.stdin.on("data", (data) => {
  if (behaviour === "cooperative" && String(data).trim() === "shutdown") {
    console.log("[ws] 'hero' saved");
    process.exit(0);
  }
});
setInterval(() => {}, 1000);
console.log("ready");
`,
  );
  return script;
}

function start(behaviour) {
  const echoed = [];
  const recorded = [];
  const server = new GameServer({
    command: process.execPath,
    args: [fakeServer(behaviour)],
    env: process.env,
    echo: (line) => echoed.push(line),
    record: (line) => recorded.push(line),
    notice: () => {},
  });
  const ready = new Promise((resolve) => {
    const check = setInterval(() => {
      if (echoed.includes("ready")) {
        clearInterval(check);
        resolve();
      }
    }, 20);
  });
  return { server, echoed, recorded, ready };
}

test("server output is echoed and recorded line by line", async () => {
  // Arrange
  const { server, recorded, ready } = start("cooperative");
  await ready;

  // Act
  await server.stop();

  // Assert
  assert.deepEqual(recorded, ["[server] ready", "[server] [ws] 'hero' saved"]);
});

test("a cooperative server saves and exits on the shutdown request", async () => {
  // Arrange
  const { server, ready } = start("cooperative");
  await ready;
  const started = Date.now();

  // Act
  const status = await server.stop();

  // Assert
  assert.equal(status, 0);
  assert.ok(Date.now() - started < 3000);
});

test("a server killed by a signal counts as exited within 3 s", async () => {
  // Arrange
  const { server, ready } = start("cooperative");
  await ready;
  const started = Date.now();

  // Act
  process.kill(server.child.pid, "SIGKILL");
  const status = await server.exited;
  const stopped = await server.stop();

  // Assert
  assert.equal(status, "SIGKILL");
  assert.equal(stopped, "SIGKILL");
  assert.ok(server.done);
  assert.ok(Date.now() - started < 3000, `took ${Date.now() - started} ms`);
});

test("a server ignoring shutdown and SIGTERM is killed within about 20 s", { timeout: 30000 }, async () => {
  // Arrange
  const { server, ready } = start("stubborn");
  await ready;
  const started = Date.now();

  // Act
  const status = await server.stop();

  // Assert
  const elapsed = Date.now() - started;
  assert.equal(status, "SIGKILL");
  assert.ok(elapsed >= 15000 && elapsed < 21000, `took ${elapsed} ms`);
});

test("server lines are not echoed to stdout unless XLQY_LOG_CONSOLE=1", () => {
  // Arrange
  const written = [];
  const stdout = { write: (text) => written.push(text) };

  // Act
  serverEcho({}, stdout)("quiet");
  serverEcho({ XLQY_LOG_CONSOLE: "0" }, stdout)("still quiet");

  // Assert
  assert.deepEqual(written, []);
});

test("XLQY_LOG_CONSOLE=1 echoes each server line to stdout", () => {
  // Arrange
  const written = [];
  const echo = serverEcho({ XLQY_LOG_CONSOLE: "1" }, { write: (text) => written.push(text) });

  // Act
  echo("[ws] 'hero' saved");

  // Assert
  assert.deepEqual(written, ["[ws] 'hero' saved\n"]);
});

test("the server waits on Windows until Chromium's graphics and page processes run", async () => {
  // Arrange
  const answers = [["Browser"], ["Browser", "GPU"], ["Browser", "GPU", "Tab"]];
  let asked = 0;
  const metrics = () => {
    const types = answers[Math.min(asked, answers.length - 1)];
    asked += 1;
    return types.map((type) => ({ type }));
  };

  // Act
  await chromiumStarted(metrics, "win32");

  // Assert
  assert.equal(asked, 3);
});

test("the server starts anyway when the graphics process never comes, and at once elsewhere", async () => {
  // Arrange
  let asked = 0;
  const metrics = () => {
    asked += 1;
    return [{ type: "Browser" }];
  };

  // Act
  await chromiumStarted(metrics, "win32", 30);
  const askedOnWindows = asked;
  await chromiumStarted(metrics, "darwin", 30);

  // Assert
  assert.ok(askedOnWindows > 0);
  assert.equal(asked, askedOnWindows);
});

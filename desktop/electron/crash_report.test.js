"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const {
  ShellReporter,
  abnormalExit,
  buildEnvelope,
  pageMetas,
  reportingConfig,
  scrubLine,
  MARKER,
  OPT_OUT_FILE,
} = require("./crash_report");

const DSN = "https://k3y@o1.ingest.example.test/42";
const ENVELOPE = "https://o1.ingest.example.test/api/42/envelope/?sentry_version=7&sentry_key=k3y";
const CONFIG = { dsn: DSN, envelopeUrl: ENVELOPE, environment: "staging", release: "xlqy@0.8.7+abc1234" };

function tempDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-report-"));
}

function reporter(overrides = {}) {
  const posts = [];
  const instance = new ShellReporter({
    config: CONFIG,
    post: async (url, body) => posts.push({ url, body }),
    fs,
    dir: tempDir(),
    random: (count) => Uint8Array.from({ length: count }, (_, index) => index),
    now: () => 1_700_000_000_000,
    runtime: { platform: "darwin", electron: "45.1.0" },
    ...overrides,
  });
  return { instance, posts };
}

test("no DSN means reporting is off", () => {
  // Arrange
  const env = { XLQY_SENTRY_DSN: "" };

  // Act
  const config = reportingConfig({ env, defaults: {}, version: "0.8.7" });

  // Assert
  assert.equal(config, null);
});

test("the packaged defaults give DSN, environment and release; the environment wins", () => {
  // Arrange
  const defaults = { SENTRY_DSN: `${DSN}/`, SENTRY_ENVIRONMENT: "production", SENTRY_RELEASE: "xlqy@0.8.7+abc1234" };

  // Act
  const packaged = reportingConfig({ env: {}, defaults, version: "0.8.7" });
  const overridden = reportingConfig({ env: { XLQY_SENTRY_ENVIRONMENT: "dev" }, defaults, version: "0.8.7" });

  // Assert
  assert.deepEqual(packaged, { dsn: DSN, envelopeUrl: ENVELOPE, environment: "production", release: "xlqy@0.8.7+abc1234" });
  assert.equal(overridden.environment, "dev");
});

test("a development run names its release after the app version", () => {
  // Arrange
  const env = { XLQY_SENTRY_DSN: DSN };

  // Act
  const config = reportingConfig({ env, version: "0.8.7" });

  // Assert
  assert.equal(config.release, "xlqy@0.8.7+dev");
});

test("reports go to the DSN host's envelope endpoint, never /store/", () => {
  // Arrange
  const env = { XLQY_SENTRY_DSN: "https://k3y@errors.example.test/7" };

  // Act
  const config = reportingConfig({ env, version: "0.8.7" });

  // Assert
  assert.equal(config.envelopeUrl, "https://errors.example.test/api/7/envelope/?sentry_version=7&sentry_key=k3y");
});

test("pageMetas fills the page's empty reporting metas", () => {
  // Arrange
  const html = ["dsn", "environment", "release"].map((name) => `<meta name="xlqy-sentry-${name}" content="">`).join("\n");

  // Act
  const filled = pageMetas(html, CONFIG);
  const off = pageMetas(html, null);

  // Assert
  assert.ok(filled.includes(`<meta name="xlqy-sentry-dsn" content="${DSN}">`));
  assert.ok(filled.includes('<meta name="xlqy-sentry-release" content="xlqy@0.8.7+abc1234">'));
  assert.equal(off, html);
});

test("scrubLine removes queries, secrets, IPs and home directory names", () => {
  // Arrange
  const line =
    "[shell] load http://xlqy.local/xlqy-bevy-native/index.html?account=bob&password=hunter2 " +
    "token=t0k from 203.0.113.9 log /Users/alice/Library/Logs/XLQY/xlqy.log";

  // Act
  const clean = scrubLine(line);

  // Assert
  for (const secret of ["bob", "hunter2", "t0k", "203.0.113.9", "alice"]) assert.ok(!clean.includes(secret), clean);
  assert.ok(clean.includes("http://xlqy.local/xlqy-bevy-native/index.html "), clean);
});

test("a report posts one envelope with release, environment, breadcrumbs and the anonymous id", async () => {
  // Arrange
  const { instance, posts } = reporter();
  instance.breadcrumb("[shell] mode: online wss://game.example.test/ws?token=abc");
  instance.breadcrumb("[page:info] [chat] meet me at 3");

  // Act
  const sent = await instance.report("renderer", "game page process gone: crashed (exit 11)", { extra: { reason: "crashed" } });

  // Assert
  assert.equal(sent, true);
  assert.equal(posts.length, 1);
  assert.equal(posts[0].url, ENVELOPE);
  const [header, item, eventLine, rest] = posts[0].body.split("\n");
  assert.equal(rest, "");
  assert.equal(JSON.parse(header).dsn, DSN);
  assert.deepEqual(JSON.parse(item), { type: "event" });
  const event = JSON.parse(eventLine);
  assert.equal(event.release, "xlqy@0.8.7+abc1234");
  assert.equal(event.environment, "staging");
  assert.deepEqual(event.tags, { kind: "renderer", process: "main" });
  assert.match(event.user.id, /^[0-9a-f]{32}$/);
  assert.deepEqual(event.breadcrumbs.values.map((crumb) => crumb.message), ["[shell] mode: online wss://game.example.test/ws"]);
});

test("without a DSN nothing is posted", async () => {
  // Arrange
  const { instance, posts } = reporter({ config: null });

  // Act
  const sent = await instance.report("main", "boom");

  // Assert
  assert.equal(sent, false);
  assert.deepEqual(posts, []);
});

test("the page's 发送错误报告 off marker stops reports now and on the next start", async () => {
  // Arrange
  const { instance, posts } = reporter();

  // Act
  instance.observeMarker(`[page:info] ${MARKER}off`);
  const sent = await instance.report("main", "boom");
  const next = new ShellReporter({ config: CONFIG, post: async () => {}, fs, dir: instance.dir, random: () => new Uint8Array(16) });

  // Assert
  assert.equal(sent, false);
  assert.deepEqual(posts, []);
  assert.ok(fs.existsSync(path.join(instance.dir, OPT_OUT_FILE)));
  assert.equal(next.enabled(), false);
});

test("switching back on removes the opt-out", () => {
  // Arrange
  const { instance } = reporter();
  instance.observeMarker(`${MARKER}off`);

  // Act
  instance.observeMarker(`${MARKER}on`);

  // Assert
  assert.equal(instance.enabled(), true);
  assert.equal(fs.existsSync(path.join(instance.dir, OPT_OUT_FILE)), false);
});

test("a crash loop stays within the session budget", async () => {
  // Arrange
  const { instance, posts } = reporter();

  // Act
  for (let index = 0; index < 30; index += 1) await instance.report("main", `boom ${index}`);

  // Assert
  assert.equal(posts.length, 20);
});

test("a failing post never throws", async () => {
  // Arrange
  const { instance } = reporter({ post: async () => { throw new Error("offline"); } });

  // Act
  const sent = await instance.report("main", "boom");

  // Assert
  assert.equal(sent, false);
});

test("quit and reload exits are normal, crashes are not", () => {
  // Arrange
  const reasons = ["clean-exit", "killed", "crashed", "oom", "launch-failed", "abnormal-exit"];

  // Act
  const abnormal = reasons.map((reason) => abnormalExit({ reason }));

  // Assert
  assert.deepEqual(abnormal, [false, false, true, true, true, true]);
});

test("buildEnvelope is three newline-terminated lines", () => {
  // Arrange
  const event = { event_id: "0".repeat(32), message: { formatted: "x" } };

  // Act
  const body = buildEnvelope(event, DSN, "2026-11-22T00:00:00.000Z");

  // Assert
  assert.equal(body.split("\n").length, 4);
  assert.ok(body.startsWith(`{"event_id":"${"0".repeat(32)}","sent_at":"2026-11-22T00:00:00.000Z","dsn":"${DSN}"`));
});

test("every report names the graphics cards, also after the log lines about them are gone", async () => {
  // Arrange
  let now = 0;
  const { instance, posts } = reporter({ now: () => now });
  instance.know({ graphics_cards: "NVIDIA 0x10de:0x2484" });
  instance.observeCard("[gpu] card: ANGLE (NVIDIA)");
  instance.observeCard("[chat] [gpu] card: somebody's text");

  // Act
  now = 90 * 60 * 1000;
  await instance.report("gpu", "GPU process gone: crashed", { extra: { exit_code: 34 } });

  // Assert
  assert.deepEqual(JSON.parse(posts[0].body.split("\n")[2]).extra, {
    graphics_cards: "NVIDIA 0x10de:0x2484",
    drawing_card: "ANGLE (NVIDIA)",
    minutes_running: 90,
    exit_code: 34,
  });
});

import assert from "node:assert/strict";
import test from "node:test";
import {
  ASSET_EVENT_COUNTS,
  ERROR_REPORTS_OPTION,
  assetFailureTracker,
  deviceId,
  ignoredError,
  isChatLine,
  observeConfig,
  parseDsn,
  reportingAllowed,
  scrubBreadcrumb,
  scrubEvent,
  scrubText,
  scrubUrl,
  sessionBudget,
  socketTracker,
  logRingBuffer,
  validateDiagRequest,
} from "../src/policy.js";

const DSN = "https://abc123@o1.ingest.example.test/42";

function memoryStorage(entries = {}) {
  const map = new Map(Object.entries(entries));
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    map,
  };
}

test("parseDsn accepts a project DSN and gives its canonical form", () => {
  // Arrange
  const dsn = "https://abc123@o1.ingest.example.test/42/";

  // Act
  const parsed = parseDsn(dsn);

  // Assert
  assert.deepEqual(parsed, {
    protocol: "https",
    publicKey: "abc123",
    host: "o1.ingest.example.test",
    projectId: "42",
    canonical: DSN,
    envelope: "https://o1.ingest.example.test/api/42/envelope/",
    origin: "https://o1.ingest.example.test",
  });
});

test("parseDsn rejects empty, keyless and non-numeric-project values", () => {
  // Arrange
  const values = ["", "   ", undefined, "https://o1.example.test/42", "https://k@o1.example.test/abc", "ftp://k@h/1"];

  // Act
  const parsed = values.map(parseDsn);

  // Assert
  assert.deepEqual(parsed, values.map(() => null));
});

test("an empty DSN disables reporting entirely", () => {
  // Arrange
  const page = { dsn: "", environment: "production" };

  // Act
  const config = observeConfig(page);

  // Assert
  assert.equal(config, null);
});

test("a DSN gives the page configuration, no tunnel", () => {
  // Arrange
  const page = { dsn: DSN, environment: "", release: "xlqy@0.8.7+abc1234" };

  // Act
  const config = observeConfig(page);

  // Assert
  assert.deepEqual(config, { dsn: DSN, environment: "production", release: "xlqy@0.8.7+abc1234" });
});

test("reporting is allowed by default", () => {
  // Arrange
  const storage = memoryStorage();

  // Act
  const allowed = reportingAllowed(storage);

  // Assert
  assert.equal(allowed, true);
});

test("the 系统设置 option line opt.25=0 turns reporting off", () => {
  // Arrange
  const storage = memoryStorage({ "xlqy.options": `opt.3=1\nopt.${ERROR_REPORTS_OPTION}=0\nscreen_mode=windowed\n` });

  // Act
  const allowed = reportingAllowed(storage);

  // Assert
  assert.equal(allowed, false);
});

test("the companion opt-out key turns reporting off", () => {
  // Arrange
  const storage = memoryStorage({ "xlqy.error-reports": "0" });

  // Act
  const allowed = reportingAllowed(storage);

  // Assert
  assert.equal(allowed, false);
});

test("blocked storage still allows reporting (the default)", () => {
  // Arrange
  const storage = {
    getItem() {
      throw new Error("SecurityError");
    },
  };

  // Act
  const allowed = reportingAllowed(storage);

  // Assert
  assert.equal(allowed, true);
});

test("deviceId is random, hex and remembered", () => {
  // Arrange
  const storage = memoryStorage();
  const bytes = (count) => Uint8Array.from({ length: count }, (_, index) => index * 7);

  // Act
  const first = deviceId(storage, bytes);
  const second = deviceId(storage, () => new Uint8Array(16));

  // Assert
  assert.match(first, /^[0-9a-f]{32}$/);
  assert.equal(second, first);
});

test("scrubUrl removes user info, query string and fragment", () => {
  // Arrange
  const url = "https://user:pw@play.example.com/index.html?account=a&password=p&char=小明#x";

  // Act
  const clean = scrubUrl(url);

  // Assert
  assert.equal(clean, "https://play.example.com/index.html");
});

test("scrubText removes URL queries, secret pairs and IPv4 addresses", () => {
  // Arrange
  const text =
    "load http://xlqy.local/xlqy-bevy-native/index.html?account=bob&password=hunter2 failed; " +
    'token=abc.def resume_token: "zzz" password=hunter2 from 203.0.113.9';

  // Act
  const clean = scrubText(text);

  // Assert
  assert.ok(!clean.includes("hunter2"), clean);
  assert.ok(!clean.includes("bob"), clean);
  assert.ok(!clean.includes("abc.def"), clean);
  assert.ok(!clean.includes("zzz"), clean);
  assert.ok(!clean.includes("203.0.113.9"), clean);
  assert.ok(clean.includes("http://xlqy.local/xlqy-bevy-native/index.html failed"), clean);
});

test("scrubText removes user names from home-directory paths in log lines", () => {
  // Arrange
  const lines = ["INFO /Users/alice/.cargo/registry/src/x.rs:10", "at /home/bob/build/a.rs", "C:\\Users\\carol\\AppData\\x"];

  // Act
  const clean = lines.map(scrubText);

  // Assert
  assert.deepEqual(clean, ["INFO /Users/~/.cargo/registry/src/x.rs:10", "at /home/~/build/a.rs", "C:\\Users\\~\\AppData\\x"]);
});

test("chat console lines are recognised", () => {
  // Arrange
  const lines = ["[chat] 你好", "[whisper:bob] hi", "[map] loaded", "[fbs] world"];

  // Act
  const chat = lines.map(isChatLine);

  // Assert
  assert.deepEqual(chat, [true, true, false, false]);
});

test("scrubBreadcrumb drops chat lines and scrubs log text", () => {
  // Arrange
  const chat = { category: "console", message: "[chat] meet at 3", data: { arguments: ["[chat] meet at 3"] } };
  const log = { category: "console", message: "connect wss://g.example.com/ws?token=t0k", data: { url: "https://x.test/a?password=p" } };

  // Act
  const dropped = scrubBreadcrumb(chat);
  const kept = scrubBreadcrumb(log);

  // Assert
  assert.equal(dropped, null);
  assert.equal(kept.message, "connect wss://g.example.com/ws");
  assert.equal(kept.data.url, "https://x.test/a");
});

test("scrubEvent strips IP, cookies, query, secrets and chat, keeps the anonymous identity", () => {
  // Arrange
  const event = {
    message: "login failed password=hunter2",
    user: { ip_address: "198.51.100.7", username: "bob", email: "b@example.com" },
    request: {
      url: "https://play.example.com/?account=bob&password=hunter2",
      query_string: "account=bob&password=hunter2",
      cookies: { session: "s" },
      headers: { "User-Agent": "UA/1", Cookie: "session=s", Referer: "https://x/?char=c" },
    },
    extra: { token: "t0k3n-value", chat: "secret words", stage: "download" },
    exception: { values: [{ type: "Error", value: "fetch https://a.test/x?password=hunter2", stacktrace: { frames: [{ filename: "https://p.test/i.html?account=bob", vars: { password: "x" } }] } }] },
    breadcrumbs: [{ message: "[chat] hi" }, { message: "[map] ok" }],
    server_name: "host",
  };

  // Act
  const clean = scrubEvent(event, { device: "d".repeat(32) });

  // Assert
  const text = JSON.stringify(clean);
  for (const secret of ["hunter2", "bob", "198.51.100.7", "b@example.com", "session=s", "t0k3n-value", "secret words", "host"]) {
    assert.ok(!text.includes(secret), `${secret} leaked: ${text}`);
  }
  assert.deepEqual(clean.user, { id: "d".repeat(32) });
  assert.equal(clean.tags, undefined);
  assert.deepEqual(clean.request, { url: "https://play.example.com/", headers: { "User-Agent": "UA/1" } });
  assert.equal(clean.extra.stage, "download");
  assert.deepEqual(clean.breadcrumbs, [{ message: "[map] ok" }]);
});

test("the session budget stops after its limit", () => {
  // Arrange
  const budget = sessionBudget(2);

  // Act
  const results = [budget(), budget(), budget()];

  // Assert
  assert.deepEqual(results, [true, true, false]);
});

test("asset failures report the first URL and the threshold counts only", () => {
  // Arrange
  const tracker = assetFailureTracker();
  const due = [];

  // Act
  for (let index = 1; index <= 100; index += 1) {
    if (tracker.record(`https://a.test/assets/packs/p${index}.bin?x=1`)) due.push(tracker.state.count);
  }

  // Assert
  assert.deepEqual(due, ASSET_EVENT_COUNTS.filter((count) => count <= 100));
  assert.equal(tracker.state.firstUrl, "https://a.test/assets/packs/p1.bin");
});

test("a reconnect failing past the window reports once per outage", () => {
  // Arrange
  let clock = 0;
  const tracker = socketTracker(() => clock, 1000);

  // Act
  const early = tracker.closed(1006);
  clock = 500;
  const stillEarly = tracker.closed(1006);
  clock = 1500;
  const due = tracker.check();
  const again = tracker.closed(1006);
  tracker.opened();
  clock = 1600;
  const nextOutage = tracker.closed(1001);

  // Assert
  assert.equal(early, null);
  assert.equal(stillEarly, null);
  assert.deepEqual(due, { failingMs: 1500, closes: 2, lastCode: 1006 });
  assert.equal(again, null);
  assert.equal(nextOutage, null);
});

test("a clean close (logout) starts no outage", () => {
  // Arrange
  let clock = 0;
  const tracker = socketTracker(() => clock, 1000);

  // Act
  tracker.closed(1000, true);
  clock = 10_000;
  const due = tracker.check();

  // Assert
  assert.equal(due, null);
  assert.equal(tracker.state.outageSince, null);
});

test("winit's control-flow exception is not an error", () => {
  // Arrange
  const error = new Error("Using exceptions for control flow, don't mind me. This isn't actually an error!");

  // Act
  const ignored = ignoredError(error);

  // Assert
  assert.equal(ignored, true);
});

test("logRingBuffer drops chat lines, scrubs secrets/IPs/paths, and enforces bounds", () => {
  const buf = logRingBuffer({ maxLines: 3, maxBytes: 400 });
  assert.equal(buf.push("info", "[chat] 悄悄话: 别发出去", 1_700_000_000_000), false);
  assert.equal(buf.push("info", "[render] path=source-gamma ip=203.0.113.5", 1_700_000_001_000), true);
  assert.equal(buf.push("warn", "token=secret123 path=/Users/alice/xlqy.log", 1_700_000_002_000), true);
  assert.equal(buf.push("error", "line3", 1_700_000_003_000), true);
  assert.equal(buf.push("error", "line4", 1_700_000_004_000), true);

  assert.equal(buf.size(), 3);
  const dumped = buf.dump();
  assert.doesNotMatch(dumped, /悄悄话/);
  assert.doesNotMatch(dumped, /secret123/);
  assert.doesNotMatch(dumped, /203\.0\.113\.5/);
  assert.doesNotMatch(dumped, /\/Users\/alice/);
  assert.match(dumped, /token=\[redacted\]/);
  assert.match(dumped, /\/Users\/~/);
  assert.match(dumped, /line4/);
});

test("validateDiagRequest rejects expired, insecure, or malformed requests", () => {
  const now = 1_700_000_000_000;
  assert.equal(validateDiagRequest(null, now).ok, false);
  assert.equal(
    validateDiagRequest({ requestId: "diag-1", token: "abc", uploadUrl: "http://evil.example.com/u", expiresUnixMs: now + 60_000 }, now).reason,
    "insecure_url",
  );
  assert.equal(
    validateDiagRequest({ requestId: "diag-1", token: "abc", uploadUrl: "https://diag.example.com/v1/diag-log", expiresUnixMs: now - 1 }, now).reason,
    "expired",
  );
  const ok = validateDiagRequest(
    { requestId: "diag-1", token: "tok", uploadUrl: "https://diag.example.com/v1/diag-log", expiresUnixMs: now + 60_000, maxBytes: 5_000_000 },
    now,
  );
  assert.equal(ok.ok, true);
  assert.equal(ok.maxBytes, 1024 * 1024);
});

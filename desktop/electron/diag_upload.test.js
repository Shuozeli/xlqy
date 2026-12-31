"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");
const zlib = require("node:zlib");
const { collectDiagnosticLogs, uploadDiagnosticLog } = require("./diag_upload");

function withTempDir(fn) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-diag-upload-"));
  try {
    return fn(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test("uploadDiagnosticLog silently skips when error reporting is disabled", async () => {
  let called = 0;
  const res = await uploadDiagnosticLog({
    request: {
      request_id: "diag-1",
      upload_url: "https://diag.example.com/v1/diag-log",
      token: "tok",
      expires_unix_ms: 1_700_000_600_000,
      max_bytes: 512 * 1024,
    },
    enabled: false,
    logDir: "/nonexistent",
    now: () => 1_700_000_000_000,
    post: async () => {
      called += 1;
      return true;
    },
  });
  assert.deepEqual(res, { uploaded: false, reason: "opted_out" });
  assert.equal(called, 0);
});

test("uploadDiagnosticLog scrubs secrets/chat/IPs/home paths, gzips, and posts headers", async () => {
  await withTempDir(async (dir) => {
    fs.writeFileSync(
      path.join(dir, "xlqy.log"),
      [
        "2026-12-31T00:00:00Z [shell] boot ip=203.0.113.9 path=/Users/player1/xlqy",
        "2026-12-31T00:00:01Z [page:info] [chat] 密语: 千万别上传",
        "2026-12-31T00:00:02Z [page:warn] token=topsecret999 ws=wss://game.example.com/ws?resume_token=abc",
      ].join("\n"),
    );
    const launcherFile = path.join(dir, "launcher.log");
    fs.writeFileSync(launcherFile, "2026-12-31T00:00:00Z [launcher] version 3.0.8\n");

    const posted = [];
    const res = await uploadDiagnosticLog({
      request: {
        request_id: "diag-42",
        upload_url: "https://diag.example.com/v1/diag-log",
        token: "single-use-secret",
        expires_unix_ms: 1_700_000_600_000,
        max_bytes: 256 * 1024,
        include: "game,launcher",
      },
      enabled: true,
      logDir: dir,
      logName: "xlqy.log",
      launcherLogPath: launcherFile,
      meta: { version: "3.0.8", platform: "win32" },
      now: () => 1_700_000_000_000,
      post: async (url, body, headers) => {
        posted.push({ url, body, headers });
        return true;
      },
    });

    assert.equal(res.uploaded, true);
    assert.equal(res.gzip, true);
    assert.equal(posted.length, 1);
    assert.equal(posted[0].url, "https://diag.example.com/v1/diag-log");
    assert.equal(posted[0].headers["X-Diag-Request-Id"], "diag-42");
    assert.equal(posted[0].headers["X-Diag-Token"], "single-use-secret");
    assert.equal(posted[0].headers["Content-Encoding"], "gzip");

    const inflated = zlib.gunzipSync(posted[0].body).toString("utf8");
    assert.doesNotMatch(inflated, /千万别上传/);
    assert.doesNotMatch(inflated, /topsecret999/);
    assert.doesNotMatch(inflated, /203\.0\.113\.9/);
    assert.doesNotMatch(inflated, /\/Users\/player1/);
    assert.match(inflated, /token=\[redacted\]/);
    assert.match(inflated, /\/Users\/~/);
    assert.match(inflated, /=== launcher\.log ===/);
  });
});

test("uploadDiagnosticLog rejects expired requests and enforces max_bytes cap", async () => {
  await withTempDir(async (dir) => {
    const bigLines = Array.from({ length: 4000 }, (_, i) => `2026-12-31T00:00:00Z [shell] event-${i}-${(i * 7919) % 99991}`).join("\n");
    fs.writeFileSync(path.join(dir, "xlqy.log"), bigLines);

    const expired = await uploadDiagnosticLog({
      request: {
        request_id: "diag-exp",
        upload_url: "https://diag.example.com/v1/diag-log",
        token: "tok",
        expires_unix_ms: 1_699_999_000_000,
        max_bytes: 4096,
      },
      enabled: true,
      logDir: dir,
      now: () => 1_700_000_000_000,
      post: async () => true,
    });
    assert.deepEqual(expired, { uploaded: false, reason: "expired" });

    let uploadedSize = 0;
    const capped = await uploadDiagnosticLog({
      request: {
        request_id: "diag-cap",
        upload_url: "https://diag.example.com/v1/diag-log",
        token: "tok",
        expires_unix_ms: 1_700_000_600_000,
        max_bytes: 2048,
      },
      enabled: true,
      logDir: dir,
      now: () => 1_700_000_000_000,
      post: async (_url, body) => {
        uploadedSize = body.byteLength;
        return true;
      },
    });
    assert.equal(capped.uploaded, true);
    assert.ok(uploadedSize > 0 && uploadedSize <= 2048);
  });
});

test("collectDiagnosticLogs tolerates missing files gracefully", () => {
  const out = collectDiagnosticLogs({ logDir: "/nonexistent-xlqy-dir", launcherLogPath: "/nonexistent-launcher.log" });
  assert.match(out, /^# xlqy diag-log client=desktop/);
});

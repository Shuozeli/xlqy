"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { brokenClientFile } = require("./client_files");

const PAGE = `<script type="module">import init from '/xlqy-bevy-native/xlqy-bevy-0a1b.js';
init({ module_or_path: '/xlqy-bevy-native/xlqy-bevy-0a1b_bg.wasm' });</script>`;

/** A folder with `files` (name to text). */
function folder(t, files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "xlqy-client-files-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  for (const [name, text] of Object.entries(files)) fs.writeFileSync(path.join(dir, name), text);
  return dir;
}

test("a whole game page has nothing broken", (t) => {
  // Arrange
  const dir = folder(t, { "index.html": PAGE, "xlqy-bevy-0a1b.js": "x", "xlqy-bevy-0a1b_bg.wasm": "x" });

  // Act
  const broken = brokenClientFile(dir, fs);

  // Assert
  assert.equal(broken, null);
});

test("a missing or empty file is named", (t) => {
  // Arrange
  const whole = { "index.html": PAGE, "xlqy-bevy-0a1b.js": "x", "xlqy-bevy-0a1b_bg.wasm": "x" };
  const { "index.html": _page, ...noPage } = whole;
  const { "xlqy-bevy-0a1b.js": _glue, ...noGlue } = whole;
  const dirs = [noPage, { ...whole, "index.html": "" }, noGlue, { ...whole, "xlqy-bevy-0a1b_bg.wasm": "" }].map((files) =>
    folder(t, files),
  );

  // Act
  const broken = dirs.map((dir) => path.basename(brokenClientFile(dir, fs)));

  // Assert
  assert.deepEqual(broken, ["index.html", "index.html", "xlqy-bevy-0a1b.js", "xlqy-bevy-0a1b_bg.wasm"]);
});

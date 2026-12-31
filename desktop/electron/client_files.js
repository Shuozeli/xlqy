// Looks whether the game page can load at all, before its window opens.
//
// A page that is missing or empty gives a black window without a word: the
// loading bar and its messages are part of the page.
"use strict";

const path = require("node:path");

const PAGE = "index.html";
/** The program parts that the page names (Trunk puts a hash in each name). */
const PARTS = /xlqy-bevy[\w-]*\.(?:js|wasm)/g;

/** The first file of the game page in `dir` that is missing or empty, or null. */
function brokenClientFile(dir, fs) {
  const page = path.join(dir, PAGE);
  let html;
  try {
    html = fs.readFileSync(page, "utf8");
  } catch {
    return page;
  }
  const names = [...new Set(html.match(PARTS) || [])];
  if (names.length === 0) return page;
  return names.map((name) => path.join(dir, name)).find((file) => !hasBytes(file, fs)) || null;
}

function hasBytes(file, fs) {
  try {
    const stat = fs.statSync(file);
    return stat.isFile() && stat.size > 0;
  } catch {
    return false;
  }
}

module.exports = { brokenClientFile };

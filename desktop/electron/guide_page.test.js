"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { ACCOUNT_PAGE, GUIDE_BASE, guideOpener, isGuidePage, isWebsitePage } = require("./guide_page");

const TABLE = path.join(__dirname, "../../client/crates/core/src/guide_links");

function opener() {
  const opened = [];
  const handler = guideOpener({ openExternal: async (url) => opened.push(url), log: () => {} });
  return { opened, handler };
}

test("every row of the game's table may open", () => {
  // Arrange
  const rows = fs.readFileSync(path.join(TABLE, "links.tsv"), "utf8").split("\n").filter((line) => line && !line.startsWith("#"));
  const urls = rows.map((line) => {
    const [, page, anchor] = line.split("\t");
    return `${GUIDE_BASE}${page}/${anchor ? `#${encodeURIComponent(anchor)}` : ""}`;
  });

  // Act
  const refused = urls.filter((url) => !isGuidePage(url));

  // Assert
  assert.ok(rows.length > 20);
  assert.deepEqual(refused, []);
});

test("the game makes its addresses below the same place", () => {
  // Act
  const source = fs.readFileSync(path.join(TABLE, "mod.rs"), "utf8");

  // Assert
  assert.ok(source.includes(`GUIDE_BASE: &str = "${GUIDE_BASE}"`));
  assert.ok(source.includes(`ACCOUNT_PAGE: &str = "${ACCOUNT_PAGE}"`));
});

test("every other address is refused", () => {
  // Arrange
  const others = [
    "https://example.com/guide/alchemy/",
    "http://xlqy.koevol.com/guide/alchemy/",
    "https://xlqy.koevol.com.example.com/guide/alchemy/",
    "https://xlqy.koevol.com@example.com/guide/alchemy/",
    "https://xlqy.koevol.com/account",
    "https://xlqy.koevol.com/account/?next=https://example.com",
    "https://xlqy.koevol.com/account/#a",
    "http://xlqy.koevol.com/account/",
    "https://xlqy.koevol.com/gift/",
    "https://xlqy.koevol.com/guide/../account/",
    "https://xlqy.koevol.com/guide/alchemy/?next=https://example.com",
    "https://xlqy.koevol.com/guide//example.com",
    "https://xlqy.koevol.com/guide/alchemy/#a\nb",
    "file:///etc/hosts",
    "javascript:alert(1)",
    "",
    undefined,
  ];

  // Act
  const allowed = others.filter(isWebsitePage);

  // Assert
  assert.deepEqual(allowed, []);
});

test("our pages go to the browser and never into a second game window", () => {
  // Arrange
  const { opened, handler } = opener();

  // Act
  const guide = handler({ url: `${GUIDE_BASE}alchemy/#%E9%85%8D%E6%96%B9` });
  const account = handler({ url: ACCOUNT_PAGE });
  const other = handler({ url: "https://example.com/" });

  // Assert
  assert.deepEqual(opened, [`${GUIDE_BASE}alchemy/#%E9%85%8D%E6%96%B9`, ACCOUNT_PAGE]);
  assert.deepEqual([guide, account, other], Array(3).fill({ action: "deny" }));
});

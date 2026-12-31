// 教程 links and 官网注册. A page of the website's guide and its registration
// page may open in the system's browser; every other address the page asks for is refused, whoever made it
// up. The addresses are made in client/crates/core/src/guide_links/.
"use strict";

const GUIDE_BASE = "https://xlqy.koevol.com/guide/";
const ACCOUNT_PAGE = "https://xlqy.koevol.com/account/";
// <page>/ and at most one percent-encoded heading. No query, no dots.
const PLACE = /^(?:[a-z-]+\/)?(?:#[A-Za-z0-9_%-]+)?$/;

/** Whether `url` is a page of our guide. */
function isGuidePage(url) {
  return typeof url === "string" && url.startsWith(GUIDE_BASE) && PLACE.test(url.slice(GUIDE_BASE.length));
}

/** Whether the game may open `url`: a guide page, or exactly the registration page. */
function isWebsitePage(url) {
  return url === ACCOUNT_PAGE || isGuidePage(url);
}

/**
 * The window-open handler of the game window: never a second window of the
 * game, and only our own pages go on to the system's browser.
 */
function guideOpener({ openExternal, log }) {
  return ({ url }) => {
    if (isWebsitePage(url)) {
      log(`[shell] website page: ${url}`);
      openExternal(url).catch((error) => log(`[shell] website page did not open: ${error}`));
    }
    return { action: "deny" };
  };
}

module.exports = { ACCOUNT_PAGE, GUIDE_BASE, guideOpener, isGuidePage, isWebsitePage };

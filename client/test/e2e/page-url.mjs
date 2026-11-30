// Shared page-URL rules of the browser harnesses.

// Static `assets/` origin of the page under test. The game server serves no art
// (db643371b), so browser harnesses take the asset origin from
// XLQY_STATIC_ASSET_BASE (set by the Rust E2E support module,
// tests/support/browser_env.rs) and use `fallback` only when it is unset.
export function staticAssetBase(fallback) {
  return (process.env.XLQY_STATIC_ASSET_BASE || fallback).replace(/\/$/, '');
}

// Add `locale=zh` to a game URL that does not choose a language. Since
// 1c898639f the client follows the browser language (en-US in the dedicated
// Chrome profile), and these scenarios assert Chinese source text. Same rule as
// gameplay_browser.driver.pin_locale.
export function pinLocale(value, locale = 'zh') {
  const url = new URL(String(value));
  if (!url.searchParams.has('locale')) url.searchParams.set('locale', locale);
  return url.toString();
}

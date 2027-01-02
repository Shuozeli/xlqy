// Writes test-artifacts/snapshot/index.html: a contents list, then baseline |
// actual | diff for every sheet, grouped (art sheets, fine art sheets, UI screens).

import { writeFileSync } from 'node:fs';

const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

function img(src, label) {
  return src
    ? `<div class="col"><h3>${label}</h3><a href="${esc(src)}"><img src="${esc(src)}" alt="${esc(label)}"></a></div>`
    : `<div class="col"><h3>${label}</h3><p class="none">none</p></div>`;
}

function row(r) {
  const detail = r.reason;
  const hasBase = r.reason !== 'no baseline (run snapshot:update)';
  return `<section id="${esc(r.name)}" class="${r.status.toLowerCase()}">
  <h2><span class="badge">${r.status}</span> ${esc(r.name)} <small>${esc(detail)}</small></h2>
  <div class="row">
    ${img(hasBase ? `${r.name}.baseline.png` : null, 'baseline')}
    ${img(`${r.name}.actual.png`, 'actual')}
    ${img(r.diff ? `${r.name}.diff.png` : null, 'diff')}
  </div>
</section>`;
}

const GROUPS = [
  ['UI screens (review/screens.html, 390x844)', (n) => n.startsWith('ui-')],
  ['Fine art (review/gallery.html)', (n) => n.startsWith('fine-')],
  ['Art (review/gallery.html)', () => true],
];

function groupOf(name) {
  return GROUPS.findIndex(([, test]) => test(name));
}

function contents(results) {
  return GROUPS.map(([title], g) => {
    const items = results.filter((r) => groupOf(r.name) === g);
    if (!items.length) return '';
    const links = items.map((r) => `<a class="${r.status.toLowerCase()}" href="#${esc(r.name)}">${esc(r.name)}</a>`).join(' ');
    return `<p class="toc"><b>${esc(title)}</b> (${items.length}): ${links}</p>`;
  }).join('\n');
}

function sections(results) {
  return GROUPS.map(([title], g) => {
    const items = results.filter((r) => groupOf(r.name) === g);
    return items.length ? `<h2 class="group">${esc(title)}</h2>\n${items.map(row).join('\n')}` : '';
  }).join('\n');
}

export function writeReport(file, results, { selftest, maxRatio, maxCell }) {
  const failed = results.filter((r) => r.status === 'FAIL').length;
  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Snapshot Review</title>
<style>
  :root { color-scheme: dark; }
  body { margin: 0; padding: 16px; background: #12161b; color: #d8dee6; font: 14px system-ui, sans-serif; }
  section { margin: 0 0 28px; padding: 12px; border: 1px solid #2a3139; border-radius: 6px; }
  section.fail { border-color: #c0453a; }
  h2 { margin: 0 0 10px; font-size: 16px; }
  h2 small { color: #8b96a3; font-weight: 400; margin-left: 8px; }
  h3 { margin: 0 0 4px; font-size: 12px; color: #8b96a3; text-transform: uppercase; }
  .badge { padding: 1px 6px; border-radius: 4px; background: #2f7d4a; font-size: 12px; }
  .fail .badge { background: #c0453a; }
  .row { display: flex; gap: 12px; overflow-x: auto; }
  .col img { display: block; max-width: 520px; height: auto; image-rendering: pixelated; background: #000; }
  .none { color: #5d6773; }
  .toc { line-height: 1.8; }
  .toc a { color: #8fd1a8; margin-right: 6px; }
  .toc a.fail { color: #ff7a6b; font-weight: 700; }
  h2.group { margin: 28px 0 12px; font-size: 18px; color: #e3c27a; }
</style>
</head>
<body>
<h1>Snapshot review (art + UI)</h1>
<p>${results.length - failed}/${results.length} sheets passed (limits: ${(maxRatio * 100).toFixed(1)}% of a sheet's pixels, ${(maxCell * 100).toFixed(0)}% of any one cell).${
    selftest ? ' <strong>Self-test run (SNAPSHOT_SELFTEST=1): a FAIL is expected.</strong>' : ''
  } Click an image for full size.</p>
${contents(results)}
${sections(results)}
</body>
</html>
`;
  writeFileSync(file, html);
}

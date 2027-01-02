// The review page: per scenario its GIF, checks and captioned step shots.
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

export function report(results) {
  const sections = results.map((r) => {
    const passed = r.checks.filter((c) => c.ok).length;
    const checks = r.checks.map((c) => `<li class="${c.ok ? 'ok' : 'bad'}">${c.ok ? '✓' : '✗'} ${esc(c.name)}${c.detail ? ` <code>${esc(c.detail)}</code>` : ''}</li>`).join('');
    const steps = r.steps.map((s) => `<figure><img loading="lazy" src="${r.name}/${s.file}" alt=""><figcaption><b>${s.at}s</b> ${esc(s.caption)}<small>${esc([s.state.map, s.state.level ? `${s.state.level}级` : '', s.state.hp, (s.state.tasks || []).join(' ')].filter(Boolean).join(' · '))}</small></figcaption></figure>`).join('');
    return `<section><h2>${esc(r.title)} <span class="${passed === r.checks.length && !r.crash ? 'ok' : 'bad'}">${passed}/${r.checks.length}</span>${r.at ? ` <small style="font-weight:normal;opacity:.6">${esc(r.at.slice(0, 16).replace('T', ' '))} UTC</small>` : ''}</h2>
      ${r.crash ? `<pre class="bad">${esc(r.crash)}</pre>` : ''}
      <div class="top">${r.gif ? `<img class="gif" src="${r.name}/${r.gif}" alt="${esc(r.title)} 录像">` : ''}<ul>${checks}</ul></div>
      ${r.video ? `<p><a href="${r.name}/${r.video}">完整录像 (webm)</a></p>` : ''}
      <div class="steps">${steps}</div></section>`;
  });
  return `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>手机版录像回顾</title><style>
:root{--bg:#f6f4ee;--fg:#1d1d1b;--card:#fff;--ok:#1f7a4d;--bad:#b3261e;--line:#ddd6c8}
@media (prefers-color-scheme:dark){:root:not([data-theme=light]){--bg:#111416;--fg:#ece6d6;--card:#1a1f23;--ok:#5fd3b0;--bad:#ff8a7a;--line:#2b3238}}
body{margin:0;padding:16px;background:var(--bg);color:var(--fg);font:14px/1.5 system-ui,"PingFang SC",sans-serif}
h1{font-size:20px}section{background:var(--card);border:1px solid var(--line);border-radius:12px;padding:12px 14px;margin:0 0 16px}
h2{font-size:16px;margin:0 0 8px}.ok{color:var(--ok)}.bad{color:var(--bad)}code{font-size:11px;opacity:.75;word-break:break-all}
.top{display:flex;gap:16px;flex-wrap:wrap;align-items:flex-start}.gif{width:270px;max-width:100%;border-radius:8px;border:1px solid var(--line)}
ul{margin:0;padding-left:18px;flex:1;min-width:240px}.steps{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:10px;margin-top:10px}
figure{margin:0}figure img{width:100%;border-radius:6px;border:1px solid var(--line)}figcaption{font-size:12px}figcaption small{display:block;opacity:.7}
pre{white-space:pre-wrap;font-size:11px}</style></head><body><h1>仙侣奇缘 手机版 · 录像回顾</h1>
<p>每个场景都在真服上通过手机界面自动游玩录制（不加载任何原版美术资源）。</p>${sections.join('')}</body></html>`;
}

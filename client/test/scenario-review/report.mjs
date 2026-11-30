import { writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';

const escapeHtml = (value) => String(value)
  .replaceAll('&', '&amp;').replaceAll('<', '&lt;')
  .replaceAll('>', '&gt;').replaceAll('"', '&quot;');

export async function writeReport(outputRoot, results) {
  const reportTitle = process.env.XLQY_REPORT_TITLE ?? 'XLQY Console Command 场景 E2E';
  const publicBasePath = (process.env.XLQY_REPORT_BASE_PATH ?? '').replace(/\/$/, '');
  const rootUrl = (path) => publicBasePath ? `${publicBasePath}/${path}` : path;
  const detailUrl = (resultId, path) => publicBasePath
    ? `${publicBasePath}/${resultId}/${path}`
    : path;
  const card = (result) => {
    const representative = result.frames[Math.floor(result.frames.length / 2)] ?? result.frames[0];
    const assertions = result.assertions
      .map((assertion) => `<li class="${assertion.passed ? 'pass' : 'fail'}">${assertion.passed ? '✓' : '✗'} ${escapeHtml(assertion.name)}</li>`)
      .join('');
    const media = result.timeline20ms?.enabled
      ? `<a href="${escapeHtml(rootUrl(`${result.id}/${result.timeline20ms.video}`))}"><img src="${escapeHtml(rootUrl(`${result.id}/${result.timeline20ms.gif}`))}" alt="${escapeHtml(result.title)} ${result.timeline20ms.exactStepMs}ms snapshot recording"></a>`
      : representative
        ? `<a href="${escapeHtml(rootUrl(`${result.id}/index.html`))}"><img src="${escapeHtml(rootUrl(`${result.id}/${representative.file}`))}" alt="${escapeHtml(result.title)}"></a>`
        : '<p class="fail">场景在首张状态截图前失败；请查看失败原因与完整时间轴。</p>';
    return `<article><h3>${escapeHtml(result.title)}</h3>
      <p>${result.frames.length} checkpoints · ${result.timeline20ms?.frameCount ?? 0} recording frames · ${result.commands.length} commands · ${result.passed ? 'PASS' : 'FAIL'}</p>
      ${result.failure ? `<p class="fail">${escapeHtml(result.failure)}</p>` : ''}
      ${media}
      <ul>${assertions}</ul><a href="${escapeHtml(rootUrl(`${result.id}/index.html`))}">查看完整时间轴</a></article>`;
  };
  const grouped = new Map();
  for (const result of results) {
    const arc = result.arc ?? '未分类';
    if (!grouped.has(arc)) grouped.set(arc, []);
    grouped.get(arc).push(result);
  }
  const sections = [...grouped.entries()].map(([arc, arcResults]) =>
    `<section><h2>${escapeHtml(arc)}</h2><main>${arcResults.map(card).join('\n')}</main></section>`)
    .join('\n');
  const passed = results.filter((result) => result.passed).length;
  const frameCount = results.reduce((total, result) => total + result.frames.length, 0);
  const html = `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
  <title>${escapeHtml(reportTitle)}</title><style>body{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}section{margin:28px 0}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px}article{padding:14px;background:#161b22;border:1px solid #30363d;border-radius:10px}h2,h3{margin:0}p{color:#9da7b3}img{width:100%;border-radius:6px;background:#000}.pass{color:#3fb950}.fail{color:#f85149}a{color:#58a6ff}</style><h1>${escapeHtml(reportTitle)}</h1><p><strong class="${passed === results.length ? 'pass' : 'fail'}">${passed}/${results.length} 场景通过</strong> · ${frameCount} 个状态截图 · 所有行为均由 window.xlqy_cmd / window.xlqy_ui 的类型化适配器驱动。</p>${sections}</html>`;
  await writeFile(resolve(outputRoot, 'index.html'), html);
  await writeFile(resolve(outputRoot, 'report.json'), `${JSON.stringify({ generatedAt: new Date().toISOString(), results }, null, 2)}\n`);

  for (const result of results) {
    const rows = result.frames.map((frame) => {
      const state = {
        tasks: frame.tasks,
        taskVariables: frame.taskVariables,
        characterState: frame.characterState,
        inventoryState: frame.inventoryState,
        inventoryWindow: frame.inventory,
        partner: frame.partner,
        uiState: frame.uiState,
        uiText: frame.uiText,
        authoritative: frame.authoritative,
      };
      const partnerImage = frame.partnerFile
        ? `<img src="${escapeHtml(detailUrl(result.id, frame.partnerFile))}" alt="队友 ${escapeHtml(frame.label)}">`
        : '';
      return `<article><h3>${escapeHtml(frame.label)} · ${frame.logicalMs}ms</h3><img src="${escapeHtml(detailUrl(result.id, frame.file))}">${partnerImage}<details><summary>完整状态快照</summary><pre>${escapeHtml(JSON.stringify(state, null, 2))}</pre></details></article>`;
    }).join('\n');
    const recording = result.timeline20ms?.enabled
      ? `<section><h2>${result.timeline20ms.exactStepMs}ms snapshot 录像</h2><p>对话、攻击、施法、受击、死亡与可见任务变化按真实 ${result.timeline20ms.exactStepMs}ms debug-lock 采样；长途寻路在输出中压缩，原始推进步长保存在 advances.ndjson。</p><video controls loop muted width="800" src="${escapeHtml(result.timeline20ms.video)}"></video><p><a href="${escapeHtml(result.timeline20ms.gif)}">打开 GIF</a> · <a href="${escapeHtml(result.timeline20ms.samples)}">打开逐帧 typed 采样</a> · <a href="${escapeHtml(result.timeline20ms.advances)}">打开原始时钟推进</a></p></section>`
      : '';
    const detail = `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><style>body{margin:20px;background:#111;color:#eee;font:14px system-ui}main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:12px}article{border:1px solid #333;padding:8px}img,video{width:100%;max-width:800px}details{margin:10px 0}summary{cursor:pointer;color:#58a6ff}a{color:#58a6ff}</style><h1>${escapeHtml(result.title)}</h1>${recording}<details><summary>命令记录</summary><pre>${escapeHtml(JSON.stringify(result.commands, null, 2))}</pre></details><main>${rows}</main></html>`;
    await writeFile(resolve(outputRoot, result.id, 'index.html'), detail);
  }
}

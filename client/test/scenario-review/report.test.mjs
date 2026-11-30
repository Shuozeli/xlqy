import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

import { writeReport } from './report.mjs';

const result = (id, arc, item) => ({
  id,
  arc,
  title: `${arc}/${id}`,
  commands: [],
  assertions: [{ name: 'item-lifecycle-exact', passed: true }],
  passed: true,
  frames: [{
    file: 'frame.png',
    partnerFile: null,
    label: 'authoritative-state',
    logicalMs: 0,
    tasks: [],
    taskVariables: {},
    characterState: { level: 90 },
    inventoryState: { bag: [{ name: item, quantity: 1 }], equip: [] },
    inventory: null,
    partner: null,
    uiState: null,
    uiText: null,
    authoritative: { typed: true },
  }],
});

test('review groups image cards by arc and keeps authoritative state collapsed', async () => {
  const output = await mkdtemp(join(tmpdir(), 'xlqy-report-'));
  try {
    for (const id of ['autumn', 'taigong']) await mkdir(join(output, id));
    await writeReport(output, [
      result('autumn', '第一章/纵横天下', '慧明方丈的信'),
      result('taigong', '第一章/月落西陲', '百花酒'),
    ]);

    const index = await readFile(join(output, 'index.html'), 'utf8');
    assert.ok(index.indexOf('第一章/纵横天下') < index.indexOf('第一章/月落西陲'));
    assert.equal(index.match(/<section>/g)?.length, 2);
    assert.equal(index.includes('<details>'), false);
    assert.equal(index.includes('<pre>'), false);

    const detail = await readFile(join(output, 'autumn', 'index.html'), 'utf8');
    const detailsStart = detail.indexOf('<details><summary>完整状态快照</summary><pre>');
    const detailsEnd = detail.indexOf('</pre></details>', detailsStart);
    assert.ok(detailsStart >= 0 && detailsEnd > detailsStart);
    assert.match(detail.slice(detailsStart, detailsEnd), /inventoryState/);
    assert.match(detail.slice(detailsStart, detailsEnd), /慧明方丈的信/);
  } finally {
    await rm(output, { recursive: true, force: true });
  }
});

test('review preserves a failure that occurs before the first screenshot', async () => {
  const output = await mkdtemp(join(tmpdir(), 'xlqy-report-zero-frame-'));
  try {
    await mkdir(join(output, 'startup-failure'));
    await writeReport(output, [{
      id: 'startup-failure',
      arc: '启动门槛',
      title: '零帧失败',
      commands: [],
      assertions: [],
      frames: [],
      failure: 'drawable render unavailable',
      passed: false,
      timeline20ms: null,
    }]);

    const index = await readFile(join(output, 'index.html'), 'utf8');
    assert.match(index, /drawable render unavailable/);
    assert.match(index, /场景在首张状态截图前失败/);
    assert.equal(index.includes('undefined'), false);
    await readFile(join(output, 'startup-failure', 'index.html'), 'utf8');
  } finally {
    await rm(output, { recursive: true, force: true });
  }
});

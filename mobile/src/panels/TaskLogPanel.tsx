// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade. Wired into the HUD in M3.
// Landscape task log and task query panel (driven by play.tasks).

import { useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';

export interface TaskLogPanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

export function TaskLogPanel({ driver, snap, onClose }: TaskLogPanelProps) {
  const tasks = snap.view.play?.tasks;
  const [tab, setTab] = useState<'active' | 'query'>('active');
  const [selectedIdx, setSelectedIdx] = useState(0);

  const count = tasks?.titles.length ?? 0;
  const rows = Array.from({ length: count }, (_, i) => ({
    title: tasks!.titles[i] ?? '',
    status: tasks!.statuses[i] ?? '',
    finished: (tasks!.finished[i] ?? 0) === 1,
    category: tasks!.categories[i] ?? '',
    npcs: tasks!.npcs[i] ?? '',
    step: tasks!.steps[i] ?? '',
    desc: tasks!.descriptions[i] ?? '',
    reward: tasks!.rewards[i] ?? '',
    objectives: tasks!.objectives[i] ?? '',
  }));

  const sel = rows[selectedIdx] ?? rows[0] ?? null;

  const queryCount = tasks?.query_tasks.length ?? 0;
  const queryRows = Array.from({ length: queryCount }, (_, i) => ({
    npc: tasks!.query_npcs[i] ?? '',
    task: tasks!.query_tasks[i] ?? '',
    level: tasks!.query_levels[i] ?? 0,
    taken: (tasks!.query_taken[i] ?? 0) === 1,
  }));

  const travelToNpcName = (npcField: string) => {
    const firstNpc = npcField.split(/[、,]/)[0]?.trim();
    if (!firstNpc) return;
    const mapNpcs = snap.view.play?.navigation.map_npcs ?? [];
    const idx = mapNpcs.findIndex((n) => n.name === firstNpc || n.name.includes(firstNpc));
    if (idx >= 0) {
      driver.act((f) => f.travel_to_map_npc(idx, true));
      onClose();
    }
  };

  return (
    <div className="panel-backdrop" data-panel="tasks" data-testid="task-panel" onClick={onClose}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">任务日志</span>
            <span className="tabular" style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>
              已完成 {tasks?.done ?? 0} / {count}
            </span>
          </div>
          <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
            <button type="button" className={`panel-tab ${tab === 'active' ? 'active' : ''}`} onClick={() => setTab('active')}>
              当前任务
            </button>
            <button type="button" className={`panel-tab ${tab === 'query' ? 'active' : ''}`} onClick={() => setTab('query')}>
              可接查询 ({queryCount})
            </button>
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
              ×
            </button>
          </div>
        </div>

        {tab === 'active' ? (
          <div className="panel-body">
            <div className="scroll-col" style={{ width: 210, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
              {rows.length === 0 ? (
                <div style={{ padding: 14, color: 'var(--ink-muted)', fontSize: 12 }}>当前暂无已接任务</div>
              ) : (
                rows.map((r, i) => (
                  <button
                    key={`${r.title}-${i}`}
                    type="button"
                    className={`ti-card ${selectedIdx === i ? 'selected' : ''}`}
                    style={{ padding: '8px 10px', textAlign: 'left', cursor: 'pointer', opacity: r.finished ? 0.6 : 1 }}
                    onClick={() => setSelectedIdx(i)}
                  >
                    <div style={{ fontWeight: 700, fontSize: 12.5, color: 'var(--ink-primary)' }}>{r.title}</div>
                    <div style={{ fontSize: 11, color: r.finished ? '#66a684' : 'var(--accent-sand)', marginTop: 2 }}>
                      {r.status} {r.category ? `· ${r.category}` : ''}
                    </div>
                  </button>
                ))
              )}
            </div>

            <div className="scroll-col ti-card" style={{ flex: 1, padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
              {sel ? (
                <>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                    <span style={{ fontWeight: 700, fontSize: 14 }}>{sel.title}</span>
                    <span style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>{sel.status}</span>
                  </div>
                  {sel.npcs && <div style={{ fontSize: 12, color: 'var(--ink-secondary)' }}>相关 NPC：{sel.npcs}</div>}
                  {sel.objectives && (
                    <div style={{ fontSize: 12, color: '#9ee0b8', whiteSpace: 'pre-line', fontWeight: 600 }}>{sel.objectives}</div>
                  )}
                  {sel.step && <div style={{ fontSize: 12, color: 'var(--ink-primary)' }}>{sel.step}</div>}
                  {sel.desc && <div style={{ fontSize: 11.5, color: 'var(--ink-secondary)', flex: 1 }}>{sel.desc}</div>}
                  {sel.reward && <div style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>奖励：{sel.reward}</div>}
                  <div style={{ display: 'flex', gap: 8, marginTop: 4 }}>
                    {sel.npcs && (
                      <button type="button" className="ti-btn ti-btn-primary" onClick={() => travelToNpcName(sel.npcs)}>
                        前往寻路
                      </button>
                    )}
                    {/* M3: 重置/放弃 needs a facade task reset (v0814 task_reset). */}
                  </div>
                </>
              ) : (
                <div style={{ color: 'var(--ink-muted)', fontSize: 12 }}>点击左侧任务查看详情</div>
              )}
            </div>
          </div>
        ) : (
          <div className="panel-body">
            <div className="scroll-col" style={{ flex: 1, display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 8 }}>
              {queryRows.slice(0, 60).map((q, i) => (
                <div key={`${q.task}-${i}`} className="ti-card" style={{ padding: '8px 10px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 700, fontSize: 12 }}>{q.task}</div>
                    <div style={{ fontSize: 11, color: 'var(--ink-secondary)' }}>
                      {q.npc} · {q.level < 9999 ? `Lv.${q.level}` : ''} {q.taken ? '（已接）' : ''}
                    </div>
                  </div>
                  <button type="button" className="ti-btn" style={{ height: 26, fontSize: 11 }} onClick={() => travelToNpcName(q.npc)}>
                    前往
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

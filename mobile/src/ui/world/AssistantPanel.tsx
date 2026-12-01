// 挂机 (仙侣助手) as a landscape panel: start/stop, the source assistant's
// status and statistics, and its settings (AssistantSettings). The assistant
// itself runs in the shared Rust core; this only forwards the buttons.

import type { GameDriver, Snapshot } from '../../app/driver';
import { AssistantSettings } from './AssistantSettings';

export function AssistantPanel({ driver, snap, onClose }: { driver: GameDriver; snap: Snapshot; onClose: () => void }) {
  const assistant = snap.view.play?.assistant;
  const scene = snap.scene;
  const running = assistant?.running ?? false;
  return (
    <div className="panel-backdrop" data-panel="afk" onClick={onClose}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">仙侣助手 · 挂机</span>
            <span style={{ fontSize: 11.5, color: running ? 'var(--accent-sage)' : 'var(--ink-secondary)' }} data-afk-status>
              {assistant?.status || (running ? '挂机中' : '未开始')}
            </span>
          </div>
          <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
            <button
              type="button"
              className={`ti-btn ${running ? 'ti-btn-coral' : 'ti-btn-primary'}`}
              data-action={running ? 'afk-stop' : 'afk-start'}
              disabled={!assistant?.synchronized}
              onClick={() => driver.act((f) => (running ? f.assistant_stop() : f.assistant_start()))}
            >
              {running ? '停止挂机' : '开始挂机'}
            </button>
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
              ×
            </button>
          </div>
        </div>
        <div className="panel-body">
          {(assistant?.statistics.length ?? 0) > 0 && (
            <div className="scroll-col" style={{ width: 180, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 5 }}>
              {assistant!.statistics.map((row) => (
                <div key={row.label} className="ti-card" style={{ padding: '6px 9px' }}>
                  <div style={{ fontSize: 10, color: 'var(--ink-secondary)' }}>{row.label}</div>
                  <div className="tabular" style={{ fontWeight: 700, fontSize: 12 }}>{row.value}</div>
                </div>
              ))}
            </div>
          )}
          <div className="scroll-col" style={{ flex: 1, minWidth: 0 }}>
            {assistant && scene ? (
              <AssistantSettings driver={driver} config={assistant.config} scene={scene} defaultOpen />
            ) : (
              <p class="meta">正在同步挂机设置…</p>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

import { useEffect } from 'preact/hooks';
import type { PlayView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';
import { Sheet } from './Sheets';

/** 日志: server event log with category filter and pagination. */
export function LogSheet({ driver, play, onClose }: { driver: GameDriver; play: PlayView; onClose: () => void }) {
  const log = play.log;
  useEffect(() => {
    driver.act((f) => f.log_open());
  }, []);
  return (
    <Sheet name="log" title="日志" onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        {log.filters.map((label, i) => (
          <button key={label} class={log.filter === i ? 'chip on' : 'chip'} data-log-filter={i} onClick={() => driver.act((f) => f.log_filter(i))}>
            {label}
          </button>
        ))}
      </div>
      {log.entries.length === 0 && !log.loading && <p class="meta">暂无记录</p>}
      {log.entries.map((entry) => (
        <div key={entry.seq} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
          {entry.icon_id && <span class="slot"><IconCanvas iconKey={`item:${entry.icon_id}`} label={entry.text} /></span>}
          <span style={{ flex: 1 }}>
            <span class="meta">[{entry.category}] {formatTime(entry.at_secs)}</span>
            <span style={{ display: 'block' }}>{entry.text}</span>
          </span>
        </div>
      ))}
      {log.loading && <p class="meta">读取中…</p>}
      {log.has_more && !log.loading && (
        <button class="chip" style={{ marginTop: '8px' }} data-action="log-more" onClick={() => driver.act((f) => f.log_more())}>加载更多</button>
      )}
    </Sheet>
  );
}

function formatTime(secs: number): string {
  if (!secs) return '';
  const d = new Date(secs * 1000);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

import { useEffect } from 'preact/hooks';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { Sheet } from './Sheets';

const CATEGORIES: ReadonlyArray<[number, string]> = [
  [0, '等级'],
  [1, '元神'],
  [3, '好感'],
  [4, '杀手'],
  [5, '帮派'],
  [7, '华中击杀'],
  [8, '装备收集'],
];

/** 排行榜 (TopTen): level, numen, favor, killer, guild, huazhong kills, equip collection. */
export function RankingSheet({
  driver,
  extras,
  onClose,
}: {
  driver: GameDriver;
  extras: ExtrasData;
  onClose: () => void;
}) {
  const r = extras.ranking;
  useEffect(() => {
    if (!r.open) driver.act((f) => f.ranking_open(r.category || 0));
  }, []);
  const close = () => {
    driver.act((f) => f.ranking_close());
    onClose();
  };
  return (
    <Sheet name="ranking" title={r.title || '排行榜'} onClose={close}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        {CATEGORIES.map(([code, label]) => (
          <button
            key={code}
            class={r.category === code ? 'chip on' : 'chip'}
            data-rank-cat={code}
            onClick={() => driver.act((f) => f.ranking_open(code))}
          >
            {label}
          </button>
        ))}
      </div>
      {r.error && <p class="status">{r.error}</p>}
      {r.loading && <p class="meta">读取中…</p>}
      {!r.loading && r.rows.length === 0 && !r.error && <p class="meta">暂无上榜记录</p>}
      {r.rows.length > 0 && (
        <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '12px' }}>
          <thead>
            <tr style={{ color: 'var(--gold)', textAlign: 'left' }}>
              <th style={{ padding: '4px' }}>#</th>
              {r.columns.map((col) => <th key={col} style={{ padding: '4px' }}>{col}</th>)}
            </tr>
          </thead>
          <tbody>
            {r.rows.map((row, i) => (
              <tr key={i} style={{ borderTop: '1px solid rgba(255,255,255,0.08)' }}>
                <td style={{ padding: '4px' }}>{i + 1}</td>
                <td style={{ padding: '4px' }}>{row.c0}</td>
                <td style={{ padding: '4px' }}>{row.c1}</td>
                <td style={{ padding: '4px' }}>{row.c2}</td>
                <td style={{ padding: '4px' }}>{row.c3}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Sheet>
  );
}

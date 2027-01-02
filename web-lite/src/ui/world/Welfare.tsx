import { useEffect, useState } from 'preact/hooks';
import type { PlayView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { Sheet } from './Sheets';

type WelfareTab = 'daily' | 'sign' | 'season' | 'ach' | 'event';

const AMBASSADOR_PAGES: ReadonlyArray<[string, string]> = [
  ['main', '活动总览'],
  ['daily', '每日活动'],
  ['welfare', '福利中心'],
  ['weekly', '每周活动'],
  ['tower', '通天塔'],
  ['calendar', '活动日历'],
];

const CHEST_LABELS = ['未达成', '可领取', '已领取'];

/** 福利: 活跃度/宝箱, 签到, 赛季, 成就, 活动大使快捷入口. */
export function WelfareSheet({ driver, play, onClose }: { driver: GameDriver; play: PlayView; onClose: () => void }) {
  const [tab, setTab] = useState<WelfareTab>('daily');
  const w = play.welfare;
  useEffect(() => {
    if (!w.loaded && !w.pending) driver.act((f) => f.welfare_open());
  }, []);

  return (
    <Sheet name="welfare" title="福利" onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'daily' ? 'chip on' : 'chip'} data-tab="daily" onClick={() => setTab('daily')}>活跃</button>
        <button class={tab === 'sign' ? 'chip on' : 'chip'} data-tab="sign" onClick={() => setTab('sign')}>签到</button>
        <button class={tab === 'season' ? 'chip on' : 'chip'} data-tab="season" onClick={() => setTab('season')}>赛季</button>
        <button class={tab === 'ach' ? 'chip on' : 'chip'} data-tab="ach" onClick={() => setTab('ach')}>成就</button>
        <button class={tab === 'event' ? 'chip on' : 'chip'} data-tab="event" onClick={() => setTab('event')}>活动</button>
      </div>
      {w.message && <p class="meta" data-welfare-message>{w.message}</p>}
      {!w.loaded && w.pending && <p class="meta">读取中…</p>}

      {tab === 'daily' && w.loaded && (
        <>
          <div class="quest">
            <header><b>今日活跃度</b><span>{w.points} / {w.points_cap}</span></header>
            <p class="meta">账号今日名额：{w.account_claimers}/{w.account_claimers_max}{w.account_slot_held ? '（本角色已占）' : ''}</p>
            <p class="meta">本周进度：{w.week_item_gold}/{w.week_item_gold_cap}</p>
            {w.at_level_cap && <p class="meta">满级经验转元神：{w.exp_remainder}/{w.exp_per_numen}</p>}
          </div>
          {Array.from(w.chest_points, (pts, tier) => {
            const st = w.chest_states[tier] ?? 0;
            return (
              <div key={tier} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
                <span style={{ flex: 1 }}>
                  <span class="name">{pts} 活跃宝箱</span>
                  <span class="meta" style={{ display: 'block' }}>{w.chest_contents[tier]}</span>
                </span>
                <button class={st === 1 ? 'chip on' : 'chip'} disabled={w.pending || st !== 1} onClick={() => driver.act((f) => f.welfare_claim_chest(tier))}>
                  {CHEST_LABELS[st] ?? '未达成'}
                </button>
              </div>
            );
          })}
          <p class="meta" style={{ marginTop: '8px' }}><b>周活跃 {w.week_points}</b></p>
          {Array.from(w.weekly_points, (pts, tier) => {
            const st = w.weekly_states[tier] ?? 0;
            return (
              <div key={tier} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
                <span style={{ flex: 1 }}>
                  <span class="name">{pts} 周活跃宝箱</span>
                  <span class="meta" style={{ display: 'block' }}>{w.weekly_contents[tier]}</span>
                </span>
                <button class={st === 1 ? 'chip on' : 'chip'} disabled={w.pending || st !== 1} onClick={() => driver.act((f) => f.welfare_claim_weekly(tier))}>
                  {CHEST_LABELS[st] ?? '未达成'}
                </button>
              </div>
            );
          })}
          <p class="meta" style={{ marginTop: '8px' }}><b>活跃来源</b></p>
          {w.source_labels.map((label, i) => (
            <p key={label} class="meta">{label}：{w.source_points[i]}/{w.source_max[i]}</p>
          ))}
        </>
      )}

      {tab === 'sign' && w.loaded && (
        <>
          <div class="quest">
            <header><b>{w.sign_month} 签到</b><span class="meta">{w.signed_today ? '今日已签' : '待签到'}</span></header>
            <p class="meta">每日奖励：{w.sign_daily_contents}</p>
            <button class="primary" data-action="sign-in" disabled={w.pending || w.signed_today} onClick={() => driver.act((f) => f.welfare_sign_in())}>
              {w.signed_today ? '今日已签到' : '今日签到'}
            </button>
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(7, 1fr)', gap: '4px', marginBottom: '8px', textAlign: 'center', fontSize: '12px' }}>
            {['一', '二', '三', '四', '五', '六', '日'].map((d) => <span key={d} class="meta">{d}</span>)}
            {Array.from({ length: w.first_weekday }, (_, i) => <span key={`pad-${i}`} />)}
            {Array.from({ length: w.month_days }, (_, i) => {
              const day = i + 1;
              const signed = (w.sign_mask & (1 << i)) !== 0;
              const today = day === w.sign_today;
              return (
                <span
                  key={day}
                  class={signed ? 'chip on' : 'chip'}
                  style={{ height: '28px', padding: 0, lineHeight: '26px', borderColor: today ? 'var(--gold)' : undefined }}
                >
                  {day}
                </span>
              );
            })}
          </div>
          {Array.from(w.milestone_days, (days, i) => (
            <p key={days} class="meta">累计 {days} 天：{w.milestone_contents[i]} {w.milestone_reached[i] ? '✓' : ''}</p>
          ))}
        </>
      )}

      {tab === 'season' && w.loaded && (
        <>
          {!w.season_active ? (
            <p class="meta">当前没有进行中的赛季</p>
          ) : (
            <>
              <div class="quest">
                <header><b>{w.season_name}</b><span>Lv.{w.season_level}/{w.season_level_max}</span></header>
                <p class="meta">积分：{w.season_points}（每级 {w.season_points_per_level}）</p>
                <button class="primary" disabled={w.pending} onClick={() => driver.act((f) => f.welfare_claim_season(0))}>一键领取</button>
              </div>
              {Array.from(w.season_level_numbers, (lvl, i) => {
                const st = w.season_level_states[i] ?? 0;
                return (
                  <div key={lvl} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
                    <span style={{ flex: 1 }}>
                      <span class="name">{w.season_level_major[i] ? '★ ' : ''}{lvl}级（{w.season_level_points[i]}分）</span>
                      <span class="meta" style={{ display: 'block' }}>{w.season_level_contents[i]}</span>
                    </span>
                    <button class={st === 1 ? 'chip on' : 'chip'} disabled={w.pending || st !== 1} onClick={() => driver.act((f) => f.welfare_claim_season(lvl))}>
                      {CHEST_LABELS[st] ?? '未达成'}
                    </button>
                  </div>
                );
              })}
            </>
          )}
        </>
      )}

      {tab === 'ach' && w.loaded && (
        <>
          {w.achievement_ids.length === 0 && <p class="meta">暂无成就</p>}
          {w.achievement_ids.map((id, i) => {
            const st = w.achievement_states[i] ?? 0;
            return (
              <div key={id} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
                <span style={{ flex: 1 }}>
                  <span class="name">{w.achievement_names[i]} <span class="meta">[{w.achievement_categories[i]}]</span></span>
                  <span class="meta" style={{ display: 'block' }}>
                    {w.achievement_descriptions[i]} · {w.achievement_progress[i]}/{w.achievement_targets[i]}
                  </span>
                  <span class="meta" style={{ display: 'block' }}>{w.achievement_contents[i]}</span>
                </span>
                <button class={st === 1 ? 'chip on' : 'chip'} disabled={w.pending || st !== 1} onClick={() => driver.act((f) => f.welfare_claim_achievement(id))}>
                  {st === 2 ? '已领' : st === 1 ? '领取' : '进行中'}
                </button>
              </div>
            );
          })}
        </>
      )}

      {tab === 'event' && (
        <div class="choices">
          {AMBASSADOR_PAGES.map(([page, label]) => (
            <button key={page} class="chip" data-ambassador={page} onClick={() => { driver.act((f) => f.welfare_open_ambassador(page)); onClose(); }}>
              {label}
            </button>
          ))}
        </div>
      )}
    </Sheet>
  );
}

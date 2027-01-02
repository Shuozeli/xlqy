import { useEffect, useState } from 'preact/hooks';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { Sheet } from './Sheets';

type V3Tab = 'board' | 'realm' | 'gacha' | 'title' | 'alchemy';

const STATUS_LABELS = ['轻松割草', '黄金推荐', '越级高压', '极度危险'];

/** 仙侣 3.0 中心: 天时看板/战力/土地卷轴, 秘境/通天塔, 天兽令轮盘, 称号, 滤鼎/炼丹. */
export function V3HubSheet({
  driver,
  extras,
  onClose,
}: {
  driver: GameDriver;
  extras: ExtrasData;
  onClose: () => void;
}) {
  const v3 = extras.v3;
  const initial: V3Tab = v3.open_sheet === 2 ? 'gacha' : v3.open_sheet === 1 ? 'realm' : 'board';
  const [tab, setTab] = useState<V3Tab>(initial);

  useEffect(() => {
    if (!v3.loaded) driver.act((f) => f.v3_status());
  }, []);

  return (
    <Sheet name="v3" title="仙侣 3.0" onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'board' ? 'chip on' : 'chip'} data-v3-tab="board" onClick={() => setTab('board')}>看板</button>
        <button class={tab === 'realm' ? 'chip on' : 'chip'} data-v3-tab="realm" onClick={() => setTab('realm')}>秘境/塔</button>
        <button class={tab === 'gacha' ? 'chip on' : 'chip'} data-v3-tab="gacha" onClick={() => setTab('gacha')}>天兽令</button>
        <button class={tab === 'title' ? 'chip on' : 'chip'} data-v3-tab="title" onClick={() => setTab('title')}>称号</button>
        <button class={tab === 'alchemy' ? 'chip on' : 'chip'} data-v3-tab="alchemy" onClick={() => setTab('alchemy')}>滤鼎/炼丹</button>
      </div>
      <div class="choices" style={{ marginBottom: '6px' }}>
        <button class="chip" data-action="v3-refresh" onClick={() => driver.act((f) => f.v3_status())}>刷新</button>
        <button class="chip" data-action="v3-repair" onClick={() => driver.act((f) => f.v3_material_repair('all'))}>材料全修</button>
      </div>
      {v3.message && <p class="meta" data-v3-message>{v3.message}</p>}

      {tab === 'board' && (
        <>
          <div class="quest">
            <header><b>天时灵气看板</b><span class="meta">{v3.sky_period || '未同步'}</span></header>
            {v3.sky_summary && <p class="meta">{v3.sky_summary}</p>}
            {v3.sky_tides.map((t, i) => <p key={i} class="meta">灵潮：{t}</p>)}
          </div>
          <div class="quest">
            <header><b>战力评分</b><span>{Math.round(v3.cp_total)}（{v3.cp_realm || '—'}）</span></header>
            {v3.cp_breakdown && <p class="meta">{v3.cp_breakdown}</p>}
            {v3.cp_advice && <p class="meta">{v3.cp_advice}</p>}
          </div>
          {v3.daily_caps.length > 0 && (
            <div class="quest">
              <header><b>今日上限</b></header>
              {v3.daily_caps.map((c, i) => <p key={i} class="meta">{c}</p>)}
            </div>
          )}
          <p class="meta"><b>推荐挂机地图（土地卷轴）</b></p>
          {v3.map_recs.map((m) => (
            <div key={m.map_name} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
              <span style={{ flex: 1 }}>
                <span class="name">{m.map_name} <span class="meta">{m.tier_label}</span></span>
                <span class="meta" style={{ display: 'block' }}>{STATUS_LABELS[m.status_code] ?? ''} · 推荐战力 {Math.round(m.cp_min)}</span>
              </span>
              {m.scroll_ok && (
                <button class="chip on" onClick={() => driver.act((f) => f.v3_land_scroll(m.map_name))}>传送</button>
              )}
            </div>
          ))}
        </>
      )}

      {tab === 'realm' && (
        <>
          <div class="quest">
            <header><b>通天塔</b><button class="chip on" onClick={() => driver.act((f) => f.v3_tower_challenge())}>挑战</button></header>
            {v3.tower_ranks.length === 0 && <p class="meta">暂无周榜记录</p>}
            {v3.tower_ranks.map((r) => (
              <p key={r.rank} class="meta">#{r.rank} {r.player}（{r.profession}）第{r.floor}层 · {r.time_secs}s {r.reward ? `· ${r.reward}` : ''}</p>
            ))}
          </div>
          <p class="meta"><b>秘境卷轴传送</b></p>
          {v3.realms.length === 0 && <p class="meta">暂无可选秘境</p>}
          {v3.realms.map((r) => (
            <div key={r.id} class="list row" style={{ flexDirection: 'column', gap: '6px' }}>
              <div style={{ display: 'flex', flexDirection: 'row', alignItems: 'center', gap: '8px', width: '100%' }}>
                <span style={{ flex: 1 }}>
                  <span class="name">{r.label}</span>
                  <span class="meta" style={{ display: 'block' }}>
                    {r.map_name} · {r.fee_text}
                    {r.active_remaining_secs > 0 ? ` · 剩余 ${Math.floor(r.active_remaining_secs / 60)}分${r.active_remaining_secs % 60}秒` : ''}
                  </span>
                </span>
                {r.timed_tiers.length === 0 ? (
                  <button class="chip on" disabled={!r.affordable} onClick={() => driver.act((f) => f.v3_secret_realm(r.id))}>进入</button>
                ) : r.active_remaining_secs > 0 ? (
                  <button class="chip on" onClick={() => driver.act((f) => f.v3_secret_realm_timed(r.id, 0))}>免费重进</button>
                ) : null}
              </div>
              {r.timed_tiers.length > 0 && (
                <div class="choices" style={{ flexWrap: 'wrap', gap: '4px' }}>
                  {r.timed_tiers.map((t) => (
                    <button
                      key={t.minutes}
                      class="chip"
                      onClick={() => driver.act((f) => f.v3_secret_realm_timed(r.id, t.minutes))}
                    >
                      {r.active_remaining_secs > 0 ? `续时 ${t.label}` : t.label} ({t.fee_text})
                    </button>
                  ))}
                </div>
              )}
            </div>
          ))}
        </>
      )}

      {tab === 'gacha' && (
        <>
          <div class="quest">
            <header><b>天兽令轮盘</b><span>持有 {Math.round(v3.gacha_tokens)} 枚</span></header>
            <p class="meta">神话保底：{v3.gacha_mythic_pity || '—'} · 稀有保底：{v3.gacha_rare_pity || '—'}</p>
            {v3.gacha_last_reward && <p>上次获得：{v3.gacha_last_reward}</p>}
            <div class="choices">
              <button class="chip on" data-action="gacha-1" onClick={() => driver.act((f) => f.v3_gacha_pull(false))}>抽 1 次</button>
              <button class="primary" data-action="gacha-10" onClick={() => driver.act((f) => f.v3_gacha_pull(true))}>十连抽</button>
            </div>
          </div>
          {v3.gacha_last_batch.map((line, i) => <p key={i} class="meta">{line}</p>)}
        </>
      )}

      {tab === 'title' && (
        <>
          <div class="quest">
            <header>
              <b>已拥有 {v3.title_owned} 个称号</b>
              {v3.equipped_title_id && (
                <button class="chip" onClick={() => driver.act((f) => f.v3_equip_title(''))}>隐藏头顶称号</button>
              )}
            </header>
            <p class="meta">当前：{v3.equipped_title_name || '未佩戴'}</p>
            {v3.title_bonus && <p class="meta">收集加成：{v3.title_bonus}</p>}
          </div>
          {v3.titles.map((t) => (
            <div key={t.id} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
              <span style={{ flex: 1 }}>
                <span class="name">{t.name} <span class="meta">T{t.tier}</span></span>
                <span class="meta" style={{ display: 'block' }}>{t.condition} · {t.bonus}</span>
              </span>
              <button class={t.equipped ? 'chip on' : 'chip'} disabled={!t.owned} onClick={() => driver.act((f) => f.v3_equip_title(t.equipped ? '' : t.id))}>
                {t.equipped ? '佩戴中' : t.owned ? '佩戴' : '未获得'}
              </button>
            </div>
          ))}
        </>
      )}

      {tab === 'alchemy' && (
        <>
          <p class="meta"><b>灵气滤鼎提纯</b></p>
          {v3.filter_recipes.map((r) => (
            <div key={r.id} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '6px' }}>
              <span style={{ flex: 1 }}>
                <span class="name">{r.label}</span>
                <span class="meta" style={{ display: 'block' }}>{r.detail}</span>
              </span>
              <button class="chip" onClick={() => driver.act((f) => f.v3_filter_purify(r.id, 1))}>提纯1次</button>
              <button class="chip on" onClick={() => driver.act((f) => f.v3_filter_purify(r.id, 0))}>全部</button>
            </div>
          ))}
          <p class="meta" style={{ marginTop: '8px' }}><b>炼丹 / 制符 / 修理包</b></p>
          {v3.alchemy_recipes.map((r) => (
            <div key={r.id} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '6px' }}>
              <span style={{ flex: 1 }}>
                <span class="name">{r.label}</span>
                <span class="meta" style={{ display: 'block' }}>{r.detail}</span>
              </span>
              <button class="chip on" onClick={() => driver.act((f) => f.v3_alchemy_craft(r.id, 1))}>炼制</button>
            </div>
          ))}
        </>
      )}
    </Sheet>
  );
}

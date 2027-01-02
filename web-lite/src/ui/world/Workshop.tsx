import { firstEmptyBagSlot } from '../../app/bag';
import { useState } from 'preact/hooks';
import type { SceneView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';
import { Sheet } from './Sheets';

type WorkshopTab = 'recycle' | 'inlay' | 'refine' | 'upgrade' | 'craft';

const RECYCLE_CLASSES = [
  { bit: 0, label: '法器（绿）' },
  { bit: 1, label: '宝器（蓝）' },
  { bit: 2, label: '仙器（紫）' },
  { bit: 3, label: '神器（金）' },
];

/** 工坊: 合成栏 + 装备回收, 宝石镶嵌, 装备洗练, 装备升级 / 神器锻造. */
export function WorkshopSheet({
  driver,
  scene,
  sheet,
  extras,
  onClose,
}: {
  driver: GameDriver;
  scene: SceneView;
  sheet: SheetView;
  extras?: ExtrasData | null;
  onClose: () => void;
}) {
  const initialTab: WorkshopTab = scene.upgrade.open
    ? 'upgrade'
    : scene.refine.open
      ? 'refine'
      : scene.inlay.open
        ? 'inlay'
        : 'recycle';
  const [tab, setTab] = useState<WorkshopTab>(initialTab);
  const recycle = scene.recycle;
  const inlay = scene.inlay;
  const refine = scene.refine;
  const upgrade = scene.upgrade;
  const craftItem = scene.craft[0];
  const freeBag = firstEmptyBagSlot(sheet.bag);

  const closeAll = () => {
    driver.act((f) => {
      if (recycle.open) f.recycle_close();
      if (inlay.open) f.inlay_close();
      if (refine.open) f.refine_close();
      if (upgrade.open) f.upgrade_close();
    });
    onClose();
  };

  return (
    <Sheet name="workshop" title="工坊" onClose={closeAll}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'recycle' ? 'chip on' : 'chip'} data-tab="recycle" onClick={() => { setTab('recycle'); driver.act((f) => f.recycle_open()); }}>回收</button>
        <button class={tab === 'inlay' ? 'chip on' : 'chip'} data-tab="inlay" onClick={() => { setTab('inlay'); driver.act((f) => f.inlay_open()); }}>镶嵌</button>
        <button class={tab === 'refine' ? 'chip on' : 'chip'} data-tab="refine" onClick={() => { setTab('refine'); driver.act((f) => f.refine_open()); }}>洗练</button>
        <button class={tab === 'upgrade' ? 'chip on' : 'chip'} data-tab="upgrade" onClick={() => setTab('upgrade')}>升级/锻造</button>
        <button class={tab === 'craft' ? 'chip on' : 'chip'} data-tab="craft" onClick={() => setTab('craft')}>生活制作</button>
      </div>

      {tab === 'craft' && (
        <div data-workshop="craft">
          <div class="choices" style={{ marginBottom: '8px' }}>
            <button class="chip" onClick={() => driver.act((f) => f.craft_prompt(4))}>炼化确认</button>
            <button class="chip" onClick={() => driver.act((f) => f.craft_prompt(5))}>升华确认</button>
          </div>
          {extras?.craft_status && <p class="meta">{extras.craft_status}</p>}
          {(!extras || extras.craft_recipes.length === 0) && <p class="meta">暂无生活技能配方</p>}
          {extras?.craft_recipes.slice(0, 80).map((r) => (
            <div key={`${r.action}-${r.recipe}`} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
              <span style={{ flex: 1 }}>
                <span class="name">{r.operation}：{r.output_name}×{r.output_qty}</span>
                <span class="meta" style={{ display: 'block' }}>{r.required_skill} Lv.{r.required_level} · {r.ingredients}</span>
              </span>
              <button class="chip on" disabled={!r.available} onClick={() => driver.act((f) => f.craft_run(r.action, r.recipe, 1))}>制作</button>
            </div>
          ))}
        </div>
      )}

      {tab !== 'recycle' && tab !== 'craft' && (
        <div class="quest" data-craft-slot>
          <header>
            <b>合成栏</b>
            {craftItem && (
              <button class="chip" data-action="craft-take" disabled={freeBag===null} onClick={() => freeBag!==null && driver.act((f) => f.move_craft_to_bag(craftItem.slot, freeBag))}>取回背包</button>
            )}
          </header>
          {craftItem ? (
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
              <span class="slot"><IconCanvas iconKey={`item:${craftItem.icon_id || craftItem.name}`} label={craftItem.name} /></span>
              <span>{craftItem.name}</span>
            </div>
          ) : (
            <p class="meta">先从下方背包放入一件装备</p>
          )}
        </div>
      )}

      {tab === 'recycle' && (
        <div data-workshop="recycle">
          {!recycle.open ? (
            <button class="primary" data-action="recycle-open" onClick={() => driver.act((f) => f.recycle_open())}>打开回收预览</button>
          ) : (
            <>
              <div class="choices" style={{ marginBottom: '8px' }}>
                {RECYCLE_CLASSES.map(({ bit, label }) => {
                  const counts = [recycle.count_class1, recycle.count_class2, recycle.count_class3, recycle.count_class4];
                  const on = (recycle.class_mask & (1 << bit)) !== 0;
                  return (
                    <button
                      key={bit}
                      class={on ? 'chip on' : 'chip'}
                      data-recycle-bit={bit}
                      onClick={() => driver.act((f) => f.recycle_set_mask(recycle.class_mask ^ (1 << bit)))}
                    >
                      {label} ({counts[bit]})
                    </button>
                  );
                })}
              </div>
              <p class="meta">预览：{recycle.preview_items} 件 · {recycle.preview_gold_text} 金 · {recycle.preview_numen} 元神</p>
              <p class="meta">今日宝石上限：强化 {recycle.enhance_today}/{recycle.enhance_cap} · 洗练 {recycle.refine_today}/{recycle.refine_cap} · 镶嵌 {recycle.inlay_today}/{recycle.inlay_cap}</p>
              {recycle.message && <p class="meta">{recycle.message}</p>}
              <div class="choices">
                <button class="primary" data-action="recycle-confirm" disabled={recycle.pending || recycle.preview_items === 0} onClick={() => driver.act((f) => f.recycle_confirm(recycle.class_mask))}>
                  确认回收
                </button>
                <button class="ghost" data-action="recycle-close" onClick={() => driver.act((f) => f.recycle_close())}>关闭</button>
              </div>
            </>
          )}
        </div>
      )}

      {tab === 'inlay' && (
        <div data-workshop="inlay">
          {!inlay.open ? (
            <button class="primary" data-action="inlay-open" onClick={() => driver.act((f) => f.inlay_open())}>读取镶嵌</button>
          ) : (
            <>
              <p class="meta">{inlay.item_name || '无装备'} · 总层数 {inlay.total_stacks}</p>
              {inlay.message && <p class="meta">{inlay.message}</p>}
              {inlay.rows.map((r) => (
                <div key={r.stat_wire} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
                  <span style={{ flex: 1 }}>
                    <span class="name">{r.label} T{r.tier}</span>
                    <span class="meta" style={{ display: 'block' }}>
                      {r.gem} 持有{r.gems_available}/需{r.next_cost} · 当前+{r.total_bonus} → +{r.next_bonus}
                    </span>
                  </span>
                  <button class="chip" disabled={inlay.pending} onClick={() => driver.act((f) => f.inlay_confirm(r.stat_wire))}>镶嵌</button>
                </div>
              ))}
              <button class="ghost" style={{ marginTop: '8px' }} onClick={() => driver.act((f) => f.inlay_close())}>关闭</button>
            </>
          )}
        </div>
      )}

      {tab === 'refine' && (
        <div data-workshop="refine">
          {!refine.open ? (
            <button class="primary" data-action="refine-open" onClick={() => driver.act((f) => f.refine_open())}>读取洗练</button>
          ) : (
            <>
              <p class="meta">{refine.item_name || '无装备'} · {refine.stone} 持有{refine.stones_available}/需{refine.stone_cost}</p>
              <p class="meta">保底：紫 {refine.rolls_since_purple}/{refine.purple_pity} · 金 {refine.rolls_since_gold}/{refine.gold_pity}</p>
              {refine.message && <p class="meta">{refine.message}</p>}
              <p class="meta"><b>当前词条（点选锁定）</b></p>
              <div class="choices" style={{ marginBottom: '8px' }}>
                {refine.lines.map((line, i) => {
                  const locked = (refine.lock_mask & (1 << i)) !== 0;
                  return (
                    <button key={i} class={locked ? 'chip on' : 'chip'} onClick={() => driver.act((f) => f.refine_set_locks(refine.lock_mask ^ (1 << i)))}>
                      {locked ? '锁 ' : ''}{line}
                    </button>
                  );
                })}
              </div>
              {refine.candidate.length > 0 && (
                <div class="quest">
                  <p class="meta"><b>洗练结果</b></p>
                  {refine.candidate.map((line, i) => <p key={i}>{line}</p>)}
                  <div class="choices">
                    <button class="chip on" disabled={refine.pending} onClick={() => driver.act((f) => f.refine_keep())}>保留新词条</button>
                    <button class="chip" disabled={refine.pending} onClick={() => driver.act((f) => f.refine_discard())}>保留原词条</button>
                  </div>
                </div>
              )}
              <div class="choices">
                <button class="primary" disabled={refine.pending} onClick={() => driver.act((f) => f.refine_roll(refine.lock_mask))}>洗练一次</button>
                <button class="ghost" onClick={() => driver.act((f) => f.refine_close())}>关闭</button>
              </div>
            </>
          )}
        </div>
      )}

      {tab === 'upgrade' && (
        <div data-workshop="upgrade">
          <div class="choices" style={{ marginBottom: '8px' }}>
            <b style={{ color: 'var(--gold)', flex: 1 }}>{upgrade.mode_title || '装备升级'}</b>
            {upgrade.switch_label && (
              <button class="chip" data-action="upgrade-switch" onClick={() => driver.act((f) => f.upgrade_switch_mode())}>
                切换：{upgrade.switch_label}
              </button>
            )}
          </div>
          {upgrade.current_name && <p>{upgrade.current_name} → {upgrade.target_name || '无法升级'}</p>}
          {upgrade.stats.map((s, i) => <p key={i} class="meta">{s}</p>)}
          {upgrade.cost_lines.map((c, i) => <p key={i} class="meta">{c}</p>)}
          {upgrade.message && <p class="meta">{upgrade.message}</p>}
          <div class="choices">
            <button class="primary" data-action="upgrade-confirm" disabled={!upgrade.confirm_enabled} onClick={() => driver.act((f) => f.upgrade_confirm())}>确定</button>
            {upgrade.open && <button class="ghost" onClick={() => driver.act((f) => f.upgrade_close())}>关闭</button>}
          </div>
        </div>
      )}

      {tab !== 'recycle' && tab !== 'craft' && (
        <>
          <p class="meta" style={{ marginTop: '10px' }}><b>背包装备</b></p>
          {sheet.bag.filter((i) => i.equippable).map((item) => (
            <div key={item.slot} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
              <span class="slot"><IconCanvas iconKey={`item:${item.icon_id || item.name}`} label={item.name} /></span>
              <span style={{ flex: 1 }} class="name">{item.name}</span>
              <button class="chip" onClick={() => driver.act((f) => f.move_bag_to_craft(item.slot, 0))}>放入合成栏</button>
            </div>
          ))}
        </>
      )}
    </Sheet>
  );
}

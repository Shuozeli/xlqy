// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade. Wired into the HUD in M3.
// Landscape equipment progression v2 modals:
// - InlayModal (宝石镶嵌, scene.inlay)
// - RecycleModal (装备回收, scene.recycle)
// - RefineModal (装备洗练, scene.refine)
// - CraftUpgradeModal (装备升级/神器锻造, scene.upgrade)

import type { GameDriver, Snapshot } from '../app/driver';
import { ItemIcon } from './Icon';

export interface EquipmentModalsProps {
  driver: GameDriver;
  snap: Snapshot;
}

const QUALITY_LABELS: { bit: number; label: string; color: string }[] = [
  { bit: 1, label: '白色', color: '#d8dde6' },
  { bit: 2, label: '绿色', color: '#66a684' },
  { bit: 4, label: '蓝色', color: '#7098c2' },
  { bit: 8, label: '紫色', color: '#b58be6' },
];

export function EquipmentModals({ driver, snap }: EquipmentModalsProps) {
  if (!snap.scene) return null;
  const { inlay, recycle, refine, upgrade } = snap.scene;
  const bagItems = snap.view.sheet?.bag ?? [];
  const equipBagItems = bagItems.filter((b) => b.equippable);

  if (inlay.open) {
    return (
      <div className="panel-backdrop" data-testid="inlay-modal" onClick={() => driver.act((f) => f.inlay_close())}>
        <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
          <div className="panel-header">
            <div className="panel-title-group">
              <span className="panel-title">宝石镶嵌</span>
              <span className="tabular" style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>
                {inlay.item_name ? `${inlay.item_name} · 已嵌 ${inlay.total_stacks} 层` : '请从左侧选择装备放入镶嵌槽'}
              </span>
            </div>
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={() => driver.act((f) => f.inlay_close())}>
              ×
            </button>
          </div>
          <div className="panel-body">
            {/* Left: Selectable bag equipment */}
            <div className="scroll-col" style={{ width: 196, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>行囊装备（点击放入）</div>
              {equipBagItems.length === 0 ? (
                <div style={{ fontSize: 11.5, color: 'var(--ink-muted)', padding: 8 }}>背包暂无可镶嵌装备</div>
              ) : (
                equipBagItems.map((it) => (
                  <button
                    key={it.slot}
                    type="button"
                    className="ti-card"
                    data-testid={`inlay-bag-${it.slot}`}
                    style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '6px 8px', cursor: 'pointer', textAlign: 'left' }}
                    onClick={() => driver.act((f) => f.move_bag_to_craft(it.slot, 0))}
                  >
                    <div className={`item-cell q${it.quality}`} style={{ width: 32, height: 32, flexShrink: 0 }}>
                      <ItemIcon iconId={it.icon_id} name={it.name} />
                    </div>
                    <span style={{ fontSize: 11.5, color: 'var(--ink-primary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {it.name}
                    </span>
                  </button>
                ))
              )}
            </div>

            {/* Right: Inlay stat rows */}
            <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 8 }}>
              {inlay.message && (
                <div className="ti-card" style={{ padding: '6px 10px', fontSize: 11.5, color: 'var(--accent-sand)' }}>
                  {inlay.message}
                </div>
              )}
              {inlay.rows.length === 0 ? (
                <div style={{ padding: 24, textAlign: 'center', color: 'var(--ink-secondary)', fontSize: 12 }}>
                  先点击左侧一件装备放入镶嵌槽，即可查看各属性宝石与加成。
                </div>
              ) : (
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 8 }}>
                  {inlay.rows.map((row) => {
                    const canAfford = !inlay.pending && row.gems_available >= row.next_cost && row.next_cost > 0;
                    return (
                      <div
                        key={row.stat_wire}
                        className="ti-card"
                        data-testid={`inlay-row-${row.stat_wire}`}
                        style={{ padding: '8px 10px', display: 'flex', flexDirection: 'column', gap: 4 }}
                      >
                        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                          <span style={{ fontWeight: 700, fontSize: 12.5 }}>{row.label}</span>
                          <span className="tabular" style={{ fontSize: 11, color: 'var(--accent-sand)' }}>
                            当前 +{row.total_bonus} ({row.stacks}层)
                          </span>
                        </div>
                        <div className="tabular" style={{ fontSize: 11, color: 'var(--ink-secondary)' }}>
                          下阶 +{row.next_bonus} · 需 {row.gem} ×{row.next_cost}（持有 {row.gems_available}）
                        </div>
                        <button
                          type="button"
                          className="ti-btn ti-btn-primary"
                          style={{ height: 28, fontSize: 11.5, marginTop: 2 }}
                          disabled={!canAfford}
                          onClick={() => driver.act((f) => f.inlay_confirm(row.stat_wire))}
                        >
                          镶嵌
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (recycle.open) {
    const counts = [recycle.count_class1, recycle.count_class2, recycle.count_class3, recycle.count_class4];
    return (
      <div className="panel-backdrop" data-testid="recycle-modal" onClick={() => driver.act((f) => f.recycle_close())}>
        <div className="panel-window ti-sheet" style={{ maxWidth: 540 }} onClick={(e) => e.stopPropagation()}>
          <div className="panel-header">
            <div className="panel-title-group">
              <span className="panel-title">装备回收</span>
              <span className="tabular" style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>
                待回收 {recycle.preview_items} 件
              </span>
            </div>
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={() => driver.act((f) => f.recycle_close())}>
              ×
            </button>
          </div>
          <div className="panel-body" style={{ flexDirection: 'column', gap: 10 }}>
            {recycle.message && (
              <div className="ti-card" style={{ padding: '6px 10px', fontSize: 11.5, color: 'var(--accent-sand)' }}>
                {recycle.message}
              </div>
            )}
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8 }}>
              {QUALITY_LABELS.map((q, idx) => {
                const checked = (recycle.class_mask & q.bit) !== 0;
                return (
                  <button
                    key={q.bit}
                    type="button"
                    className={`ti-card ${checked ? 'selected' : ''}`}
                    data-testid={`recycle-mask-${q.bit}`}
                    style={{
                      padding: '10px 8px',
                      cursor: 'pointer',
                      borderColor: checked ? q.color : undefined,
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                      gap: 4,
                    }}
                    onClick={() => driver.act((f) => f.recycle_set_mask(recycle.class_mask ^ q.bit))}
                  >
                    <span style={{ fontWeight: 700, color: q.color, fontSize: 13 }}>
                      {checked ? '☑ ' : '☐ '}
                      {q.label}
                    </span>
                    <span className="tabular" style={{ fontSize: 11, color: 'var(--ink-secondary)' }}>
                      {counts[idx]} 件
                    </span>
                  </button>
                );
              })}
            </div>

            <div className="ti-card" style={{ padding: 12, display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12 }}>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                <div className="tabular" style={{ fontSize: 12.5, fontWeight: 700, color: 'var(--accent-sand)' }}>
                  预计获得：金钱 {recycle.preview_gold_text || '0'} · 元神 {recycle.preview_numen}
                </div>
                <div className="tabular" style={{ fontSize: 11, color: 'var(--ink-secondary)' }}>
                  今日上限：强化 {recycle.enhance_today}/{recycle.enhance_cap} · 洗练 {recycle.refine_today}/{recycle.refine_cap} · 镶嵌 {recycle.inlay_today}/{recycle.inlay_cap}
                </div>
              </div>
              <button
                type="button"
                data-testid="recycle-confirm-btn"
                className="ti-btn ti-btn-primary"
                style={{ height: 38, minWidth: 116, fontSize: 13 }}
                disabled={recycle.pending || recycle.preview_items === 0}
                onClick={() => driver.act((f) => f.recycle_confirm(recycle.class_mask))}
              >
                {recycle.pending ? '回收中…' : `确认回收 (${recycle.preview_items})`}
              </button>
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (refine.open) {
    const canRoll = !refine.pending && Boolean(refine.item_name) && refine.stones_available >= refine.stone_cost;
    return (
      <div className="panel-backdrop" data-testid="refine-modal" onClick={() => driver.act((f) => f.refine_close())}>
        <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
          <div className="panel-header">
            <div className="panel-title-group">
              <span className="panel-title">装备洗练</span>
              <span className="tabular" style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>
                {refine.item_name || '请先放入装备'} · {refine.stone || '洗练石'} {refine.stones_available}/{refine.stone_cost}
              </span>
            </div>
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={() => driver.act((f) => f.refine_close())}>
              ×
            </button>
          </div>
          <div className="panel-body">
            <div className="scroll-col" style={{ width: 184, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>行囊装备</div>
              {equipBagItems.map((it) => (
                <button
                  key={it.slot}
                  type="button"
                  className="ti-card"
                  style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '6px 8px', cursor: 'pointer', textAlign: 'left' }}
                  onClick={() => driver.act((f) => f.move_bag_to_craft(it.slot, 0))}
                >
                  <div className={`item-cell q${it.quality}`} style={{ width: 30, height: 30, flexShrink: 0 }}>
                    <ItemIcon iconId={it.icon_id} name={it.name} />
                  </div>
                  <span style={{ fontSize: 11.5, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{it.name}</span>
                </button>
              ))}
            </div>
            <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 8 }}>
              {refine.message && (
                <div className="ti-card" style={{ padding: '6px 10px', fontSize: 11.5, color: 'var(--accent-sand)' }}>
                  {refine.message}
                </div>
              )}
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                <div className="ti-card" style={{ padding: 10, display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <div style={{ fontSize: 11.5, fontWeight: 700, color: 'var(--ink-secondary)' }}>当前词条（点击可锁定）</div>
                  {refine.lines.length === 0 ? (
                    <div style={{ fontSize: 11.5, color: 'var(--ink-muted)' }}>暂无词条</div>
                  ) : (
                    refine.lines.map((line, i) => {
                      const locked = (refine.lock_mask & (1 << i)) !== 0;
                      return (
                        <button
                          key={i}
                          type="button"
                          className="ti-btn"
                          style={{ justifyContent: 'flex-start', fontSize: 11.5, borderColor: locked ? 'var(--accent-sand)' : undefined }}
                          onClick={() => driver.act((f) => f.refine_set_locks(refine.lock_mask ^ (1 << i)))}
                        >
                          {locked ? '🔒 ' : '○ '}
                          {line}
                        </button>
                      );
                    })
                  )}
                </div>
                <div className="ti-card" style={{ padding: 10, display: 'flex', flexDirection: 'column', gap: 6 }}>
                  <div style={{ fontSize: 11.5, fontWeight: 700, color: 'var(--accent-sand)' }}>新洗练结果</div>
                  {refine.candidate.length === 0 ? (
                    <div style={{ fontSize: 11.5, color: 'var(--ink-muted)' }}>点击下方「开始洗练」生成新词条</div>
                  ) : (
                    refine.candidate.map((line, i) => (
                      <div key={i} style={{ fontSize: 12, color: 'var(--ink-primary)' }}>
                        • {line}
                      </div>
                    ))
                  )}
                </div>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                <span className="tabular" style={{ fontSize: 11, color: 'var(--ink-secondary)' }}>
                  紫保底 {refine.rolls_since_purple}/{refine.purple_pity} · 金保底 {refine.rolls_since_gold}/{refine.gold_pity}
                </span>
                <div style={{ display: 'flex', gap: 8 }}>
                  {refine.candidate.length > 0 && (
                    <>
                      <button type="button" className="ti-btn" onClick={() => driver.act((f) => f.refine_discard())}>
                        放弃新词条
                      </button>
                      <button type="button" className="ti-btn ti-btn-sand" onClick={() => driver.act((f) => f.refine_keep())}>
                        保留新词条
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    data-testid="refine-roll-btn"
                    className="ti-btn ti-btn-primary"
                    disabled={!canRoll}
                    onClick={() => driver.act((f) => f.refine_roll(refine.lock_mask))}
                  >
                    开始洗练
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (upgrade.open) {
    const craftItems = snap.scene.craft ?? [];
    const firstEmptyBagSlot = (() => {
      const used = new Set((snap.view.sheet?.bag ?? []).map((b) => b.slot));
      for (let s = 0; s < 48; s++) {
        if (!used.has(s)) return s;
      }
      return 0;
    })();
    return (
      <div className="panel-backdrop" data-testid="upgrade-modal" onClick={() => driver.act((f) => f.upgrade_close())}>
        <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
          <div className="panel-header">
            <div className="panel-title-group">
              <span className="panel-title">{upgrade.mode_title || '装备升级'}</span>
              <span className="tabular" style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>
                {upgrade.current_name || '请先放入装备或坐骑'} → {upgrade.target_name || '—'}
              </span>
            </div>
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={() => driver.act((f) => f.upgrade_close())}>
              ×
            </button>
          </div>
          <div className="panel-body">
            <div className="scroll-col" style={{ width: 184, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
              <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>生活技能栏</div>
              {craftItems.length === 0 ? (
                <div style={{ fontSize: 11, color: 'var(--ink-muted)' }}>空（点击下方行囊装备或坐骑放入）</div>
              ) : (
                craftItems.map((it) => (
                  <button
                    key={it.slot}
                    type="button"
                    data-testid="upgrade-craft-item"
                    className="ti-card"
                    style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '6px 8px', cursor: 'pointer', textAlign: 'left', borderColor: 'var(--accent-sand)' }}
                    onClick={() => driver.act((f) => f.move_craft_to_bag(it.slot, firstEmptyBagSlot))}
                  >
                    <div className={`item-cell q${it.quality}`} style={{ width: 30, height: 30, flexShrink: 0 }}>
                      <ItemIcon iconId={it.icon_id} name={it.name} />
                    </div>
                    <span style={{ fontSize: 11.5, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', flex: 1 }}>{it.name}</span>
                    <span style={{ fontSize: 10, color: 'var(--ink-muted)' }}>取回</span>
                  </button>
                ))
              )}
              <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600, marginTop: 4 }}>行囊装备 / 坐骑</div>
              {equipBagItems.map((it) => (
                <button
                  key={it.slot}
                  type="button"
                  data-testid={`upgrade-bag-item-${it.slot}`}
                  className="ti-card"
                  style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '6px 8px', cursor: 'pointer', textAlign: 'left' }}
                  onClick={() => driver.act((f) => f.move_bag_to_craft(it.slot, 0))}
                >
                  <div className={`item-cell q${it.quality}`} style={{ width: 30, height: 30, flexShrink: 0 }}>
                    <ItemIcon iconId={it.icon_id} name={it.name} />
                  </div>
                  <span style={{ fontSize: 11.5, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{it.name}</span>
                </button>
              ))}
            </div>
            <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 10 }}>
              {upgrade.message && (
                <div className="ti-card" style={{ padding: '6px 10px', fontSize: 11.5, color: 'var(--accent-sand)' }}>
                  {upgrade.message}
                </div>
              )}
              <div className="ti-card" style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 6 }}>
                {upgrade.cost_lines.length > 0 ? (
                  // The desktop window's cost lines: 升级宝石/神器碎片, 坐骑灵羽, 金钱, 元神 (with what you have).
                  upgrade.cost_lines.map((line, i) => (
                    <div key={`cost-${i}`} data-testid="upgrade-cost-line" style={{ fontSize: 12, fontWeight: 700 }}>
                      {line}
                    </div>
                  ))
                ) : (
                  <div style={{ fontSize: 12, fontWeight: 700 }}>
                    材料消耗：{upgrade.gem || '升级宝石'} ×{upgrade.gem_count}
                  </div>
                )}
                {upgrade.stats.map((s, i) => (
                  <div key={i} style={{ fontSize: 12, color: 'var(--ink-secondary)' }}>
                    {s}
                  </div>
                ))}
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                <div style={{ display: 'flex', gap: 6 }}>
                  <button
                    type="button"
                    data-testid="upgrade-switch-mode-btn"
                    className="ti-btn ti-btn-sand"
                    onClick={() => driver.act((f) => f.upgrade_switch_mode())}
                  >
                    {upgrade.switch_label || '锻造神器'}
                  </button>
                  <button
                    type="button"
                    data-testid="upgrade-open-refine-btn"
                    className="ti-btn ti-btn-sand"
                    onClick={() => driver.act((f) => f.refine_open())}
                  >
                    装备洗练
                  </button>
                </div>
                <div style={{ display: 'flex', gap: 8 }}>
                  <button type="button" className="ti-btn" onClick={() => driver.act((f) => f.upgrade_close())}>
                    取消
                  </button>
                  <button
                    type="button"
                    data-testid="upgrade-confirm-btn"
                    className="ti-btn ti-btn-primary"
                    disabled={!upgrade.confirm_enabled}
                    onClick={() => driver.act((f) => f.upgrade_confirm())}
                  >
                    {upgrade.mode_is_forge ? '确认锻造' : '确认升级'}
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    );
  }

  return null;
}

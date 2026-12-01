// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade. Wired into the HUD in M3.
// Landscape bag and equipment panel.

import { useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';
import { localNotice } from '../ui/world/notice';
import { ItemIcon } from './Icon';
import { isTravelItemName } from './icons';

type BagFilter = 'all' | 'usable' | 'equip';

export interface BagEquipPanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

interface DisplayItem {
  slot: number;
  slot_label: string;
  name: string;
  icon_id: string;
  quantity: number;
  quality: number;
  usable: boolean;
  equippable: boolean;
  detail: string[];
  source: 'bag' | 'equip';
}

const EQUIP_SLOT_NAMES = ['头戴', '佩戴', '左戒', '右戒', '护腕', '衣服', '鞋子', '武器', '坐骑', '宠物'];

export function BagEquipPanel({ driver, snap, onClose }: BagEquipPanelProps) {
  const sheet = snap.view.sheet;
  const scene = snap.scene;

  const bagItems: DisplayItem[] = (sheet?.bag ?? []).map((it) => ({
    slot: it.slot,
    slot_label: it.slot_label,
    name: it.name,
    icon_id: it.icon_id,
    quantity: it.quantity,
    quality: it.quality,
    usable: it.usable,
    equippable: it.equippable,
    detail: it.detail,
    source: 'bag',
  }));

  const equipItems: DisplayItem[] = (sheet?.equipment ?? []).map((it) => ({
    slot: it.slot,
    slot_label: it.slot_label,
    name: it.name,
    icon_id: it.icon_id,
    quantity: it.quantity,
    quality: it.quality,
    usable: it.usable,
    equippable: it.equippable,
    detail: it.detail,
    source: 'equip',
  }));

  const [bagFilter, setBagFilter] = useState<BagFilter>('all');
  const visibleBagItems = bagItems.filter((it) => {
    if (bagFilter === 'usable') return it.usable || isTravelItemName(it.name);
    if (bagFilter === 'equip') return it.equippable;
    return true;
  });

  const [selectedKey, setSelectedKey] = useState<{ source: 'bag' | 'equip'; slot: number } | null>(
    bagItems[0] ? { source: 'bag', slot: bagItems[0].slot } : equipItems[0] ? { source: 'equip', slot: equipItems[0].slot } : null,
  );
  const selected =
    (selectedKey?.source === 'bag'
      ? bagItems.find((b) => b.slot === selectedKey.slot)
      : selectedKey?.source === 'equip'
        ? equipItems.find((e) => e.slot === selectedKey.slot)
        : null) ??
    visibleBagItems[0] ??
    bagItems[0] ??
    equipItems[0] ??
    null;

  const goldText = scene?.player.gold_text ?? '0';
  const itemGoldText = scene?.player.item_gold_text ?? '0';

  const handleUseOrEquip = (it: DisplayItem) => {
    if (it.source === 'equip') {
      driver.act((f) => f.unequip_item(it.slot));
    } else if (it.equippable) {
      driver.act((f) => f.equip_item(it.slot));
    } else if (it.usable) {
      driver.act((f) => f.use_item(it.slot));
    }
  };

  return (
    <div className="panel-backdrop" data-panel="bag" onClick={onClose}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">背包与装备</span>
            <span className="tabular" style={{ fontSize: 11, color: 'var(--accent-sand)' }}>
              金钱 {goldText} · 元宝 {itemGoldText}
            </span>
          </div>
          <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
            <button type="button" className="ti-btn" onClick={() => driver.act((f) => f.sort_bag())}>
              整理
            </button>
            <button type="button" className="ti-btn ti-btn-sand" onClick={() => driver.act((f) => f.recycle_open())}>
              回收
            </button>
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
              ×
            </button>
          </div>
        </div>

        <div className="panel-body">
          {/* Left column: 10-slot equipment paperdoll */}
          <div style={{ width: 192, display: 'flex', flexDirection: 'column', gap: 8, flexShrink: 0 }}>
            <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>已穿戴装备</div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 6 }}>
              {EQUIP_SLOT_NAMES.map((label, slotIdx) => {
                const eq = equipItems.find((e) => e.slot === slotIdx);
                const isSel = selected?.source === 'equip' && selected.slot === slotIdx;
                return (
                  <button
                    key={slotIdx}
                    type="button"
                    className={`item-cell ${eq ? `q${eq.quality}` : ''} ${isSel ? 'selected' : ''}`}
                    style={{ aspectRatio: 'auto', height: 48, justifyContent: 'flex-start', gap: 6, padding: '0 7px' }}
                    onClick={() => eq && setSelectedKey({ source: 'equip', slot: eq.slot })}
                    data-testid={eq ? `equip-slot-${slotIdx}` : undefined}
                    data-item-name={eq?.name}
                  >
                    {eq ? (
                      <ItemIcon iconId={eq.icon_id} name={eq.name} size={30} />
                    ) : (
                      <span style={{ fontSize: 10, color: 'var(--ink-muted)' }}>{label}</span>
                    )}
                    {eq && (
                      <span style={{ fontSize: 10, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', color: 'var(--ink-primary)' }}>
                        {eq.name}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Centre column: scrollable bag grid */}
          <div className="scroll-col" style={{ flex: 1, paddingRight: 4 }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, marginBottom: 8 }}>
              <span style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>
                行囊物品 ({visibleBagItems.length}/{bagItems.length})
              </span>
              <div style={{ display: 'flex', gap: 4 }}>
                {(
                  [
                    ['all', '全部'],
                    ['usable', '传送·常用'],
                    ['equip', '装备'],
                  ] as const
                ).map(([k, label]) => (
                  <button
                    key={k}
                    type="button"
                    className={`panel-tab ${bagFilter === k ? 'active' : ''}`}
                    style={{ height: 22, padding: '0 8px', fontSize: 10.5 }}
                    onClick={() => setBagFilter(k)}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>
            <div className="item-grid">
              {visibleBagItems.map((it) => {
                const isSel = selected?.source === 'bag' && selected.slot === it.slot;
                const isTravel = isTravelItemName(it.name);
                return (
                  <button
                    key={it.slot}
                    type="button"
                    className={`item-cell q${it.quality} ${isSel ? 'selected' : ''} ${isTravel ? 'travel-item' : ''}`}
                    data-testid={`bag-item-${it.name}`}
                    data-item-name={it.name}
                    onClick={() => setSelectedKey({ source: 'bag', slot: it.slot })}
                  >
                    <ItemIcon iconId={it.icon_id} name={it.name} />
                    {isTravel && <span className="item-cell-tag">传</span>}
                    {it.quantity > 1 && <span className="item-cell-qty tabular">{it.quantity}</span>}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Right column: item inspector */}
          <div className="ti-card" style={{ width: 210, padding: 12, display: 'flex', flexDirection: 'column', gap: 8, flexShrink: 0 }}>
            {selected ? (
              <>
                <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
                  <div className={`item-cell q${selected.quality}`} style={{ width: 46, height: 46, flexShrink: 0 }}>
                    <ItemIcon iconId={selected.icon_id} name={selected.name} />
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 700, fontSize: 13 }}>{selected.name}</div>
                    <div style={{ fontSize: 11, color: 'var(--ink-secondary)' }}>
                      {selected.slot_label} · 数量 {selected.quantity}
                    </div>
                  </div>
                </div>
                <div className="scroll-col" style={{ flex: 1, fontSize: 11.5, color: 'var(--ink-secondary)', display: 'flex', flexDirection: 'column', gap: 4 }}>
                  {selected.detail.length === 0 ? (
                    <span>点击下方按钮可直接使用或装备。</span>
                  ) : (
                    selected.detail.map((line, i) => <div key={i}>{line}</div>)
                  )}
                </div>
                <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                  {(selected.usable || selected.equippable || selected.source === 'equip') && (
                    <button
                      type="button"
                      data-testid="bag-action-btn"
                      className="ti-btn ti-btn-primary"
                      style={{ flex: 1 }}
                      onClick={() => handleUseOrEquip(selected)}
                    >
                      {selected.source === 'equip'
                        ? selected.slot === 9
                          ? '召回宠物'
                          : '卸下'
                        : selected.equippable
                          ? '装备'
                          : '使用'}
                    </button>
                  )}
                  {selected.source === 'bag' && selected.usable && (
                    <button
                      type="button"
                      data-testid="bag-quick-btn"
                      data-action="to-quick"
                      className="ti-btn"
                      onClick={() => {
                        const taken = new Set((scene?.quick_items ?? []).map((q) => q.slot));
                        const free = [0, 1, 2, 3, 4].find((slot) => !taken.has(slot));
                        if (free === undefined) localNotice('快捷栏已满');
                        else driver.act((f) => f.move_bag_to_quick(selected.slot, free));
                      }}
                    >
                      快捷栏
                    </button>
                  )}
                  {selected.source === 'bag' && (
                    <>
                      <button
                        type="button"
                        data-testid="bag-inlay-btn"
                        className="ti-btn"
                        onClick={() =>
                          driver.act((f) => {
                            if (selected.equippable) f.move_bag_to_craft(selected.slot, 0);
                            f.inlay_open();
                          })
                        }
                      >
                        镶嵌
                      </button>
                      <button
                        type="button"
                        data-testid="bag-refine-btn"
                        className="ti-btn"
                        onClick={() =>
                          driver.act((f) => {
                            if (selected.equippable) f.move_bag_to_craft(selected.slot, 0);
                            f.refine_open();
                          })
                        }
                      >
                        洗练
                      </button>
                    </>
                  )}
                </div>
              </>
            ) : (
              <div style={{ color: 'var(--ink-muted)', fontSize: 12 }}>点击任意物品查看原版属性</div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

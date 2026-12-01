// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade. Wired into the HUD in M3.
// Landscape warehouse (仓库) panel: deposit/withdraw items and store gold.

import { useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';
import { ItemIcon } from './Icon';

export interface WarehousePanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

export function WarehousePanel({ driver, snap, onClose }: WarehousePanelProps) {
  const sheet = snap.view.sheet;
  const bag = sheet?.bag ?? [];
  const store = sheet?.warehouse ?? [];
  const goldText = snap.scene?.player.gold_text ?? '0';
  const storeGoldAttr = sheet?.attributes.find((a) => a.label === '存款')?.value ?? '0';
  const [goldAmount, setGoldAmount] = useState('10000');

  const closeWarehouse = () => {
    driver.act((f) => f.close_panel());
    onClose();
  };

  const transfer = (sign: 1 | -1) => {
    const val = Math.max(0, Number.parseInt(goldAmount, 10) || 0);
    if (val > 0) {
      driver.act((f) => f.store_gold(sign > 0, val));
    }
  };

  return (
    <div className="panel-backdrop" data-panel="warehouse" data-testid="warehouse-panel" onClick={closeWarehouse}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">钱庄仓库</span>
            <span className="tabular" style={{ fontSize: 11.5, color: 'var(--accent-sand)' }}>
              随身金钱 {goldText} · 仓库存款 {storeGoldAttr}
            </span>
          </div>
          <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={closeWarehouse}>
            ×
          </button>
        </div>

        <div className="panel-body">
          {/* Left: Bag items (tap to deposit) */}
          <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>
              随身行囊 ({bag.length}) · 点击存入
            </div>
            <div className="item-grid">
              {bag.map((it) => (
                <button
                  key={it.slot}
                  type="button"
                  className={`item-cell q${it.quality}`}
                  data-testid={`wh-bag-${it.slot}`}
                  data-item-name={it.name}
                  title={`存入 ${it.name}`}
                  onClick={() => driver.act((f) => f.deposit_item(it.slot))}
                >
                  <ItemIcon iconId={it.icon_id} name={it.name} />
                  {it.quantity > 1 && <span className="item-cell-qty tabular">{it.quantity}</span>}
                </button>
              ))}
            </div>
          </div>

          {/* Right: Warehouse items (tap to withdraw) */}
          <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>
              仓库储物 ({store.length}) · 点击取出
            </div>
            {store.length === 0 ? (
              <div style={{ fontSize: 12, color: 'var(--ink-muted)', padding: 16 }}>仓库暂无物品</div>
            ) : (
              <div className="item-grid">
                {store.map((it) => (
                  <button
                    key={it.slot}
                    type="button"
                    className={`item-cell q${it.quality}`}
                    data-testid={`wh-store-${it.slot}`}
                    data-item-name={it.name}
                    title={`取出 ${it.name}`}
                    onClick={() => driver.act((f) => f.withdraw_item(it.slot))}
                  >
                    <ItemIcon iconId={it.icon_id} name={it.name} />
                    {it.quantity > 1 && <span className="item-cell-qty tabular">{it.quantity}</span>}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>

        {/* Footer: Store Gold Deposit / Withdraw */}
        <div
          style={{
            padding: '8px 14px',
            borderTop: '1px solid var(--hairline)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
          }}
        >
          <span style={{ fontSize: 11.5, color: 'var(--ink-secondary)' }}>金钱存取</span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <input
              type="number"
              className="ti-input tabular"
              style={{ width: 110, height: 30, fontSize: 12 }}
              value={goldAmount}
              onInput={(e) => setGoldAmount((e.currentTarget as HTMLInputElement).value)}
            />
            <button type="button" data-testid="wh-deposit-gold" className="ti-btn ti-btn-primary" style={{ height: 30 }} onClick={() => transfer(1)}>
              存钱
            </button>
            <button type="button" data-testid="wh-withdraw-gold" className="ti-btn" style={{ height: 30 }} onClick={() => transfer(-1)}>
              取钱
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

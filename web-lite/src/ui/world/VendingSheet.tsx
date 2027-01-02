import { useState } from 'preact/hooks';
import type { SheetView } from '../../generated/facade/xlqy_web_facade.js';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';
import { Sheet } from './Sheets';

/** 摆摊: own stall management + browsing/buying/leaving words on another player's stall. */
export function VendingSheet({
  driver,
  extras,
  sheet,
  onClose,
}: {
  driver: GameDriver;
  extras: ExtrasData;
  sheet: SheetView;
  onClose: () => void;
}) {
  const v = extras.vending;
  const [tab, setTab] = useState<'mine' | 'view'>(v.viewing ? 'view' : 'mine');
  const [ad, setAd] = useState(v.sale_ad);
  const [priceInputs, setPriceInputs] = useState<Record<number, string>>({});
  const [word, setWord] = useState('');

  return (
    <Sheet name="vending" title={v.on_sale ? '摆摊（营业中）' : '摆摊'} onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'mine' ? 'chip on' : 'chip'} data-tab="mine" onClick={() => setTab('mine')}>我的摊位</button>
        <button class={tab === 'view' ? 'chip on' : 'chip'} data-tab="view" onClick={() => setTab('view')}>
          正在查看{v.seller_name ? `：${v.seller_name}` : ''}
        </button>
      </div>

      {tab === 'mine' && (
        <>
          <div class="choices" style={{ marginBottom: '8px' }}>
            <input class="chip" style={{ flex: 1 }} name="stall-ad" placeholder="摊位广告词" value={ad} onInput={(e) => setAd(e.currentTarget.value)} />
            <button class="chip" data-action="stall-ad" onClick={() => driver.act((f) => f.vending_cmd(1, '', 0, 0, ad))}>设广告</button>
          </div>
          <div class="choices" style={{ marginBottom: '8px' }}>
            {!v.on_sale ? (
              <button class="primary" data-action="stall-start" onClick={() => driver.act((f) => f.vending_cmd(2, '', 0, 0, ad))}>开始摆摊</button>
            ) : (
              <button class="ghost" data-action="stall-stop" onClick={() => driver.act((f) => f.vending_cmd(3, '', 0, 0, ''))}>收摊</button>
            )}
          </div>
          <p class="meta"><b>摊位物品（{v.sale_items.length}）</b></p>
          {v.sale_items.length === 0 && <p class="meta">摊位空着，在下方背包设价上架</p>}
          {v.sale_items.map((item) => (
            <div key={item.slot} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
              <span class="slot"><IconCanvas iconKey={`item:${item.icon_id || item.name}`} label={item.name} /></span>
              <span style={{ flex: 1 }} class="name">{item.name}{item.quantity > 1 ? ` ×${item.quantity}` : ''}</span>
              <input class="chip" style={{ width: '80px' }} inputMode="numeric" placeholder="单价" value={priceInputs[item.slot] ?? ''} onInput={(e) => setPriceInputs({ ...priceInputs, [item.slot]: e.currentTarget.value.replace(/\D/g, '') })} />
              <button class="chip" disabled={v.on_sale} onClick={() => driver.act((f) => f.vending_cmd(5, '', item.slot, Number(priceInputs[item.slot] || 0), ''))}>改价</button>
              <button class="chip" disabled={v.on_sale} onClick={() => driver.act((f) => f.vending_unstage(item.slot))}>下架</button>
            </div>
          ))}
          <p class="meta" style={{ marginTop: '8px' }}><b>从背包上架</b></p>
          {sheet.bag.map((item) => (
            <div key={item.slot} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
              <span style={{ flex: 1 }} class="name">{item.name}{item.quantity > 1 ? ` ×${item.quantity}` : ''}</span>
              <input class="chip" style={{ width: '80px' }} inputMode="numeric" placeholder="单价" value={priceInputs[1000 + item.slot] ?? ''} onInput={(e) => setPriceInputs({ ...priceInputs, [1000 + item.slot]: e.currentTarget.value.replace(/\D/g, '') })} />
              <button class="chip" disabled={v.on_sale} onClick={() => driver.act((f) => f.vending_stage_bag(item.slot, Math.max(1, Number(priceInputs[1000 + item.slot] || 1))))}>上架</button>
            </div>
          ))}
        </>
      )}

      {tab === 'view' && (
        <>
          {!v.viewing ? (
            <p class="meta">在「社交 → 附近」点玩家旁的「逛摊」查看摊位</p>
          ) : (
            <>
              <div class="quest">
                <header><b>{v.seller_name}</b></header>
                {v.advertisement && <p class="meta">{v.advertisement}</p>}
              </div>
              {v.listings.length === 0 && <p class="meta">摊位上没有在售物品</p>}
              {v.listings.map((l) => (
                <div key={l.slot} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
                  <span class="slot"><IconCanvas iconKey={`item:${l.icon_id || l.name}`} label={l.name} /></span>
                  <span style={{ flex: 1 }}>
                    <span class="name">{l.name}{l.quantity > 1 ? ` ×${l.quantity}` : ''}</span>
                    <span class="meta" style={{ display: 'block' }}>{l.unit_price} 钱</span>
                  </span>
                  <button class="chip on" onClick={() => driver.act((f) => f.vending_buy(v.seller_id, l.slot, 1, l.unit_price))}>购买</button>
                </div>
              ))}
              <p class="meta" style={{ marginTop: '8px' }}><b>留言板</b></p>
              <div class="choices" style={{ marginBottom: '6px' }}>
                <input class="chip" style={{ flex: 1 }} placeholder="给摊主留言" value={word} onInput={(e) => setWord(e.currentTarget.value)} />
                <button class="chip" onClick={() => { if (word.trim()) { driver.act((f) => f.vending_cmd(8, v.seller_id, 0, 0, word.trim())); setWord(''); } }}>留言</button>
              </div>
              {v.words.map((w, i) => (
                <div key={i} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '6px' }}>
                  <span style={{ flex: 1 }} class="meta"><b>{w.author}</b>：{w.word}</span>
                  <button class="chip" onClick={() => driver.act((f) => f.vending_cmd(9, v.seller_id, i, 0, ''))}>删</button>
                </div>
              ))}
            </>
          )}
        </>
      )}
    </Sheet>
  );
}

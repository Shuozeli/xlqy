import { TransferRows } from './ItemPages';
import { BAG_CAPACITY, STORE_CAPACITY } from '../../app/bag';
import { useEffect, useRef, useState } from 'preact/hooks';
import type { PlayView, SceneView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';
import { Sheet } from './Sheets';

/** NPC 商店: buy from the list, sell from the bag (the facade's shop panel). */
export function ShopSheet({ driver, play, sheet }: { driver: GameDriver; play: PlayView; sheet: SheetView }) {
  const shop = play.shop!;
  const [tab, setTab] = useState<'buy' | 'sell'>('buy');
  const [qty, setQty] = useState(1);
  return (
    <Sheet name="shop" title={`${shop.title} · ${shop.balance}`} onClose={() => driver.act((f) => f.close_panel())}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'buy' ? 'chip on' : 'chip'} data-tab="buy" onClick={() => setTab('buy')}>购买</button>
        <button class={tab === 'sell' ? 'chip on' : 'chip'} data-tab="sell" onClick={() => setTab('sell')}>出售</button>
        <button class="chip" data-action="qty" onClick={() => setQty(qty >= 20 ? 1 : qty === 1 ? 5 : qty + 5)}>数量 ×{qty}</button>
      </div>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class="chip" data-action="repair-all" onClick={() => driver.act((f) => f.shop_repair(0, 0, true))}>修理全部</button>
        <button class="chip" data-action="cash-shop" onClick={() => driver.act((f) => f.open_cash_shop())}>藏珍阁</button>
      </div>
      {tab === 'buy' && shop.rows.map((row, index) => (
        <div key={index} class="list row" data-shop-row={index} style={{ flexDirection: 'row', alignItems: 'center', gap: '10px' }}>
          <span class="slot"><IconCanvas iconKey={`item:${row.icon_id || row.name}`} label={row.name} /></span>
          <span style={{ flex: 1 }}><span class="name">{row.name}</span><span class="meta" style={{ display: 'block' }}>{row.price}</span></span>
          <button class="chip" data-action="buy" disabled={!row.available} onClick={() => driver.act((f) => f.buy_item(index, Math.max(1, Math.min(qty, row.max_quantity || qty))))}>买</button>
        </div>
      ))}
      {tab === 'sell' && sheet.bag.map((item) => (
        <div key={item.slot} class="list row" data-sell-slot={item.slot} style={{ flexDirection: 'row', alignItems: 'center', gap: '10px' }}>
          <span class="slot"><IconCanvas iconKey={`item:${item.icon_id || item.name}`} label={item.name} /></span>
          <span style={{ flex: 1 }} class="name">{item.name}{item.quantity > 1 ? ` ×${item.quantity}` : ''}</span>
          {item.equippable && <button class="chip" onClick={() => driver.act((f) => f.shop_repair(1, item.slot, false))}>修</button>}
          <button class="chip" data-action="sell" onClick={() => driver.act((f) => f.sell_item(item.slot, item.quantity))}>卖</button>
        </div>
      ))}
    </Sheet>
  );
}

/** 仓库 at the 客栈: deposit / withdraw items and gold. */
export function WarehouseSheet({ driver, sheet, scene }: { driver: GameDriver; sheet: SheetView; scene: SceneView }) {
  const [tab, setTab] = useState<'store' | 'bag'>('store');
  const [gold, setGold] = useState('');
  const amount = Number(gold) || 0;
  return (
    <Sheet name="warehouse" title={`仓库 · 身上 ${scene.player.gold_text}`} onClose={() => driver.act((f) => f.close_panel())}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'store' ? 'chip on' : 'chip'} data-tab="store" onClick={() => setTab('store')}>仓库 {sheet.warehouse.length}/{STORE_CAPACITY}</button>
        <button class={tab === 'bag' ? 'chip on' : 'chip'} data-tab="bag-items" onClick={() => setTab('bag')}>背包 {sheet.bag.length}/{BAG_CAPACITY}</button>
      </div>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <input class="chip" name="gold" inputMode="numeric" placeholder="银两" value={gold} onInput={(e) => setGold(e.currentTarget.value.replace(/\D/g, ''))} />
        <button class="chip" data-action="gold-in" disabled={!amount} onClick={() => driver.act((f) => f.store_gold(true, amount))}>存银两</button>
        <button class="chip" data-action="gold-out" disabled={!amount} onClick={() => driver.act((f) => f.store_gold(false, amount))}>取银两</button>
      </div>
      <TransferRows key={tab} deposit={tab === 'bag'} rows={tab === 'store' ? sheet.warehouse : sheet.bag} driver={driver}/>
    </Sheet>
  );
}

/** Personal notices (facade + hero action rejections) as short non-blocking toasts.
 *  World/system `【系】` chat broadcasts stay in `.chat-strip`, never popping over the viewport. */
export function Toasts({
  notices,
  heroNotices = [],
}: {
  notices: string[];
  heroNotices?: readonly { seq: number; text: string }[];
}) {
  const seen = useRef<string[] | null>(null);
  const seenHeroSeq = useRef<number | null>(null);
  const [shown, setShown] = useState<{ id: number; text: string }[]>([]);
  const id = useRef(0);
  const lastPushed = useRef<Map<string, number>>(new Map());
  const push = (texts: string[]) => {
    const now = Date.now();
    const unique: string[] = [];
    for (const text of texts) {
      if (!text) continue;
      const prev = lastPushed.current.get(text) ?? 0;
      if (now - prev < 500) continue;
      lastPushed.current.set(text, now);
      unique.push(text);
    }
    if (!unique.length) return;
    const add = unique.slice(-3).map((text) => ({ id: ++id.current, text }));
    setShown((s) => [...s, ...add].slice(-3));
    const ids = add.map((a) => a.id);
    window.setTimeout(() => setShown((s) => s.filter((t) => !ids.includes(t.id))), 3200);
  };
  useEffect(() => {
    const local = (event: Event) => push([(event as CustomEvent<string>).detail]);
    window.addEventListener('xlqy-notice', local);
    return () => window.removeEventListener('xlqy-notice', local);
  }, []);
  useEffect(() => {
    if (!seen.current) {
      seen.current = [...notices];
      return;
    }
    const fresh = newer(seen.current, notices);
    seen.current = [...notices];
    if (fresh.length) push(fresh);
  }, [notices.length, notices.at(-1)]);
  useEffect(() => {
    const lastSeq = heroNotices.at(-1)?.seq ?? 0;
    if (seenHeroSeq.current === null) {
      seenHeroSeq.current = lastSeq;
      return;
    }
    const { fresh, nextSeq } = newerHeroNotices(seenHeroSeq.current, heroNotices);
    seenHeroSeq.current = nextSeq;
    if (fresh.length) push(fresh);
  }, [heroNotices.length, heroNotices.at(-1)?.seq]);
  return (
    <div class="toasts" data-hud="toasts" aria-live="polite">
      {shown.map((t) => <div key={t.id} class="toast" data-toast={t.id}>{t.text}</div>)}
    </div>
  );
}

/** Hero action refusal notices with sequence strictly newer than `lastSeq`. */
export function newerHeroNotices(
  lastSeq: number,
  now: readonly { seq: number; text: string }[],
): { fresh: string[]; nextSeq: number } {
  if (now.length === 0) return { fresh: [], nextSeq: 0 };
  const latest = now[now.length - 1].seq;
  if (latest < lastSeq) {
    // Sequence reset (reconnect / new session).
    return { fresh: now.map((n) => n.text), nextSeq: latest };
  }
  return {
    fresh: now.filter((n) => n.seq > lastSeq).map((n) => n.text),
    nextSeq: latest,
  };
}

/** Lines of a capped log added since `before` (the log may have shifted). */
export function newer(before: readonly string[], now: readonly string[]): string[] {
  if (before.length === 0) return [...now];
  for (let overlap = Math.min(before.length, now.length); overlap > 0; overlap--) {
    const tail = before.slice(before.length - overlap);
    if (tail.every((line, i) => line === now[i])) return now.slice(overlap);
  }
  return [...now];
}

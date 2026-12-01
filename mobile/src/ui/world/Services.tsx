import { useEffect, useRef, useState } from 'preact/hooks';
import type { PlayView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { ItemIcon } from '../../panels/Icon';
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
      {tab === 'buy' && shop.rows.map((row, index) => (
        <div key={index} class="list row" data-shop-row={index} style={{ flexDirection: 'row', alignItems: 'center', gap: '10px' }}>
          <span class="slot"><ItemIcon iconId={row.icon_id} name={row.name} /></span>
          <span style={{ flex: 1 }}><span class="name">{row.name}</span><span class="meta" style={{ display: 'block' }}>{row.price}</span></span>
          <button class="chip" data-action="buy" disabled={!row.available} onClick={() => driver.act((f) => f.buy_item(index, Math.max(1, Math.min(qty, row.max_quantity || qty))))}>买</button>
        </div>
      ))}
      {tab === 'sell' && sheet.bag.map((item) => (
        <div key={item.slot} class="list row" data-sell-slot={item.slot} style={{ flexDirection: 'row', alignItems: 'center', gap: '10px' }}>
          <span class="slot"><ItemIcon iconId={item.icon_id} name={item.name} /></span>
          <span style={{ flex: 1 }} class="name">{item.name}{item.quantity > 1 ? ` ×${item.quantity}` : ''}</span>
          <button class="chip" data-action="sell" onClick={() => driver.act((f) => f.sell_item(item.slot, Math.min(qty, item.quantity)))}>卖</button>
        </div>
      ))}
    </Sheet>
  );
}

/** System notices (facade + server answers) as short toasts. */
export function Toasts({ notices, chat }: { notices: string[]; chat: string[] }) {
  const seen = useRef<{ n: string[]; c: string[] } | null>(null);
  const [shown, setShown] = useState<{ id: number; text: string }[]>([]);
  const id = useRef(0);
  const push = (texts: string[]) => {
    const add = texts.slice(-3).map((text) => ({ id: ++id.current, text }));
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
      seen.current = { n: [...notices], c: [...chat] };
      return;
    }
    const fresh = [
      ...newer(seen.current.n, notices),
      ...newer(seen.current.c, chat).filter((l) => l.startsWith('【系】')).map((l) => l.slice(3)),
    ];
    seen.current = { n: [...notices], c: [...chat] };
    if (fresh.length) push(fresh);
  }, [notices.length, chat.length, notices.at(-1), chat.at(-1)]);
  return (
    <div class="toasts" data-hud="toasts" aria-live="polite">
      {shown.map((t) => <div key={t.id} class="toast" data-toast={t.id}>{t.text}</div>)}
    </div>
  );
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

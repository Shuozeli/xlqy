import { useState } from 'preact/hooks';
import { BAG_PAGE_SIZE, BAG_CAPACITY, STORE_CAPACITY } from '../../app/bag';
import type { ItemRowView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';

export function useItemPages(rows: ItemRowView[], capacity: number) {
  const [page, setPage] = useState(() => Math.floor((rows[0]?.slot ?? 0) / BAG_PAGE_SIZE));
  const [text, setText] = useState('');
  const q = text.trim().toLowerCase();
  const matches = q ? rows.filter(r => r.name.toLowerCase().includes(q)) : rows;
  const count = q ? Math.max(1, Math.ceil(matches.length / BAG_PAGE_SIZE)) : capacity / BAG_PAGE_SIZE;
  const current = Math.min(page, count - 1);
  const start = current * BAG_PAGE_SIZE;
  const visible = q ? matches.slice(start, start + BAG_PAGE_SIZE)
    : rows.filter(r => r.slot >= start && r.slot < start + BAG_PAGE_SIZE);
  const counts = Array<number>(count).fill(0);
  if (!q) for (const row of rows) counts[Math.floor(row.slot / BAG_PAGE_SIZE)]++;
  const controls = <>
    <div class="choices" style={{ marginBottom:'8px' }}>
      <input class="chip" style={{ minWidth:0, flex:1 }} aria-label="搜索物品" placeholder="搜索全部页"
        value={text} onInput={e => {setText(e.currentTarget.value); setPage(0);}} />
      <select class="chip" aria-label="页码" value={current} onChange={e => setPage(Number(e.currentTarget.value))}>
        {counts.map((n,i) => <option value={i} key={i}>{i+1}/{count} 页{q ? '' : ' · '+n+' 组'}</option>)}
      </select>
    </div>
    {!visible.length && <p class="meta">{q ? '没有匹配物品' : '本页为空'}</p>}
  </>;
  return {visible, controls};
}

type Pick = {slot:number; guard:string; name:string; quantity:number};
function pick(row: ItemRowView): Pick {
  return {slot:row.slot, guard:row.discard_guard, name:row.name, quantity:row.quantity};
}
export function TransferRows({rows,deposit,driver}: {rows:ItemRowView[]; deposit:boolean; driver:GameDriver}) {
  const {visible,controls} = useItemPages(rows, deposit ? BAG_CAPACITY : STORE_CAPACITY);
  const [picks,setPicks] = useState<Pick[] | null>(null);
  const [review,setReview] = useState(false);
  const label = deposit ? '存入' : '取出';
  const selected = new Set(picks?.map(p => p.slot));
  const pageFull = visible.length > 0 && visible.every(r => selected.has(r.slot));
  const extra = visible.filter(r => !selected.has(r.slot));
  const stale = picks?.some(p => !rows.some(r => r.slot === p.slot && r.discard_guard === p.guard));
  function submit(batch: Pick[]) {
    if (!batch.length || batch.length > BAG_PAGE_SIZE || stale) return;
    const slots = Uint16Array.from(batch, row => row.slot);
    const guards = BigUint64Array.from(batch.map(row => BigInt(row.guard)));
    driver.act(f => f.store_batch(deposit,slots,guards));
    setReview(false);
    setPicks(null);
  }
  const valid = (r:ItemRowView) => !!r.discard_guard && r.discard_guard !== '0';
  return <>
    {controls}
    <div class="choices">
      <button class="chip" data-action="batch" onClick={() => {setPicks(picks ? null : []);setReview(false);}}>
        {picks ? '取消多选' : '批量'+label}
      </button>
      {picks && !review && <>
        <button class="chip" data-action="page" disabled={!visible.length || selected.size+extra.length>BAG_PAGE_SIZE || !extra.every(valid)}
          onClick={() => setPicks(pageFull ? picks.filter(p => !visible.some(r => r.slot===p.slot)) : [...picks,...extra.map(pick)])}>
          {pageFull ? '取消本页' : '全选本页'}
        </button>
        <button class="chip" data-action="review" disabled={!picks.length || !!stale} onClick={() => setReview(true)}>
          {label} {picks.length}/{BAG_PAGE_SIZE} 组
        </button>
      </>}
    </div>
    {stale && <p role="alert">所选物品已变化，请取消多选后重新选择。</p>}
    {review && picks && !stale && <div class="quest">
      <p>{label} {picks.length} 组，优先叠放，空间不足则整批取消。</p>
      <p>{picks.map(p => p.name+' ×'+p.quantity).join('、')}</p>
      <button class="chip" data-action="confirm" onClick={() => submit(picks)}>确认{label}</button>
      <button class="chip" onClick={() => setReview(false)}>返回选择</button>
    </div>}
    {!review && visible.map(r => <div class="list row" key={r.slot} data-storage-slot={r.slot}
      style={{ flexDirection:'row', alignItems:'center', gap:'8px' }}>
      <span class="slot"><IconCanvas iconKey={`item:${r.icon_id || r.name}`} label={r.name}/></span>
      <span class="name" style={{flex:1}}>#{r.slot+1} {r.name} ×{r.quantity}</span>
      {picks ? <button class="chip" data-action="pick" aria-pressed={selected.has(r.slot)}
        disabled={!valid(r) || (!selected.has(r.slot) && picks.length>=BAG_PAGE_SIZE)}
        onClick={() => setPicks(selected.has(r.slot) ? picks.filter(p=>p.slot!==r.slot) : [...picks,pick(r)])}>
        {selected.has(r.slot) ? '已选' : '选择'}
      </button> : <button class="chip" data-action={deposit ? 'deposit':'withdraw'} disabled={!valid(r)} onClick={() => submit([pick(r)])}>{label}</button>}
    </div>)}
  </>;
}

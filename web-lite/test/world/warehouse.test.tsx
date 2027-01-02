import { render } from 'preact';
import { act } from 'preact/test-utils';
import { expect, it, vi } from 'vitest';
import { firstEmptyBagSlot } from '../../src/app/bag';
import type { GameDriver } from '../../src/app/driver';
import type { WebFacade, SheetView, SceneView } from '../../src/generated/facade/xlqy_web_facade.js';
import { WarehouseSheet } from '../../src/ui/world/Services';
import { BagSheet } from '../../src/ui/world/Sheets';
vi.mock('../../src/ui/world/IconCanvas', () => ({IconCanvas: () => null}));
const item = (slot:number,guard='18446744073709551615') => ({slot,name:'材料'+slot,quantity:2,discard_guard:guard,detail:[]});
function setup() {
  const root=document.createElement('div');
  const store_batch=vi.fn(),move_item=vi.fn();
  const driver={act:(fn:(f: WebFacade)=>void)=>fn({store_batch,move_item} as unknown as WebFacade)} as unknown as GameDriver;
  const draw=(warehouse=[item(0),item(1999)])=>{
    const sheet={warehouse,bag:[item(999)]} as unknown as SheetView;
    act(()=>render(<WarehouseSheet sheet={sheet} driver={driver} scene={{player:{}} as SceneView}/>,root));
  };
  const click=(sel:string)=>act(()=>root.querySelector<HTMLButtonElement>(sel)!.click());
  const page=(n:number)=>act(()=>{
    const select=root.querySelector('select')!;
    select.value=String(n-1); select.dispatchEvent(new Event('change',{bubbles:true}));
  });
  return {root,driver,draw,click,page,store_batch,move_item};
}
it('batches the first and last warehouse slots without narrowing guards',()=>{
  const {draw,click,page,store_batch}=setup();
  draw();click('[data-action=batch]');click('[data-action=pick]');page(50);click('[data-action=page]');
  click('[data-action=review]');expect(store_batch).not.toHaveBeenCalled();
  click('[data-action=confirm]');
  expect(store_batch).toHaveBeenCalledWith(false,new Uint16Array([0,1999]),new BigUint64Array([2n**64n-1n,2n**64n-1n]));
});
it('blocks stale confirmations and clears picks on direction changes',()=>{
  const {root,draw,click,store_batch}=setup();
  draw();click('[data-action=batch]');click('[data-action=pick]');click('[data-action=review]');
  draw([item(0,'88')]);expect(root.querySelector('[data-action=confirm]')).toBeNull();
  expect(root.querySelector('[role=alert]')).toBeTruthy();click('[data-tab=bag-items]');
  click('[data-action=deposit]');expect(store_batch).toHaveBeenCalledWith(true,new Uint16Array([999]),new BigUint64Array([2n**64n-1n]));
});
it('never silently truncates the next selection past 40',()=>{
  const {root,draw,click,page}=setup();
  draw(Array.from({length:41},(_,i)=>item(i)));click('[data-action=batch]');click('[data-action=page]');page(2);
  expect(root.querySelector<HTMLButtonElement>('[data-action=pick]')!.disabled).toBe(true);
  expect(root.querySelector<HTMLButtonElement>('[data-action=page]')!.disabled).toBe(true);
});
it('keeps a 1-based target in the bag UI and refuses slot 1001',()=>{
  const {root,driver,click,move_item}=setup();
  const sheet={bag:[item(256)]} as unknown as SheetView;
  act(()=>render(<BagSheet sheet={sheet} driver={driver} onClose={()=>{}}/>,root));
  act(()=>Array.from(root.querySelectorAll('button')).find(b=>b.textContent==='更多')!.click());
  const type=(v:string)=>act(()=>{const input=root.querySelector<HTMLInputElement>('[aria-label^=目标格号]')!;input.value=v;input.dispatchEvent(new Event('input',{bubbles:true}));});
  type('1001');expect(root.querySelector<HTMLButtonElement>('[data-action=move-item]')!.disabled).toBe(true);
  type('1000');click('[data-action=move-item]');expect(move_item).toHaveBeenCalledWith(256,999);
  const full=Array.from({length:1000},(_,slot)=>({slot}));
  expect(firstEmptyBagSlot(full)).toBeNull();expect(firstEmptyBagSlot(full.slice(0,999))).toBe(999);
});

import { render } from 'preact';
import { act } from 'preact/test-utils';
import { expect, it, vi } from 'vitest';
import type { GameDriver } from '../../src/app/driver';
import type { SheetView, WebFacade, AssistantConfigView, SceneView } from '../../src/generated/facade/xlqy_web_facade.js';
import { BagSheet } from '../../src/ui/world/Sheets';
import { AssistantFiltersTab } from '../../src/ui/world/AssistantSettings';
vi.mock('../../src/ui/world/IconCanvas', () => ({ IconCanvas: () => null }));
const discard = vi.fn();
const all = vi.fn();
const v3_recycle_all = vi.fn();
const v3_update_filter_rule = vi.fn();
const driver = {act: (fn: (f:WebFacade)=>void) => fn({discard_item:discard,assistant_select_all_grades:all,v3_recycle_all,v3_update_filter_rule} as unknown as WebFacade)} as unknown as GameDriver;
it('preserves the selected server stamp and cancels a replaced stack', () => {
  const root = document.createElement('div');
  const draw = (guard:string) => {
    const sheet = {bag:[{slot:199, name:'物品', quantity:2, discard_guard:guard, detail:[]}]} as unknown as SheetView;
    act(()=>render(<BagSheet sheet={sheet} driver={driver} onClose={()=>{}}/>,root));
  };
  const click = (name:string) => act(()=>Array.from(root.querySelectorAll('button')).find(b=>b.textContent===name)!.click());
  draw('2');
  click('更多'); click('丢弃');
  expect(root.textContent).toContain('物品×2');
  draw('18446744073709551615');
  expect(root.querySelector('[data-action="drop-confirm"]')).toBeNull();
  expect(discard).not.toHaveBeenCalled();
  click('取消'); click('销毁'); click('确认销毁');
  expect(discard).toHaveBeenCalledWith(199,'18446744073709551615',true);
});
it('exposes one-click recycle and auto-recycle rules inside BagSheet', () => {
  const root = document.createElement('div');
  const sheet = {bag:[]} as unknown as SheetView;
  act(()=>render(<BagSheet sheet={sheet} driver={driver} onClose={()=>{}}/>,root));
  act(()=>root.querySelector<HTMLButtonElement>('[data-action="recycle-all"]')!.click());
  expect(v3_recycle_all).toHaveBeenCalledOnce();
  act(()=>root.querySelector<HTMLButtonElement>('[data-action="toggle-recycle-rule"]')!.click());
  act(()=>root.querySelector<HTMLButtonElement>('[data-action="save-filter-rule"]')!.click());
  expect(v3_update_filter_rule).toHaveBeenCalledOnce();
});
it('offers select all and explains empty name filters',()=>{
  const root=document.createElement('div');
  const config={editable:true,synchronized:true,pages:{attack_grades:Array.from({length:5},(_,i)=>({on:false,key:String(i)})),legacy_filters:[],filters:[{activity:4,enabled:true,lines:''}]}} as unknown as AssistantConfigView;
  render(<AssistantFiltersTab config={config} driver={driver} scene={{entities:[]} as unknown as SceneView}/>,root);
  expect(root.textContent).toContain('名单为空');
  Array.from(root.querySelectorAll('button')).find(b=>b.textContent==='恢复全选')!.click();
  expect(all).toHaveBeenCalledOnce();
});

import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:900,height:600});
const logs=[]; p.on('console', m=>logs.push(m.text()));
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,8000)); // let state (bag/equip) arrive
const S = async()=>{ return await p.evaluate(()=>{try{return JSON.parse(window.xlqy_ui_state())}catch(e){return null}}); };
const D = async(s)=>{ await p.evaluate((x)=>window.xlqy_ui(x), s); await new Promise(r=>setTimeout(r,250)); return S(); };
let pass=0,fail=0;const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};

console.log('bag:', await p.evaluate(()=>{try{return JSON.parse(window.xlqy_state()).bag.map(x=>({i:x.i,name:x.name,eq:x.equippable}))}catch(e){return e+''}}));

// 1. window open/close state machine
let s = await D('toggle:Inventory');
chk(s.open.includes('Inventory'), `toggle 背包 → open=${JSON.stringify(s.open)}`);
s = await D('toggle:Inventory');
chk(!s.open.includes('Inventory'), `toggle 背包 again → closed, open=${JSON.stringify(s.open)}`);
// 2. multi-window + z-order
await D('open:Character'); s = await D('open:Skill');
chk(s.open.includes('Character')&&s.open.includes('Skill'), `多窗同开 open=${JSON.stringify(s.open)}`);
chk(JSON.stringify(s.z_order.slice(-2))==='["Character","Skill"]', `z序=打开顺序 ${JSON.stringify(s.z_order)}`);
s = await D('close:Character');
chk(!s.open.includes('Character')&&s.open.includes('Skill'), `关角色留技能 open=${JSON.stringify(s.open)}`);
// 3. cursor pick up
s = await D('slotclick:Bag:0');
chk(s.carried && s.carried.source==='Bag:0', `拿起 Bag:0 → carried source=${s.carried?.source} name=${s.carried?.name}`);
// 4. cursor swap (bag→bag: 交换，光标变成 Bag:1 的物品)
s = await D('slotclick:Bag:1');
chk(s.carried && s.carried.source==='Bag:1', `交换到 Bag:1 → 手里变 ${s.carried?.name} (source ${s.carried?.source})`);
// 5. cancel
s = await D('cancel');
chk(!s.carried, `取消 → 手里空 carried=${JSON.stringify(s.carried)}`);
// 6. equip: 拿起可装备的 暗龙冠(Bag:1) → 落到 Equip:0 → 发 equip 动作 + 手里空
await D('slotclick:Bag:1');
const beforeLen = logs.filter(l=>l.includes('[→server]')&&l.includes('equip')).length;
s = await D('slotclick:Equip:0');
const equipSent = logs.filter(l=>l.includes('[→server]')&&l.includes('equip')).length > beforeLen;
chk(!s.carried, `装备后手里空 carried=${JSON.stringify(s.carried)}`);
chk(equipSent, `落到装备槽 → 发出 equip 动作`);
console.log(fail===0?'✅ PASS':'❌ FAIL',`${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

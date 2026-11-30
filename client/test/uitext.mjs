import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:900,height:600});
p.on('console', m=>{ const t=m.text(); if(t.includes('[←server]')||t.includes('[→server]')) {} });
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,8000)); // let bag/equip snapshot arrive
const T = async()=> await p.evaluate(()=>{try{return window.xlqy_ui_text()}catch(e){return 'ERR '+e}});
const D = async(s)=>{ await p.evaluate((x)=>window.xlqy_ui(x), s); await new Promise(r=>setTimeout(r,250)); };

console.log('=== initial (all closed) ===');
console.log(await T());

await D('open:Character');
await D('open:Inventory');
console.log('\n=== after open:Character + open:Inventory ===');
console.log(await T());

await D('slotclick:Bag:1');
console.log('\n=== after slotclick:Bag:1 (拿起) ===');
console.log(await T());

await D('open:Skill');
await D('open:Task');
console.log('\n=== after open:Skill + open:Task ===');
console.log(await T());

let t = await T();
let pass=0,fail=0; const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};
chk(t.includes('光标'), 'text 含 光标 段');
chk(t.includes('角色')||t.includes('人物'), 'text 含 角色窗');
chk(t.includes('背包'), 'text 含 背包窗');
chk(t.includes('技能'), 'text 含 技能窗');
chk(t.includes('任务'), 'text 含 任务窗');
console.log(fail===0?'✅ PASS':'❌ FAIL',`${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

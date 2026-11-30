import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1000,height:750});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
const S=async()=>p.evaluate(()=>{try{return JSON.parse(window.xlqy_ui_state()).open}catch(e){return null}});
const D=async(s)=>{await p.evaluate((x)=>window.xlqy_ui(x),s); await new Promise(r=>setTimeout(r,400)); return S();};
let pass=0,fail=0;const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};
let o=await D('toggle:Character'); chk(o.includes('Character'), `开角色 → ${JSON.stringify(o)}`);
o=await D('toggle:Inventory'); chk(o.includes('Character')&&o.includes('Inventory'), `多窗同开 → ${JSON.stringify(o)}`);
await p.screenshot({path:'uilive-2win.png'});
o=await D('toggle:Character'); chk(!o.includes('Character')&&o.includes('Inventory'), `关角色留背包 → ${JSON.stringify(o)}`);
o=await D('toggle:Inventory'); chk(o.length===0, `全关 → ${JSON.stringify(o)}`);
console.log(fail===0?'✅ PASS':'❌ FAIL',`${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

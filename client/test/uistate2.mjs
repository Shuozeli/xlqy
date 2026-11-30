// Verify the doc-driven state additions: 加点暂存 / TaskQuery 窗 / 技能页.
import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:900,height:600});
const sent=[]; p.on('console', m=>{const t=m.text(); if(t.includes('[→server]'))sent.push(t);});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,8000));
const S = async()=> await p.evaluate(()=>{try{return JSON.parse(window.xlqy_ui_state())}catch(e){return null}});
const D = async(s)=>{ await p.evaluate((x)=>window.xlqy_ui(x), s); await new Promise(r=>setTimeout(r,200)); return S(); };
let pass=0,fail=0;const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};

// 1. 加点暂存: alloc 三次不发服务器，只累积 pending_alloc
sent.length=0;
let s = await D('alloc:Str'); s = await D('alloc:Str'); s = await D('alloc:Body');
chk(JSON.stringify(s.pending_alloc)==='[2,0,1,0]', `暂存 力×2 体×1 → ${JSON.stringify(s.pending_alloc)}`);
chk(sent.filter(x=>x.includes('alloc')).length===0, `暂存期间未发服务器 (发出 ${sent.filter(x=>x.includes('alloc')).length})`);
// 2. 取消 → 清空
s = await D('cancelalloc');
chk(JSON.stringify(s.pending_alloc)==='[0,0,0,0]', `取消 → 清空 ${JSON.stringify(s.pending_alloc)}`);
// 3. 再暂存 + 确定 → 发服务器 + 清空
await D('alloc:Cel'); await D('alloc:Cel'); await D('alloc:Soul');
sent.length=0;
s = await D('confirmalloc');
const allocSent = sent.filter(x=>x.includes('alloc'));
chk(JSON.stringify(s.pending_alloc)==='[0,0,0,0]', `确定后清空 ${JSON.stringify(s.pending_alloc)}`);
chk(allocSent.some(x=>x.includes('celerity'))&&allocSent.some(x=>x.includes('soul')), `确定 → 发 celerity+soul (${allocSent.length} 条)`);

// 4. TaskQuery 窗: task:Query 打开独立窗 (本地，不发服务器)
sent.length=0;
s = await D('task:Query');
chk(s.open.includes('TaskQuery'), `查询 → 打开 TaskQuery 窗 open=${JSON.stringify(s.open)}`);
chk(sent.length===0, `打开查询窗未发服务器 (发 ${sent.length})`);
// 5. 选行 + 自动寻找 → 发 autofind + 关窗
await D('queryrow:2');
sent.length=0;
s = await D('autofind');
chk(!s.open.includes('TaskQuery'), `自动寻找后关窗 open=${JSON.stringify(s.open)}`);
chk(sent.some(x=>x.includes('autofind')), `自动寻找 → 发 autofind (idx=2)`);

// 6. 技能页切换 (本地)
s = await D('skillpage:3');
chk(s!==null, `skillpage:3 dispatched ok`);

console.log(fail===0?'✅ PASS':'❌ FAIL',`${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

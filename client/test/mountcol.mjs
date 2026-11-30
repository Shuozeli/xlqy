import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
const cells=async()=>p.evaluate(()=>{try{return JSON.parse(window.xlqy_render()).terrain_cells}catch(e){return -1}});
const mounted=async()=>p.evaluate(()=>{try{return JSON.parse(window.xlqy_state()).char.mount}catch(e){return null}});
// ensure unmounted
if(await mounted()){ await p.evaluate(()=>window.xlqy_cmd('mount')); await new Promise(r=>setTimeout(r,1800)); }
const foot=await cells(); const fm=await mounted();
await p.evaluate(()=>window.xlqy_cmd('mount')); await new Promise(r=>setTimeout(r,1800));
const mnt=await cells(); const mm=await mounted();
console.log(`client blocked cells: foot(mount=${fm})=${foot}  mounted(mount=${mm})=${mnt}  Δ=${foot-mnt}`);
let pass=0,fail=0;const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};
chk(fm===false && mm===true, 'mount state toggled on client');
chk(mnt < foot, `mounted has FEWER blocked cells (rivers passable): ${mnt} < ${foot}`);
chk(mnt > 0, 'walls/houses still block when mounted');
console.log(fail===0?'✅ PASS':'❌ FAIL', `${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

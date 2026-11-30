import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
const rnd=async()=>p.evaluate(()=>{try{const r=JSON.parse(window.xlqy_render());return{px:r.camera?.player_x,py:r.camera?.player_y}}catch(e){return null}});
const srv=async()=>p.evaluate(()=>{try{const c=JSON.parse(window.xlqy_state()).char;return{x:c.x,y:c.y}}catch(e){return null}});
const s0=await srv(); console.log('spawn',s0);
// walk east ~1500 (known-open road from spawn)
await p.evaluate(([x,y])=>window.xlqy_cmd(`walk ${x} ${y}`),[s0.x+1500, s0.y]);
let maxPx=s0.x, snapBack=false, maxDiv=0, samples=[];
for(let i=0;i<20;i++){ await new Promise(r=>setTimeout(r,200));
  const r=await rnd(), s=await srv();
  if(r.px < maxPx - 300) snapBack=true;
  maxPx=Math.max(maxPx,r.px); maxDiv=Math.max(maxDiv, Math.abs(r.px-s.x)); samples.push(Math.round(r.px)); }
const moved=maxPx-s0.x;
console.log('samples:', samples.join(' '));
let pass=0,fail=0;const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};
chk(moved>800, `walked a real distance east (Δ=${Math.round(moved)})`);
chk(!snapBack, 'no snap-back during the walk');
chk(maxDiv<350, `client leashed to server (max divergence ${Math.round(maxDiv)})`);
console.log(fail===0?'✅ PASS':'❌ FAIL',`${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

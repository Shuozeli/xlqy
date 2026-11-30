import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1280,height:720}); // LANDSCAPE desktop window
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
const rnd=async()=>p.evaluate(()=>{try{const r=JSON.parse(window.xlqy_render());return{mobile:r.hud?.mobile,radial:r.hud?.radial_slots,px:r.camera?.player_x,py:r.camera?.player_y}}catch(e){return null}});
const srv=async()=>p.evaluate(()=>{try{const c=JSON.parse(window.xlqy_state()).char;return{x:c.x,y:c.y}}catch(e){return null}});
let pass=0,fail=0;const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};
const r0=await rnd();
chk(r0.mobile===true, `mobile HUD on a 1280×720 desktop window (mobile=${r0.mobile})`);
chk(r0.radial>=0, `radial dock present (下马/坐骑 button available), slots=${r0.radial}`);
// walk far and watch for snap-back / leash
const s0=await srv();
await p.evaluate(([x,y])=>window.xlqy_cmd(`walk ${x} ${y}`),[s0.x+3000, s0.y]);
let maxPx=-1, snapBack=false, maxDiverge=0, samples=[];
for(let i=0;i<25;i++){
  await new Promise(r=>setTimeout(r,200));
  const r=await rnd(), s=await srv();
  if(r.px < maxPx - 300) snapBack=true;      // sudden backward jump = snap-back
  maxPx=Math.max(maxPx, r.px);
  maxDiverge=Math.max(maxDiverge, Math.abs(r.px - s.x));
  samples.push(Math.round(r.px));
}
const moved = maxPx - s0.x;
console.log('client px samples:', samples.join(' '));
chk(moved>200, `player actually moved (Δ=${Math.round(moved)}, leash not falsely blocking)`);
chk(!snapBack, 'no snap-back (no sudden >300 backward jump while walking)');
chk(maxDiverge<350, `client stays leashed to server (max divergence ${Math.round(maxDiverge)} < 350)`);
console.log(fail===0?'✅ PASS':'❌ FAIL', `${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

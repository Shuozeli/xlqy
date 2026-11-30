import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
const rd=async()=>p.evaluate(()=>{try{return JSON.parse(window.xlqy_render()).hud?.radial||[]}catch(e){return []}});
const mana=async()=>p.evaluate(()=>{try{return JSON.parse(window.xlqy_state()).char.mana}catch(e){return -1}});
await p.evaluate(()=>window.xlqy_cmd('autoplay'));
console.log('autoplay on');
const shots=[]; const seen=new Set(); let firstCast=false;
for(let i=0;i<150 && shots.length<3;i++){
  const rad=await rd();
  const active=rad.filter(s=>s.pie_drawn);
  if(active.length && !firstCast){ firstCast=true; console.log('first cooldown seen at poll',i,'mana=',await mana()); }
  if(active.length){
    const key=active.map(s=>s.cd_frac.toFixed(2)).join(',');
    if(!seen.has(key)){ seen.add(key);
      const path=`mob-cd-${shots.length}.png`; await p.screenshot({path});
      shots.push({path, active:active.map(s=>({n:s.name,frac:+s.cd_frac.toFixed(2),cdr:s.cd_remaining,cdt:s.cd_total}))});
    }
  }
  await new Promise(r=>setTimeout(r,120));
}
console.log('captured', shots.length, 'cooldown frames:');
for(const s of shots) console.log(' ', s.path, JSON.stringify(s.active));
let pass=0,fail=0; const chk=(c,d)=>{ (c?pass++:fail++); console.log((c?'✓':'✗'),d); };
chk(shots.length>=1, 'captured >=1 cooldown frame');
chk(shots.some(s=>s.active.length>0), 'a slot drew the cooldown pie');
chk(shots.every(s=>s.active.every(a=>a.frac>0 && a.frac<=1)), 'all cd_frac in (0,1]');
chk(shots.every(s=>s.active.every(a=>Math.abs(a.frac - a.cdr/a.cdt)<0.02)), 'cd_frac == cd_remaining/cd_total');
console.log(fail===0?'✅ PASS':'❌ FAIL', `${pass}/${pass+fail}`);
await p.evaluate(()=>window.xlqy_cmd('autoplay'));
await b.close();
process.exit(fail===0?0:1);

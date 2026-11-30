import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
console.log('render:', await p.evaluate(()=>{try{const r=JSON.parse(window.xlqy_render());return JSON.stringify({radial:r.hud?.radial_slots,mobile:r.hud?.mobile})}catch(e){return String(e)}}));
console.log('loadout:', await p.evaluate(()=>{try{return JSON.stringify(JSON.parse(window.xlqy_state()).loadout?.map(s=>({n:s.name,cd:s.cd_remaining,ready:s.ready})))}catch(e){return String(e)}}));
await p.screenshot({path:'mob-radial.png'});
await b.close();

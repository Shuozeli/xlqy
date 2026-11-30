import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
const errs=[]; p.on('pageerror',e=>errs.push(String(e).slice(0,200)));
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,12000));
const rd=async k=>p.evaluate((k)=>{try{return JSON.parse(window.xlqy_render())[k]}catch(e){return String(e)}},k);
console.log('vfx before:', await rd('vfx_active'), 'action:', (await rd('player'))?.action);
await p.evaluate(()=>window.xlqy_cmd('cast 道家/符术/001'));
await new Promise(r=>setTimeout(r,150));
console.log('vfx after cast:', await rd('vfx_active'), 'action:', (await rd('player'))?.action);
await p.screenshot({path:'mob-vfx.png'});
await new Promise(r=>setTimeout(r,1500));
console.log('vfx after 1.5s (should be 0):', await rd('vfx_active'));
if(errs.length) console.log('ERRORS:', errs.slice(0,3));
await b.close();

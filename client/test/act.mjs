import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,12000));
const act=async()=>p.evaluate(()=>{try{return JSON.parse(window.xlqy_render()).player?.action}catch(e){return String(e)}});
const st=async()=>p.evaluate(()=>{try{const c=JSON.parse(window.xlqy_state()).char;return {x:c.x,y:c.y}}catch(e){return String(e)}});
console.log('idle action:', await act());
// walk far: target current pos + big delta
const s=await st(); console.log('pos',s);
await p.evaluate(([x,y])=>window.xlqy_cmd(`walk ${x} ${y}`),[s.x+1500,s.y+1500]);
await new Promise(r=>setTimeout(r,700));
console.log('moving action:', await act());
await new Promise(r=>setTimeout(r,4000));
// cast a skill
await p.evaluate(()=>window.xlqy_cmd('cast 道家/符术/001'));
await new Promise(r=>setTimeout(r,250));
console.log('cast action:', await act());
await b.close();

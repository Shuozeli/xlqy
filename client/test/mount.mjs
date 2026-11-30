import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
const info=async()=>p.evaluate(()=>{try{const c=JSON.parse(window.xlqy_state()).char;return{mount:c.mount,speed:c.speed}}catch(e){return null}});
// ensure mounted (server already toggled; ensure true)
let s=await info(); if(!s.mount){ await p.evaluate(()=>window.xlqy_cmd('mount')); await new Promise(r=>setTimeout(r,1500)); s=await info(); }
console.log('mounted state:', s);
await new Promise(r=>setTimeout(r,3000)); // let mount sprite load
await p.screenshot({path:'mob-mounted.png'});
// walk to see 骑行 + faster speed
const st=await p.evaluate(()=>{const c=JSON.parse(window.xlqy_state()).char;return{x:c.x,y:c.y}});
await p.evaluate(([x,y])=>window.xlqy_cmd(`walk ${x} ${y}`),[st.x, st.y-1200]);
await new Promise(r=>setTimeout(r,900));
await p.screenshot({path:'mob-mounted-move.png'});
console.log('done');
await b.close();

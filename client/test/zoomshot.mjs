import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage();
// 16:9 window → should letterbox to 4:3
await p.setViewportSize({width:1280,height:720});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,14000));
console.log('scale:', await p.evaluate(()=>{try{const r=JSON.parse(window.xlqy_render());return JSON.stringify({scale:r.camera?.scale,hud_scale:r.hud?.scale_x})}catch(e){return e+''}}));
await p.screenshot({path:'zoom-169.png'});
// 4:3 window → fills
await p.setViewportSize({width:1000,height:750});
await new Promise(r=>setTimeout(r,2500));
await p.screenshot({path:'zoom-43.png'});
console.log('done');
await b.close();

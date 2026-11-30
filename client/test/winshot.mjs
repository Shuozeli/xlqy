import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1280,height:800});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,6000));
await p.evaluate(()=>window.xlqy_cmd('window 背包')); await new Promise(r=>setTimeout(r,2500));
await p.screenshot({path:'win_bag.png'});
await p.evaluate(()=>window.xlqy_cmd('window 角色')); await new Promise(r=>setTimeout(r,2000));
await p.screenshot({path:'win_char.png'});
console.log('window shots saved');
await b.close();

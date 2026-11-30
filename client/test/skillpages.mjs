import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,12000));
await p.evaluate(()=>window.xlqy_cmd('window skill'));
for(const pg of [2,3,4]){
  await p.evaluate((n)=>window.xlqy_cmd('skillpage '+n), pg);
  await new Promise(r=>setTimeout(r,2200));
  await p.screenshot({path:`mob-skill-p${pg}.png`});
}
console.log('done');
await b.close();

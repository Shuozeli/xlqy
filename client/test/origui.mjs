import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1000,height:750}); // 800x600-ish desktop
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,14000));
console.log('mobile?', await p.evaluate(()=>{try{return JSON.parse(window.xlqy_render()).hud?.mobile}catch(e){return e+''}}));
await p.screenshot({path:'orig-hud.png'});
for(const [w,f] of [['角色','orig-char'],['背包','orig-bag'],['技能','orig-skill'],['任务','orig-task']]){
  await p.evaluate((x)=>window.xlqy_cmd('window '+({'角色':'char','背包':'bag','技能':'skill','任务':'quest'})[x]),w);
  await new Promise(r=>setTimeout(r,2200));
  await p.screenshot({path:f+'.png'});
  await p.evaluate(()=>window.xlqy_cmd('close'));
  await new Promise(r=>setTimeout(r,600));
}
console.log('done');
await b.close();

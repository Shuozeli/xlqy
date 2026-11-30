import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1280,height:800});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,7000));
const wins = [['Character','view-char.png'],['Inventory','view-bag.png'],['Skill','view-skill.png'],['Task','view-task.png']];
for(const [w,file] of wins){
  await p.evaluate(x=>window.xlqy_ui('toggle:'+x), w); await new Promise(r=>setTimeout(r,2000));
  const st = await p.evaluate(()=>window.xlqy_ui_state()).catch(()=>'');
  await p.screenshot({path:file});
  console.log(file, '| open:', (st||'').slice(0,120));
  await p.evaluate(x=>window.xlqy_ui('toggle:'+x), w); await new Promise(r=>setTimeout(r,600));
}
await b.close();

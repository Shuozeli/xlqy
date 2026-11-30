import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:420,height:900});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
await p.screenshot({path:'mob-world.png'});
console.log('render:', await p.evaluate(()=>{try{const r=JSON.parse(window.xlqy_render());return JSON.stringify({mobile:r.hud?.mobile,buttons:r.hud?.buttons_drawn,life:r.hud?.life_meter_frac,cells:r.map?.cells_drawn})}catch(e){return String(e)}}));
// open 角色 (character/attributes) panel
await p.evaluate(()=>window.xlqy_cmd('window char'));
await new Promise(r=>setTimeout(r,2500));
await p.screenshot({path:'mob-char.png'});
// open 背包 then screenshot
await p.evaluate(()=>window.xlqy_cmd('close'));
await p.evaluate(()=>window.xlqy_cmd('window bag'));
await new Promise(r=>setTimeout(r,2000));
await p.screenshot({path:'mob-bag.png'});
// open 技能 (skill book) — page 1, then page 2
await p.evaluate(()=>window.xlqy_cmd('close'));
await p.evaluate(()=>window.xlqy_cmd('window skill'));
await new Promise(r=>setTimeout(r,2500));
await p.screenshot({path:'mob-skill.png'});
// close skill, open log
await p.evaluate(()=>window.xlqy_cmd('close'));
await p.evaluate(()=>window.xlqy_cmd('log'));
await new Promise(r=>setTimeout(r,1200));
await p.screenshot({path:'mob-log.png'});
console.log('qbar render:', await p.evaluate(()=>{try{const r=JSON.parse(window.xlqy_render());return JSON.stringify({qbar:r.hud?.quickbar_drawn})}catch(e){return String(e)}}));
console.log('shots saved');
await b.close();

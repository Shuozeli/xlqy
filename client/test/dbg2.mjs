import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1000,height:750});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,13000));
console.log('render keys:', await p.evaluate(()=>{try{return Object.keys(JSON.parse(window.xlqy_render()))}catch(e){return 'ERR '+e}}));
console.log('render.open BEFORE:', await p.evaluate(()=>{try{return JSON.stringify(JSON.parse(window.xlqy_render()).open)}catch(e){return 'ERR'}}));
await p.evaluate(()=>window.xlqy_ui('toggle:Character'));
await new Promise(r=>setTimeout(r,600));
console.log('render.open AFTER toggle:Character:', await p.evaluate(()=>{try{return JSON.stringify(JSON.parse(window.xlqy_render()).open)}catch(e){return 'ERR'}}));
console.log('ui_state:', await p.evaluate(()=>{try{return window.xlqy_ui_state()}catch(e){return 'ERR'}}));
await b.close();

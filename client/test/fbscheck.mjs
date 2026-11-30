import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage();
const fbs = [];
p.on('console', m => { const t = m.text(); if (t.includes('[fbs') || t.includes('server')) fbs.push(t); });
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,9000));
// probe: open character window via the typed model, then read ui state
await p.evaluate(()=>window.xlqy_ui && window.xlqy_ui('toggle:Character')).catch(()=>{});
await new Promise(r=>setTimeout(r,1500));
console.log('=== [fbs]/server console lines ===');
for(const l of fbs.slice(0,20)) console.log(l);
console.log('=== count:', fbs.length, '===');
await b.close();

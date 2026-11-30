import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage();
const assetReqs = [];
p.on('response', r => { const u=r.url(); if(u.includes('/asset/')) assetReqs.push(r.status()+' '+u.split('/asset/')[1]); });
const fbs=[]; p.on('console',m=>{const t=m.text(); if(t.includes('[fbs'))fbs.push(t);});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
await new Promise(r=>setTimeout(r,9000));
// open character window to trigger portrait fetch
await p.evaluate(()=>window.xlqy_ui&&window.xlqy_ui('toggle:Character')).catch(()=>{});
await new Promise(r=>setTimeout(r,3000));
console.log('fbs:', fbs.join(' | ') || '(none)');
console.log('asset requests to :7003 ('+assetReqs.length+'):');
for(const a of assetReqs.slice(0,10)) console.log('  '+a);
await b.close();

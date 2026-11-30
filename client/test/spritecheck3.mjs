import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1280,height:800});
const cat=[]; p.on('console',m=>{const t=m.text(); if(t.includes('[fbs]'))cat.push(t.slice(0,120));});
const spr=[]; p.on('response',r=>{const u=r.url(); if(u.includes('/sprite/'))spr.push(r.status());});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
await new Promise(r=>setTimeout(r,8000));
await p.screenshot({path:'/tmp/fp.png'});                 // force paint → triggers texture loads
await new Promise(r=>setTimeout(r,4000));
await p.screenshot({path:'/tmp/fp2.png'});
await new Promise(r=>setTimeout(r,2000));
console.log('fbs:', cat.join(' | ')||'(none)');
console.log('/sprite:', spr.length, '200:', spr.filter(s=>s===200).length, 'codes:', [...new Set(spr)].join(','));
await b.close();

import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1280,height:800});
const reqs=[]; p.on('response',r=>{const u=r.url(); if(u.includes(':7003/')&&!u.includes('/ws'))reqs.push(r.status()+' '+u.split(':7003/')[1].slice(0,40));});
const errs=[]; p.on('console',m=>{const t=m.text(); if(/error|fail|refused/i.test(t))errs.push(t.slice(0,120));});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
await new Promise(r=>setTimeout(r,10000));
await p.screenshot({path:'/tmp/force-paint.png'}); // force a paint
await new Promise(r=>setTimeout(r,3000));
await p.screenshot({path:'/tmp/force-paint2.png'});
await new Promise(r=>setTimeout(r,2000));
console.log('http reqs to :7003 ('+reqs.length+'):');
for(const r of reqs.slice(0,12)) console.log('  '+r);
console.log('errors:', errs.slice(0,4).join(' || ')||'none');
await b.close();

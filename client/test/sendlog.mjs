import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:900,height:600});
const logs=[]; p.on('console', m => logs.push(m.text()));
await p.goto('http://localhost:8894/?component=main-panel',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,4000));
// issue server-bound actions via the console interface
await p.evaluate(()=>window.xlqy_cmd('rest'));
await p.evaluate(()=>window.xlqy_cmd('move 12000 9000'));
await new Promise(r=>setTimeout(r,1500));
const toServer = logs.filter(l=>l.includes('[→server]'));
console.log('[→server] events after xlqy_cmd(rest)/(move):');
toServer.forEach(l=>console.log('  ',l));
console.log(toServer.some(l=>l.includes('rest')) && toServer.some(l=>l.includes('move')) ? '✅ client→server logging works' : '❌ FAIL');
await b.close();

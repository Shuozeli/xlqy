import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:900,height:600});
const logs=[];
p.on('console', m => logs.push(m.text()));
// preview mode via URL
await p.goto('http://localhost:8894/?component=quick-skills',{waitUntil:'domcontentloaded'});
for(let i=0;i<40;i++){ if(await p.evaluate(()=>window.xlqy_ready===true).catch(()=>0)) break; await new Promise(r=>setTimeout(r,500)); }
await new Promise(r=>setTimeout(r,6000));
await p.screenshot({path:'preview-shell.png'});
const render = await p.evaluate(()=>{try{return JSON.parse(window.xlqy_render())}catch(e){return null}});
const comps = await p.evaluate(()=>{try{return window.xlqy_components()}catch(e){return 'ERR'}});
const toServer = logs.filter(l=>l.includes('[→server]'));
const fromServer = logs.filter(l=>l.includes('[←server]'));
const previewLog = logs.filter(l=>l.includes('[preview]'));
console.log('render.preview =', render?.preview, '| registered =', JSON.stringify(render?.registered));
console.log('xlqy_components() =', comps);
console.log('[preview] logs:', previewLog.slice(0,2));
console.log('[→server] count:', toServer.length, 'e.g.', toServer.slice(0,2));
console.log('[←server] count:', fromServer.length, 'e.g.', fromServer.slice(0,2).map(s=>s.slice(0,80)));
let pass=0,fail=0;const chk=(c,d)=>{(c?pass++:fail++);console.log((c?'✓':'✗'),d)};
chk(render?.preview==='quick-skills', 'preview mode active from ?component= URL');
chk(fromServer.length>0, 'server→client events logged to console');
chk(toServer.length>0, 'client→server events logged to console');
chk(comps==='[]', 'component registry exposed (empty for now)');
// runtime switch
await p.evaluate(()=>window.xlqy_component('main-panel'));
await new Promise(r=>setTimeout(r,1500));
const r2 = await p.evaluate(()=>{try{return JSON.parse(window.xlqy_render()).preview}catch(e){return null}});
chk(r2==='main-panel', 'xlqy_component() runtime switch works');
console.log(fail===0?'✅ PASS':'❌ FAIL',`${pass}/${pass+fail}`);
await b.close(); process.exit(fail===0?0:1);

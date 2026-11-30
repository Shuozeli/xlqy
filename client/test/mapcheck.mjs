import { chromium } from 'playwright';
const b = await chromium.launch({headless:true,args:['--no-sandbox','--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const p = await b.newPage(); await p.setViewportSize({width:1280,height:800});
const cats={map:0,tiles:0,scene:0,sprite:0,mapimg:0,other:0};
const failedScene=[];
p.on('response',r=>{const u=r.url(); if(!u.includes(':7003/'))return;
  if(u.includes('/map/'))cats.map++; else if(u.includes('/assets/tiles/'))cats.tiles++;
  else if(u.includes('/assets/img/')){cats.scene++;if(!r.ok())failedScene.push(`${r.status()} ${u}`);}
  else if(u.includes('/assets/maps/'))cats.mapimg++; else if(u.includes('/sprite/'))cats.sprite++; else cats.other++;});
const fbs=[]; p.on('console',m=>{const t=m.text(); if(t.includes('[fbs]'))fbs.push(t.slice(0,90));});
await p.goto('http://localhost:8894/',{waitUntil:'domcontentloaded'});
await new Promise(r=>setTimeout(r,9000));
await p.screenshot({path:'/tmp/mp.png'}); await new Promise(r=>setTimeout(r,4000));
await p.screenshot({path:'/tmp/mp2.png'}); await new Promise(r=>setTimeout(r,2000));
const render = await p.evaluate(() => {
  try {
    const value = JSON.parse(window.xlqy_render());
    return {map:value.map, objects:value.objects};
  } catch {
    return null;
  }
});
console.log('fbs:', fbs.join(' | ')||'(none)');
console.log('requests to :7003:', JSON.stringify(cats));
console.log('render:', JSON.stringify(render));
const sceneOk=(render?.objects?.visible??0)>0&&(render?.objects?.drawn??0)>0&&failedScene.length===0;
console.log(sceneOk?'✓ scene objects loaded and drawn':'✗ scene object regression', failedScene.slice(0,3));
await b.close();
if(!sceneOk)process.exit(1);

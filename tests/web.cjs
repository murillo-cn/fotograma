const {chromium}=require('playwright');const http=require('http');
const call=(c,a={})=>new Promise((ok,no)=>{const b=JSON.stringify(a);const r=http.request({port:47990,path:'/'+c,method:'POST',headers:{'x-fotograma':1,'content-length':Buffer.byteLength(b)}},s=>{let d='';s.on('data',x=>d+=x);s.on('end',()=>ok(JSON.parse(d||'null')))});r.on('error',no);r.end(b)});
(async()=>{for(let i=0;i<60;i++){try{await call('snapshot');break}catch{await new Promise(r=>setTimeout(r,200))}}
const p=await call('pairing'); // suba o motor com FOTOGRAMA_WEB= (vazio)
console.log('qr',!!p.app.svg,!!p.browser.svg,p.app.url?.replace(/t=.*/,'t=…'));
const b=await chromium.launch({args:['--use-fake-ui-for-media-stream','--use-fake-device-for-media-stream']});const c=await b.newContext({ignoreHTTPSErrors:true,viewport:{width:390,height:844}});const g=await c.newPage();
g.on('console',m=>console.log('page',m.text()));g.on('pageerror',e=>console.log('pageerr',e.message));
const base='https://127.0.0.1:47803';const bad=await g.goto(base+'/?t=errado');console.log('token errado',bad.status());
await g.goto(base+'/'+new URL(p.browser.url).search);console.log('h264?',await g.evaluate(async()=>(await VideoEncoder.isConfigSupported({codec:'avc1.42e028',width:1280,height:720,bitrate:5e6,avc:{format:'annexb'}})).supported));
await g.selectOption('#res','1280x720x30');await g.click('#go');await new Promise(r=>setTimeout(r,5000));console.log(await g.textContent('#info'));
const s=await call('snapshot');for(const e of s.events)if(['connected','stats','decoder','hello','disconnected'].includes(e.event))console.log(JSON.stringify(e).slice(0,420));
await b.close();await new Promise(r=>setTimeout(r,1000));console.log((await call('snapshot')).events.find(e=>e.event=='disconnected'));})().catch(e=>{console.log(e);process.exit(1)});

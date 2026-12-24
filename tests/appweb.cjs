// App web: página em outro endereço, vídeo por WebRTC direto ao motor real. Suba antes: FOTOGRAMA_WEB=http://localhost:8099/ <cli> bridge 47990
let pw, channel; try { pw = require('playwright'); } catch { pw = require('playwright-core'); channel = 'msedge'; } // no Windows usa o Edge instalado
const { chromium } = pw, http = require('http'), fs = require('fs'), path = require('path');
let fails = 0, n = 0; const ok = (t, c, x = '') => { n++; if (!c) fails++; console.log(c ? 'ok  ' : 'FALHA', t, x); }, sleep = ms => new Promise(r => setTimeout(r, ms));
const call = (c, a = {}) => new Promise((y, no) => { const b = JSON.stringify(a), r = http.request({ port: 47990, path: '/' + c, method: 'POST', headers: { 'x-fotograma': 1, 'content-length': Buffer.byteLength(b) } }, s => { let d = ''; s.on('data', x => d += x); s.on('end', () => y(JSON.parse(d || 'null'))); }); r.on('error', no); r.end(b); });
const event = async k => (await call('snapshot')).events.find(e => e.event === k), until = async (f, s = 15) => { for (let i = 0; i < s * 5; i++) { const v = await f(); if (v) return v; await sleep(200); } };
const asked = [], site = http.createServer((q, r) => { asked.push(q.url); const f = path.join(__dirname, '../engine/web', q.url.split('?')[0] === '/' ? 'index.html' : q.url); fs.existsSync(f) ? r.end(fs.readFileSync(f)) : r.writeHead(404).end(); }).listen(8099);
(async () => {
  for (let i = 0; i < 60; i++) { try { await call('snapshot'); break; } catch { await sleep(200); } }
  const p = await call('pairing'), url = p.browser.url; ok('QR aponta para o app web', p.webApp && url.startsWith('http://localhost:8099/#'), url.replace(/t=.*/, 't=…'));
  const b = await chromium.launch({ channel, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'] });
  const open = async (u, wait = 0) => { const c = await b.newContext({ viewport: { width: 390, height: 844 } }), g = await c.newPage(); await g.addInitScript(d => { const m = navigator.mediaDevices, o = m.getUserMedia.bind(m); let ok = !d; m.getUserMedia = async c => { if (!ok) { await new Promise(r => setTimeout(r, d)); ok = true; } return o(c); }; }, wait); g.on('pageerror', e => ok('sem erro na página', false, e.message)); await g.goto(u); return g; };
  const bad = await open(url.replace(/t=.{32}/, 't=' + '0'.repeat(32))); await sleep(3000); ok('chave errada não conecta', !(await event('connected'))); await bad.context().close();
  const fake = await open(url.replace(/fp=.{4}/, 'fp=0000')); await sleep(3000); ok('PC com outro certificado é recusado', !(await event('connected'))); await fake.context().close();
  const g = await open(url), c = await until(() => event('connected'), 20); ok('conecta sozinho ao abrir', !!c, c?.via);
  await until(() => event('stats')); await g.selectOption('#res', '1280x720x30'); await sleep(6000);
  const s = await event('stats'); ok('vídeo chega', s?.fps > 5, JSON.stringify(s && { fps: s.fps, latencyMs: s.latencyMs, mbps: s.mbps, dropped: s.dropped, rttMs: s.rttMs })); console.log('     celular:', await g.textContent('#info'));
  ok('chave não vai para o site', !asked.some(u => /t=|fp=/.test(u)), asked.join(' '));
  await call('control', { set: { width: 640, height: 480, fps: 30 } }); ok('PC controla o celular', await until(async () => (await event('state'))?.data.width === 640));
  await g.reload(); ok('reabrir reconecta', !!await until(async () => { const e = await event('connected'); return e && await event('stats') && e; }, 20));
  await g.context().close(); ok('fechar a página é percebido', !!await until(() => event('disconnected'), 15), (await event('disconnected'))?.reason);
  const late = await open(url, 9000); ok('demorar para permitir a câmera não atrapalha', !!await until(async () => { const e = await event('connected'), s = await event('stats'); return e && s?.fps > 0 && s; /* em 1080p, máquina sem GPU faz 1 a 3 fps */ }, 22)); await late.context().close();
  await b.close(); site.close();
})().catch(e => { fails++; console.log('FALHA', e.message); }).finally(() => { console.log(`${n - fails}/${n} passaram`); process.exit(fails ? 1 : 0); });

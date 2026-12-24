// O iPhone em qualquer posição chega em pé ao PC. Imita o sensor do Safari: pixels fixos e rotação à parte. Suba antes: FOTOGRAMA_WEB=http://localhost:8099/ <cli> bridge 47990
let pw, channel; try { pw = require('playwright'); } catch { pw = require('playwright-core'); channel = 'msedge'; }
const http = require('http'), fs = require('fs'), path = require('path'), sleep = ms => new Promise(r => setTimeout(r, ms));
const call = (c, a = {}) => new Promise((y, no) => { const b = JSON.stringify(a), r = http.request({ port: 47990, path: '/' + c, method: 'POST', headers: { 'x-fotograma': 1, 'content-length': Buffer.byteLength(b) } }, s => { const d = []; s.on('data', x => d.push(x)); s.on('end', () => { const all = Buffer.concat(d); y(c === 'frame' ? all : JSON.parse(all.toString() || 'null')); }); }); r.on('error', no); r.end(b); });
const site = http.createServer((q, r) => r.end(fs.readFileSync(path.join(__dirname, '../engine/web', q.url === '/' ? 'index.html' : 'icone.png')))).listen(8099);
(async () => {
  let bad = 0; for (let i = 0; i < 60; i++) { try { await call('snapshot'); break; } catch { await sleep(200); } }
  const url = (await call('pairing')).browser.url, b = await pw.chromium.launch({ channel, args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream'] });
  for (const informs of [true, false]) for (const rot of [0, 90, 180, 270]) {
    const g = await (await b.newContext()).newPage(); g.on('pageerror', e => console.log('erro na página', e.message));
    await g.addInitScript(([rot, informs]) => {
      const W = 640, H = 360, side = rot % 180 !== 0, up = document.createElement('canvas'), raw = document.createElement('canvas'); raw.width = W; raw.height = H; up.width = side ? H : W; up.height = side ? W : H;
      const paint = () => { const x = up.getContext('2d'), w = up.width / 2, h = up.height / 2; ['red', 'lime', 'blue', 'white'].forEach((c, i) => { x.fillStyle = c; x.fillRect(i % 2 * w, (i >> 1) * h, w, h); });
        const y = raw.getContext('2d'); y.setTransform(1, 0, 0, 1, W / 2, H / 2); y.rotate(-rot * Math.PI / 180); y.drawImage(up, -up.width / 2, -up.height / 2); };
      paint(); setInterval(paint, 33); navigator.mediaDevices.getUserMedia = async () => up.captureStream(30);
      delete self.MediaStreamTrackProcessor; const Real = VideoFrame;
      self.VideoFrame = function (src, init) { return src instanceof HTMLVideoElement ? new Real(raw, { ...init, ...(informs ? { rotation: rot } : {}) }) : new Real(src, init); }; self.VideoFrame.prototype = Real.prototype;
      if (!informs) delete Real.prototype.rotation; self.virar = () => { rot = (rot + 180) % 360; };
    }, [rot, informs]);
    await g.goto(url); let st; for (let i = 0; i < 50 && !(st?.fps > 1); i++) { await sleep(200); st = (await call('snapshot')).events.find(e => e.event === 'stats'); }
    const side = rot % 180 !== 0, [w, h] = side ? [180, 320] : [320, 180]; await call('previewSize', { w, h }); await sleep(1500); st = (await call('snapshot')).events.find(e => e.event === 'stats');
    const f = await call('frame', { after: 0 }), at = (x, y) => { const Y = f[Math.floor(y * h) * w + Math.floor(x * w)], c = w * h + Math.floor(y * h / 2) * w + (Math.floor(x * w) & ~1); return Y > 200 ? 'branco' : f[c] > 180 ? 'azul' : f[c + 1] > 180 ? 'vermelho' : Y > 130 ? 'verde' : `?${Y},${f[c]},${f[c + 1]}`; };
    const got = [[.25, .3], [.75, .3], [.25, .7], [.75, .7]].map(p => at(...p)).join(' '), ok = got === 'vermelho verde azul branco' && (st?.outHeight > st?.outWidth) === side; bad += !ok;
    console.log(ok ? 'ok  ' : 'FALHA', informs ? 'iOS atual' : 'iOS antigo', rot + '°', `${st?.outWidth}x${st?.outHeight}`, f.length === w * h * 3 / 2 ? '' : 'preview ' + f.length, got);
    if (!informs) { // muda de lado com a transmissão aberta
      await g.evaluate(() => virar()); await sleep(3500); const f = await call('frame', { after: 0 }), y = (a, b) => f[Math.floor(b * h) * w + Math.floor(a * w)], ok = y(.75, .7) > 200 && y(.25, .3) < 110; bad += !ok; console.log(ok ? 'ok  ' : 'FALHA', 'virou para o outro lado durante o vídeo', y(.25, .3), y(.75, .7)); }
    await g.context().close(); await sleep(700);
  }
  await b.close(); site.close(); process.exit(bad ? 1 : 0);
})().catch(e => { console.log('FALHA', e.message); process.exit(1); });

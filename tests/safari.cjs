// App web no Safari real, com câmera simulada pelo próprio Safari. uso (macOS): node tests/safari.cjs <mac|ios> <receptor> [ip]
const cp = require('child_process'), http = require('http'), fs = require('fs'), path = require('path');
const [where, bin, ip = '127.0.0.1'] = process.argv.slice(2), sleep = ms => new Promise(r => setTimeout(r, ms)); let fails = 0;
const ok = (t, c, x = '') => { if (!c) fails++; console.log(c ? 'ok  ' : 'FALHA', where, t, x); };
const web = path.join(__dirname, '../engine/web'), site = http.createServer((q, r) => { const f = path.join(web, q.url === '/' ? 'index.html' : q.url); if (!fs.existsSync(f)) return r.writeHead(404).end(); r.setHeader('content-type', f.endsWith('html') ? 'text/html; charset=utf-8' : 'image/png'); r.end(fs.readFileSync(f)); }).listen(8098);
const wd = async (method, url, body) => { const r = await fetch('http://127.0.0.1:4723' + url, { method, body: body && JSON.stringify(body), headers: { 'content-type': 'application/json' } }), j = await r.json(); if (j.value?.error) throw Error(j.value.error + ': ' + j.value.message); return j.value; };
(async () => {
  const out = `safari-${where}.h264`, rx = cp.spawn(bin, [out, ip]); let log = ''; rx.stdout.on('data', d => log += d); rx.stderr.on('data', d => log += d);
  const driver = cp.spawn('safaridriver', ['-p', '4723'], { stdio: 'inherit' }); await sleep(3000);
  const caps = { browserName: 'safari', 'webkit:WebRTC': { DisableInsecureMediaCapture: true, DisableICECandidateFiltering: false }, ...(where === 'ios' && { platformName: 'iOS', 'safari:useSimulator': true, 'safari:deviceType': 'iPhone' }) };
  let s; for (let i = 0; !s; i++) s = await wd('POST', '/session', { capabilities: { alwaysMatch: caps } }).catch(e => { if (i > 2) throw e; console.log('      de novo:', e.message.slice(0, 90)); }); // o simulador demora a abrir o Safari
  const base = '/session/' + s.sessionId, js = script => wd('POST', base + '/execute/sync', { script, args: [] });
  console.log('     ', JSON.stringify(s.capabilities).slice(0, 120));
  try {
    await wd('POST', base + '/url', { url: (process.env.SITE || 'http://localhost:8098/') + log.split('\n')[0] });
    console.log('     ', JSON.stringify(await js('return { ua: navigator.userAgent, seguro: isSecureContext, VideoEncoder: !!self.VideoEncoder, rotacao: "rotation" in VideoFrame.prototype, RTC: !!self.RTCPeerConnection, camera: !!navigator.mediaDevices, processor: !!self.MediaStreamTrackProcessor }')));
    for (let i = 0; i < 40 && !/quadros 60/.test(log); i++) await sleep(500);
    console.log('      página:', await js("return document.getElementById('info').textContent"), '|', JSON.stringify(await js("const v = document.getElementById('v'), t = v.srcObject?.getVideoTracks()[0]; return { w: v.videoWidth, h: v.videoHeight, ajustes: t?.getSettings(), recursos: t?.getCapabilities?.() }")).slice(0, 900));
    console.log('      codificador:', JSON.stringify(await js("return { giro: informs ? 'informado' : guess, visto: looked, formato: self.formato, estado: encoder?.state, fila: encoder?.encodeQueueSize, dropped, enviados: frames, canal: ws?.bufferedAmount }")));
    const before = log.length; await js("const r = document.getElementById('res'); r.value = '3840x2160x30'; r.dispatchEvent(new Event('change'))"); const fps = [];
    for (let i = 0; i < 12; i++) { await sleep(1000); fps.push((await js("return document.getElementById('info').textContent")).split('  ').slice(0, 3).join(' ')); }
    console.log('      4K:', fps.slice(-6).join(' | '), JSON.stringify(await js('return { dropped, fila: encoder?.encodeQueueSize, canal: ws?.bufferedAmount, bitrate }')));
    ok('4K chega ao PC', /config 3840x2160[\s\S]*quadros \d+/.test(log.slice(before)));
    const png = await wd('GET', base + '/screenshot'); fs.writeFileSync(`safari-${where}.png`, Buffer.from(png, 'base64'));
  } finally { await wd('DELETE', base).catch(() => {}); await sleep(1500); driver.kill(); rx.kill(); site.close(); }
  console.log(log.replace(/t=\w+/, 't=…').split('\n').filter(l => !/quadros \d*[1-9]\d$/.test(l)).map(l => '      ' + l.slice(0, 700)).slice(0, 14).join('\n'));
  ok('conecta sozinho', /conectado/.test(log)); ok('vídeo chega ao PC', /quadros 60/.test(log));
  const f = fs.existsSync(out) && fs.statSync(out).size ? cp.spawnSync('ffprobe', ['-v', 'error', '-count_frames', '-show_entries', 'stream=codec_name,profile,width,height,nb_read_frames', '-of', 'compact', out]) : null;
  ok('H.264 decodifica sem erros', f && /nb_read_frames=[1-9]/.test(f.stdout) && !`${f.stderr}`.trim(), f && `${f.stdout}${f.stderr}`.trim().slice(0, 300));
})().catch(e => { fails++; console.log('FALHA', where, e.message); }).finally(() => process.exit(fails ? 1 : 0));

// Cores dos quatro cantos no Chrome: vermelho, verde / azul, branco. Precisa do programa aberto com um celular simulado.
const { chromium } = require('playwright-core'), http = require('http');
(async () => {
  const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<video></video>'); }).listen(8095); let bad = 0;
  const b = await chromium.launch({ channel: 'chrome', headless: false, args: ['--use-fake-ui-for-media-stream'] }), g = await b.newPage(); await g.goto('http://localhost:8095/');
  for (const [width, height] of [[1280, 720], [1920, 1080], [640, 480]]) {
    const c = await g.evaluate(async ([width, height]) => {
      await (await navigator.mediaDevices.getUserMedia({ video: true })).getTracks()[0].stop();
      const f = (await navigator.mediaDevices.enumerateDevices()).find(d => d.label.includes('Fotograma')), s = await navigator.mediaDevices.getUserMedia({ video: { deviceId: { exact: f.deviceId }, width, height } }), v = document.querySelector('video');
      v.srcObject = s; v.muted = true; await v.play(); await new Promise(r => setTimeout(r, 4000));
      const k = new OffscreenCanvas(100, 100), x = k.getContext('2d'); x.drawImage(v, 0, 0, 100, 100); s.getTracks()[0].stop();
      return [[25, 30], [75, 30], [25, 70], [75, 70]].map(([a, b]) => [...x.getImageData(a, b, 1, 1).data].slice(0, 3).map(n => +(n > 128)).join(''));
    }, [width, height]);
    const ok = c.join() === '100,010,001,111'; bad += !ok; console.log(ok ? 'ok  ' : 'FALHA', 'sentido no Chrome', width + 'x' + height, c.join(' '));
  }
  await b.close(); site.close(); process.exit(bad ? 1 : 0);
})();

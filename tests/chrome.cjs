// Lista e abre a webcam Fotograma no Chrome e no Edge instalados, como o Meet faz.
// node tests/chrome.cjs <rótulo>
const { chromium } = require('playwright-core'), http = require('http');
(async () => {
  const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<video></video>'); }).listen(8097);
  let bad = 0;
  for (const channel of ['chrome', 'msedge']) {
    try {
      const b = await chromium.launch({ channel, headless: false, args: ['--use-fake-ui-for-media-stream'] }), g = await b.newPage();
      await g.goto('http://localhost:8097/');
      const r = await Promise.race([g.evaluate(async () => {
        const first = (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === 'videoinput').length;
        try { (await navigator.mediaDevices.getUserMedia({ video: true })).getTracks().forEach(t => t.stop()); } catch (e) { return { first, erro: e.name + ' ' + e.message }; }
        const cams = (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === 'videoinput'), f = cams.find(d => d.label.includes('Fotograma'));
        if (!f) return { first, cams: cams.map(d => d.label) };
        const s = await navigator.mediaDevices.getUserMedia({ video: { deviceId: { exact: f.deviceId }, width: 1280, height: 720 } }), v = document.querySelector('video');
        v.srcObject = s; v.muted = true; await v.play(); let n = 0; const t = performance.now();
        while (performance.now() - t < 3000) { await new Promise(r => v.requestVideoFrameCallback(r)); n++; }
        return { cams: cams.map(d => d.label), quadros: n, tamanho: v.videoWidth + 'x' + v.videoHeight };
      }), new Promise(r => setTimeout(() => r({ erro: 'sem resposta em 25 s' }), 25000))]);
      const ok = r.quadros > 10; bad += !ok;
      console.log(ok ? 'ok  ' : 'FALHA', process.argv[2] || '', channel, b.version(), JSON.stringify(r));
      await b.close();
    } catch (e) { bad++; console.log('FALHA', process.argv[2] || '', channel, String(e).slice(0, 300)); }
  }
  site.close(); process.exit(bad ? 1 : 0);
})();

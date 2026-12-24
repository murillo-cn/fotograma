// O Chrome já aberto enxerga a webcam registrada depois? node tests/chrome-aberto.cjs <fotograma.exe>
const { chromium } = require('playwright-core'), http = require('http'), { spawn, spawnSync } = require('child_process');
const sleep = ms => new Promise(r => setTimeout(r, ms));
(async () => {
  const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<video></video>'); }).listen(8096);
  const list = async g => { await g.goto('http://localhost:8096/'); return g.evaluate(async () => { const all = async () => (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === 'videoinput').map(d => d.label); await all(); try { (await navigator.mediaDevices.getUserMedia({ video: true })).getTracks().forEach(t => t.stop()); } catch (e) { return [e.name, ...await all()]; } return all(); }); };
  const b = await chromium.launch({ channel: 'chrome', headless: false, args: ['--use-fake-ui-for-media-stream'] });
  console.log('antes de instalar:', JSON.stringify(await list(await b.newPage())));
  spawn(process.argv[2], [], { detached: true, stdio: 'ignore' }).unref(); await sleep(8000);
  console.log('mesmo Chrome, registro do usuário:', JSON.stringify(await list(await b.newPage())));
  console.log('registro:', spawnSync(process.argv[2], ['--system-setup']).status); await sleep(2000);
  console.log('mesmo Chrome, registro do sistema:', JSON.stringify(await list(await b.newPage())));
  await b.close(); site.close(); process.exit(0);
})();

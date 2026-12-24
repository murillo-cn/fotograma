// Programa instalado, janela real (WebView2) contra um celular simulado em 127.0.0.1:47800.
// uso: node tests/janela.cjs <fotograma.exe> <pasta das capturas>
const { chromium } = require('playwright-core'), { spawn } = require('child_process'), fs = require('fs'), path = require('path');
const [exe, out] = process.argv.slice(2); fs.mkdirSync(out, { recursive: true }); let fails = 0, n = 0;
const ok = (name, c, x = '') => { n++; if (!c) fails++; console.log(c ? 'ok  ' : 'FALHA', name, x); }, sleep = ms => new Promise(r => setTimeout(r, ms));
const log = path.resolve(out, 'motor.log');
const app = spawn(exe, [], { env: { ...process.env, FOTOGRAMA_LOG: log, FOTOGRAMA_DEPURAR: '9333' } });
(async () => {
  let b; for (let i = 0; i < 40 && !b; i++) { await sleep(500); b = await chromium.connectOverCDP('http://127.0.0.1:9333').catch(() => null); }
  ok('janela abre', !!b); if (!b) {
    const ps = c => { try { return require('child_process').execFileSync('powershell', ['-NoProfile', '-Command', c]).toString(); } catch (e) { return String(e); } };
    console.log(ps("Get-CimInstance Win32_Process | ? Name -match 'fotograma|msedgewebview2' | % { $_.Name + ' ' + $_.CommandLine.Substring(0, [Math]::Min(700, $_.CommandLine.Length)) } | Out-String -Width 1500").slice(0, 5000));
    console.log(ps(`Add-Type -A System.Windows.Forms,System.Drawing; $r=[Windows.Forms.Screen]::PrimaryScreen.Bounds; $m=New-Object Drawing.Bitmap $r.Width,$r.Height; [Drawing.Graphics]::FromImage($m).CopyFromScreen(0,0,0,0,$m.Size); $m.Save('${path.resolve(out, 'tela.png')}')`)); throw Error('sem janela');
  }
  let p; for (let i = 0; i < 60 && !p; i++) { p = b.contexts().flatMap(c => c.pages())[0]; if (!p) await sleep(500); } if (!p) throw Error('página não apareceu');
  const errs = []; p.on('pageerror', e => errs.push(e.message)); await p.waitForSelector('aside', { timeout: 40000 });
  const call = (command, args = {}) => p.evaluate(a => window.__TAURI_INTERNALS__.invoke('call', a), { command, args });
  const event = async k => (await call('snapshot')).events.find(e => e.event === k);
  await call('connect', { address: '127.0.0.1:47800' }); await p.getByRole('button', { name: 'Autorizar' }).click({ timeout: 25000 });
  for (let i = 0; i < 40 && !(await event('stats')); i++) await sleep(500);
  const s = await event('stats'), g = await event('gpu'); ok('vídeo chega pela janela', !!s, JSON.stringify(s)); console.log('     GPU', JSON.stringify(g), 'decoder', (await event('decoder'))?.name);
  await sleep(1500); await p.screenshot({ path: `${out}/janela.png` });
  const size = await p.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke('frame', { after: 0 })).byteLength); ok('preview binário pelo IPC', size > 10000, size);
  const slider = p.getByRole('slider', { name: 'Exposição', exact: true }).first(); await slider.focus(); for (let i = 0; i < 6; i++) await p.keyboard.press('ArrowRight'); await sleep(400);
  ok('ajuste chega ao motor', Math.abs((await call('snapshot')).look.grade.exposure - 0.3) < 0.011);
  ok('sem erros na página', !errs.length, errs.join(' | '));
  ok('webcam registrada', !(await event('camera'))?.error, JSON.stringify(await event('camera')));
})().catch(e => { fails++; console.log('FALHA', e.message); }).finally(() => {
  console.log(`${n - fails}/${n} passaram`); if (fs.existsSync(log)) console.log(fs.readFileSync(log, 'utf8').split('\n').filter(l => !/"(stats|state|look)"/.test(l)).slice(0, 20).map(l => l.slice(0, 220)).join('\n')); app.kill(); process.exit(fails ? 1 : 0);
});

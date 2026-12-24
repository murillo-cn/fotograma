<script>
  import { call, openApk, PC } from "./api.js";
  let { usb, connected, listening, camera, close } = $props();
  let mode = $state("browser"), data = $state(null), phones = $state([]), address = $state(""), error = $state(""), done = $state(false), busy = $state(false), copied = $state(false), link = $state();
  const copy = () => { link.select(); copied = document.execCommand("copy"); };
  const setup = async () => { busy = true; error = ""; try { await call("systemSetup"); done = true; } catch (e) { error = e; } busy = false; };
  const load = async () => { data = await call("pairing"); phones = await call("phones"); };
  load();
  const connect = async () => { error = ""; try { await call("connect", { address }); if (address) close(); } catch (e) { error = e; } };
  let dialog; $effect(() => { dialog.showModal(); });
</script>
<dialog bind:this={dialog} onclose={close} onclick={(e) => e.target === dialog && dialog.close()}>
  <div class="in">
  <h2>Conectar um celular</h2>
  <div class="cols">
    <div class="qr">
      <div class="seg"><button class:on={mode === "browser"} onclick={() => (mode = "browser")}>Sem instalar</button><button class:on={mode === "app"} onclick={() => (mode = "app")}>Com o app</button><button class:on={mode === "apk"} onclick={() => (mode = "apk")}>Baixar app</button></div>
      <div class="code">{#if data?.[mode].svg}{@html data[mode].svg}{:else}<p>{data ? `Sem rede local. Use o cabo USB ou conecte o ${PC} ao Wi-Fi.` : ""}</p>{/if}</div>
      {#if mode === "app"}<p>No app, toque em <b>Conectar por QR</b>. {PC} e celular precisam estar na mesma rede.</p>
      {:else if mode === "apk"}<p>Para <b>Android 10</b> ou mais novo. Aponte a câmera do celular, baixe o arquivo e permita instalar de fonte desconhecida. No iPhone, use <b>Sem instalar</b>.</p>
        <input class="link" type="text" readonly bind:this={link} value={data?.apk.url ?? ""} aria-label="Link do app Android" onfocus={() => link.select()} />
        <div class="two"><button class="btn" onclick={copy}>{copied ? "Link copiado" : "Copiar link"}</button><button class="btn" onclick={() => openApk(data.apk.url)}>Baixar no {PC}</button></div>
      {:else if data?.webApp}<p>Aponte a câmera do celular, abra o link e permita a câmera. {PC} e celular no mesmo Wi-Fi. No iPhone, requer iOS 16.4.</p>
      {:else}<p>Aponte a câmera do celular e abra o link. O aviso de certificado é esperado: a conexão é cifrada com a chave deste {PC}. Toque em <b>Avançado</b> e continue. No iPhone, requer iOS 16.4.</p>{/if}
    </div>
    <div class="side">
      <h3>Cabo USB</h3>
      <p>{#if usb?.unauthorized}Celular detectado. Toque em <b>Permitir depuração USB</b> na tela dele.
        {:else if usb?.devices}Celular Android detectado no cabo.
        {:else if usb && !usb.adb}Android por USB precisa do <b>adb</b> (Platform-Tools do Google). {#if PC !== "Mac"}iPhone precisa do app Dispositivos Apple.{/if}
        {:else}Conecte o cabo, abra o app e ative a depuração USB (Android).{/if}</p>
      <h3>Endereço manual</h3>
      <form onsubmit={(e) => { e.preventDefault(); connect(); }}><input type="text" bind:value={address} placeholder="192.168.0.12" aria-label="Endereço do celular" /><button class="btn">Conectar</button></form>
      {#if error}<p class="err">{error}</p>{/if}
      <button class="text auto" onclick={() => { address = ""; connect(); }}>Voltar à busca automática</button>
      {#if phones.length}<h3>Celulares pareados</h3>
        <ul>{#each phones as p}<li><span>{p.name}{p.fingerprint === connected ? " (conectado)" : ""}</span><button class="text" onclick={async () => { await call("forget", { fingerprint: p.fingerprint }); load(); }}>Esquecer</button></li>{/each}</ul>{/if}
      {#if !camera?.mac && !camera?.system && !done}<h3>Firewall e apps em administrador</h3><p>Se o QR não conecta, ou o OBS aberto como administrador não vê a webcam, libere uma vez.</p><button class="btn auto" disabled={busy} onclick={setup}>Liberar no Windows</button>{/if}
      {#if listening?.errors?.length}<p class="err">{listening.errors.join(". ")}</p>{/if}
      {#if camera?.error}<p class="err">Webcam virtual: {camera.error}</p>{/if}
    </div>
  </div>
  <div class="end"><button class="btn main" onclick={() => dialog.close()}>Fechar</button></div>
  </div>
</dialog>
<style>
  dialog { margin: auto; width: 710px; background: var(--panel); color: inherit; border: 1px solid var(--rail); border-radius: 8px; padding: 0; } dialog::backdrop { background: rgba(0, 0, 0, .6); }
  .in { padding: 20px 22px; } h2 { font-size: 17px; font-weight: 600; margin-bottom: 14px; } h3 { font-size: 13px; font-weight: 600; margin: 16px 0 4px; } h3:first-child { margin-top: 0; }
  .cols { display: grid; grid-template-columns: 290px 1fr; gap: 26px; } p { color: var(--mid); } b { color: var(--text); font-weight: 600; }
  .code { background: #fff; border-radius: 6px; margin: 10px 0; aspect-ratio: 1; display: grid; place-items: center; overflow: hidden; } .code p { color: #333; padding: 24px; text-align: center; } .code :global(svg) { width: 100%; height: 100%; }
  .link { width: 100%; margin: 8px 0 6px; } .two { display: flex; gap: 6px; } .two .btn { flex: 1; }
  form { display: flex; gap: 6px; } .auto { margin-top: 6px; } .err { color: var(--warn); margin-top: 6px; } ul { padding: 0; list-style: none; } li { display: flex; justify-content: space-between; padding: 4px 0; } .end { display: flex; justify-content: flex-end; margin-top: 16px; }
</style>

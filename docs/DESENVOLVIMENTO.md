# Desenvolvimento

| Pasta | Conteúdo |
|---|---|
| `engine/` | Motor em Rust e `fotograma-cli` |
| `engine/shaders/` | Pipeline de imagem em HLSL |
| `vcam/` | Webcam DirectShow em C++ |
| `desktop/` | Interface Svelte e casca Tauri |
| `android/`, `ios/` | Apps nativos |
| `tests/` | Testes contra o motor real |

## Windows ou Linux

Requisitos: Rust, Node.js 20+, MinGW-w64 e NSIS.

```bash
sh build-vcam.sh
```
```bash
cd desktop && npm ci && npx tauri build --target x86_64-pc-windows-gnu
```

No Linux também é preciso `libayatana-appindicator3-dev` e `rustup target add x86_64-pc-windows-gnu`. O instalador sai em `desktop/src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/`.

## macOS

Requisitos: Xcode, Rust e Node.js 20+.

```bash
cd desktop && npm ci && npx tauri build --target universal-apple-darwin
```

A versão universal pede `rustup target add x86_64-apple-darwin aarch64-apple-darwin`. O motor usa `engine/src/mac/` (Metal, VideoToolbox, AVFoundation e a câmera do OBS). Os shaders Metal são gerados do HLSL: depois de mudar o HLSL, rode `engine/shaders/gerar-metal.sh` (glslang e spirv-cross).

## Android

JDK 17 e Android SDK 36:

```bash
cd android && ./gradlew testDebugUnitTest assembleRelease
```

Sem `android/signing.properties` (`storeFile`, `storePassword`, `keyAlias`, `keyPassword`), o APK usa a chave de depuração da máquina; atualizar por cima exige a mesma chave.

## iOS

Só no macOS: `cd ios && ./build-ipa.sh`.

## Testes

`fotograma-cli.exe` sai de `cargo build --release` em `engine/`. No Linux, os testes rodam com Wine.

| Teste | Verifica |
|---|---|
| `cargo test` em `engine/` | protocolo, geometria, LUT, MP4, pareamento |
| `python tests/render.py <cli>` | pixels do shader real contra valores calculados |
| `python tests/e2e.py <cli> <ffmpeg.exe>` | celular simulado até a webcam lida por DirectShow |
| `node tests/appweb.cjs` | app web até o motor, com `FOTOGRAMA_WEB=http://localhost:8099/ <cli> bridge 47990` aberto |
| `node tests/safari.cjs mac\|ios <receptor>` | app web no Safari real (macOS); fluxo `safari` no GitHub |
| `node tests/web.cjs` | modo navegador, com `<cli> bridge 47990` aberto |
| `bash tests/app-mac.sh` | app instalado no macOS, da descoberta à imagem; fluxo `mac` no GitHub |
| `bash tests/obs-mac.sh` e `FG_CAM="OBS Virtual Camera" python3 tests/e2e.py <cli> ffmpeg` | webcam no Mac pela câmera real do OBS; fluxo `mac-obs`. **Só em Mac descartável com SIP desligado** |
| `node tests/ui.cjs <pasta>` | interface ligada ao motor, com capturas de tela |

`tests/phone_serve.py` mantém um celular simulado para desenvolver sem aparelho. Interface no navegador: `npm run dev` em `desktop/`, com `fotograma-cli bridge 47990`.

A conexão por cabo existe no motor, mas fica desligada até ser validada com aparelhos reais. Para experimentar: `FOTOGRAMA_USB=1`.

Diagnóstico no programa instalado: `FOTOGRAMA_LOG=C:\caminho\log.txt` grava os eventos do motor.

## Hospedar o app web

A pasta `engine/web` é um site estático; publique em qualquer endereço HTTPS. Informe o endereço em `WEB_APP` (`engine/src/app.rs`) ou na variável `FOTOGRAMA_WEB`, com a barra final. O site só entrega a página: não recebe vídeo nem a chave do QR.

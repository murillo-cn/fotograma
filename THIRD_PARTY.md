# Créditos e licenças de terceiros

O Fotograma é distribuído sob a licença MIT (`LICENSE`).

## Código reaproveitado

| Projeto | Licença | O que foi usado |
|---|---|---|
| [PhoneCam](https://github.com/rsxcore/phonecam), © 2026 rsxcore | MIT | Base do projeto: protocolo TLS e pareamento, leitura de rede e decodificação do motor, filtro DirectShow, casca Tauri, servidor, codificador e relé de GPU do app Android. Renomeado, estendido e em parte reescrito. |
| [iPhone Webcam](https://github.com/liamniou/iphone-webcam), © liamniou | Apache-2.0 (`licenses/Apache-2.0.txt`) | `ios/project.yml`, `ios/build-ipa.sh` e a estrutura do `Info.plist`, modificados. O código Swift do app foi escrito do zero. |

DroidVideo, OmniCam e OBS Studio foram só estudados. Nenhum código GPL faz parte do Fotograma.

## Dependências

- Programa do Windows: textos completos em `THIRD_PARTY_LICENSES.txt`, gerado por `tools/licenses.py` e instalado com o programa. Principais: Tauri, windows-rs, rustls, ring, rcgen, serde, tungstenite, qrcode (MIT, Apache-2.0 ou ISC), Svelte (MIT) e a fonte Hanken Grotesk (OFL-1.1).
- Programa do macOS: as mesmas bibliotecas, sem windows-rs, e frameworks da Apple. A câmera virtual do OBS é instalada pela pessoa e não é distribuída com o Fotograma.
- App Android: AndroidX, Jetpack Compose, Kotlin, kotlinx.coroutines e ZXing core, todos Apache-2.0.
- App iOS: apenas frameworks da Apple.
- Instalador: NSIS (zlib). O WebView2 é baixado da Microsoft quando falta no Windows.
- Testes: ffmpeg, Python, Node.js e Playwright, não distribuídos.

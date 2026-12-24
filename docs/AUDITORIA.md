# Auditoria dos projetos de referência

Versões analisadas em dezembro de 2026, com o código clonado.

| | PhoneCam | DroidVideo | OmniCam | iPhone Webcam | OBS Studio |
|---|---|---|---|---|---|
| Commit | `563daa5`, 08/11/2026 | `fb21b7e`, 16/12/2026 | `fbd1d66`, 17/11/2026 | `70b293e`, 31/10/2026 | `1aa92f2`, 23/12/2026 |
| Histórico | 37 commits | 18 commits, um autor | 230 commits | 8 commits | projeto consolidado |
| Licença | MIT | MIT, com partes nativas GPL-2.0/LGPL | MIT | Apache-2.0 | GPL-2.0 |
| PC | Rust, Tauri 2, Svelte 5 | Electron | Electron | C++ e WPF | C/C++, Qt |
| Celular | Kotlin, Camera2 | Java; iPhone pelo Safari | navegador | Swift, AVFoundation | não tem |
| Transporte | TLS 1.3, certificado dos dois lados | próprio | WebRTC | TCP sem criptografia | não se aplica |
| Codec | H.264 e HEVC | H.264 | o do WebRTC | H.264 | não se aplica |
| Cor | não tem | CPU, 8 bits | básica | não tem | filtros na GPU |
| Webcam virtual | DirectShow própria (MIT) | derivada do OBS (GPL) | softcam | Media Foundation, só Windows 11 | DirectShow (GPL) |

## Base escolhida: PhoneCam, não DroidVideo

A preferência era o DroidVideo se a auditoria confirmasse a arquitetura. Não confirmou:

1. **Cor na CPU em NV12 de 8 bits.** Um pipeline 4K de alta precisão exigiria trocar o núcleo.
2. **Só H.264.** Sem HEVC não existe 10 bits, HLG nem Log.
3. **Webcam derivada do OBS (GPL-2.0).** Contaminaria a licença do programa.
4. **iPhone só pelo Safari**, sem acesso a ISO, obturador ou Kelvin.
5. **Electron com vídeo passando por processos JavaScript**, com cópias extras em 4K.

O PhoneCam já tinha decodificação na GPU, HEVC, TLS com certificado mútuo, controles Camera2 e uma webcam própria em MIT. Faltavam cor, 10 bits, Kelvin/tint, foco por toque, monitoração, gravação, iPhone e modo navegador, que foram escritos aqui.

## O que cada um ensinou

- **DroidVideo:** iPhone pelo navegador com WebCodecs funciona como alternativa simples.
- **OmniCam:** o mais maduro no pareamento por QR; confirma que navegador não dá controle físico.
- **iPhone Webcam:** geração de `.ipa` sem assinatura no macOS. A webcam Media Foundation foi descartada por excluir o Windows 10.
- **OBS:** referência de comportamento da webcam DirectShow. Nenhum código usado.

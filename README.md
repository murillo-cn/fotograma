# Fotograma

Transforma celulares Android e iPhone em webcams de cinema para Windows 10 e 11 e macOS 13 ou mais novo, com controle físico da câmera, colorimetria na GPU e monitoração profissional. Local, sem conta, sem marca d'água, código aberto (MIT).

## Baixar

| | |
|---|---|
| **Windows 10 e 11** | [Fotograma-windows.exe](https://github.com/murillo-cn/fotograma/releases/latest/download/Fotograma-windows.exe) |
| **macOS 13 ou mais novo** (beta) | [Fotograma-mac-beta.dmg](https://github.com/murillo-cn/fotograma/releases/latest/download/Fotograma-mac-beta.dmg) |
| **Android 10 ou mais novo** | [Fotograma-android.apk](https://github.com/murillo-cn/fotograma/releases/latest/download/Fotograma-android.apk) |
| **iPhone** | Nada para instalar: leia o QR que o programa mostra |

A conexão é **só por Wi-Fi**; o cabo USB não transmite a imagem. **Use com o celular carregando.** A câmera e a transmissão gastam muita bateria, principalmente em 4K.

**Estado: 0.1.0, MVP.** Veja [docs/LIMITACOES.md](docs/LIMITACOES.md) antes de usar em produção.

## O que faz

- **Captura:** só por Wi-Fi, pareamento por QR ou código, reconexão automática, H.264 e HEVC, até 4K, HLG de 10 bits e Apple Log onde o aparelho entrega de verdade.
- **Controles físicos:** lente, ISO, obturador em velocidade ou ângulo, EV, Kelvin e tint, foco manual, contínuo e por toque, travas, zoom, estabilização e lanterna. Atuam na câmera do celular, nunca por filtro. O que o aparelho não aceita aparece desativado com o motivo.
- **Cor na GPU, em 16 bits por canal:** exposição, tons, temperatura, vibração, curvas, HSL, nitidez, ruído, vinheta, LUT técnica e criativa `.cube`, com 22 LUTs próprias inclusas (estilo de câmera, película e cinema).
- **Monitoração só no preview:** histograma, waveform, parade, vetorscópio, false color, zebra, peaking, clipping, guias, marcadores e desqueeze.
- **Webcam virtual "Fotograma"**, 64 e 32 bits, com todos os ajustes aplicados. No Mac, sai pela câmera virtual do OBS.
- **Gravação local** do sinal original, do sinal com cor ou de ambos.
- **Presets** por aparelho, com importação e exportação.

## Documentação

| | |
|---|---|
| [Instalação](docs/INSTALACAO.md) | Windows, Mac, Android e iPhone |
| [Conexão](docs/CONEXAO.md) | QR, Wi-Fi, navegador e problemas comuns |
| [Limitações](docs/LIMITACOES.md) | O que cada plataforma não faz e o que não foi testado |
| [Desempenho](docs/DESEMPENHO.md) | Medições e como repetir |
| [Arquitetura](docs/ARQUITETURA.md) | Fluxo, protocolo e escolha das tecnologias |
| [Auditoria](docs/AUDITORIA.md) | Análise dos cinco projetos de referência |
| [Desenvolvimento](docs/DESENVOLVIMENTO.md) | Compilar e testar |

Licença MIT. Créditos em [THIRD_PARTY.md](THIRD_PARTY.md).

# Arquitetura

```
Celular (Kotlin/Camera2 ou Swift/AVFoundation)      Navegador (WebCodecs)
   câmera → codificador de hardware → TLS 1.3          WSS + token
                         └───────────┬──────────────────┘
                              motor em Rust
   rede → Media Foundation na GPU → HLSL RGBA16F ─┬→ NV12 → memória compartilhada → webcam DirectShow
      └→ gravação original (sem recodificar)      ├→ gravação com cor
                                                  └→ preview reduzido → interface (monitoração)
```

## Por que estas tecnologias

- **Rust no motor.** Rede, decodificação e GPU na mesma memória, sem coletor de lixo pausando quadros. Acesso direto a Direct3D 11 e Media Foundation, que usam o NVDEC das placas NVIDIA sem depender do CUDA.
- **Tauri 2 em vez de Electron.** Instalador de cerca de 3 MB contra mais de 80 MB. O vídeo não passa pelo JavaScript no caminho até a webcam: a interface pode travar ou fechar sem afetar a chamada.
- **C++ só no filtro DirectShow.** Ele é carregado dentro do Zoom, Teams e outros; precisa ser pequeno, sem runtime, em 64 e 32 bits. DirectShow cobre Windows 10 e 11; a API nova da Microsoft só existe no 11.
- **Kotlin e Swift nativos.** Só Camera2 e AVFoundation dão acesso ao sensor.
- **Um único shader** para tudo, então webcam, preview e gravação têm a mesma cor.

## Cor

1. NV12 ou P010 vira linear, com a matriz e a faixa informadas pelo celular.
2. HLG e Apple Log são convertidos para Rec.709 com mapeamento de tons, ou por uma LUT técnica.
3. Os ajustes rodam em ponto flutuante de 16 bits; a LUT criativa entra no fim, com intensidade.
4. A conversão final para NV12 usa dithering.

O estado do ajuste é só um conjunto de parâmetros: nada altera a captura ou a gravação original. Zebra, false color e as demais ferramentas existem apenas no WebGL da interface e não têm caminho até a webcam.

## Protocolo

Portas: 47800 (celular, TLS), 47801 (descoberta UDP), 47802 (PC espera celulares), 47803 (página servida pelo PC, HTTPS), 47804 (app web, WebRTC em UDP).

O celular é sempre o servidor TLS e os dois lados têm certificado próprio. As mensagens são `u8 tipo, u32 tamanho, conteúdo`; detalhes em `engine/src/proto.rs`.

- **QR:** leva o endereço, a impressão digital do PC e um segredo de uso daquela sessão. Autoriza os dois lados.
- **Sem QR:** celular e PC mostram os mesmos seis dígitos, derivados dos dois certificados.
- **Link aberto fora do app** sempre pede confirmação, para uma página da internet não conseguir ligar a sua câmera.

## Estabilidade e latência

- Fila de envio de no máximo 300 ms no celular; passou disso, descarta e recomeça de um quadro-chave, com bitrate menor até a rede se recuperar.
- PC atrasado deixa de renderizar, mas continua decodificando, para nunca quebrar a imagem.
- A latência é medida com o relógio do celular, sincronizado por ping, do instante da captura até a webcam.
- Queda detectada em até 5 s, webcam limpa e reconexão automática.
- Câmera perdida ou celular quente: o app reabre sozinho, em 1080p30 se preciso.

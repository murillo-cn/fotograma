# Limitações reais

**Todas as plataformas:** só Wi-Fi, sem imagem pelo cabo. O consumo de bateria é alto, principalmente em 4K: use com o celular carregando.

## O que ainda não foi validado

Esta versão foi testada em um Windows real de servidor, em máquina virtual sem GPU, com celular simulado. Não houve acesso a GPU nem a celulares.

Em uso real já foram confirmados o iPhone pelo navegador com a webcam no Google Meet, no Windows, e a instalação do app Android.

| Item | Situação |
|---|---|
| Motor, webcam, instalador | Instalados e testados em Windows real (Windows Server): pareamento, cor, orientação, espelhamento, queda e volta da rede, leitura da webcam por DirectShow. A webcam de 32 bits só foi testada no Wine |
| Interface | Janela do programa instalado aberta em Windows real: conexão, autorização, prévia, controles e webcam registrada. As telas completas foram testadas no Chromium |
| Discord, Teams, Meet, Zoom e OBS | Não testados. Usam a mesma API DirectShow verificada com o ffmpeg |
| GPU NVIDIA, decodificação por hardware, HEVC e 10 bits no PC | Não testados. Os shaders de 10 bits, HLG e Log foram conferidos com quadros sintéticos |
| Gravação | Original e com cor gravadas em Windows real sem GPU, em 640×360. Não testada em 1080p ou 4K |
| App Android | Compilado, 11 testes unitários, e executado no emulador do Android 13 com câmera emulada: pareamento por QR (link) e por código, transmissão até a webcam, troca de lente e resolução, controles e reconexão. **Não testado em celular real**: HEVC, HLG, 60 fps e 4K, codificador de hardware, leitura do QR pela câmera e efeito óptico dos controles |
| App iPhone | Compila no Xcode e passa em 9 testes no simulador: certificado, TLS, pareamento, reconhecimento do PC, envio de vídeo e conexão iniciada pelo QR. **Não testado em iPhone real**: câmera, lentes, ISO, obturador, Kelvin, foco, HEVC, 10 bits, Apple Log e leitura do QR (o simulador não tem câmera) |

## Não implementado

- Microfone do celular. Uma entrada de áudio virtual no Windows exige driver assinado pela Microsoft; hoje, use o microfone do PC.
- Assinatura digital do instalador e atualização automática.
- Mais de um celular ao mesmo tempo.

## Windows

- A webcam usa DirectShow. A câmera nativa do Windows e outros aplicativos da Microsoft Store não a enxergam.
- Programas executados como administrador só veem a webcam depois de **Liberar no Windows**.
- A saída da webcam é NV12 de 8 bits em Rec.709, o que os aplicativos de chamada aceitam. Os 10 bits servem para ter margem na cor e na gravação.
- O instalador precisa de internet só se faltar o WebView2, já presente no Windows 11 e no 10 atualizado.
- Gravar original e com cor ao mesmo tempo em 4K depende da GPU. Quadros descartados pela gravação aparecem na tela.

## macOS

- A webcam depende da câmera virtual do OBS, instalada e autorizada uma vez, e aparece com o nome **OBS Virtual Camera**. O Fotograma e o OBS não podem usar essa câmera ao mesmo tempo.
- A saída da webcam é sempre 1920×1080. Outras proporções ganham barras pretas. A gravação mantém a resolução original.
- Programa sem assinatura paga da Apple: o macOS bloqueia a primeira abertura.
- Testado em Macs do GitHub (Apple Silicon, máquina virtual) com celular simulado: programa instalado, autorização, prévia, cor, gravação, reconexão, app web e a imagem lida pela câmera do OBS como fazem o Meet e o Zoom. Na máquina virtual, sem GPU real, a saída pelo OBS ficou em 22 fps de 30. **Não testado:** Mac físico, Mac com Intel, celular real no Mac e a autorização da extensão feita à mão.

## Android

- Cada fabricante decide o que libera. ISO, obturador, Kelvin, foco manual, lentes e 60 fps aparecem desativados, com o motivo, quando o aparelho não entrega.
- Teleobjetiva e ultrawide só aparecem quando o fabricante as expõe a outros aplicativos.
- Kelvin e tint usam a API nativa do Android 16 ou a calibração do próprio sensor. Sem nenhuma das duas, ficam indisponíveis.
- HLG de 10 bits exige Android 13 e hardware compatível. Nesse modo a prévia fica só no PC.
- Não há Log nativo: o Android não tem API pública para isso, e o app não simula.
- Temperatura é o nível informado pelo sistema, não graus.

## iPhone

- O iOS suspende a câmera fora do primeiro plano: o app precisa ficar aberto.
- Sem Mac, a instalação depende de Sideloadly ou AltStore, com validade de 7 dias em conta gratuita.
- Não há descoberta automática na rede: use QR ou endereço.
- Apple Log só nos modelos que o oferecem, com iOS 17. A estabilização óptica não é controlável.

## App web

- H.264 de 8 bits, sem ISO, obturador, Kelvin ou foco manual: o Safari não libera esses controles. Zoom, lanterna, lente e resolução funcionam quando o navegador os oferece.
- A tela precisa ficar aberta. O iPhone pode pedir a permissão da câmera de novo a cada abertura.
- Um celular por vez.
- Testado no Safari do macOS e do simulador de iPhone, com câmera simulada pelo Safari. **Não testado em iPhone real**, nem o ícone na tela de início.

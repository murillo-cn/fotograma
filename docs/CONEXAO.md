# Conexão

## QR, o caminho mais simples

1. PC e celular na mesma rede.
2. No PC, **Conexões** e a aba **Com o app**. Sem o app no Android? Leia antes o QR de **Baixar app**.
3. No celular, **Conectar por QR** e aponte para a tela.

Da próxima vez os dois se reconectam sozinhos.

## Wi-Fi sem QR

- **Android:** abra o app; o PC o encontra em segundos. Confira se os seis dígitos são iguais nas duas telas.
- **iPhone:** digite em **Endereço manual** o endereço mostrado no app. O iOS não permite a descoberta automática.

Prefira 5 GHz ou 6 GHz. Para 4K, use cabo.

## Cabo USB

- **Android:** ative **Opções do desenvolvedor > Depuração USB**, conecte o cabo e aceite o computador. É preciso ter o `adb` no PC (Android Platform Tools, no `PATH`).
- **iPhone:** instale o *Dispositivos Apple* ou o iTunes, conecte e toque em **Confiar**.

## App web

Sem instalar nada: em **Conexões > Sem instalar**, leia o QR com a câmera do celular, abra o link e permita a câmera. PC e celular precisam estar no mesmo Wi-Fi. No iPhone, iOS 16.4 ou mais novo.

Para abrir sem o QR: **Compartilhar > Adicionar à Tela de Início**. O ícone guarda o endereço do PC; se o IP do PC mudar, leia o QR de novo e recrie o ícone (ou reserve o IP no roteador).

A página vem de `https://fotograma-chi.vercel.app`, mas o vídeo vai direto do celular ao PC, cifrado (WebRTC). O QR leva o endereço, a impressão digital do certificado e a chave deste PC depois do `#`, parte que o navegador não envia ao site. Quem tiver uma foto do QR e estiver na sua rede consegue se conectar.

Funciona com H.264 de 8 bits e só com os controles que o navegador oferece. Com `FOTOGRAMA_WEB` vazia (veja [Desenvolvimento](DESENVOLVIMENTO.md)), a página sai do próprio PC e o celular mostra um aviso de certificado.

## Problemas comuns

| Sintoma | Solução |
|---|---|
| QR lido, mas não conecta | **Conexões > Liberar no Windows** |
| Redes de hotel ou empresa | Costumam isolar aparelhos: use cabo ou o roteador do celular |
| Webcam não aparece no aplicativo | Feche e abra o aplicativo; se ele roda como administrador, **Liberar no Windows** |
| Conexão "Instável" | Reduza o bitrate ou a resolução, ou use cabo |
| Imagem parou no iPhone | O app precisa ficar aberto na tela; use **Apagar tela** |

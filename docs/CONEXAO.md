# Conexão

## QR, o caminho mais simples

1. PC e celular na mesma rede.
2. No PC, **Conexões** e a aba **App Fotograma**.
3. No celular, **Conectar por QR** e aponte para a tela.

Da próxima vez os dois se reconectam sozinhos.

## Wi-Fi sem QR

- **Android:** abra o app; o PC o encontra em segundos. Confira se os seis dígitos são iguais nas duas telas.
- **iPhone:** digite em **Endereço manual** o endereço mostrado no app. O iOS não permite a descoberta automática.

Prefira 5 GHz ou 6 GHz. Para 4K, use cabo.

## Cabo USB

- **Android:** ative **Opções do desenvolvedor > Depuração USB**, conecte o cabo e aceite o computador. É preciso ter o `adb` no PC (Android Platform Tools, no `PATH`).
- **iPhone:** instale o *Dispositivos Apple* ou o iTunes, conecte e toque em **Confiar**.

## Navegador

Aba **Pelo navegador**, leia o QR com a câmera do celular e aceite o aviso de certificado: ele é do seu próprio PC. Funciona com H.264 de 8 bits e os poucos controles que o navegador oferece.

## Problemas comuns

| Sintoma | Solução |
|---|---|
| QR lido, mas não conecta | **Conexões > Liberar no Windows** |
| Redes de hotel ou empresa | Costumam isolar aparelhos: use cabo ou o roteador do celular |
| Webcam não aparece no aplicativo | Feche e abra o aplicativo; se ele roda como administrador, **Liberar no Windows** |
| Conexão "Instável" | Reduza o bitrate ou a resolução, ou use cabo |
| Imagem parou no iPhone | O app precisa ficar aberto na tela; use **Apagar tela** |

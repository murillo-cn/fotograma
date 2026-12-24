# Instalação

## Windows 10 e 11 (64 bits)

1. Execute `Fotograma_0.1.0_x64-setup.exe`. Não pede administrador.
2. O instalador não é assinado. Se o SmartScreen aparecer, use **Mais informações > Executar assim mesmo**.
3. Na primeira abertura a webcam **Fotograma** é registrada. Reinicie os aplicativos que já estavam abertos.
4. Em **Conexões > Liberar no Windows**, aceite o pedido de administrador uma vez. Isso abre o firewall só para a rede local e mostra a webcam a programas executados como administrador.

Fechar a janela mantém a webcam ligada na bandeja. Para encerrar: ícone da bandeja > **Sair**.

Desinstale em **Configurações > Aplicativos**. A webcam é removida junto. Presets e LUTs ficam em `%APPDATA%\Fotograma`.

## Android 10 ou mais novo

1. Copie `Fotograma-0.1.0.apk` para o celular e abra.
2. Permita instalar de fonte desconhecida quando o Android pedir.
3. Abra o app e permita câmera e notificações.

## iPhone (iOS 16 ou mais novo)

A Apple exige assinatura, e o app só compila no macOS.

- **Com Mac:** `brew install xcodegen && cd ios && xcodegen`, abra `Fotograma.xcodeproj`, escolha sua equipe em *Signing* e execute no iPhone.
- **Sem Mac:** publique o repositório no GitHub, baixe o `.ipa` que o fluxo `build` gera e instale com Sideloadly ou AltStore usando seu Apple ID. Com conta gratuita, a assinatura vence em 7 dias.
- **Sem instalar nada:** use o modo navegador, com menos controles.

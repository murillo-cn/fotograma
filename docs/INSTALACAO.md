# Instalação

Arquivos em [Downloads](https://github.com/murillo-cn/fotograma/releases/latest).

## Windows 10 e 11 (64 bits)

1. Execute `Fotograma-windows.exe`. Não pede administrador.
2. O instalador não é assinado. Se o SmartScreen aparecer, use **Mais informações > Executar assim mesmo**.
3. Na primeira abertura a webcam **Fotograma** é registrada. Reinicie os aplicativos que já estavam abertos.
4. Em **Conexões > Liberar no Windows**, aceite o pedido de administrador uma vez. Isso abre o firewall só para a rede local e mostra a webcam a programas executados como administrador.

Fechar a janela mantém a webcam ligada na bandeja. Para encerrar: ícone da bandeja > **Sair**.

Desinstale em **Configurações > Aplicativos**. A webcam é removida junto. Presets e LUTs ficam em `%APPDATA%\Fotograma`.

## macOS 13 ou mais novo (Apple Silicon e Intel)

1. Abra `Fotograma-mac-beta.dmg` e arraste o Fotograma para **Aplicativos**.
2. O programa não tem assinatura paga da Apple. Na primeira abertura o macOS bloqueia: vá em **Ajustes do Sistema > Privacidade e Segurança** e clique em **Abrir Mesmo Assim**.
3. Permita **Rede Local**. Sem isso o celular não conecta.

**Para usar como webcam** é preciso o [OBS](https://obsproject.com/download), gratuito. A Apple só aceita câmera virtual de programa com assinatura paga, então o Fotograma envia a imagem pela câmera que o OBS instala.

1. Instale o OBS em **Aplicativos**.
2. No Fotograma, clique em **Ativar câmera**. O OBS abre e o macOS pede autorização para a extensão: aceite em **Ajustes do Sistema > Geral > Itens de Início e Extensões**.
3. Feche o OBS. Ele não precisa ficar aberto.
4. No Meet, Zoom ou outro, escolha **OBS Virtual Camera**. Reinicie os que já estavam abertos.

Presets exportados vão para **Downloads** e as gravações para **Filmes/Fotograma**. Para encerrar: **Cmd+Q**. Fechar a janela mantém a webcam ligada.

## Android 10 ou mais novo

1. No programa do computador, **Conexões > Baixar app**: leia o QR com a câmera do celular. Ou baixe `Fotograma-android.apk` pelo link acima e copie para o celular.
2. Permita instalar de fonte desconhecida quando o Android pedir.
3. Abra o app e permita câmera e notificações.

Se o Android recusar por conflito com a versão instalada, desinstale a antiga antes: a assinatura muda entre versões.

## iPhone (iOS 16 ou mais novo)

A Apple exige assinatura, e o app só compila no macOS.

**Sem Mac, pelo Windows:**

1. No GitHub, abra **Actions**, a última execução verde de `build` e baixe `ipa-ios-sem-assinatura`. Extraia o `.ipa` do zip.
2. Instale o [Sideloadly](https://sideloadly.io) e os programas da Apple que ele pedir (iTunes e iCloud do site da Apple, não da Microsoft Store).
3. Ligue o iPhone no cabo, toque em **Confiar**, arraste o `.ipa` para o Sideloadly, informe um Apple ID e clique em **Start**.
4. No iPhone: **Ajustes > Geral > VPN e Gerenciamento de Dispositivo**, toque no seu Apple ID e em **Confiar**.
5. **Ajustes > Privacidade e Segurança > Modo de Desenvolvedor**: ative e reinicie.
6. Abra o Fotograma e permita **Câmera** e **Rede Local**. Sem a Rede Local o PC não encontra o iPhone.

Com Apple ID gratuito a assinatura vence em 7 dias; repita o passo 3 para renovar.

**Com Mac:** `brew install xcodegen && cd ios && xcodegen`, abra `Fotograma.xcodeproj`, escolha sua equipe em *Signing* e execute no iPhone.

**Sem instalar nada:** use o modo navegador, com menos controles.

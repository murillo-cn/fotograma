#!/bin/bash
# Instala e autoriza a câmera do OBS em um Mac descartável com SIP desligado (máquinas do GitHub).
# Num Mac de verdade quem autoriza é a pessoa, em Ajustes do Sistema.
lim() { perl -e 'alarm shift; exec @ARGV' "$@" || echo "(passou do limite ou falhou: $2 $3)"; }
passo() { echo "--- $(date +%T) $*"; }
fecha() { pkill -x OBS; sleep 2; pkill -9 -x OBS; sleep 1; }
foto() { lim 10 screencapture -x -t jpg /tmp/t.jpg; sips -Z 1100 -s formatOptions 45 /tmp/t.jpg --out /tmp/t2.jpg >/dev/null; echo "FOTO $1 $(base64 < /tmp/t2.jpg | tr -d '\n')"; }
brew install --cask obs 2>&1 | tail -1
# A Apple já verificou o OBS; aqui não há quem clique em "Abrir".
xattr -dr com.apple.quarantine /Applications/OBS.app
mkdir -p "$HOME/Library/Application Support/obs-studio"
cat > "$HOME/Library/Application Support/obs-studio/global.ini" <<'I'
[General]
FirstRun=true
MacOSPermissionsDialogLastShown=9
EnableAutoUpdates=false
I
cp "$HOME/Library/Application Support/obs-studio/global.ini" "$HOME/Library/Application Support/obs-studio/user.ini"
passo abre OBS; lim 20 open -a /Applications/OBS.app --args --startvirtualcam --disable-updater --minimize-to-tray
sleep 20; foto pedido
tem() { ffmpeg -hide_banner -f avfoundation -list_devices true -i "" 2>&1 | grep -q "OBS Virtual"; }
estado() { systemextensionsctl list | grep obsproject; ls /Library/SystemExtensions; sudo launchctl list | grep -i obsproject; pgrep -fl "mac-camera-extension|registerassistant|cameracaptured|sysextd"; }
DB=/Library/SystemExtensions/db.plist
troca() { sudo sh -c "plutil -convert xml1 -o - $DB | sed -E 's#<string>activated_[a-z_]+</string>#<string>$1</string>#' > /var/root/db.plist && cat /var/root/db.plist > $DB"; }
estado; fecha
for novo in activated_enabling activated_enabled; do
  tem && break
  passo "tenta $novo"; troca $novo; lim 15 sudo launchctl kickstart -k system/com.apple.sysextd; sleep 4; estado
  tem && break
  for p in registerassistantservice cameracaptured UVCAssistant; do sudo pkill -x $p; done; sleep 2
  open -a /Applications/OBS.app --args --startvirtualcam --disable-updater --minimize-to-tray; sleep 12; foto $novo; estado; fecha
done
passo cameras; tem && echo "ok   câmera do OBS disponível"
sudo log show --last 3m --style compact --predicate 'process == "sysextd" OR process == "registerassistantservice" OR (process == "OBS" AND eventMessage CONTAINS[c] "extension")' 2>/dev/null | cut -c1-260 | tail -60
sudo plutil -convert xml1 -o - $DB | tail -70

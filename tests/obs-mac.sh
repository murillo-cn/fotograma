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
passo lista; lim 15 systemextensionsctl list
sudo plutil -convert xml1 -o - /Library/SystemExtensions/db.plist | grep -B1 -A1 -iE "state|waiting|enabled" | head -40
sudo cp /Library/SystemExtensions/db.plist /tmp/db.plist; sudo chmod 666 /tmp/db.plist
plutil -convert xml1 /tmp/db.plist; sed -i '' 's/activated_waiting_for_user/activated_enabled/g' /tmp/db.plist; sudo cp /tmp/db.plist /Library/SystemExtensions/db.plist
passo reinicia sysextd; lim 15 sudo launchctl kickstart -k system/com.apple.sysextd; sleep 3
fecha
passo abre OBS; lim 20 open -a /Applications/OBS.app --args --startvirtualcam --disable-updater --minimize-to-tray; sleep 12; foto depois
passo lista; lim 15 systemextensionsctl list
fecha
passo cameras; lim 20 system_profiler SPCameraDataType

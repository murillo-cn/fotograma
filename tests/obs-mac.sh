#!/bin/bash
# Instala e autoriza a câmera do OBS em um Mac descartável com SIP desligado (máquinas do GitHub).
# Num Mac de verdade quem autoriza é a pessoa, em Ajustes do Sistema.
foto() { screencapture -x -t jpg /tmp/t.jpg; sips -Z 1100 -s formatOptions 45 /tmp/t.jpg --out /tmp/t2.jpg >/dev/null; echo "FOTO $1 $(base64 < /tmp/t2.jpg | tr -d '\n')"; }
brew install --cask obs 2>&1 | tail -1
mkdir -p "$HOME/Library/Application Support/obs-studio"
cat > "$HOME/Library/Application Support/obs-studio/global.ini" <<'I'
[General]
FirstRun=true
MacOSPermissionsDialogLastShown=9
EnableAutoUpdates=false
I
cp "$HOME/Library/Application Support/obs-studio/global.ini" "$HOME/Library/Application Support/obs-studio/user.ini"
open -a OBS --args --startvirtualcam --disable-updater --minimize-to-tray
sleep 20; foto pedido
systemextensionsctl list
sudo plutil -convert xml1 -o - /Library/SystemExtensions/db.plist | grep -B1 -A1 -iE "state|waiting|enabled" | head -40
sudo cp /Library/SystemExtensions/db.plist /tmp/db.plist; sudo chmod 666 /tmp/db.plist
plutil -convert xml1 /tmp/db.plist; sed -i '' 's/activated_waiting_for_user/activated_enabled/g' /tmp/db.plist; sudo cp /tmp/db.plist /Library/SystemExtensions/db.plist
sudo launchctl kickstart -k system/com.apple.sysextd; sleep 3
osascript -e 'quit app "OBS"'; sleep 3; pkill -x OBS; sleep 1
open -a OBS --args --startvirtualcam --disable-updater --minimize-to-tray; sleep 12; foto depois
systemextensionsctl list
osascript -e 'quit app "OBS"'; sleep 3; pkill -x OBS; sleep 1
system_profiler SPCameraDataType

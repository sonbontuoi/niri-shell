#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
command -v sway > /dev/null || { echo "cần sway"; exit 1; }
if [ "${1:-}" != ben-trong ]; then
  if [ $# = 0 ]; then
    rm -rf "$root"; "$0" bang & "$0" app & wait; "$0" phim; exit
  fi
  dir=$root/$1; rm -rf "$dir"; mkdir -p "$dir/config/niri" "$dir/config/niri-shell" "$dir/home"/{Desktop,Documents,Downloads,Music,Pictures,Projects,Videos}
  magick -size 192x108 xc: -sparse-color Shepards '0,0 #1b2a6b 60,18 #3f6be0 191,0 #7a3fb8 150,50 #e0668a 30,80 #1f8f9a 96,107 #243a8c 191,107 #f2a65a' \
    -blur 0x10 -resize 1920x1080! -attenuate 0.02 +noise Gaussian "$dir/wallpaper.png"
  mkdir -p "$dir/share/applications"
  for part in icons mime glib-2.0 sounds fonts themes locale X11 dbus-1 alacritty; do [ -e /usr/share/$part ] && ln -s /usr/share/$part "$dir/share/$part"; done
  for app in Alacritty firefox org.telegram.desktop org.gnome.Calculator org.gnome.Snapshot btop mpv chromium; do
    [ -f /usr/share/applications/$app.desktop ] && cp /usr/share/applications/$app.desktop "$dir/share/applications/"
  done
  for app in GIMP:gimp Inkscape:inkscape VLC:vlc Blender:blender Thunderbird:thunderbird Steam:steam Spotify:spotify Krita:krita 'OBS Studio:obs' Writer:libreoffice-writer Calc:libreoffice-calc Impress:libreoffice-impress; do
    printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=%s\nExec=true\n' "${app%:*}" "${app#*:}" > "$dir/share/applications/${app#*:}.desktop"
  done
  printf '#!/bin/sh\necho "alex:x:%s:%s:Alex Morgan:%s:/bin/bash"\n' "$(id -u)" "$(id -g)" "$dir/home" > "$dir/getent"; chmod +x "$dir/getent"
  magick -size 256x256 gradient:'#7aa2ff'-'#c26bd6' -gravity center -fill white -pointsize 132 -annotate +0+0 A "png:$dir/home/.face"
  cp settings/*.desktop files/*.desktop "$dir/share/applications/"
  cp setup/config.kdl "$dir/config/niri/config.kdl"
  sed -i '/^spawn-at-startup/d' "$dir/config/niri/config.kdl"
  cat > "$dir/config/niri-shell/config.toml" << T
pinned = ["Alacritty", "firefox", "org.telegram.desktop", "dev.NiriShell.Files"]
wallpaper = "$dir/wallpaper.png"
language = "english"
[bar]
accounts = []
T
  printf 'output * bg #000000 solid_color\noutput HEADLESS-1 mode 1920x1080\ndefault_border none\nexec %s ben-trong %s\n' "$PWD/examples/chup-anh.sh" "$1" > "$dir/sway.conf"
  env -u DISPLAY -u WAYLAND_DISPLAY WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 WLR_LIBINPUT_NO_DEVICES=1 timeout "${LAU:-55}" sway -c "$dir/sway.conf" > "$dir/sway.log" 2>&1
  cat "$dir/ket-qua.txt"; exit
fi

dir=$root/$2
if [ "${3:-}" != trong-niri ]; then
  export DBUS_SESSION_BUS_ADDRESS=unix:path=$dir/bus XDG_CONFIG_HOME=$dir/config
  ln -sfn "$HOME/.config/dconf" "$dir/config/dconf"
  target/release/niri-shell write-niri
  dbus-daemon --config-file=examples/gia/bus.conf --address="$DBUS_SESSION_BUS_ADDRESS" --nofork --nopidfile & bus=$!
  env -u DISPLAY -u NIRI_SOCKET HOME="$dir/home" XDG_DATA_DIRS="$dir/share" ADW_DEBUG_COLOR_SCHEME=prefer-dark LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 niri -c "$dir/config/niri/config.kdl" -- "$PWD/examples/chup-anh.sh" ben-trong "$2" trong-niri > "$dir/niri.log" 2>&1
  kill $bus; swaymsg exit; exit
fi
exec > "$dir/ket-qua.txt" 2>&1
export GIA=$dir PATH=$PWD/examples/gia:$PATH
fake_system
shell=target/release/niri-shell
"$shell" > "$dir/shell.log" 2>&1 & own=$!
sleep 1.5
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"'); echo "màn $W x $H"
shot() { sleep "${2:-0.8}"; grim "$dir/$1.png"; }
mouse() { target/debug/examples/chuot "$@"; }
at() { echo "to:$1,$2,$W,$H"; }
term() { niri msg action spawn -- alacritty -o window.dynamic_title=false -o 'window.decorations_theme_variant="Dark"' -o 'window.dimensions={columns=92,lines=30}' -o 'window.padding={x=18,y=16}' -o font.size=12 -T "$1" -e bash -c "$2; sleep 90"; }
open_all() {
  term 'flip.rs' "bat --paging=never --color=always --style=numbers $PWD/examples/anh/flip.rs"
  until_windows 1
  niri msg action spawn -- "$PWD/target/release/niri-shell-files" "$dir/home"
  until_windows 2
}
away="$(at 960 620)"
status="$(at $((W - 60)) 18)" clock="$(at $((W / 2)) 18)"
notify() {
  /usr/bin/gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications \
    --method org.freedesktop.Notifications.Notify "$1" 0 "$2" "$3" "$4" '[]' "{'desktop-entry': <'$2'>}" 1200 > /dev/null
}
press() { mouse "$1" wait:120 down:272 up:272 wait:250 "$away"; }
place() {
  local id; id=$(niri msg -j windows | jq "map(select(.app_id == \"$1\")) | min_by(.id).id")
  niri msg action set-window-width --id "$id" "$4"; niri msg action set-window-height --id "$id" "$5"
  niri msg action move-floating-window --id "$id" -x "$2" -y "$3"
}
open_all; place Alacritty 150 90 860 640; place dev.NiriShell.Files 860 270 900 580; sleep 0.8
if [ "$2" = bang ]; then
  mouse "$away" wait:50; shot 1-desktop
  press "$status"; shot 2-quick-settings; press "$status"
  notify Telegram org.telegram.desktop 'Lan Anh' 'Lunch at noon? I found a new place.'; sleep 0.3
  notify Firefox firefox 'Download complete' 'wallpaper.png is ready'; sleep 2.2
  press "$clock"; shot 3-calendar; press "$clock"
  "$shell" apps; shot 4-apps 1.1
elif [ "$2" = app ]; then
  term 'config.kdl' 'bat --paging=never --color=always --style=numbers setup/config.kdl | tail -30'; term 'cargo build' 'echo'; until_windows 4
  "$shell" minimize; sleep 0.8
  icon=$((W / 2 - 116))
  mouse "$(at $icon $((H - 1)))" wait:500 "$(at $icon $((H - 40)))" wait:700 "$(at $((icon + 20)) $((H - 130)))" wait:500 "run:grim $dir/5-windows.png" wait:200 "$away" wait:400
  niri msg action close-window; sleep 0.5
  niri msg action spawn -- "$PWD/target/release/niri-shell-settings" thanh-tren; until_windows 4; sleep 1
  place dev.NiriShell.Settings 430 100 1060 740; shot 6-settings 0.9
  "$shell" toggle-layout; sleep 0.8; shot 7-tiled
  bwrap --dev-bind / / --ro-bind "$dir/getent" /usr/bin/getent "$shell" lock & lock=$!; shot 8-lock 1.6; pkill -P $lock; kill $lock
elif [ "$2" = phim ]; then
  term 'cargo build' 'printf "   Compiling niri-shell v0.1.0\n    Finished release profile [optimized]\n"'; until_windows 3
  "$shell" minimize; sleep 0.8; mouse "$away" wait:50
  while [ ! -e "$dir/thoi" ]; do grim -t ppm -; done | ffmpeg -v error -f image2pipe -c:v ppm -use_wallclock_as_timestamps 1 -i - \
    -vf scale=1200:-2 -c:v libx264 -preset veryfast -crf 10 -fps_mode vfr "$dir/demo.mkv" & roll=$!
  icon=$((W / 2 - 116))
  mouse wait:500 "$status" wait:350 down:272 up:272 wait:1100 "$(at $((W - 140)) 100)" wait:350 "$(at $((W - 70)) 100)" wait:350 "$status" wait:150 down:272 up:272 wait:500 \
    "$clock" wait:200 down:272 up:272 wait:1100 down:272 up:272 wait:500
  "$shell" apps; sleep 1.3; "$shell" apps; sleep 0.6
  mouse "$(at $icon $((H - 40)))" wait:1000 "$(at $((icon + 20)) $((H - 130)))" wait:600 down:272 up:272 wait:1100 "$away" wait:300
  "$shell" minimize; sleep 0.9
  touch "$dir/thoi"; wait $roll
  ffmpeg -v error -ss 0.4 -i "$dir/demo.mkv" -vf fps=25 -c:v libwebp_anim -quality 80 -compression_level 5 -loop 0 "$dir/demo.webp"
fi
kill $own; echo XONG
niri msg action quit -s

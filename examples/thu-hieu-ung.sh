#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"
layout { background-color "#406080"; }
window-rule { open-floating true; }
binds {
    Mod+T hotkey-overlay-title="Terminal" { spawn "alacritty"; }
    Mod+Y { toggle-overview; }
}'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  [ "$1" != rong ] || echo 'animations { slowdown 5; }' >> "$dir/config/niri/config.kdl"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-truot hop cua-so thu-nho rong}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export GIA=$dir PATH=$PWD/examples/gia:$PATH
touch "$dir/goi.txt" "$dir/tin.txt" "$dir/loi.txt"
bin=${CARGO_TARGET_DIR:-target}/debug
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
mouse() { target/debug/examples/chuot "$@"; }
window() { niri msg -j windows | jq '.[0].id // empty'; }
frames() { mkdir -p "$dir/$1"; for n in $(seq -w "$2"); do niri msg action screenshot-screen --path "$dir/$1/$n.png"; sleep 0.012; done; sleep 0.4; }
spot() { niri msg -j windows | jq -r --argjson x "$1" --argjson y "$2" '.[0].layout.tile_pos_in_workspace_view | "\(.[0] + $x | round),\(.[1] + $y | round)"'; }
click() { mouse "to:$(spot "$1" "$2"),$W,$H" wait:"${3:-300}"; }
. examples/theo-ten.sh
kinds() { magick "$dir/$1"/*.png -crop "$2" +repage -format '%#\n' info: | sort -u | wc -l; }
many() { [ "$1" -ge "$2" ] && echo nhiều || echo "$1"; }
"$bin/niri-shell" write-niri; sleep 0.4
start() {
  DBUS_SESSION_BUS_ADDRESS=unix:path=/khong-co GTK_A11Y=none "$bin/niri-shell-settings" "$1" 2>> "$dir/loi.txt" &
  for _ in $(seq 60); do [ -n "$(window)" ] && break; sleep 0.05; done
}

case $2 in
truot)
  start thanh-tren; sleep 1.2
  a=$(spot 110 110) b=$(spot 110 330)
  mouse "to:$a,$W,$H" wait:500
  (frames truot 26) & sleep 0.05
  mouse "to:$b,$W,$H" wait:700; wait $!
  niri msg action screenshot-window --id "$(window)" --path "$dir/dung.png"; sleep 0.3
  read -r x y < <(spot 0 0 | tr , ' ')
  check "vệt sáng trượt qua nhiều chỗ giữa hai dòng" "$(many "$(kinds truot "200x420+$x+$((y + 60))")" 6)" nhiều
  mouse "to:$(spot 560 560),$W,$H" wait:300 scroll:40 wait:60 "run:grim $dir/cuon.png" wait:700 "run:grim $dir/cuon-xong.png"
  ;;
hop)
  start phim-tat; sleep 1.2
  on Terminal 300 && grim "$dir/tren-dong.png"
  (frames mo 22) & sleep 0.03
  mouse down:272 wait:30 up:272 wait:500; wait $!
  check "vệt sáng không đè lên hộp thoại" "$(magick "$dir/mo/22.png" -format '%[fx:p{510,300}==p{510,395}]' info:)" 1
  (frames dong 20) & sleep 0.03
  wtype -k Escape; wait $!
  check "hộp thoại nghiêng dần vào, nghiêng dần ra" "$(many "$(kinds mo 900x660+190+70)" 6) $(many "$(kinds dong 900x660+190+70)" 4)" "nhiều nhiều"
  ;;
cua-so)
  (frames mo 60) & alacritty --config-file /dev/null 2> /dev/null & app=$!
  sleep 2.2
  (frames dong 20) & sleep 0.03; kill $app; wait %1 2> /dev/null; sleep 0.8
  check "cửa sổ mở và đóng đều có nhịp" "$(many "$(kinds mo "${W}x$H+0+0")" 6) $(many "$(kinds dong "${W}x$H+0+0")" 5)" "nhiều nhiều"
  check "niri nhận shader" "$(grep -c 'error compiling.*shader\|error.*custom.*shader' "$dir/niri.log")" 0
  ;;
thu-nho)
  alacritty --config-file /dev/null 2> /dev/null & app=$!
  until_windows 1
  (frames thu 24) & sleep 0.2; "$bin/niri-shell" minimize; wait %2; sleep 0.4
  check "thu nhỏ thì cửa sổ lật xuống dần" "$(many "$(kinds thu "${W}x$H+0+0")" 4)" nhiều
  check "thu nhỏ xong thì khuất hẳn" "$(niri msg -j windows | jq length) $(niri msg -j workspaces | jq '[.[] | select(.is_active) | .active_window_id] | map(select(. != null)) | length')" "1 0"
  (frames hien 24) & sleep 0.2; "$bin/niri-shell" restore; wait %2; sleep 0.4
  check "hiện lại thì cửa sổ lật lên dần" "$(many "$(kinds hien "${W}x$H+0+0")" 5)" nhiều
  kill $app; wait $app 2> /dev/null; sleep 0.6
  ;;
rong)
  alacritty --config-file /dev/null -e sh -c 'seq -f "dòng chữ số %g" 30; sleep 60' 2> /dev/null & app=$!
  until_windows 1
  niri msg action move-window-to-tiling; sleep 2.5
  tall() { niri msg -j windows | jq '.[0].layout.tile_size[1]'; }
  before=$(tall)
  still() { sleep 1.2; niri msg action screenshot-screen --path "$dir/$1/yen.png"; sleep 0.4; }
  words() {
    local far=0 last=$dir/$1/yen.png
    for shot in "$dir/$1"/*.png; do
      off=$(magick "$shot" "$last" -crop 190x400+20+60 +repage -fuzz 25% -metric AE -compare -format '%[distortion]\n' info: | awk '{ printf "%d", $1 * 190 * 400 }')
      [ "$off" -le "$far" ] || far=$off
    done
    [ "$far" -lt 60 ] && echo yên || echo "lệch $far điểm"
  }
  edges() { for shot in "$dir/$1"/*.png; do magick "$shot" -crop "${W}x1+0+500" +repage -fuzz 12% -fill white +opaque '#181818' -format '%[fx:int(mean*1000)]\n' info:; done | uniq | wc -l; }
  niri msg action maximize-window-to-edges; frames ra 26; still ra
  check "phóng to: chữ đứng yên, không bị kéo giãn" "$(words ra)" yên
  check "phóng to: mép chạy ra dần" "$(many "$(edges ra)" 8)" nhiều
  check "phóng to: chiều cao giữ nguyên" "$(tall)" "$before"
  niri msg action maximize-window-to-edges; frames vao 26; still vao
  check "thu về: chữ đứng yên, không bị kéo giãn" "$(words vao)" yên
  check "thu về: mép chạy vào dần" "$(many "$(edges vao)" 8)" nhiều
  check "niri nhận shader" "$(grep -c 'error compiling.*shader\|error.*custom.*shader' "$dir/niri.log")" 0
  kill $app; wait $app 2> /dev/null; sleep 0.4
  ;;
esac
check "không báo lỗi" "$(grep -vc '^$' "$dir/loi.txt")" 0
echo XONG

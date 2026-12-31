#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"
debug { dbus-interfaces-in-non-session-instances; }
window-rule { open-floating true; default-column-width { fixed 400; }; default-window-height { fixed 300; }; }'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  printf 'wallpaper = "%s/nen.png"\n[bar]\nislands = true\n' "$dir" > "$dir/config/niri-shell/config.toml"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-vung man cua-so yeu hong tat}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export GIA=$dir PATH=$PWD/examples/gia:$PATH
touch "$dir/goi.txt"
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
shell=target/release/niri-shell
mouse() { target/debug/examples/chuot "$@"; }
at() { echo "to:$1,$2,$W,$H"; }
click() { mouse "$(at "$1" "$2")" wait:120 down:272 wait:40 up:272 wait:"${3:-300}"; }
drag() { mouse "$(at "$1" "$2")" wait:60 down:272 "$(at $((($1 + $3) / 2)) $((($2 + $4) / 2)))" wait:40 "$(at "$3" "$4")" wait:60 up:272 wait:250; }
button() { click $((W / 2 + $1)) $((H - 82)) "${2:-300}"; }
shot() { grim "$dir/$1.png"; }
layers() { niri msg -j layers | jq "[.[] | select(.namespace == \"niri-shell-$1\")] | length"; }
films() { find "$dir" -name '*.mp4' | wc -l; }
film() { find "$dir" -name '*.mp4' | head -1; }
lamp() { grim -g "0,0 ${W}x44" - | magick - -depth 8 txt: | grep -im1 '#ED333B' | cut -d: -f1; }
wait_for() { for _ in $(seq "${3:-60}"); do [ "$($1)" = "$2" ] && break; sleep 0.1; done; $1; }
lit() { [ -n "$(lamp)" ] && echo sáng || echo tắt; }
bubbles() { layers note; }
about() { ffprobe -v error -select_streams "$1" -show_entries "stream=$2" -of csv=p=0 "$(film)"; }
length() { ffprobe -v error -show_entries format=duration -of csv=p=0 "$(film)" | awk -v a="$1" -v b="$2" '{print ($1 >= a && $1 <= b) ? "vừa" : $1}'; }
near() { magick compare -metric RMSE "$1" "$2" null: 2>&1 | sed 's/.*(\(.*\))/\1/' | awk '{print ($1 < 0.05) ? "giống" : $1}'; }
frame() { ffmpeg -v error -y -ss 0.5 -i "$(film)" -frames:v 1 "$dir/khung.png"; }
stop() { x=$(lamp) && click "${x%,*}" "${x#*,}" 100; }

if [ "$2" = yeu ] || [ "$2" = hong ]; then
  mkdir -p "$dir/bin" && bad=nvh264enc && [ "$2" = hong ] && bad=pipewiresrc
  printf '#!/bin/sh\ncase "$*" in *%s*) echo "ERROR: no such thing" >&2; exit 1;; esac\nexec /usr/bin/gst-launch-1.0 "$@"\n' $bad > "$dir/bin/gst-launch-1.0"
  chmod +x "$dir/bin/gst-launch-1.0" && PATH=$dir/bin:$PATH
fi
$shell write-niri
$shell 2> "$dir/loi.txt" & daemon=$!
sleep 2

case $2 in
vung)
  grim -g "200,150 400x270" "$dir/that.png"
  $shell capture & sleep 0.7; shot 0-anh
  button -165; shot 1-phim
  drag 200 150 601 420; shot 2-da-keo
  check "chưa bấm thì chưa quay" "$(layers capture) $(films) $(lit)" "1 0 tắt"
  button 134 100
  check "bấm nút đỏ thì màn chọn nhường chỗ, đèn đỏ sáng" "$(wait_for lit sáng) $(layers capture)" "sáng 0"
  mouse "$(at 40 $((H - 40)))"; sleep 0.12; shot 3-dang-hien; sleep 2; shot 4-dang-quay
  stop; shot 5-dang-tat
  check "bấm đèn thì dừng, đèn tắt" "$(wait_for lit tắt)" tắt
  check "báo đã lưu" "$(wait_for bubbles 1) $(films)" "1 1"
  sleep 0.6; shot 6-bao
  check "đúng vùng, đúng kiểu" "$(about v:0 codec_name,width,height)" "h264,400,270"
  check "dài vừa đủ, không tiếng" "$(length 1.6 6) $(about a codec_name)" "vừa "
  check "không quá 60 hình một giây" "$(about v:0 avg_frame_rate | awk -F/ '{print ($1 / $2 < 63) ? "vừa" : $1 / $2}')" vừa
  frame
  check "hình đúng chỗ đã khoanh" "$(near "$dir/that.png" "$dir/khung.png")" giống
  ;;
man)
  $shell record; sleep 0.8; shot 1-mo-thang-phim
  check "gọi quay thì mở thẳng kiểu quay" "$(layers capture)" 1
  button 188; button -27; shot 2-tieng
  wtype -k Return
  check "Enter thì quay" "$(wait_for lit sáng)" sáng
  sleep 1.8
  $shell record
  check "gọi quay lần nữa thì dừng" "$(wait_for lit tắt) $(layers capture)" "tắt 0"
  check "cả màn, có tiếng" "$(wait_for films 1) $(about v:0 width,height) $(about a codec_name)" "1 $((W / 2 * 2)),$((H / 2 * 2)) aac"
  check "dài vừa đủ" "$(length 1.2 4)" vừa
  ;;
cua-so)
  alacritty --config-file /dev/null 2> /dev/null & app=$!
  for _ in $(seq 40); do [ "$(niri msg -j windows | jq length)" = 1 ] && break; sleep 0.1; done; sleep 0.5
  $shell capture & sleep 0.7; wtype v; sleep 0.4; button 56 700
  check "chọn Window thì nhường chỗ" "$(layers capture)" 0
  click $((W / 2)) $((H / 2)) 200
  check "bấm vào cửa sổ thì quay nó" "$(wait_for lit sáng)" sáng
  sleep 1.5; stop
  check "dừng và lưu" "$(wait_for lit tắt) $(wait_for bubbles 1) $(films)" "tắt 1 1"
  echo "cỡ: $(about v:0 width,height) cửa sổ: $(niri msg -j windows | jq -c '.[0].layout.window_size')"
  frame
  kill $app
  ;;
yeu)
  $shell capture video & sleep 0.7; drag 200 150 601 420; wtype -k Return
  check "card không quay được thì đổi cách" "$(wait_for lit sáng)" sáng
  sleep 1.8; grim -g "200,150 400x270" "$dir/that.png"; stop
  check "vẫn lưu đúng vùng" "$(wait_for lit tắt) $(about v:0 codec_name,width,height)" "tắt h264,400,270"
  frame; check "hình đúng chỗ đã khoanh" "$(near "$dir/that.png" "$dir/khung.png")" giống
  : > "$dir/loi.txt"
  ;;
hong)
  $shell capture video & sleep 0.7; wtype -k Return
  check "không quay được thì báo, không để tệp rỗng" "$(wait_for bubbles 1 90) $(films) $(lit)" "1 0 tắt"
  sleep 0.6; shot 1-bao-hong; : > "$dir/loi.txt"
  ;;
tat)
  $shell capture video & sleep 0.7; wtype -k Return
  check "đang quay" "$(wait_for lit sáng)" sáng
  sleep 1.5; kill -9 $daemon; sleep 1.5
  check "shell chết giữa chừng thì phim vẫn mở được" "$(length 0.8 4) $(about v:0 codec_name)" "vừa h264"
  check "không còn máy quay chạy ngầm" "$(pgrep -fc "gst-launch-1.0.*$dir")" 0
  ;;
esac
check "không báo lỗi" "$(grep -vc '^$' "$dir/loi.txt")" 0
[ "$2" = tat ] || kill $daemon
echo XONG

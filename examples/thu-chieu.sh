#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
shell=$PWD/${CARGO_TARGET_DIR:-target}/debug/niri-shell
niri_config="include optional=true \"niri-shell-mode.kdl\"
binds { Super+P repeat=false { spawn \"$shell\" \"chieu\"; }; }"
hai_man() {
  dir=$root/hai-man && mkdir -p "$dir/config/niri" "$dir/config/niri-shell" && : > "$dir/config/niri/config.kdl"
  ln -sfn "${XDG_CONFIG_HOME:-$HOME/.config}/dconf" "$dir/config/dconf"
  printf 'pinned = ["Alacritty"]\n' > "$dir/config/niri-shell/config.toml"
  printf 'output HEADLESS-1 mode 1000x700 position 0 0 bg #c02040 solid_color\noutput HEADLESS-2 mode 1000x700 position 1000 0 bg #2040c0 solid_color\nseat * hide_cursor 0\nexec %s ben-trong hai-man\n' "$PWD/examples/thu-chieu.sh" > "$dir/sway.conf"
  env -u DISPLAY -u WAYLAND_DISPLAY -u NIRI_SOCKET XDG_CONFIG_HOME="$dir/config" WLR_RENDERER=gles2 WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2 WLR_LIBINPUT_NO_DEVICES=1 timeout 50 sway -c "$dir/sway.conf" > "$dir/sway.log" 2>&1
}
if [ "${1:-}" != ben-trong ]; then
  rm -rf "$root"
  (run_parts phim) & one=$!
  while [ ! -d "$root/phim" ]; do sleep 0.05; done
  if command -v sway > /dev/null; then hai_man; fi
  wait $one; bad=$?
  command -v sway > /dev/null || { echo "BỎ QUA hai-man: không có sway"; exit $bad; }
  echo "[hai-man]" && cat "$dir/ket-qua.txt"
  grep -q '^XONG' "$dir/ket-qua.txt" && ! grep -q '^HỎNG' "$dir/ket-qua.txt" || bad=1
  exit $bad
fi

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
touch "$dir/viec.txt"; upstream=()
[ "$2" = phim ] && upstream=("$NIRI_SOCKET")
python3 -I examples/gia/niri-gia.py "$dir/niri.sock" "$dir/viec.txt" "$dir/config/niri/niri-shell.kdl" "$dir/rut" "${upstream[@]}" 2> "$dir/gia.log" & fake=$!
while [ ! -S "$dir/niri.sock" ]; do sleep 0.05; done
NIRI_SOCKET=$dir/niri.sock "$shell" 2> "$dir/dock.log" & dock=$!
sleep 1.2
conf=$dir/config/niri-shell/config.toml
mirror() { sed -n 's/^mirror = "\(.*\)"/\1/p' "$conf" | grep . || echo không; }
lit() { grep -A1 '^name = ' "$conf" | paste - - - | sed -nE 's/.*name = "([^"]+)".*on = true.*/\1/p' | sort | paste -sd+; }
done_as() { for _ in $(seq 40); do [ "$(mirror) $(lit)" = "$1" ] && break; sleep 0.05; done; echo "$(mirror) $(lit)"; }

case $2 in
phim)
  layers() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-project")] | length'; }
  shot() { niri msg action screenshot-screen --path "$dir/$1.png" && sleep 0.2; }
  wtype -M logo -k p -m logo; sleep 0.06; shot 0-dang-mo; sleep 0.4; shot 1-da-mo
  check "Super+P mở bảng rồi thả tay vẫn ở đó" "$(layers) $(mirror)" "1 không"
  wtype -k Right; sleep 0.4; shot 2-mirror; wtype -k Escape; sleep 0.5
  check "Esc thì đóng, không đổi gì" "$(layers) $(mirror)" "0 không"
  wtype -M logo -k p -s 250 -k p -s 250 -m logo; sleep 0.05; shot 3-dang-dong
  check "giữ Super bấm P hai lần rồi thả thì sang Mirror" "$(done_as 'DP-1 DP-1+HDMI-A-1')" "DP-1 DP-1+HDMI-A-1"
  sleep 0.4; check "xong thì bảng tự đóng" "$(layers)" 0
  ;;
hai-man)
  at() { echo "to:$1,$2,2000,700"; }
  click() { target/debug/examples/chuot "$(at "$1" "$2")" wait:120 down:272 wait:40 up:272 wait:200; }
  look() { grim -o HEADLESS-2 - 2> /dev/null | magick - -format '%[hex:p{500,100}]' info: 2> /dev/null | cut -c1-6; }
  until_seen() { for _ in $(seq 60); do seen=$(look); [ "$seen" = "$1" ] && break; sleep 0.05; done; echo "${seen:-tắt}"; }
  active() { swaymsg -r -t get_outputs | jq -r '[.[] | select(.active) | .name] | sort | join("+")'; }
  until_lit() { for _ in $(seq 80); do [ "$(active)" = "$1" ] && break; sleep 0.05; done; active; }
  wtype -s 45000 & keys=$!
  target/debug/examples/chuot "$(at 500 650)" wait:45000 & hand=$!
  sleep 0.3; before=$(look)
  wtype -M logo -s 900 -m logo & sleep 0.15; "$shell" project; sleep 0.25; "$shell" project; sleep 0.25; grim "$dir/1-mirror.png"; wait $!
  check "chọn Mirror thì ghi lại" "$(done_as 'HEADLESS-1 HEADLESS-1+HEADLESS-2')" "HEADLESS-1 HEADLESS-1+HEADLESS-2"
  check "màn kia hiện ảnh màn gốc" "$(until_seen C02040)" C02040
  check "cửa sổ ở màn kia được đưa sang" "$(grep -c '"MoveWorkspaceToMonitor": {"output": "HEADLESS-1", "reference": {"Id": 2}}' "$dir/viec.txt")" 1
  check "màn kia đứng xa, chuột không lạc" "$(grep -c 'position x=[24]0000' "$dir/config/niri/niri-shell.kdl")" 1
  "$shell" project; sleep 0.4; wtype -k Left -s 100 -k Return
  check "về Join thì trả lại ảnh cũ" "$(until_seen "$before")" "$before"
  check "cửa sổ về lại màn của nó" "$(done_as 'không HEADLESS-1+HEADLESS-2'; grep -c '"MoveWorkspaceToMonitor": {"output": "HEADLESS-2", "reference": {"Id": 2}}' "$dir/viec.txt")" "$(printf 'không HEADLESS-1+HEADLESS-2\n1')"
  "$shell" project; sleep 0.4; click 900 60; sleep 0.45
  check "bấm ra ngoài thì đóng, không đổi" "$(mirror) $(grim -o HEADLESS-1 - | magick - -crop 400x200+300+250 +repage -format %k info:)" "không 1"
  "$shell" project; sleep 0.4; click 578 350
  check "bấm ô Only thì tắt màn kia" "$(done_as 'không HEADLESS-1') $(until_lit HEADLESS-1)" "không HEADLESS-1 HEADLESS-1"
  echo HEADLESS-1 > "$dir/rut"; swaymsg output HEADLESS-1 disable > /dev/null
  check "rút màn đang sáng thì màn còn lại tự bật" "$(until_lit HEADLESS-2)" HEADLESS-2
  rm "$dir/rut"; swaymsg output HEADLESS-1 enable > /dev/null
  check "cắm lại thì màn kia tắt như cũ" "$(until_lit HEADLESS-1) $(lit)" "HEADLESS-1 HEADLESS-1"
  "$shell" project; sleep 0.4; wtype -k Right -s 100 -k Right -s 100 -k Return
  check "bấm tới nữa thì vòng lại, về Join" "$(done_as 'không HEADLESS-1+HEADLESS-2')" "không HEADLESS-1+HEADLESS-2"
  hosts() { for name in HEADLESS-1 HEADLESS-2; do [ "$(grim -o $name - | magick - -crop "$1" +repage -format '%k' info: 2> /dev/null || echo 0)" -gt 1 ] && echo $name; done | paste -sd+; }
  top=1000x40+0+0 bottom=1000x100+0+600
  until_hosts() { for _ in $(seq 60); do [ "$(hosts "$1")" = "$2" ] && break; sleep 0.05; done; hosts "$1"; }
  check "mặc định thanh có ở cả hai màn" "$(until_hosts "$top" HEADLESS-1+HEADLESS-2)" HEADLESS-1+HEADLESS-2
  main=$(grep -B8 '^main = true' "$conf" | sed -n 's/^name = "\(.*\)"/\1/p' | tail -1)
  sed -i 's/^only_main = false/only_main = true/' "$conf"
  check "chỉ hiện ở màn chính thì màn kia hết thanh" "$(until_hosts "$top" "${main:-HEADLESS-1}")" "${main:-HEADLESS-1}"
  check "dock cũng chỉ ở màn chính" "$(until_hosts "$bottom" "${main:-HEADLESS-1}")" "${main:-HEADLESS-1}"
  sed -i '/name = "HEADLESS-2"/,/^main/s/^main = false/main = true/' "$conf"
  check "đổi màn chính thì thanh và dock đi theo" "$(until_hosts "$top" HEADLESS-2) $(until_hosts "$bottom" HEADLESS-2)" "HEADLESS-2 HEADLESS-2"
  grim "$dir/chi-man-chinh.png"
  kill $keys $hand
  ;;
esac
check "không báo lỗi" "$(grep -vc '^$' "$dir/dock.log") $(grep -c Error "$dir/gia.log")" "0 0"
kids=$(pgrep -P $dock | paste -sd,)
kill $dock $fake; wait $dock 2> /dev/null; sleep 0.2
check "tắt thì tiến trình con cũng tắt" "${kids:+có} $(ps -o pid= -p "${kids:-0}" | wc -l)" "có 0"
echo XONG
[ "$2" = hai-man ] && swaymsg exit

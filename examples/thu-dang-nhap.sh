#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='window-rule {
    geometry-corner-radius 12
}'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  mkdir -p "$dir/nha" && magick -size 300x300 gradient:'#ffb040'-'#a02060' "png:$dir/nha/.face"
  printf 'wallpaper = "%s/nen.png"\n' "$dir" > "$dir/config/niri-shell/config.toml"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-vao sai nguoi nut mat}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export GIA=$dir PATH=$PWD/examples/gia:$PATH XDG_STATE_HOME=$dir/nho GREETD_SOCK=$dir/greetd.sock
[ "$(command -v systemctl)" = "$PWD/examples/gia/systemctl" ] || exit 1
read -r width height < <(niri msg -j outputs | jq -r '[.[].logical]|first|"\(.width) \(.height)"')
shot() { grim "$dir/$1.png" 2> /dev/null; }
light() { shot soi && magick "$dir/soi.png" -format '%[fx:round(100*mean)]' info:; }
alive() { [ -d /proc/$dang ] && echo còn || echo hết; }
start() { target/debug/niri-shell greet 2>> "$dir/loi.txt" & dang=$!; }
heard() { cat "$dir/greetd.txt" 2> /dev/null | tr '\n' '|'; }
top=$((height / 2 - 72 * (526 / 2 - 204) / 100))
click() { press $((width / 2 + $1 * 72 / 100)) $((top + $2 * 72 / 100)) "$3"; }
corner() { press $((width - 43 - $1)) $((height - 43)) "$2"; }
press() {
  local at="$1,$2,$width,$height"
  target/debug/examples/chuot "to:$at" wait:60 "to:$at" down:272 wait:40 up:272 wait:"$3"
}
if [ "$2" != mat ]; then
  python3 -I examples/gia/greetd.py "$dir" 2>> "$dir/loi.txt" & may=$!
  sleep 0.3
fi
bare="$(light)"

case $2 in
vao)
  start; sleep 0.2; shot 1-dang-hien; sleep 1.3; shot 2-hien
  wtype sai -k Return; sleep 3.2; : > "$dir/greetd.txt"
  wtype mo-cua && sleep 0.4 && shot 3-go && wtype -k Return
  wait $dang; check "đúng mật khẩu thì thoát êm, mã" "$?" 0
  check "vào đúng phiên niri" "$(heard)" "tạo lan|vào niri-session XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=niri XDG_SESSION_DESKTOP=niri DESKTOP_SESSION=niri|"
  check "nhớ người vừa vào" "$(jq -r '.last + " " + .sessions.lan' "$dir/nho/niri-shell-login.json")" "lan niri"
  ;;
sai)
  start; sleep 1.4
  wtype -k Return; sleep 0.6; shot 1-trong
  check "Enter khi trống không gửi mật khẩu" "$(heard)" "tạo lan|"
  wtype sai -k Return; sleep 3.2
  check "sai rồi thử tiếp được" "$(heard)" "tạo lan|tạo lan|sai|"
  wtype sai -k Return; sleep 0.6; shot 2-sai
  wtype mo-cua -k Return; sleep 0.6; shot 3-bi-khoa
  check "sai thì không vào" "$(alive) $(heard | grep -c 'vào')" "còn 0"
  ;;
nguoi)
  start; sleep 1.4
  click 104 56 90; shot 1-dang-doi; sleep 0.8; shot 2-nguoi-kia
  click 0 289 90; shot 3-dang-doi-phien; sleep 0.6; shot 4-phien
  wtype mo-cua -k Return; wait $dang
  check "vào đúng người" "$(heard | cut -d'|' -f1)" "tạo minh"
  check "nhớ phiên của người đó" "$(jq -r '.last' "$dir/nho/niri-shell-login.json")" minh
  start; sleep 1.4; shot 5-lan-sau
  wtype -k Up && sleep 0.6 && wtype mo-cua -k Return; wait $dang
  check "mũi tên lên thì về người trước" "$(grep tạo "$dir/greetd.txt" | tail -1)" "tạo lan"
  ;;
nut)
  start; sleep 1.4
  for at in 96 48 0; do corner $at 600; done; shot 1-hoi-lai
  check "bấm một lần thì chỉ hỏi lại" "$(grep -c 'systemctl.*' "$dir/goi.txt" 2> /dev/null || true)" ""
  press $((width / 2)) 40 500; shot 2-thu-lai
  for at in 96 48 0; do corner $at 600; corner $at 700; done; shot 3-nut
  check "ngủ, khởi động lại, tắt máy" "$(grep -o 'systemctl.*' "$dir/goi.txt" | tr '\n' '|')" "systemctl suspend|systemctl reboot|systemctl poweroff|"
  ;;
mat)
  start; sleep 1.4
  wtype mo-cua -k Return; sleep 0.7; shot 1-khong-co-greetd
  check "không nói được với greetd thì không vào" "$(alive)" còn
  : > "$dir/loi.txt"
  ;;
esac
check "không báo lỗi" "$(cat "$dir/loi.txt")" ""
[ "$(alive)" = còn ] && kill $dang
[ -z "${may:-}" ] || kill $may
echo XONG

#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='window-rule {
    geometry-corner-radius 12
}'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  printf 'wallpaper = "%s/nen.png"\n[power]\nlock = %d\n' "$dir" "$([ "$1" = ranh ] && echo 3 || echo 0)" > "$dir/config/niri-shell/config.toml"
}
if [ "${1:-}" != ben-trong ]; then
  mkdir -p target && gcc -shared -fPIC -o target/pam-gia.so examples/gia/pam.c || exit 1
  run_parts ${*:-mo sai chet may ranh nut ngu bang}
fi

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
shot() { grim "$dir/$1.png" 2> /dev/null; }
lock() { LD_PRELOAD=$PWD/target/pam-gia.so target/debug/niri-shell lock 2>> "$dir/loi.txt" & khoa=$!; }
alive() { [ -d /proc/$khoa ] && echo còn || echo hết; }
light() { shot soi && magick "$dir/soi.png" -format '%[fx:round(100*mean)]' info:; }
locked() { [ "$(light)" = "$bare" ] && echo mở || echo khóa; }
daemon() {
  LD_PRELOAD=$PWD/target/pam-gia.so target/debug/niri-shell 2>> "$dir/loi.txt" & khoa=$!
  sleep "$1"
  bare="$(light)"
}
bare="$(light)"

case $2 in
mo)
  lock; sleep 0.25; shot 1-dang-khoa; sleep 1.2; shot 2-khoa
  check "khóa xong thì tiến trình còn sống" "$(alive)" còn
  check "ô mật khẩu sáng viền và có con trỏ nháy" "$(ringed 2-khoa) $(blinks)" "viền nháy"
  wtype abc && sleep 0.05 && shot 3-dang-go && sleep 0.4 && shot 4-go
  wtype -k Escape && sleep 0.4 && wtype mo-cua && sleep 0.3 && wtype -k Return && sleep 0.2 && shot 5-dang-kiem
  sleep 0.35; shot 6-dang-mo; sleep 0.9
  wait $khoa
  check "đúng mật khẩu thì mở, mã thoát" "$?" 0
  check "mở xong thì màn về như cũ" "$(light)" "$bare"
  ;;
sai)
  lock; sleep 1.4
  wtype sai-roi -k Return && sleep 0.62 && shot 1-rung && sleep 0.3 && shot 2-bao-sai
  check "sai mật khẩu thì vẫn khóa" "$(alive)" còn
  sleep 3; shot 3-het-bao
  wtype -k Return && sleep 0.8
  check "Enter khi ô trống thì vẫn khóa" "$(alive)" còn
  wtype mo-cua -k Return && sleep 1.6
  check "nhập lại đúng thì mở" "$(alive)" hết
  ;;
chet)
  lock; sleep 1.4
  kill -9 $khoa; wait $khoa 2> /dev/null; sleep 0.5; shot 1-khoa-chet
  [ "$(light)" != "$bare" ] && echo "ĐẠT  tiến trình khóa chết thì màn vẫn khóa" || echo "HỎNG tiến trình khóa chết thì màn mở toang"
  lock; sleep 1.4; shot 2-khoa-lai
  check "khóa lại được khi bản cũ chết" "$(alive)" còn
  old=$khoa; LD_PRELOAD=$PWD/target/pam-gia.so timeout 4 target/debug/niri-shell lock 2> "$dir/lan-hai.txt"
  [ $? = 124 ] && echo "HỎNG khóa chồng lần hai thì treo" || echo "ĐẠT  khóa chồng lần hai thì tự thôi"
  khoa=$old
  wtype mo-cua -k Return && sleep 1.6
  check "bản khóa lại vẫn mở được" "$(alive)" hết
  ;;
may)
  fake_system
  daemon 2
  check "giữ máy lại để kịp khóa trước khi ngủ" "$(said 'giữ sleep delay')" 1
  order Lock b true; sleep 1.5
  check "loginctl lock-session thì khóa" "$(locked)" khóa
  order Lock b false; sleep 2
  check "loginctl unlock-session thì mở" "$(locked)" mở
  order Sleep b true
  for _ in $(seq 40); do [ "$(said 'nhả sleep delay')" = 1 ] && break; sleep 0.05; done
  check "sắp ngủ thì khóa xong mới nhả" "$(said 'nhả sleep delay') $(locked)" "1 khóa"
  order Sleep b false; sleep 0.8
  check "thức dậy vẫn khóa và giữ lại cho lần sau" "$(said 'giữ sleep delay') $(locked)" "2 khóa"
  wtype mo-cua -k Return && sleep 1.6
  check "nhập đúng thì mở" "$(locked)" mở
  ;;
bang)
  apps() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-apps")] | length'; }
  daemon 1.8; daemon_pid=$khoa
  target/debug/niri-shell apps && sleep 0.9
  check "bảng app đang mở" "$(apps)" 1
  lock; sleep 1.4
  check "khóa màn thì bảng tự đóng" "$(apps)" 0
  wtype mo-cua -k Return && sleep 1.6; shot 1-mo-lai
  check "mở khóa thì màn trống" "$(alive) $(apps)" "hết 0"
  khoa=$daemon_pid
  ;;
ngu)
  export GIA=$dir PATH=$PWD/examples/gia:$PATH; : > "$dir/goi.txt"
  read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
  at() { target/debug/examples/chuot "to:$1,$2,$W,$H" wait:80 down:272 wait:40 up:272 wait:"$3"; }
  slept() { grep -c 'systemctl suspend' "$dir/goi.txt"; }
  lock; sleep 1.4; shot 1-yen
  for y in 50 60 70 80 85; do at $((W / 2)) $((H * y / 100)) 60; done
  check "bấm quanh giữa màn không ngủ" "$(slept)" 0
  at $((W - 43)) $((H - 43)) 60; shot 2-dang-mo; sleep 0.4; shot 3-hoi-lai
  check "bấm nút ngủ một lần thì chỉ hỏi lại" "$(slept) $(alive)" "0 còn"
  sleep 4.6; shot 4-thu-lai
  check "để đó thì nút thu lại như cũ" "$(magick compare -metric AE "$dir/1-yen.png[170x60+$((W - 240))+$((H - 70))]" "$dir/4-thu-lai.png[170x60+$((W - 240))+$((H - 70))]" null: 2>&1 | cut -d' ' -f1)" 0
  at $((W - 43)) $((H - 43)) 600; at $((W - 43)) $((H - 43)) 500
  check "bấm lần nữa mới ngủ" "$(slept) $(alive)" "1 còn"
  wtype -k Escape; sleep 0.2; wtype mo-cua -k Return && sleep 1.4
  ;;
nut)
  export GIA=$dir PATH=$PWD/examples/gia:$PATH
  read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
  press() { target/debug/examples/chuot "to:$((W - 480 + $1)),$2,$W,$H" wait:150 down:272 wait:40 up:272 wait:"$3"; }
  flaps() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-flap")] | length'; }
  daemon 2
  press 410 23 900 && press 438 414 700 && shot 1-bang
  press 146 475 120 && shot 2-dang-khoa && sleep 1.6 && shot 3-khoa
  check "bấm Lock trong bảng nhanh thì khóa, bảng đã đóng" "$(locked) $(flaps)" "khóa 0"
  wtype mo-cua -k Return && sleep 1.6 && shot 4-mo
  check "nhập đúng thì mở" "$(locked)" mở
  press 410 23 900
  check "mở lại rồi thì bảng nhanh vẫn chạy" "$(flaps)" 1
  ;;
ranh)
  daemon 2
  sleep 3
  check "để yên đủ lâu thì khóa" "$(locked)" khóa
  wtype mo-cua -k Return && sleep 1.7
  check "nhập đúng thì mở" "$(locked)" mở
  sleep 3.4
  check "để yên nữa thì khóa lại" "$(locked)" khóa
  ;;
esac
check "không báo lỗi" "$(cat "$dir/loi.txt")" ""
[ "$(alive)" = còn ] && kill $khoa
[ -z "${fake:-}" ] || kill $fake $bus
echo XONG

#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='window-rule {
    geometry-corner-radius 12
}'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  printf 'wallpaper = "%s/nen.png"\n[bar]\nsolid = 0.64\n' "$dir" > "$dir/config/niri-shell/config.toml"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-dung huy}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
fake_system
target/debug/niri-shell 2> /dev/null & paper=$!
bwrap --dev-bind / / --bind "$dir/polkit" /run/polkit target/debug/niri-shell ask-password 2> "$dir/loi.txt" & agent=$!
sleep 1
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
ask() { order Ask sss "$1" "Authentication is required to change the system time." "${2:-System Settings}"; }
shot() { grim "$dir/$1.png"; }
count() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-auth")] | length'; }
click() { target/debug/examples/chuot "to:$1,$2,$W,$H" wait:120 down:272 wait:40 up:272; }
check "đăng ký với hệ thống" "$(said 'đăng ký unix-session 9')" 1

case $2 in
dung)
  ask c1; sleep 0.12; shot 1-dang-hien; sleep 0.9; shot 2-hien
  check "hiện bảng hỏi" "$(count)" 1
  check "ô mật khẩu sáng viền và có con trỏ nháy" "$(ringed 2-hien) $(blinks)" "viền nháy"
  wtype sai -k Return && sleep 0.5 && shot 3-sai && sleep 0.4
  check "sai thì vẫn hỏi tiếp" "$(said 'c1 hỏi sai') $(said 'c1 được') $(count)" "1 0 1"
  wtype mo-cua && sleep 0.3 && shot 4-go
  click $((W / 2 + 95)) $((H / 2 - 217 + 381)); sleep 0.2; shot 5-dang-kiem; sleep 0.25; shot 6-dang-an; sleep 0.8
  check "đúng thì xong và bảng đóng" "$(said 'c1 được') $(count)" "1 0"
  ask c2 "A program with a really long name that never seems to end"; sleep 0.8; shot 7-ten-dai
  check "hỏi lần nữa thì hiện lại" "$(count)" 1
  wtype mo-cua -k Return && sleep 1.2
  check "lần hai cũng xong" "$(said 'c2 được') $(count)" "1 0"
  ;;
huy)
  ask h1; sleep 0.8; wtype -k Escape && sleep 0.8
  check "Escape thì hủy" "$(said 'h1 Cancelled') $(count)" "1 0"
  ask h2; sleep 0.8; click $((W / 2 - 100)) $((H / 2 - 217 + 381)); sleep 0.8
  check "bấm Cancel thì hủy" "$(said 'h2 Cancelled') $(count)" "1 0"
  ask h3; sleep 0.8; order Stop s h3; sleep 0.8
  check "hệ thống hủy thì bảng tự đóng" "$(said 'h3 Cancelled') $(count)" "1 0"
  ask h4; sleep 0.6; wtype mo-cua -k Return && sleep 0.1 && wtype -k Escape && sleep 1
  check "hủy lúc đang kiểm thì không tính là đúng" "$(said 'h4 Cancelled') $(said 'h4 được') $(count)" "1 0 0"
  name=$(order Agent | cut -d'"' -f2)
  busctl --address="$DBUS_SYSTEM_BUS_ADDRESS" call "$name" /org/freedesktop/PolicyKit1/AuthenticationAgent \
    org.freedesktop.PolicyKit1.AuthenticationAgent BeginAuthentication 'sssa{ss}sa(sa{sv})' a b "" 0 la 0 > "$dir/la.txt" 2>&1
  check "người lạ gọi thì từ chối" "$(grep -c Unauthorized "$dir/la.txt") $(count)" "1 0"
  ;;
esac
check "không báo lỗi" "$(cat "$dir/loi.txt")" ""
kill $agent $fake $paper $bus 2> /dev/null
echo XONG

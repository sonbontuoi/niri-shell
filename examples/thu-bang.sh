#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell-mode.kdl"'
prepare() { printf 'pinned = ["Alacritty"]\n[sound]\non_change = %s\n' "$([ "$1" = tat-tieng ] && echo false || echo true)" > "$dir/config/niri-shell/config.toml"; }
[ "${1:-}" = ben-trong ] || run_parts ${*:-am-luong tat-tieng do-sang den-phim}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export GIA=$dir PATH=$PWD/examples/gia:$PATH
touch "$dir/goi.txt"
[ "$2" = den-phim ] && fake_system
shell=${CARGO_TARGET_DIR:-target}/release/niri-shell
"$shell" > "$dir/dock.log" 2>&1 &
pid=$!
sleep 1.5
panels() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-level")] | length'; }
shot() { niri msg action screenshot-screen --path "$dir/$1.png" && sleep 0.25; }
played() { grep -c '^pw-play .*audio-volume-change' "$dir/goi.txt"; }
key() { "$shell" volume "$1"; }
bright() { magick "$dir/$1.png" -gravity south -crop 260x40+0+118 +repage -alpha off -colorspace gray -format '%[fx:maxima>0.6?1:0]' info:; }

case $2 in
am-luong)
  shot 0-chua-bam
  check "chưa bấm thì chưa có gì" "$(panels) $(bright 0-chua-bam)" "0 0"
  key up && sleep 0.03 && niri msg action screenshot-screen --path "$dir/1-dang-mo.png" && sleep 0.5 && shot 2-da-mo
  check "bấm to thì hiện bảng" "$(panels) $(bright 2-da-mo)" "1 1"
  check "tăng thật" "$(cat "$dir/loa")" "60 0"
  check "có tiếng như GNOME" "$(played)" 1
  sleep 1.6
  check "thôi bấm thì tự ẩn" "$(panels)" 0
  for _ in $(seq 8); do key down; done
  sleep 0.3 && shot 3-nho-dan
  check "bấm liên tục thì vẫn một bảng, giảm đủ" "$(panels) $(cat "$dir/loa")" "1 0 0"
  key up && key up && key mute && sleep 0.4
  before=$(played) && key mute && key mute && sleep 0.4 && shot 4-tat
  check "đang tắt tiếng thì không kêu" "$(cat "$dir/loa") $(($(played) - before))" "20 1 1"
  key up && sleep 0.4
  check "đang tắt mà bấm to thì mở tiếng lại, chưa tăng" "$(cat "$dir/loa")" "20 0"
  before=$(played) && key mic && sleep 0.5 && shot 5-mic
  check "tắt mic thì hiện bảng, không kêu" "$(panels) $(cat "$dir/mic") $(($(played) - before))" "1 50 1 0"
  niri msg action power-off-monitors 2> /dev/null; niri msg action power-on-monitors 2> /dev/null
  sleep 2
  check "ẩn hẳn, dock vẫn chạy" "$(panels) $([ -d /proc/$pid ] && echo sống)" "0 sống"
  ;;
do-sang)
  sent() { grep -c '^i2ctransfer' "$dir/goi.txt"; }
  "$shell" brightness up && sleep 0.03 && niri msg action screenshot-screen --path "$dir/1-dang-mo.png" && sleep 0.6 && shot 2-da-mo
  check "bấm sáng hơn thì hiện bảng, màn đang dùng sáng lên" "$(panels) $(bright 2-da-mo) $(cat "$dir/sang")" "1 1 91"
  for _ in $(seq 6); do "$shell" brightness down; done; sleep 0.8; shot 3-toi-dan
  check "bấm liên tục thì tới đúng mức cuối" "$(panels) $(cat "$dir/sang")" "1 31"
  check "và không bắt màn chạy từng nấc" "$([ "$(sent)" -le 6 ] && echo gọn)" gọn
  for _ in $(seq 6); do "$shell" brightness down; done; sleep 0.6
  check "tối nhất thì dừng ở 0" "$(cat "$dir/sang") $(played)" "0 0"
  sleep 1.6; check "thôi bấm thì tự ẩn" "$(panels)" 0
  kill $pid; sleep 0.3; "$shell" brightness up; sleep 0.2
  check "dock không chạy thì phím vẫn chỉnh được" "$(cat "$dir/sang")" 10
  ;;
den-phim)
  order Keys is 2 external; sleep 0.4
  check "chỉnh trong Cài đặt thì không hiện bảng" "$(panels)" 0
  order Keys is 2 internal; sleep 0.5; shot 1-den-phim
  check "bấm phím đèn bàn phím thì hiện mức" "$(panels) $(bright 1-den-phim)" "1 1"
  order Keys is 0 internal; sleep 0.5; shot 2-tat
  sleep 1.6; check "thôi bấm thì tự ẩn" "$(panels) $(played)" "0 0"
  ;;
tat-tieng)
  key up && sleep 0.4
  check "tắt tiếng báo trong Cài đặt thì chỉ hiện bảng" "$(panels) $(played)" "1 0"
  kill $pid; sleep 0.3
  key up
  check "dock không chạy thì phím vẫn chỉnh được" "$(cat "$dir/loa")" "70 0"
  ;;
esac
check "dock không báo lỗi" "$(grep -vc '^$' "$dir/dock.log")" 0
[ -z "${fake:-}" ] || kill $fake $bus
kill $pid 2> /dev/null; echo XONG

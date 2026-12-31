#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"'
[ "${1:-}" = ben-trong ] || run_parts ${*:-xep noi so doi}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
target/release/niri-shell write-niri
target/release/niri-shell 2> "$dir/loi.txt" &
sleep 1.2

count() { niri msg -j windows | jq length; }
open() {
  had=$(count)
  niri msg action spawn -- alacritty -T "$1" -o window.dimensions.columns=60 -o window.dimensions.lines=16 -e sleep 50
  for _ in $(seq 50); do [ "$(count)" -gt "$had" ] && break; sleep 0.1; done
  sleep 0.6
}
kinds() { niri msg -j windows | jq -r 'sort_by(.id) | map(if .is_floating then "nổi" else "hàng" end) | join(" ")'; }

open mot
check "mới vào thì nổi" "$(kinds)" "nổi"
case $2 in
xep)
  niri msg action toggle-window-floating && sleep 0.6 && open hai
  check "đang xếp hàng thì cửa sổ mới cũng xếp hàng" "$(kinds)" "hàng hàng"
  open ba
  check "cái thứ ba cũng vậy" "$(kinds)" "hàng hàng hàng"
  niri msg action toggle-window-floating && sleep 0.6 && open bon
  check "đổi lại thành nổi thì cửa sổ mới nổi" "$(kinds)" "hàng hàng nổi nổi"
  niri msg action focus-workspace-down && sleep 0.6 && open nam
  check "sang slide trống thì theo Cài đặt" "$(kinds)" "hàng hàng nổi nổi nổi"
  niri msg action focus-workspace-up && sleep 0.2 && niri msg action focus-tiling && sleep 0.6 && open sau
  check "quay về chọn cái xếp hàng thì lại xếp hàng" "$(kinds)" "hàng hàng nổi nổi nổi hàng"
  ;;
noi)
  open hai
  check "đang nổi thì cửa sổ mới cũng nổi" "$(kinds)" "nổi nổi"
  niri msg action maximize-window-to-edges && sleep 0.8 && open ba
  check "phóng to cửa sổ nổi thì cái mới vẫn nổi" "$(kinds)" "nổi hàng nổi"
  niri msg action fullscreen-window && sleep 0.8 && open bon
  check "toàn màn hình cũng vậy" "$(kinds)" "nổi hàng hàng nổi"
  writes=$(stat -c %Y "$XDG_CONFIG_HOME/niri/niri-shell-mode.kdl")
  sleep 1.1 && open nam
  check "kiểu không đổi thì không ghi lại tệp" "$(stat -c %Y "$XDG_CONFIG_HOME/niri/niri-shell-mode.kdl")" "$writes"
  ;;
doi)
  switch() { target/release/niri-shell toggle-layout && sleep 0.8; }
  names() { niri msg -j windows | jq -r 'map(select(.is_floating | not)) | sort_by(.layout.pos_in_scrolling_layout[0]) | map(.title) | join(" ")'; }
  chosen() { niri msg -j windows | jq -r '.[] | select(.is_focused) | .title'; }
  place() { niri msg action move-floating-window --id "$(niri msg -j windows | jq --arg t "$1" '.[] | select(.title == $t) | .id')" -x "$2" -y 50; }
  niri msg action focus-workspace-down && sleep 0.5 && open hai && open ba && open bon
  place bon 20 && place hai 200 && place ba 600 && sleep 0.6
  niri msg action focus-window --id "$(niri msg -j windows | jq '.[] | select(.title == "hai") | .id')" && sleep 0.3
  switch
  check "một lần thì cả slide xếp hàng, từ trái qua" "$(names) | $(chosen)" "bon hai ba | hai"
  check "slide khác không đổi" "$(niri msg -j windows | jq -r '.[] | select(.title == "mot") | .is_floating')" true
  open nam
  check "đang xếp thì cửa sổ mới cũng xếp" "$(names | wc -w)" 4
  switch
  check "thêm lần nữa thì tất cả tự do" "$(names) | $(chosen)" " | nam"
  open sau
  check "đang tự do thì cửa sổ mới cũng tự do" "$(names)" ""
  ;;
so)
  press() { target/release/niri-shell open "$1" && sleep "${2:-0.6}"; }
  here() { niri msg -j windows | jq -r --argjson ws "$(niri msg -j workspaces | jq '.[] | select(.is_focused) | .id')" '[.[] | select(.workspace_id == $ws)] | length'; }
  press 1
  check "app đang chọn thì không mở thêm" "$(count)" 1
  target/release/niri-shell minimize && sleep 0.6
  check "thu nhỏ thì khỏi màn" "$(here)" 0
  press 1
  check "số 1 gọi lại app ghim đầu tiên" "$(count) $(here)" "1 1"
  niri msg action close-window && sleep 0.6 && press 1 && until_windows 1
  check "chưa mở thì mở app lên" "$(count) $(niri msg -j windows | jq -r '.[0].app_id')" "1 Alacritty"
  open hai && open ba
  visited=""
  for _ in 1 2 3 4; do
    press 1 0.15
    visited="$visited $(niri msg -j windows | jq '.[] | select(.is_focused) | .id')"
  done
  check "bấm nhanh số 1 thì đi vòng qua đủ ba terminal" "$(echo $visited | cut -d' ' -f1-3 | tr ' ' '\n' | sort -u | wc -l) $(echo $visited | awk '{print $1 == $4}')" "3 1"
  press 7
  check "không có app ghim thứ 7 thì thôi" "$(count)" 3
  ;;
esac
check "không báo lỗi" "$(cat "$dir/loi.txt")" ""
echo XONG
niri msg action quit -s > /dev/null 2>&1

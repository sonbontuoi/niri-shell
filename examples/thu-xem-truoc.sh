#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"'
prepare() {
  [ "$1" = theo-bang ] || return
  rm "$dir/config/dconf" && mkdir -p "$dir/config/dconf" "$dir/bin"
  printf '#!/usr/bin/env bash\nexec /usr/bin/gsettings "$@"\n' > "$dir/bin/gsettings" && chmod +x "$dir/bin/gsettings"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-huy chet ap-dung noi-khac theo-bang}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
config=$XDG_CONFIG_HOME/niri-shell/config.toml
kdl=$XDG_CONFIG_HOME/niri/niri-shell.kdl
export GIA=$dir PATH=$PWD/examples/gia:$PATH
[ "$2" = theo-bang ] && { export PATH=$dir/bin:$PATH; /usr/lib/dconf-service & bus_kept=$DBUS_SESSION_BUS_ADDRESS; }
touch "$dir/goi.txt" "$dir/tin.txt"
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
target/debug/niri-shell write-niri
target/debug/niri-shell 2> "$dir/loi.txt" & shell=$!
sleep 1.5

window() { niri msg -j windows | jq '.[0].id // empty'; }
start() {
  DBUS_SESSION_BUS_ADDRESS=${bus_kept:-unix:path=/khong-co} GTK_A11Y=none target/debug/niri-shell-settings "$1" 2>> "$dir/cai-dat.txt" & app=$!
  for _ in $(seq 60); do [ -n "$(window)" ] && break; sleep 0.1; done
  id=$(window)
  niri msg action move-window-to-floating --id "$id"
  niri msg action set-window-width --id "$id" 1040 && niri msg action set-window-height --id "$id" 660
  niri msg action center-window --id "$id" && sleep 1.4
}
click() {
  read -r x y < <(niri msg -j windows | jq -r --argjson x "$1" --argjson y "$2" '.[0].layout.tile_pos_in_workspace_view | "\(.[0] + $x | round) \(.[1] + $y | round)"')
  target/debug/examples/chuot to:"$x,$((y - 3)),$W,$H" wait:120 to:"$x,$y,$W,$H" wait:120 down:272 wait:40 up:272 wait:"${3:-900}"
}
. examples/theo-ten.sh
bars() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-bar")] | length'; }
gap() { sed -n '/^layout/,/^}/s/^ *gaps //p' "$kdl"; }
saved() { sed -n "/^\[$1\]/,/^\[/p" "$config" | grep -c "$2"; }
until_bars() { for _ in $(seq 40); do [ "$(bars)" = "$1" ] && break; sleep 0.05; done; bars; }
shot() { grim "$dir/$1.png"; }

case $2 in
huy)
  start thanh-tren
  on "Show the top bar" 900 && shot 1-xem-truoc
  check "tắt thanh trong Cài đặt thì thấy ngay" "$(until_bars 0) $(saved bar '^on = false')" "0 0"
  on Cancel 900 - && shot 2-huy
  check "Hủy thì thanh về" "$(until_bars 1)" 1
  niri msg action close-window --id "$id" && sleep 0.8
  check "Hủy rồi thì đóng luôn, không hỏi" "$(window)" ""
  target/debug/examples/chuot to:"5,5,$W,$H" wait:50
  ;;
chet)
  start cua-so && before=$(gap)
  pull "Between windows" 0.7 900 && shot 1-xem-truoc
  check "kéo khe thì niri đổi ngay" "$([ "$(gap)" != "$before" ] && echo đổi) $(saved windows "^gap")" "đổi 0"
  on "Top Bar" 700 - && shot 2-sang-trang && on "Show the top bar" 900 && check "sang trang khác vẫn xem trước được" "$(until_bars 0)" 0
  { kill -9 $app && wait $app; } 2> /dev/null; sleep 1.2
  check "Cài đặt chết giữa chừng thì mọi thứ về cũ" "$(bars) $(gap)" "1 $before"
  ;;
noi-khac)
  start thanh-tren
  printf '[bar]\non = false\n' >> "$config"; until_bars 0 > /dev/null
  niri msg action spawn -- alacritty && sleep 1.2 && niri msg action focus-window --id "$id" && sleep 0.9 && shot 1-theo-kip
  id=$(niri msg -j windows | jq '.[] | select(.app_id == "Alacritty") | .id') && niri msg action close-window --id "$id" && sleep 0.6
  on "Show the top bar" 900 && on Apply 1200 -
  check "thanh bị tắt ở nơi khác, cửa sổ theo kịp nên gạt là bật lại" "$(until_bars 1) $(saved bar '^on = true')" "1 1"
  cp target/debug/niri-shell-settings "$dir/ban-moi" && mv "$dir/ban-moi" "$dir/cai-dat"; id=$(window) && niri msg action close-window --id "$id" && sleep 0.8
  "$dir/cai-dat" dock 2>> "$dir/cai-dat.txt" & sleep 1.5; old=$(window)
  cp target/debug/niri-shell-settings "$dir/ban-moi" && mv "$dir/ban-moi" "$dir/cai-dat"
  "$dir/cai-dat" am-thanh 2>> "$dir/cai-dat.txt"; sleep 2; shot 2-ban-moi
  check "có bản mới thì gọi lại là mở bản mới" "$([ -n "$(window)" ] && [ "$(window)" != "$old" ] && echo mới)" mới
  rm "$dir/cai-dat"
  ;;
theo-bang)
  tile() { target/debug/examples/chuot to:"$((W - 480 + $1)),$2,$W,$H" wait:150 down:272 wait:40 up:272 wait:"${3:-500}"; }
  drag() { target/debug/examples/chuot to:"$((W - 190)),$1,$W,$H" wait:100 down:272 wait:40 to:"$((W - 220)),$1,$W,$H" wait:40 to:"$((W - 250)),$1,$W,$H" wait:60 up:272 wait:600; }
  page() { "target/debug/niri-shell-settings" "$1" 2>> "$dir/cai-dat.txt"; sleep 0.9; }
  bar_of() { [ -n "$(place_of nút Apply)" ] && echo "đòi áp dụng" || echo gọn; }
  start thong-bao
  tile 410 23 900
  check "mở bảng thì Cài đặt chưa đổi gì" "$(value_of "Do Not Disturb") $(bar_of)" "tắt gọn"
  tile 416 161 && shot 1-im-lang
  check "bấm Silent thì công tắc trong Cài đặt trượt theo" "$(value_of "Do Not Disturb") $(bar_of)" "bật gọn"
  tile 416 161
  check "bấm lại thì về" "$(value_of "Do Not Disturb") $(bar_of)" "tắt gọn"
  page man-hinh
  tile 416 93 && shot 2-den-dem
  check "bấm Night Light thì theo" "$(value_of "Night Light") $(bar_of)" "bật gọn"
  drag 365 && shot 3-do-sang
  check "kéo độ sáng thì theo" "$(value_of winit)" "$(cat "$dir/sang")"
  page am-thanh
  drag 269 && shot 4-loa
  check "kéo loa thì theo" "$(awk -F'\t' '$1 == "trị" && $2 ~ /^[0-9]+$/ { print $2; exit }' <(map; cat "$dir/so-do"))" "$(cut -d' ' -f1 "$dir/loa")"
  page nguon
  tile 286 220 900 && shot 5-che-do
  check "bấm Balanced thì theo" "$(value_of Now)" Balanced
  page kieu
  check "đang sáng" "$(chosen Light) $(chosen Dark)" "chọn không"
  tile 329 93 900 && shot 6-toi
  check "bấm Dark thì theo" "$(chosen Light) $(chosen Dark) $(bar_of)" "không chọn gọn"
  tile 410 23 700
  on Light 900 && check "đổi trong Cài đặt thì đòi áp dụng" "$(chosen Light) $(bar_of)" "chọn đòi áp dụng"
  page thong-bao
  tile 410 23 900; tile 416 161
  check "đang sửa dở mà bấm bảng thì vẫn theo, phần sửa dở còn nguyên" "$(value_of "Do Not Disturb") $(bar_of)" "bật đòi áp dụng"
  tile 410 23 700
  page kieu && check "nền sáng đang thử vẫn đó" "$(chosen Light)" chọn
  on Cancel 900 - && check "Hủy thì về tối, chuông vẫn im" "$(chosen Dark) $(saved notices '^quiet = true')" "chọn 1"
  ;;
ap-dung)
  start thanh-tren
  on "Show the top bar" 900 && on Apply 1200 -
  check "Áp dụng thì lưu và giữ" "$(bars) $(saved bar '^on = false')" "0 1"
  niri msg action close-window --id "$id" && sleep 1
  check "đóng rồi vẫn giữ" "$(bars) $(window)" "0 "
  ;;
esac
check "không báo lỗi" "$(grep -vc '^$' "$dir/loi.txt")" 0
kill $shell; wait $shell 2> /dev/null
echo XONG

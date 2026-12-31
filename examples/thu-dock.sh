#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell-mode.kdl"'
prepare() {
  magick -size 800x600 xc:'#c02040' "$dir/do.png"
  magick -size 800x600 xc:'#2040c0' "$dir/xanh.png"
  cat > "$dir/config/niri-shell/config.toml" <<TOML
pinned = ["Alacritty", "firefox", "org.telegram.desktop", "org.gnome.Nautilus"]
wallpaper = "$dir/do.png"
bar = { on = false }
dock = { apps_button = false }
TOML
}
[ "${1:-}" = ben-trong ] || run_parts dock cat

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
target/release/niri-shell > "$dir/dock.log" 2>&1 &
dock=$!
sleep 1.5
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
icon=$(((W - 242) / 2 + 34)),$((H - 48)),$W,$H
edge=$(((W - 242) / 2 + 34)),$((H - 1)),$W,$H
close_row=$(((W - 242) / 2 + 34)),$((H - 113)),$W,$H
outside=$((W / 4)),$((H / 3)),$W,$H

mouse() { target/debug/examples/chuot "$@"; }
shot() { echo "run:niri msg action screenshot-screen --path $dir/$1.png"; }
windows() { niri msg -j windows | jq length; }
menus() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-catcher")] | length'; }
color() { niri msg action screenshot-screen --path "$dir/$1.png" && sleep 0.25 && magick "$dir/$1.png" -format '%[hex:p{20,20}]' info: | cut -c1-6; }
config=$XDG_CONFIG_HOME/niri-shell/config.toml
set_config() { sed "$1" "$config" > "$config.moi" && mv "$config.moi" "$config"; }
place() { niri msg -j windows | jq -c 'sort_by(.id) | map(.layout.tile_pos_in_workspace_view) | unique | length'; }
stores() { niri msg -j workspaces | jq '[.[] | select((.name // "") | startswith("thu-nho-"))] | length'; }
here() { jq -n --argjson w "$(niri msg -j windows)" --argjson s "$(niri msg -j workspaces)" '[$w[] | . as $x | $s[] | select(.id == $x.workspace_id and .is_active)] | length'; }

if [ "$2" = cat ]; then
mouse to:"$edge" wait:350 to:"$icon" wait:50 down:272 up:272 wait:1300 down:274 up:274 wait:900
check "mở sẵn hai cửa sổ" "$(windows) $(here)" "2 2"
target/release/niri-shell minimize && sleep 0.5
check "thu nhỏ một cái" "$(windows) $(here) $(stores)" "2 1 1"
target/release/niri-shell minimize && sleep 0.5
check "thu nhỏ cả hai" "$(windows) $(here) $(stores)" "2 0 1"
mouse to:"$edge" wait:350 to:"$icon" wait:50 down:272 up:272 wait:700 "$(shot 4-hien-lai)" wait:100
check "bấm icon thì hiện lại cái thu nhỏ sau cùng" "$(windows) $(here) $(stores)" "2 1 1"
target/release/niri-shell restore && sleep 0.5
check "hiện nốt thì kho biến mất" "$(windows) $(here) $(stores)" "2 2 0"
target/release/niri-shell minimize && sleep 0.5
check "thu nhỏ một, cái kia nhận phím" "$(here) $(niri msg -j windows | jq '[.[] | select(.is_focused)] | length')" "1 1"
mouse to:"$edge" wait:350 to:"$icon" wait:50 down:272 up:272 wait:900
check "còn cái khác đang hiện, bấm icon vẫn lấy lại cái đã thu nhỏ" "$(windows) $(here) $(stores)" "2 2 0"
mouse to:"$outside"
slide() { niri msg action focus-workspace "$1"; }
target/release/niri-shell minimize && sleep 0.5
slide 2 && sleep 0.15 && slide 1 && sleep 1
check "lướt ngang chỗ cất thì vẫn còn cất" "$(here) $(stores)" "1 1"
slide 2 && sleep 1.2
check "dừng lại ở chỗ cất thì nó thành slide thường" "$(here) $(stores)" "1 0"
target/release/niri-shell minimize && sleep 0.5
check "đứng ở đó vẫn thu nhỏ được" "$(here) $(stores)" "0 1"
slide 1 && sleep 0.5 && target/release/niri-shell restore && sleep 0.5
check "gọi lại thì về đủ" "$(windows) $(here) $(stores)" "2 2 0"
lists() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-windows")] | length'; }
now() { niri msg -j windows | jq '.[] | select(.is_focused) | .id'; }
line() { echo "$(((W - 242) / 2 + 60)),$((H - 150 + $1 * 36)),$W,$H"; }
eldest=$(niri msg -j windows | jq 'map(.id) | min') youngest=$(niri msg -j windows | jq 'map(.id) | max')
mouse to:"$edge" wait:350 to:"$icon" wait:90 to:"$outside" wait:500
check "lướt nhanh qua icon thì không bật danh sách" "$(lists)" 0
mouse to:"$edge" wait:350 to:"$icon" wait:900 "$(shot 4-danh-sach)" wait:150
check "đứng ở icon có hai cửa sổ thì hiện danh sách" "$(lists)" 1
mouse to:"$(line 0)" wait:500 "$(shot 4-danh-sach-chon)" wait:150 down:272 up:272 wait:700
check "bấm dòng đầu thì tới cửa sổ mở trước" "$(now) $(lists)" "$eldest 0"
mouse to:"$outside" wait:500 to:"$edge" wait:350 to:"$icon" wait:900 to:"$(line 1)" wait:300 down:272 up:272 wait:700
check "bấm dòng sau thì tới cửa sổ mở sau" "$(now) $(lists)" "$youngest 0"
target/release/niri-shell minimize && sleep 0.5
mouse to:"$outside" wait:500 to:"$edge" wait:350 to:"$icon" wait:900 "$(shot 4-danh-sach-cat)" wait:150 to:"$(line 1)" wait:300 down:272 up:272 wait:700
check "chọn cái đã thu nhỏ thì nó trở ra" "$(now) $(here) $(stores)" "$youngest 2 0"
mouse to:"$outside" wait:500 to:"$edge" wait:350 to:"$icon" wait:900 to:"$outside" wait:900
check "chuột đi chỗ khác thì danh sách đóng" "$(lists)" 0
kill $dock
echo XONG
exit
fi

check "hiện hình nền" "$(color nen-1)" C02040
set_config 's/do.png/xanh.png/'
sleep 0.2
between=$(color nen-2)
case $between in C02040 | 2040C0) check "đổi hình nền thì mờ dần" "$between" "màu ở giữa" ;; *) check "đổi hình nền thì mờ dần" "" "" ;; esac
sleep 0.6
check "hình nền mới hiện hẳn" "$(color nen-3)" 2040C0
echo 'hỏng = [' > "$config.hong" && cp "$config" "$config.tot" && mv "$config.hong" "$config" && sleep 0.3
check "cấu hình hỏng thì giữ như cũ" "$(color nen-4)" 2040C0
mv "$config.tot" "$config"

mouse to:"$icon" wait:400 "$(shot 1-re-chuot)" wait:150 down:272 up:272 wait:1300
check "bấm icon thì mở app" "$(windows)" 1
mouse down:273 up:273 wait:400 "$(shot 2-menu)" wait:150
check "mở app xong chuột vẫn ở trên dock, bấm phải ra menu" "$(menus)" 1
mouse to:"$outside" down:272 up:272 wait:700 "$(shot 3-da-an)" wait:150
check "bấm ra ngoài thì menu đóng" "$(menus) $(windows)" "0 1"

for delay in 1 50 100 160; do
  mouse to:"$edge" wait:350 to:"$icon" wait:50 down:273 up:273 wait:350 \
    to:"$outside" down:272 up:272 wait:$delay "$(shot "dong-$delay")" wait:500
done

mouse to:"$edge" wait:350 to:"$icon" wait:50 down:273 up:273 wait:350 to:"$close_row" wait:150 down:272 up:272 wait:900
check "menu Đóng thì đóng cửa sổ" "$(windows)" 0

mouse to:"$edge" wait:350 to:"$icon" wait:50 down:272 up:272 wait:900 down:274 up:274 wait:900
check "cửa sổ mới không nằm chồng khít" "$(windows) $(place)" "2 2"
mouse to:"$outside" wait:900

dock_shown() { niri msg action screenshot-screen --path "$dir/ne.png" && sleep 0.4 && [ "$(magick "$dir/ne.png" -format "%[hex:p{$(((W - 242) / 2 + 60)),$((H - 14))}]" info: | cut -c1-6)" != 2040C0 ] && echo hiện || echo ẩn; }
top=$(niri msg -j windows | jq '.[] | select(.is_focused) | .id')
for id in $(niri msg -j windows | jq '.[].id'); do niri msg action move-floating-window --id "$id" -x 100 -y 20; niri msg action set-window-height --id "$id" 400; done
sleep 0.9
check "không ai đè thì dock hiện" "$(dock_shown)" hiện
niri msg action move-floating-window --id "$top" -x 400 -y 350 && sleep 0.9
check "cửa sổ đè lên thì dock chui xuống" "$(dock_shown)" ẩn
beside=$((W / 2 + 170)) frames=()
for n in $(seq 24); do frames+=("to:$((beside + n % 2)),$((H - 1)),$W,$H" wait:30 "run:grim -g '$(((W - 242) / 2)),$((H - 90)) 242x90' $dir/mep-$n.png"); done
mouse to:"$beside,$((H - 1)),$W,$H" wait:900 "${frames[@]}" to:"$outside" wait:900
check "chuột nằm ở mép dưới, cạnh dock, thì dock đứng yên" "$(magick "$dir"/mep-*.png -format '%#\n' info: | sort -u | wc -l) $([ "$(magick "$dir/mep-9.png" -format '%[hex:p{181,76}]' info: | cut -c1-6)" != 2040C0 ] && echo hiện)" "1 hiện"
check "chuột đi thì dock chui xuống" "$(dock_shown)" ẩn
niri msg action move-floating-window --id "$top" -x 400 -y 20 && sleep 0.9
check "cửa sổ đi khỏi thì dock lên lại" "$(dock_shown)" hiện
niri msg action close-window --id "$top" && sleep 0.4

sizes() { niri msg -j windows | jq -c '[.[] | select(.title == "to") | {f: .is_floating, w: (.layout.tile_size[0] * 100 / '"$W"' | round)}]'; }
niri msg action spawn -- alacritty -T to -o window.dimensions.columns=80 -o window.dimensions.lines=20 -e sleep 60
for _ in $(seq 30); do [ "$(sizes)" != "[]" ] && break; sleep 0.1; done
sleep 0.3
big=$(niri msg -j windows | jq '.[] | select(.title == "to") | .id')
chosen=$(sizes)
niri msg action focus-window --id "$big" && niri msg action maximize-window-to-edges && sleep 0.6
check "phóng to thì lấp đầy" "$(sizes)" '[{"f":false,"w":99}]'
niri msg action screenshot-screen --path "$dir/phong-to.png" && sleep 0.4
at() { magick "$dir/phong-to.png" -format "%[hex:p{$1,$2}]" info: | cut -c1-6; }
check "phóng to vẫn chừa lề đủ bốn phía" "$(at 5 $((H / 2))) $(at $((W - 6)) $((H / 2))) $(at $((W / 2)) 5) $(at $((W / 2)) $((H - 6)))" "2040C0 2040C0 2040C0 2040C0"
check "lề chỉ rộng 8 px" "$([ "$(at 11 $((H / 2)))" != 2040C0 ] && [ "$(at $((W / 2)) $((H - 12)))" != 2040C0 ] && echo đúng)" đúng
niri msg action maximize-window-to-edges && sleep 1.2
check "trả lại thì về đúng cỡ đã chọn" "$(sizes)" "$chosen"
niri msg action set-window-width --id "$big" 100% && niri msg action set-window-height --id "$big" 100% && sleep 0.6
niri msg action maximize-window-to-edges && sleep 0.6 && niri msg action maximize-window-to-edges && sleep 1.4
check "trả lại mà vẫn choán hết màn thì thu về 70%" "$(sizes)" '[{"f":true,"w":69}]'
niri msg action close-window --id "$big" && sleep 0.5

printf '\n[dock]\nicon = 72.0\ntext = 16.0\n' >> "$config"
sleep 0.12 && niri msg action screenshot-screen --path "$dir/5-dang-to-ra.png"
sleep 0.8 && niri msg action screenshot-screen --path "$dir/6-to-han.png"
printf 'auto_hide = false\n' >> "$config"
sleep 2 && niri msg action screenshot-screen --path "$dir/7-luon-hien.png"
set_config '/auto_hide/d'
niri msg action toggle-overview && sleep 2 && niri msg action screenshot-screen --path "$dir/8-toan-canh.png" && sleep 0.3
niri msg action toggle-overview && sleep 2.5

ticks() { awk '{print $14 + $15}' "/proc/$dock/stat"; }
for _ in 1 2 3 4; do
  start=$(ticks)
  sleep 1.5
  used=$(($(ticks) - start))
  [ "$used" = 0 ] && break
done
check "đứng yên thì không tốn CPU" "$used" 0
awk '/^Pss:/ {printf "RAM %.1f MB\n", $2 / 1024}' "/proc/$dock/smaps_rollup"
echo "màn con: lúc đầu ${W}x$H, lúc cuối $(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width)x\(.height)"')"
kill "$dock" && echo XONG
niri msg action quit -s > /dev/null 2>&1

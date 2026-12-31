#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='input { mod-key-nested "Super"; }
binds { Mod+T { spawn "alacritty" "-e" "sleep" "30"; }; }
include optional=true "niri-shell.kdl"
include optional=true "niri-shell-mode.kdl"'
prepare() {
  magick -size 800x600 xc:'#2040c0' "$dir/xanh.png"
  printf 'pinned = ["Alacritty", "firefox"]\nwallpaper = "%s/xanh.png"\n' "$dir" > "$dir/config/niri-shell/config.toml"
  [ "$1" != trinh-duyet ] || echo 'animations { slowdown 4; }' >> "$dir/config/niri/config.kdl"
}
after() {
  until_so '! grep -q release "$dir/config/niri/niri-shell-mode.kdl"'
  check "thoát rồi thì tệp về dạng bản nào cũng đọc được" "$(grep -c release "$dir/config/niri/niri-shell-mode.kdl")" 0
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-keo phong-to phim-super keo-ngang nut trinh-duyet}

dir=$root/$2 config=$XDG_CONFIG_HOME/niri/config.kdl
exec > "$dir/ket-qua.txt" 2>&1
target/release/niri-shell write-niri
target/release/niri-shell 2> "$dir/loi.txt" &
sleep 1.5
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
shot() { niri msg action screenshot-screen --path "$dir/$1.png" && sleep 0.3; }
at() { magick "$dir/$1.png" -format "%[hex:p{$2,$3}]" info: | cut -c1-6; }

held() { niri msg -j workspaces > "$dir/slide.json"; niri msg -j windows | jq -c --slurpfile w "$dir/slide.json" '[.[] | .workspace_id as $id | ($w[0][] | select(.id == $id) | .name // "" | startswith("thu-nho-"))]'; }
case $2 in
keo)
  DBUS_SESSION_BUS_ADDRESS=unix:path=/khong-co GTK_A11Y=none target/release/niri-shell-settings cua-so 2> /dev/null &
  for _ in $(seq 60); do [ "$(niri msg -j windows | jq length)" = 1 ] && break; sleep 0.1; done
  sleep 1 && id=$(niri msg -j windows | jq '.[0].id')
  niri msg action set-window-width --id "$id" 500 && niri msg action set-window-height --id "$id" 330 && sleep 0.8
  niri msg action move-floating-window --id "$id" -x 60 -y 40 && sleep 0.8 && shot dau
  check "chưa đè thì dock hiện" "$([ "$(at dau $((W / 2)) $((H - 14)))" != 2040C0 ] && echo hiện)" hiện
  target/debug/examples/chuot to:310,62,$W,$H wait:100 down:272 wait:60 to:330,120,$W,$H wait:60 to:450,300,$W,$H wait:60 \
    to:560,440,$W,$H wait:900 "run:niri msg action screenshot-screen --path $dir/dang-keo.png" wait:300 \
    "run:niri msg -j windows > $dir/dang-keo.json" to:330,100,$W,$H wait:900 "run:niri msg action screenshot-screen --path $dir/keo-ve.png" wait:300 up:272 wait:300
  check "đang kéo vẫn biết cửa sổ ở đâu" "$(jq -c '.[0] | [.workspace_id != null, .layout.tile_pos_in_workspace_view != null]' "$dir/dang-keo.json")" "[true,true]"
  check "kéo đè lên thì dock chui xuống ngay" "$(at dang-keo $((W / 2 + 60)) $((H - 4)))$(at dang-keo $((W / 2 - 60)) $((H - 4)))" 2040C02040C0
  check "kéo đi thì dock lên lại" "$([ "$(at keo-ve $((W / 2)) $((H - 14)))" != 2040C0 ] && echo hiện)" hiện
  ;;
phong-to)
  niri msg action spawn -- alacritty -o colors.primary.background='"#103010"' -e sleep 40 && until_windows 1
  niri msg action maximize-window-to-edges && sleep 0.9 && shot phong-to
  check "phóng to thì góc vẫn bo" "$(at phong-to 9 9) $(at phong-to $((W - 10)) $((H - 10)))" "2040C0 2040C0"
  check "cạnh thì đầy" "$([ "$(at phong-to 10 $((H / 2)))" != 2040C0 ] && echo đầy)" đầy
  niri msg action fullscreen-window && sleep 0.9 && shot toan-man
  check "toàn màn hình thì kín cả góc" "$([ "$(at toan-man 1 1)" != 2040C0 ] && echo kín)" kín
  ;;
keo-ngang)
  for n in 1 2 3; do
    niri msg action spawn -- sh -c "WAYLAND_DEBUG=1 exec alacritty -T $n -e sleep 50 2> '$dir/app-$n.log'"
    for _ in $(seq 50); do [ "$(niri msg -j windows | jq length)" = "$n" ] && break; sleep 0.1; done
    sleep 0.5
    [ "$n" = 1 ] && niri msg action move-window-to-tiling && sleep 0.7
    niri msg action set-column-width 70% && sleep 0.5
  done
  order() { niri msg -j windows | jq -r 'sort_by(.layout.pos_in_scrolling_layout[0]) | map(.title) | join("")'; }
  chosen() { niri msg -j windows | jq -r '.[] | select(.is_focused) | .title'; }
  spot() { niri msg -j windows | jq -c '.[] | select(.is_focused) | .layout.tile_pos_in_workspace_view | map(round)'; }
  heard() { grep -oE "$1\([0-9]+" "$dir/app-$2.log" | grep -oE '[0-9]+$' | sort -u | wc -l; }
  drag() {
    wtype -M "$1" -s 1500 -m "$1" &
    target/debug/examples/chuot wait:200 to:"$2,$3,$W,$H" wait:120 down:272 wait:60 to:"$((($2 * 2 + $4) / 3)),$3,$W,$H" wait:60 \
      to:"$((($2 + $4 * 2) / 3)),$3,$W,$H" wait:60 to:"$4,$5,$W,$H" wait:100 "run:niri msg action screenshot-screen --path $dir/keo-$6.png" wait:200 up:272 wait:100
    wait $! && sleep 0.8
  }
  check "đang xếp hàng, đứng ở cái cuối" "$(order) $(chosen)" "123 3"
  drag alt 500 400 1200 400 phai
  check "giữ Alt kéo sang phải thì trượt về cửa sổ trước" "$(order) $(chosen)" "123 2"
  drag alt 1000 400 200 420 trai
  check "kéo sang trái thì trượt tới cửa sổ sau" "$(order) $(chosen)" "123 3"
  check "app không thấy cú kéo đó" "$(heard 'button' 3)" 0
  left=$(heard 'wl_keyboard#[0-9]+\.leave' 3)
  drag alt 800 400 840 400 nhe
  check "kéo nhẹ thì trở lại chỗ cũ, app không tưởng là bấm riêng phím Alt" "$(order) $(chosen) $(($(heard 'wl_keyboard#[0-9]+\.leave' 3) - left))" "123 3 1"
  wtype -M alt -s 900 -m alt &
  target/debug/examples/chuot wait:200 to:"$((W / 2)),400,$W,$H" wait:120 down:272 wait:60 up:272 wait:100; wait $!; sleep 0.4
  check "Alt bấm tại chỗ thì app vẫn nhận đủ một cú" "$(heard 'button' 3)" 2
  drag logo 1000 400 200 400 doi
  check "giữ Super kéo thì dời chính cửa sổ đó" "$([ "$(order)" != 123 ] && echo dời)" dời
  niri msg action toggle-window-floating && sleep 0.8
  before=$(spot)
  read -r x y < <(niri msg -j windows | jq -r '.[] | select(.is_focused) | .layout | "\(.tile_pos_in_workspace_view[0] + 200 | round) \(.tile_pos_in_workspace_view[1] + 150 | round)"')
  drag alt "$x" "$y" $((x + 90)) $((y + 40)) noi-alt
  check "cửa sổ nổi thì Alt để cho app dùng" "$(spot)" "$before"
  drag logo "$x" "$y" $((x + 90)) $((y + 40)) noi-super
  check "cửa sổ nổi thì Super vẫn kéo đi được" "$([ "$(spot)" != "$before" ] && echo dời)" dời
  ;;
nut)
  sed -i '/^prefer-no-csd/d' "$config" && sleep 0.4
  niri msg action spawn -- alacritty -o window.dimensions.columns=70 -o window.dimensions.lines=18 -e sleep 40; until_windows 1
  check "mở ra thì đang ở ngoài" "$(held)" "[false]"
  read -r x y < <(niri msg -j windows | jq -r '.[0].layout | "\(.tile_pos_in_workspace_view[0] + .window_offset_in_tile[0] + .window_size[0] - 97 | round) \(.tile_pos_in_workspace_view[1] + .window_offset_in_tile[1] + 18 | round)"')
  shot nut-truoc; target/debug/examples/chuot "to:$x,$y,$W,$H" wait:150 down:272 wait:30 up:272 wait:700
  check "bấm nút thu nhỏ của app thì cất đi như Super+Q" "$(held)" "[true]"
  target/release/niri-shell restore; sleep 0.7
  check "gọi lại thì trở ra" "$(held)" "[false]"
  ;;
trinh-duyet)
  mkdir -p "$dir/ho-so"
  for line in '"browser.aboutwelcome.enabled", false' '"browser.shell.checkDefaultBrowser", false' '"toolkit.telemetry.reportingpolicy.firstRun", false' \
    '"datareporting.policy.dataSubmissionEnabled", false' '"browser.startup.homepage_override.mstone", "ignore"' '"app.normandy.enabled", false' \
    '"network.captive-portal-service.enabled", false' '"network.connectivity-service.enabled", false'; do echo "user_pref($line);"; done > "$dir/ho-so/user.js"
  echo '<!doctype html><meta charset=utf-8><style>body{margin:0;background:#102030;color:#fff;font:bold 40px sans-serif}p{margin:200px 30px}</style><p>Một dòng chữ' > "$dir/trang.html"
  firefox --no-remote --profile "$dir/ho-so" "file://$dir/trang.html" > /dev/null 2>&1 & app=$!
  until_windows 1; sleep 3
  niri msg action move-window-to-tiling; sleep 2
  wide() { magick "$1" -crop 600x200+0+300 +repage -colorspace gray -threshold 55% -trim -format '%w' info: 2> /dev/null; }
  for way in mot hai; do
    mkdir -p "$dir/$way"; shot "yen-$way"; still=$(wide "$dir/yen-$way.png")
    niri msg action maximize-window-to-edges
    for n in $(seq -w 24); do niri msg action screenshot-screen --path "$dir/$way/$n.png"; sleep 0.02; done; sleep 1.6
    most=$(for frame in "$dir/$way"/*.png; do wide "$frame"; echo; done | sort -n | tail -1)
    check "đổi bề ngang lần $way: chữ trong trình duyệt không bị kéo giãn" "$([ "$most" -le $((still + 24)) ] && echo giữ || echo "$still thành $most")" giữ
  done
  read -r x y < <(niri msg -j windows | jq -r '.[0].layout | "\(.tile_pos_in_workspace_view[0] + .window_size[0] - 96 | round) \(.tile_pos_in_workspace_view[1] + 22 | round)"')
  shot nut-truoc; target/debug/examples/chuot "to:$x,$y,$W,$H" wait:200 down:272 wait:30 up:272 wait:900
  check "nút thu nhỏ của trình duyệt chỉ cất đi, không đóng" "$(held)" "[true]"
  target/release/niri-shell restore; sleep 0.9
  check "gọi lại thì trình duyệt trở ra" "$(held)" "[false]"
  kill $app; wait $app 2> /dev/null
  ;;
phim-super)
  overview() { niri msg -j overview-state | jq .is_open; }
  tap() { wtype -M logo -P Super_L -p Super_L -m logo && sleep 0.7; }
  tap && check "bấm Super thì mở danh sách slide" "$(overview)" true
  tap && check "bấm lần nữa thì đóng" "$(overview)" false
  wtype -M logo -P Super_L -k t -p Super_L -m logo && until_windows 1
  check "Super+T vẫn mở terminal, không mở danh sách" "$(overview) $(niri msg -j windows | jq length)" "false 1"
  ;;
esac
echo XONG
niri msg action quit -s > /dev/null 2>&1

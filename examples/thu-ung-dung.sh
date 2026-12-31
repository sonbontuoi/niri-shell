#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"
include optional=true "niri-shell-mode.kdl"
window-rule {
    geometry-corner-radius 12
    clip-to-geometry true
}'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  printf 'pinned = ["Alacritty", "firefox"]\nwallpaper = "%s/nen.png"\n[bar]\nislands = true\n' "$dir" > "$dir/config/niri-shell/config.toml"
  mkdir -p "$dir/data/applications"
  entry() { printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=firefox\nExec=touch %s/%s\n%s\n' "$2" "$dir" "$1" "$3" > "$dir/data/applications/$1.desktop"; }
  entry mo-bang-phim "Zebra Keyboard" "Keywords=qwertz;"
  entry mo-bang-chuot "Aardvark Mouse" ""
  entry an-di "Zebra Hidden" "NoDisplay=true"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-bam phim tinh}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export XDG_DATA_HOME=$dir/data
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
shot() {
  niri msg action screenshot-screen --path "$dir/$1.png"
  for _ in $(seq 40); do magick identify "$dir/$1.png" > /dev/null 2>&1 && break; sleep 0.05; done
}
mouse() { target/debug/examples/chuot "$@"; }
at() { echo "to:$1,$2,$W,$H"; }
count() { niri msg -j layers | jq "[.[] | select(.namespace == \"$1\")] | length"; }
came() { for _ in $(seq 20); do [ -e "$dir/$1" ] && echo có && return; sleep 0.05; done; echo không; }
target/release/niri-shell write-niri
target/release/niri-shell 2> "$dir/loi.txt" &
shell=$!
sleep 2.2
button="$(at $((W / 2 + 58)) $((H - 48)))"
click="down:272 wait:40 up:272"

case $2 in
bam)
  mouse "$button" wait:350 "run:niri msg action screenshot-screen --path $dir/1-re.png" wait:250 $click wait:40 \
    "run:niri msg action screenshot-screen --path $dir/2-dang-mo.png" wait:700
  check "bấm nút trên dock thì mở bảng app" "$(count niri-shell-apps)" 1
  shot 3-mo
  mouse "$button" wait:80 $click wait:500
  check "bấm nút lần nữa thì đóng" "$(count niri-shell-apps) $(count niri-shell-catcher)" "0 0"
  mouse "$button" wait:80 $click wait:500 "$(at 30 $((H / 2)))" wait:80 $click wait:500
  check "bấm ra ngoài thì đóng" "$(count niri-shell-apps)" 0
  mouse "$button" wait:80 $click wait:600 "$(at $((W / 2 - 318)) $((H - 84 - 14 - 540 + 14 + 40)))" wait:250 \
    "run:niri msg action screenshot-screen --path $dir/4-re-app.png" wait:200 $click wait:500
  check "bấm app đầu bảng thì chạy" "$(came mo-bang-chuot)" có
  check "chạy xong thì bảng đóng" "$(count niri-shell-apps)" 0
  ;;
phim)
  target/release/niri-shell apps && sleep 0.6
  check "Super+D mở bảng app" "$(count niri-shell-apps)" 1
  mouse "$(at $((W / 2)) $((H / 2)))" wait:60 scroll:60 wait:60 scroll:60 wait:500
  shot 1-cuon
  wtype zebra && sleep 0.12 && shot 2-dang-tim && sleep 0.5 && shot 3-tim
  wtype -k Return && sleep 0.5
  check "gõ rồi Enter thì chạy app đầu tiên" "$(came mo-bang-phim)" có
  check "chạy xong thì bảng đóng" "$(count niri-shell-apps)" 0
  target/release/niri-shell apps && sleep 0.5
  wtype khongcoapnao && sleep 0.5 && shot 4-khong-co
  wtype -k Escape && sleep 0.3
  check "Escape lần đầu chỉ xóa chữ" "$(count niri-shell-apps)" 1
  wtype -k Escape && sleep 0.5
  check "Escape lần nữa thì đóng" "$(count niri-shell-apps)" 0
  target/release/niri-shell apps && sleep 0.4 && target/release/niri-shell apps && sleep 0.5
  check "Super+D lần nữa thì đóng" "$(count niri-shell-apps)" 0
  ;;
tinh)
  export XDG_DATA_HOME=$dir/data
  target/release/niri-shell apps && sleep 0.5
  wtype '11 * 8' && sleep 0.1 && shot 1-dang-hien && sleep 0.4 && shot 2-ket-qua
  wtype -M ctrl a -m ctrl && sleep 0.3 && shot 3-chon-het
  wtype '12/8' && sleep 0.5 && shot 4-thay
  wtype -k Return && sleep 0.5
  check "Enter thì chép kết quả" "$(wl-paste -n)" 1.5
  check "chép xong thì bảng đóng" "$(count niri-shell-apps)" 0
  target/release/niri-shell apps && sleep 0.5
  wtype -M ctrl v -m ctrl && wtype '*2' && sleep 0.4 && shot 5-dan
  wtype -M ctrl c -m ctrl && sleep 0.3
  check "Ctrl+V dán số vào, Ctrl+C chép kết quả" "$(wl-paste -n)" 3
  wtype -M ctrl a -m ctrl -k BackSpace && wtype zebra && sleep 0.4 && wtype -k Return && sleep 0.4
  check "Ctrl+A rồi xóa thì tìm app như thường" "$(came mo-bang-phim)" có
  ;;
esac
check "không báo lỗi" "$(cat "$dir/loi.txt")" ""
kill $shell && wait $shell
echo XONG

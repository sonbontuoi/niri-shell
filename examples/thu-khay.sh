#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  printf 'pinned = ["Alacritty"]\nwallpaper = "%s"\n[bar]\naccounts = []\ntray = %s\n' "$dir/nen.png" "$([ "$1" = tat ] && echo false || echo true)" > "$dir/config/niri-shell/config.toml"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-ngam cua-so tat}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export GIA=$dir PATH=$PWD/examples/gia:$PATH
config=$XDG_CONFIG_HOME/niri-shell/config.toml
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
shot() {
  niri msg action screenshot-screen --path "$dir/$1.png"
  for _ in $(seq 40); do magick identify "$dir/$1.png" > /dev/null 2>&1 && break; sleep 0.05; done
}
mouse() { target/debug/examples/chuot "$@"; }
at() { echo "to:$1,$2,$W,$H"; }
press() { mouse "$(at "$1" "$2")" wait:250 "down:${3:-272}" wait:40 "up:${3:-272}" wait:"${4:-900}"; }
flaps() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-flap")] | length'; }
heard() { tr '\n' '|' < "$dir/$1.txt" 2> /dev/null; }
app() { GDK_BACKEND=wayland python3 -I examples/gia/khay.py "$dir" "$1" 2> "$dir/$1-loi.txt" & }
color() { magick "$dir/$1.png" -crop "1x1+$2+23" +repage -format '%[fx:round(255*r)] %[fx:round(255*g)] %[fx:round(255*b)]' info:; }
part() { echo "$dir/$1.png[260x40+$((W - 260))+0]"; }
apart() { magick compare -metric AE -fuzz 8% "$(part "$1")" "$(part "$2")" null: 2>&1 | awk '{print ($1 > 60) ? "khác" : "giống"}'; }
icon_at() {
  local x=$(magick "$(part 0-chua-co)" "$(part 1-hien)" -compose difference -composite -threshold 12% -format '%@' info:)
  IFS='x+' read -r w _ x _ <<< "$x" && echo $((W - 260 + x + w / 2))
}
target/release/niri-shell write-niri
target/release/niri-shell 2> "$dir/loi.txt" & shell=$!
sleep 1.8

case $2 in
ngam)
  shot 0-chua-co
  app ngam && guest=$! && sleep 1.6 && shot 1-hien
  X=$(icon_at) && echo "icon ở $X"
  press "$X" 23 273
  shot 2-menu
  check "bấm phải thì mở menu" "$(flaps)" 1
  press $((X - 40)) 124
  check "bấm Mute thì app nhận, menu đóng" "$(heard ngam) $(flaps)" "Mute 1| 0"
  press "$X" 23 && shot 3-co-dau
  check "app không có cửa sổ thì bấm trái cũng ra menu" "$(flaps)" 1
  mouse "$(at $((X - 40)) 188)" wait:200 down:272 wait:40 up:272 wait:70 "run:niri msg action screenshot-screen --path $dir/4-dang-vao.png" wait:700
  shot 5-ben-trong
  check "mục có mục con thì ở lại" "$(flaps)" 1
  press $((X - 40)) 124
  check "chọn mục con" "$(heard ngam)" "Mute 1|Online 0|Away 1|"
  press "$X" 23 273 && press "$X" 23 273
  check "bấm lần nữa thì đóng" "$(flaps)" 0
  press "$X" 23 273 && press 300 500
  check "bấm ra ngoài thì đóng" "$(flaps)" 0
  press "$X" 23 273 && kill $guest && sleep 0.9 && shot 6-app-tat
  check "app tắt thì menu đóng theo" "$(flaps)" 0
  check "và icon biến mất" "$(apart 0-chua-co 6-app-tat)" giống
  ;;
cua-so)
  shot 0-chua-co
  app cua-so && guest=$! && sleep 1.6 && shot 1-hien
  X=$(icon_at) && echo "icon ở $X"
  check "có khay thì app biết" "$(heard cua-so)" "có khay 1|"
  press "$X" 23
  focused() { niri msg -j windows | jq -r '[.[] | select(.is_focused) | .title] | join(",")'; }
  check "bấm trái thì cửa sổ hiện" "$(focused)" Chat
  niri msg action focus-workspace-down && niri msg action spawn -- alacritty -T khac -e sleep 60 && sleep 1
  check "đang ở slide khác" "$(focused)" khac
  press "$X" 23
  check "bấm trái thì nhảy về cửa sổ của app" "$(focused)" Chat
  before=$(color 1-hien "$X")
  press "$X" 23 274 && shot 2-goi
  check "bấm giữa thì app nhận" "$(grep -c 'bấm giữa' "$dir/cua-so.txt")" 1
  check "app đổi icon thì đổi theo" "$before → $(color 2-goi "$X")" "40 200 120 → 220 60 60"
  mouse "$(at "$X" 23)" wait:100 scroll:15 wait:300
  check "lăn trên icon thì app nhận" "$(tail -1 "$dir/cua-so.txt")" "lăn -120 vertical"
  mouse "$(at $((X + 1)) 23)" wait:400 "run:niri msg action screenshot-screen --path $dir/3-re.png" wait:200
  press "$X" 23 273
  check "app không có menu thì bấm phải không ra gì" "$(flaps)" 0
  spent() { awk '{print $14 + $15}' "/proc/$shell/stat"; }
  mouse "$(at 600 600)" && sleep 1.2 && before=$(spent) && sleep 3
  check "để yên thì không tốn CPU" "$(($(spent) - before <= 1))" 1
  ;;
tat)
  app cua-so && guest=$! && sleep 1.4 && shot 1-tat
  check "tắt khay thì nói thật với app" "$(heard cua-so)" "có khay 0|"
  sed -i 's/^tray = false/tray = true/' "$config" && sleep 1 && shot 2-bat
  check "bật thì icon hiện ngay" "$(apart 1-tat 2-bat)" khác
  ;;
esac
kill $guest 2> /dev/null
check "không báo lỗi" "$(grep -vcE '^$' "$dir/loi.txt")" 0
cat "$dir/loi.txt"
kill $shell && wait $shell 2> /dev/null
echo XONG

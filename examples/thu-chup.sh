#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell-mode.kdl"
window-rule { open-floating true; default-column-width { fixed 400; }; default-window-height { fixed 300; }; }'
hai_man() {
  dir=$root/hai-man && mkdir -p "$dir"
  printf 'output HEADLESS-1 mode 1000x700 position 0 0 bg #c02040 solid_color\noutput HEADLESS-2 mode 1000x700 position 1000 0 bg #2040c0 solid_color\nexec %s ben-trong hai-man\n' "$PWD/examples/thu-chup.sh" > "$dir/sway.conf"
  env -u DISPLAY -u WAYLAND_DISPLAY WLR_RENDERER=pixman WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2 WLR_LIBINPUT_NO_DEVICES=1 timeout 50 sway -c "$dir/sway.conf" > "$dir/sway.log" 2>&1
  echo "[hai-man]" && cat "$dir/ket-qua.txt"
  grep -q '^XONG' "$dir/ket-qua.txt" && ! grep -q '^HỎNG' "$dir/ket-qua.txt"
}
xoay() {
  dir=$root/xoay && mkdir -p "$dir"
  magick -size 900x700 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  { n=0; for turn in 90 270 flipped flipped-90; do echo "output HEADLESS-$((n + 1)) mode 900x700 position $((n * 1000)) 0 transform $turn bg $dir/nen.png fill"; n=$((n + 1)); done
    echo "exec $PWD/examples/thu-chup.sh ben-trong xoay"; } > "$dir/sway.conf"
  env -u DISPLAY -u WAYLAND_DISPLAY WLR_RENDERER=pixman WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=4 WLR_LIBINPUT_NO_DEVICES=1 timeout 50 sway -c "$dir/sway.conf" > "$dir/sway.log" 2>&1
  echo "[xoay]" && cat "$dir/ket-qua.txt"
  grep -q '^XONG' "$dir/ket-qua.txt" && ! grep -q '^HỎNG' "$dir/ket-qua.txt"
}
if [ "${1:-}" != ben-trong ]; then
  command -v sway > /dev/null || echo "BỎ QUA hai-man: không có sway"
  case "$*" in hai-man | xoay) ok=0;; *) (run_parts ${*:-vung man huy cua-so chop bang kinh}); ok=$?;; esac
  if command -v sway > /dev/null; then
    [ "$*" = xoay ] || hai_man || ok=1
    [ "$*" = hai-man ] || xoay || ok=1
  fi
  exit $ok
fi

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export GIA=$dir PATH=$PWD/examples/gia:$PATH
touch "$dir/goi.txt"
shell=${CARGO_TARGET_DIR:-target}/debug/niri-shell
if [ "$2" = hai-man ]; then W=2000 H=700; elif [ "$2" = xoay ]; then W=3700 H=900; else read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"'); fi
mouse() { target/debug/examples/chuot "$@"; }
at() { echo "to:$1,$2,$W,$H"; }
drag() { mouse "$(at "$1" "$2")" wait:60 down:272 "$(at $((($1 + $3) / 2)) $((($2 + $4) / 2)))" wait:40 "$(at "$3" "$4")" wait:60 up:272 wait:"${5:-250}"; }
click() { mouse "$(at "$1" "$2")" wait:120 down:272 wait:40 up:272 wait:"${3:-300}"; }
open() { WAYLAND_DEBUG=${NOI:-0} "$shell" capture 2>> "$dir/${NHAT_KY:-loi.txt}" & pid=$!; sleep 0.7; }
layers() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-capture")] | length'; }
shot() { niri msg action screenshot-screen --path "$dir/$1.png" && sleep 0.25; }
pictures() { find "$dir/anh" -name '*.png' 2> /dev/null | wc -l; }
last() { find "$dir/anh" -name '*.png' -printf '%T@ %p\n' | sort -n | tail -1 | cut -d' ' -f2-; }
size() { magick "$(last)" -format '%wx%h' info:; }
ended() { for _ in $(seq 30); do [ -d /proc/$pid ] || { echo đóng; return; }; sleep 0.1; done; echo "còn mở"; }

case $2 in
vung)
  open && shot 0-vua-mo
  check "bấm phím thì chỉ mở màn chọn" "$(layers) $(pictures)" "1 0"
  drag 200 150 600 400 && shot 1-da-keo
  check "kéo xong chưa chụp" "$(layers) $(pictures)" "1 0"
  drag 600 400 700 500 && drag 400 300 420 330
  drag 220 330 170 330 && shot 2-da-chinh
  "$shell" capture; check "bấm phím lần nữa thì không mở chồng" "$(layers)" 1
  wtype -M ctrl c -m ctrl; sleep 0.05; niri msg action screenshot-screen --path "$dir/3-nhay.png"
  check "Ctrl+C mới chụp, xong thì đóng" "$(ended) $(pictures)" "đóng 1"
  check "ảnh đúng vùng đã chỉnh" "$(size)" 550x350
  check "chép vào bộ nhớ tạm" "$(cmp "$(last)" "$dir/bo-nho.png" && echo giống) $(grep -c 'wl-copy -t image/png' "$dir/goi.txt")" "giống 1"
  check "có tiếng chụp" "$(grep -c 'pw-play.*screen-capture' "$dir/goi.txt")" 1
  open && drag 200 150 500 350 && click $((W / 2 + 156)) $((H - 82)) 50
  check "bấm nút tròn thì chụp" "$(ended) $(size) $(pictures)" "đóng 300x200 2"
  open && drag 200 150 500 350 && click 900 600 && shot 4-bo-chon && wtype -k Return
  check "không chọn vùng mà Enter thì chụp cả màn" "$(ended) $(size)" "đóng ${W}x${H}"
  ;;
chop)
  open && drag 200 150 600 400
  mouse "$(at $((W / 2 + 156)) $((H - 82)))" wait:120 down:272 wait:30 up:272 &
  count=0
  while [ -d /proc/$pid ] && [ $count -lt 60 ]; do count=$((count + 1)); niri msg action screenshot-screen --path "$dir/chop-$count.png"; sleep 0.02; done
  sleep 0.4
  tones=$(for n in $(seq $count); do magick "$dir/chop-$n.png" -format '%[fx:round(100*p{400,300}.r)] ' info:; done)
  echo "độ sáng: $tones"
  check "vùng chụp chớp sáng rồi tắt dần" "$(echo "$tones" | tr ' ' '\n' | grep . | sort -u | wc -l | awk '{print ($1 >= 3) ? "tắt dần" : "không"}')" "tắt dần"
  check "chụp xong thì đóng" "$(ended) $(size)" "đóng 400x250"
  ;;
man)
  open && click $((W / 2 - 6)) $((H - 82)) && shot 1-ca-man
  check "chọn Screen thì chưa chụp" "$(layers) $(pictures)" "1 0"
  click 300 200 50
  check "bấm vào màn thì chụp cả màn" "$(ended) $(size)" "đóng ${W}x${H}"
  open && wtype c && sleep 0.3 && wtype s && sleep 0.3 && drag 100 100 300 300 && wtype -k space
  check "phím c, s đổi kiểu như GNOME" "$(ended) $(size)" "đóng 200x200"
  ;;
huy)
  open && drag 200 150 600 400 && wtype -k Escape && sleep 0.05 && niri msg action screenshot-screen --path "$dir/dang-dong.png"
  check "Esc thì đóng, không có ảnh" "$(ended) $(pictures)" "đóng 0"
  open && click $((W / 2 + 210)) $((H - 82)) 50
  check "nút X cũng đóng" "$(ended) $(pictures)" "đóng 0"
  check "không kêu, không chép" "$(grep -cE 'pw-play|wl-copy' "$dir/goi.txt")" 0
  ;;
cua-so)
  alacritty --config-file /dev/null 2> /dev/null & app=$!
  for _ in $(seq 40); do [ "$(niri msg -j windows | jq length)" = 1 ] && break; sleep 0.1; done; sleep 0.5
  wanted=$(niri msg -j windows | jq -r '.[0].layout.window_size | "\(.[0])x\(.[1])"')
  open && click $((W / 2 + 78)) $((H - 82)) 700
  check "chọn Window thì màn chọn nhường chỗ" "$(layers) $(pictures)" "0 0"
  click $((W / 2)) $((H / 2)) 600
  check "bấm vào cửa sổ thì chụp riêng nó" "$(ended) $(size)" "đóng $wanted"
  kill $app
  ;;
kinh)
  magick -size $((W / 2))x$H xc:'#2060d0' xc:'#e07020' +append "$dir/nen.png"
  printf 'wallpaper = "%s/nen.png"\n[bar]\nsolid = 0.4\n[glass]\nmist = 0.6\n' "$dir" > "$dir/config/niri-shell/config.toml"
  "$shell" 2>> "$dir/loi.txt" & own=$!
  sleep 2 && "$shell" capture 2>> "$dir/loi.txt" & sleep 2.12
  for n in 1 2 3 4 5; do niri msg action screenshot-screen --path "$dir/mo-$n.png"; sleep 0.04; done
  sleep 0.5 && shot da-mo
  tone() { magick "$dir/da-mo.png" -crop "4x4+$1+$((H - 44 - 38))" +repage -resize '1x1!' -format '%[fx:p{0,0}.r>p{0,0}.b?1:0]' info:; }
  check "thanh nhìn xuyên được: bên trái xanh, bên phải cam" "$(tone $((W / 2 - 220))) $(tone $((W / 2 + 130)))" "0 1"
  wtype -k Escape & sleep 0.06
  for n in 1 2 3 4 5; do niri msg action screenshot-screen --path "$dir/dong-$n.png"; sleep 0.03; done
  sleep 0.5; check "đóng hẳn" "$(layers)" 0
  kill $own
  ;;
bang)
  "$shell" 2>> "$dir/loi.txt" & bar=$!; sleep 1.5
  flaps() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-flap")] | length'; }
  click $((W / 2)) 20 700 && check "bấm đồng hồ thì mở lịch" "$(flaps)" 1
  open && drag 200 450 500 600 && shot 1-lich-dang-mo && wtype -M ctrl c -m ctrl
  check "lịch đang mở, Ctrl+C vẫn chụp" "$(ended) $(pictures)" "đóng 1"
  open && drag 200 450 500 600 && wtype -k Escape
  check "lịch đang mở, Esc đóng màn chụp trước" "$(ended) $(flaps)" "đóng 1"
  wtype -k Escape; sleep 0.8
  check "chụp xong thì lịch lại nghe phím Esc" "$(flaps)" 0
  kill $bar
  ;;
hai-man)
  NOI=1 NHAT_KY=wayland.txt open && grim "$dir/0-vua-mo.png"
  grep -v '^\[' "$dir/wayland.txt" > "$dir/loi.txt"
  check "mỗi màn một vùng nhớ vừa khít, niri chỉ nhận như vậy" "$(python3 -I examples/vua-khit.py "$dir/wayland.txt")" "2 ảnh, 0 lệch"
  drag 900 100 1100 200 && grim "$dir/1-qua-hai-man.png"
  drag 1100 200 1150 250 && grim "$dir/2-chinh.png" && click 1656 618 50
  check "vùng qua hai màn, chỉnh rồi bấm nút ở màn bên kia" "$(ended) $(size)" "đóng 250x150"
  check "ghép đúng từng điểm" "$(magick "$(last)" -format '%[hex:p{0,0}] %[hex:p{99,149}] %[hex:p{100,0}] %[hex:p{249,149}]' info: | sed 's/FF\b//g')" "C02040 C02040 2040C0 2040C0"
  ;;
xoay)
  sleep 0.5
  for n in 1 2 3 4; do grim -o "HEADLESS-$n" "$dir/that-$n.png"; done
  for n in 1 2 3 4; do
    x=$(((n - 1) * 1000)) && open && drag $((x + 60)) 80 $((x + 460)) 380
    w=700 h=900; [ $n = 3 ] && w=900 h=700
    grim -o "HEADLESS-$n" "$dir/chon-$n.png"; click $((x + w / 2 + 156)) $((h - 82)) 50; echo "$(ended) $(size)" > "$dir/$n.txt"
    magick "$dir/that-$n.png" -crop 400x300+60+80 +repage "$dir/dung-$n.png"
    check "màn xoay kiểu $n: ảnh đứng đúng chiều" "$(cat "$dir/$n.txt") $(magick compare -metric AE "$dir/dung-$n.png" "$(last)" null: 2>&1 | cut -d' ' -f1)" "đóng 400x300 0"
  done
  ;;
esac
check "không báo lỗi" "$(grep -vc '^$' "$dir/loi.txt")" 0
echo XONG
case $2 in hai-man | xoay) swaymsg exit;; esac

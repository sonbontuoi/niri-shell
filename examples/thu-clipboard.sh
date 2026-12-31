#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"
window-rule {
    geometry-corner-radius 12
}'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  printf 'wallpaper = "%s/nen.png"\n[bar]\nislands = true\n' "$dir" > "$dir/config/niri-shell/config.toml"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-xem sua trong}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export CLIPHIST_DB_PATH=$dir/kho
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
shot() { grim "$dir/$1.png"; }
mouse() { target/debug/examples/chuot "$@"; }
at() { echo "to:$1,$2,$W,$H"; }
count() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-clipboard")] | length'; }
kept() { cliphist list | wc -l; }
toggle() { target/release/niri-shell clipboard; }
click="down:272 wait:40 up:272"
left=$((W / 2 - 235)) top=$((H / 2 - 280))
if [ "$2" != trong ]; then
  for n in $(seq 24); do echo "Line number $n" | cliphist store; done
  printf 'a rather long piece of text that somebody copied from a page, long enough to need a second line and then even more than that, so it has to be cut off' | cliphist store
  printf 'https://example.com/a/page?with=query' | cliphist store
  printf '#ff8800' | cliphist store
  magick -size 640x360 plasma:red-blue png:- | cliphist store
  magick -size 300x600 plasma:green-yellow png:- | cliphist store
fi
target/release/niri-shell write-niri
target/release/niri-shell 2> "$dir/loi.txt" &
shell=$!
sleep 2.2
mouse "$(at 30 $((H / 2)))"

case $2 in
xem)
  toggle; sleep 0.13; shot 1-dang-mo; sleep 0.7; shot 2-mo
  check "mở bảng" "$(count)" 1
  mouse "$(at $((left + 200)) $((top + 330)))" wait:350 "run:grim $dir/3-re.png" scroll:60 wait:90 "run:grim $dir/4-dang-cuon.png" wait:500 "run:grim $dir/5-cuon.png"
  toggle; sleep 0.09; shot 6-dang-dong; sleep 0.5
  check "gọi lần nữa thì đóng" "$(count)" 0
  toggle; sleep 0.6; mouse "$(at $((left + 200)) $((top + 368)))" wait:150 $click wait:600
  check "bấm vào mục thì chép và đóng" "$(wl-paste -n) $(count)" "https://example.com/a/page?with=query 0"
  toggle; sleep 0.6; mouse "$(at 40 $((H / 2)))" $click wait:500
  check "bấm ra ngoài thì đóng" "$(count)" 0
  ;;
sua)
  toggle; sleep 0.7
  wtype number; sleep 0.12; shot 1-dang-loc; wtype " 12"; sleep 0.6; shot 2-loc
  wtype -k Return; sleep 0.6
  check "gõ tìm rồi Enter thì chép" "$(wl-paste -n) $(count)" "Line number 12 0"
  before=$(kept); toggle; sleep 0.7
  wtype -k Down -k Down; sleep 0.4; shot 3-xuong; wtype -k Delete; sleep 0.09; shot 4-dang-xoa; sleep 0.5; shot 5-xoa
  check "Delete thì bỏ một mục" "$((before - $(kept)))" 1
  mouse "$(at $((left + 437)) $((top + 122)))" wait:300 "run:grim $dir/6-re-x.png" $click wait:500
  check "bấm dấu x thì bỏ một mục" "$((before - $(kept)))" 2
  wtype zzzz; sleep 0.5; shot 7-khong-thay
  wtype -M ctrl -k a -m ctrl; sleep 0.3; shot 8-chon-het; wtype -k BackSpace; sleep 0.3
  mouse "$(at $((left + 412)) $((top + 38)))" wait:200 $click wait:300 "run:grim $dir/9-hoi.png" wait:200
  check "bấm xóa hết một lần thì chưa xóa" "$([ "$(kept)" -gt 5 ] && echo còn)" còn
  mouse "$(at $((left + 412)) $((top + 38)))" wait:150 $click wait:300 $click wait:80 "run:grim $dir/10-dang-xoa-het.png" wait:600
  shot 11-xoa-het
  check "bấm lần hai thì xóa hết" "$(kept)" 0
  wtype -k Escape; sleep 0.5
  check "Escape thì đóng" "$(count)" 0
  ;;
trong)
  toggle; sleep 0.8; shot 1-trong
  check "chưa có gì vẫn mở được" "$(count)" 1
  toggle; toggle; sleep 0.7
  check "bấm dồn thì không kẹt" "$(count)" 1
  target/release/niri-shell apps; sleep 0.7
  check "mở bảng app thì bảng này đóng" "$(count)" 0
  toggle; sleep 0.7; target/release/niri-shell power; sleep 0.6
  check "mở bảng nguồn thì bảng này đóng" "$(count)" 0
  ;;
esac
check "không báo lỗi" "$(cat "$dir/loi.txt")" ""
kill $shell && wait $shell
echo XONG

#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='include optional=true "niri-shell.kdl"
window-rule {
    geometry-corner-radius 12
}'
prepare() {
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png"
  notices='[notices]
muted = ["mo-tat-tieng"]'
  [ "$1" = yen ] && notices="$notices
quiet = true"
  [ "$1" = tieng ] && notices="$notices
[sound]
alert = \"$dir/keng.oga\""
  printf 'wallpaper = "%s/nen.png"\n[bar]\nislands = true\n%s\n' "$dir" "$notices" > "$dir/config/niri-shell/config.toml"
  mkdir -p "$dir/data/applications"
  printf '[Desktop Entry]\nType=Application\nName=Talk Talk\nIcon=firefox\nExec=true\n' > "$dir/data/applications/mo-noi.desktop"
  printf '[Desktop Entry]\nType=Application\nName=Silent\nIcon=firefox\nExec=true\n' > "$dir/data/applications/mo-tat-tieng.desktop"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-hien nut yen hop nhac tieng}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
export XDG_DATA_HOME=$dir/data
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')
shot() { grim "$dir/$1.png"; }
mouse() { target/debug/examples/chuot "$@"; }
at() { echo "to:$1,$2,$W,$H"; }
count() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-note")] | length'; }
click="down:272 wait:40 up:272"
mkdir -p "$dir/bin" && ln -sf "$PWD/examples/gia/pw-play" "$dir/bin/pw-play" && touch "$dir/goi.txt"
export GIA=$dir PATH=$dir/bin:$PATH
target/release/niri-shell write-niri
target/release/niri-shell 2> "$dir/loi.txt" &
shell=$!
sleep 2.2
away="$(at 30 $((H / 2)))"
mouse $away

left=$((W / 2 - 367)) top=46
case $2 in
hien)
  notify-send -a mo-noi -h string:desktop-entry:mo-noi "An, 1 new message" "Are you coming tonight? The <b>table</b> is booked for seven." -t 4000
  sleep 0.1; shot 1-dang-hien; sleep 0.5; shot 2-hien
  check "hiện một thông báo" "$(count)" 1
  notify-send "Backup finished" "38 files copied" -t 4000; sleep 0.12; shot 3-dang-day; sleep 0.4
  notify-send "Third" -t 4000; sleep 0.1; notify-send "Fourth" "One more line" -t 4000; sleep 0.7; shot 4-nhieu
  check "xếp nhiều nhất ba cái" "$(count)" 3
  sleep 4.3
  check "hết giờ thì tự ẩn" "$(count)" 0
  notify-send "Stay" "Pointed at" -t 3000; sleep 0.6
  mouse "$(at $((W / 2)) 80)" wait:3600 "run:grim $dir/5-re.png"
  check "đang rê chuột thì không ẩn" "$(count)" 1
  mouse "$(at $((W / 2)) 80)" wait:100 $away; sleep 3.6
  check "rời chuột thì ẩn" "$(count)" 0
  notify-send -a mo-tat-tieng -h string:desktop-entry:mo-tat-tieng "Muted" "x"; sleep 0.5
  check "app bị tắt thông báo thì không hiện" "$(count)" 0
  ;;
tieng)
  rings() { grep -c '^pw-play .*keng.oga' "$dir/goi.txt"; }
  notify-send "One" -t 3000 && sleep 0.5
  check "có thông báo thì kêu một tiếng" "$(rings)" 1
  notify-send -h boolean:suppress-sound:true "Two" -t 3000 && sleep 0.4
  check "app tự lo tiếng thì thôi" "$(rings)" 1
  notify-send -a mo-tat-tieng -h string:desktop-entry:mo-tat-tieng "Three" && sleep 0.4
  check "app bị tắt thông báo thì không kêu" "$(rings)" 1
  id=$(notify-send -p "Copying 10%" -t 5000) && sleep 0.4 && notify-send -r "$id" "Copying 50%" -t 5000 && sleep 0.4
  check "cập nhật cái đang hiện thì không kêu thêm" "$(rings)" 2
  ;;
nut)
  timeout 8 notify-send -a mo-noi -A tra-loi=Reply -A sau="Later" "Question" "Which one?" > "$dir/chon.txt" &
  sleep 0.7; shot 1-nut
  mouse "$(at $((W / 2 - 60)) 137)" wait:350 "run:grim $dir/2-re-nut.png" wait:150 $click wait:80 \
    "run:grim $dir/3-dang-an.png" wait:500
  check "bấm nút thì app nhận được và thông báo ẩn" "$(cat "$dir/chon.txt") $(count)" "tra-loi 0"
  timeout 8 notify-send -A default=Open "Open me" "Body" > "$dir/mo.txt" &
  sleep 0.7; mouse "$(at $((W / 2)) 80)" wait:150 $click wait:500
  check "bấm vào thân thì mở" "$(cat "$dir/mo.txt") $(count)" "default 0"
  timeout 8 notify-send -A default=Open "Close me" "Body" > "$dir/dong.txt" &
  sleep 0.7; mouse "$(at $((W / 2 + 167)) 66)" wait:350 "run:grim $dir/4-re-dong.png" wait:100 $click wait:500
  check "bấm dấu x thì chỉ đóng" "$(cat "$dir/dong.txt")$(count)" 0
  id=$(notify-send -p "Copying" "10%"); sleep 0.5
  notify-send -r "$id" "Copying" "90% of a much longer line that has to be broken into two or even three pieces to fit"; sleep 0.12; shot 5-dang-thay; sleep 0.5; shot 6-thay
  check "thay nội dung thì vẫn một cái" "$(count)" 1
  gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications \
    --method org.freedesktop.Notifications.CloseNotification "$id" > /dev/null; sleep 0.5
  check "app tự rút thông báo lại thì ẩn" "$(count)" 0
  ;;
hop)
  notify-send -a mo-noi -h string:desktop-entry:mo-noi "An, 1 new message" "Are you coming tonight? The table is booked for seven." -t 3000
  notify-send "Backup finished" "38 files copied" -t 600; sleep 1.4; shot 1-chua-doc
  mouse "$(at $((W / 2)) 20)" $click wait:60 "run:grim $dir/2-dang-mo.png" wait:600
  shot 3-mo
  check "mở hộp thì bong bóng ẩn" "$(count)" 0
  notify-send "While open" "Goes straight into the list" -t 3000; sleep 0.1; shot 4-dang-them; sleep 0.5; shot 5-them
  check "đang mở hộp thì không hiện bong bóng" "$(count)" 0
  mouse "$(at $((left + 100)) $((top + 95)))" wait:350 "run:grim $dir/6-re.png"
  mouse "$(at $((left + 340)) $((top + 74)))" wait:300 "run:grim $dir/7-re-dong.png" $click wait:90 "run:grim $dir/8-dang-dong.png" wait:500
  shot 9-dong
  mouse "$(at $((left + 180)) $((top + 408)))" wait:200 $click wait:60 "run:grim $dir/10-dang-yen-lang.png" wait:400
  check "bật yên lặng thì ghi lại" "$(grep -c '^quiet = true' "$dir/config/niri-shell/config.toml")" 1
  mouse "$(at $((left + 330)) $((top + 27)))" wait:200 $click wait:90 "run:grim $dir/11-dang-xoa.png" wait:500
  shot 12-trong
  mouse "$away" $click wait:600; shot 13-dong-hop
  notify-send "Quiet" "Straight to the list"; sleep 0.5; shot 14-cham
  check "yên lặng thì chỉ vào hộp" "$(count)" 0
  for n in $(seq 12); do notify-send "Number $n" "Text of number $n"; done
  mouse "$(at $((W / 2)) 20)" $click wait:700 "$(at $((left + 180)) $((top + 200)))" wait:100 "run:grim $dir/15-nhieu.png" \
    scroll:90 wait:40 scroll:90 wait:40 scroll:90 wait:400 "run:grim $dir/16-cuon.png"
  ;;
nhac)
  python3 -I examples/gia/may-nhac.py "$dir" 2> "$dir/may-nhac.txt" & player=$!
  sleep 0.8
  mouse "$(at $((W / 2)) 20)" $click wait:700 "run:grim $dir/1-nhac.png"
  mouse "$(at $((left + 299)) $((top + 90)))" wait:300 "run:grim $dir/2-re.png" $click wait:70 "run:grim $dir/3-dang-ngat.png" wait:500
  check "bấm nút giữa thì ngắt nhạc" "$(tail -1 "$dir/nhac.txt")" "đổi"
  mouse "$(at $((left + 334)) $((top + 90)))" wait:100 $click wait:90 "run:grim $dir/4-dang-sang-bai.png" wait:500 "run:grim $dir/5-bai-sau.png"
  check "bấm nút phải thì sang bài sau" "$(tail -1 "$dir/nhac.txt")" "sau"
  mouse "$(at $((left + 267)) $((top + 90)))" wait:100 $click wait:500
  check "bấm nút trái thì về bài trước" "$(tail -1 "$dir/nhac.txt")" "trước"
  kill $player; wait $player 2> /dev/null; sleep 0.09; shot 6-dang-tat; sleep 0.6; shot 7-tat
  ;;
yen)
  notify-send "Quiet" "Nobody sees me"; sleep 0.5
  check "đang yên lặng thì không hiện" "$(count)" 0
  notify-send -u critical "Battery is almost empty" "Plug in now"; sleep 0.6; shot 1-khan
  check "loại khẩn vẫn hiện" "$(count)" 1
  sleep 7
  check "loại khẩn không tự ẩn" "$(count)" 1
  ;;
esac
check "không báo lỗi" "$(cat "$dir/loi.txt")" ""
kill $shell && wait $shell
echo XONG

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
  cat > "$dir/config/niri-shell/config.toml" <<T
pinned = ["Alacritty", "firefox"]
wallpaper = "$dir/nen.png"
[bar]
islands = $([ "$1" = dai ] && echo false || echo true)
accounts = [
  { name = "claude", provider = "claude" }, { name = "claude2", provider = "claude" },
  { name = "claude3", provider = "claude" }, { name = "codex", provider = "codex" },
]
T
  [ "$1" = nghi ] && printf '[power]\nscreen_off = 0\nsleep_battery = 3\nsleep_plugged = 3\n' >> "$dir/config/niri-shell/config.toml"
  [ "$1" = the-gioi ] && printf '[world]\nzones = ["America/New_York", "Europe/London", "Asia/Tokyo"]\n' >> "$dir/config/niri-shell/config.toml"
  [ "$1" = go ] || return
  mkdir -p "$dir/config/fcitx5"
  printf '[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=bamboo\n[Groups/0/Items/0]\nName=keyboard-us\n[Groups/0/Items/1]\nName=bamboo\n[GroupOrder]\n0=Default\n' > "$dir/config/fcitx5/profile"
}
[ "${1:-}" = ben-trong ] || run_parts ${*:-khu dai tat yen han-muc lich the-gioi nhanh mang nguon nghi go quay-dau}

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
layers() { niri msg -j layers | jq "[.[] | select(.namespace == \"niri-shell-bar\")] | length"; }
active() { niri msg -j workspaces | jq '.[] | select(.is_focused) | .idx'; }
top() { niri msg -j windows | jq ".[] | select(.is_focused) | .layout | (.tile_pos_in_workspace_view // [0, ($H - 8 - .tile_size[1])])[1] | round"; }
flaps() { niri msg -j layers | jq '[.[] | select(.namespace == "niri-shell-flap")] | length'; }
open() {
  local had && had=$(niri msg -j windows | jq length)
  niri msg action spawn -- alacritty -o window.dimensions.columns=70 -e sleep 60
  for _ in $(seq 60); do [ "$(niri msg -j windows | jq length)" -gt "$had" ] && break; sleep 0.05; done
  sleep 0.5
}
[ "$2" = mang ] && fake_system
target/release/niri-shell write-niri
[ "$2" = khu ] && (for n in 1 2 3 4 5 6; do sleep 0.09; niri msg action screenshot-screen --path "$dir/ra-$n.png"; done) &
target/release/niri-shell 2> "$dir/loi.txt" &
shell=$!
sleep 1.8

case $2 in
mang)
  asked() { grep -c "^nmcli $1\$" "$dir/goi.txt"; }
  shot 0-thanh
  mouse "$(at $((W - 60)) 23)" wait:200 down:272 wait:40 up:272 wait:700
  check "bảng mở ra" "$(flaps)" 1
  shot 1-day-va-wifi
  press() { mouse "$(at $((W - 335)) $((95 + $1 * 63)))" wait:150 down:272 wait:40 up:272 wait:"${2:-900}"; }
  press 1
  check "bấm Wi-Fi thì tắt" "$(asked 'radio wifi off') $(asked 'radio wifi on')" "1 0"
  shot 2-wifi-tat
  press 1
  check "bấm lần nữa thì bật, không gửi tắt lại" "$(asked 'radio wifi off') $(asked 'radio wifi on')" "1 1"
  press 1; press 1
  check "bấm qua lại nhiều lần vẫn đúng" "$(asked 'radio wifi off') $(asked 'radio wifi on')" "2 2"
  press 0
  check "bấm dòng có dây thì ngắt" "$(asked 'device disconnect enp4s0') $(asked 'device connect enp4s0')" "1 0"
  shot 3-day-ngat
  press 0
  check "bấm lần nữa thì nối lại" "$(asked 'device disconnect enp4s0') $(asked 'device connect enp4s0')" "1 1"
  shot 4-nhu-cu
  bar() { magick "$dir/$1.png" -crop 260x34+$((W - 260))+6 +repage -format '%#' info:; }
  check "icon mạng trên thanh đổi khi ngắt rồi về như cũ" "$([ "$(bar 3-day-ngat)" != "$(bar 2-wifi-tat)" ] && echo đổi) $(magick compare -metric AE -fuzz 6% "$dir/2-wifi-tat.png[260x34+$((W - 260))+6]" "$dir/4-nhu-cu.png[260x34+$((W - 260))+6]" null: 2>&1 | awk '{print ($1<30)?"về":$1}')" "đổi về"
  ;;
khu | dai)
  check "có một thanh" "$(layers)" 1
  open && niri msg action focus-workspace-down && open && niri msg action focus-workspace-down && open
  niri msg action focus-workspace 1 && sleep 0.8
  shot 1-yen
  niri msg action maximize-window-to-edges && sleep 0.8 && shot 2-phong-to
  check "phóng to thì chừa thanh và khe trên" "$(top)" 48
  mouse "$(at 73 23)" wait:300 "run:niri msg action screenshot-screen --path $dir/3-re.png" wait:200 down:272 wait:40 up:272 wait:700
  check "bấm chấm thứ ba thì tới slide 3" "$(active)" 3
  shot 4-slide-3
  mouse "$(at 40 23)" wait:80 scroll:-15 wait:700
  check "lăn trên các chấm thì lùi một slide" "$(active)" 2
  mouse "$(at $((W / 2)) 23)" wait:900 &
  sleep 0.5 && shot 5-re-gio && wait $!
  ;;
tat)
  open && niri msg action maximize-window-to-edges && sleep 0.8
  sed -i 's/^\[bar\]/[bar]\non = false/' "$config" && sleep 0.12 && shot giua && sleep 0.8
  check "tắt trong cấu hình thì thanh đi" "$(layers) $(top)" "0 8"
  sed -i 's/^on = false/on = true/' "$config" && sleep 1.2
  check "bật lại thì thanh về" "$(layers) $(top)" "1 48"
  sed -i 's/^islands = true/islands = false\nmargin = 0.0\nside = 0.0\nradius = 0.0/' "$config" && sleep 1 && shot sat-mep
  check "đổi kiểu dáng thì chỗ chừa đổi theo" "$(layers) $(top)" "1 42"
  grain() { magick "$dir/$1.png" -crop 100x20+300+6 +repage -colorspace gray -format '%[fx:round(standard_deviation*10000)]' info:; }
  shot co-mo && sed -i 's/^islands = false/&\nblur = false/' "$config" && sleep 0.6 && shot khong-mo
  check "tắt mờ kính thì thấy rõ nền phía sau" "$(($(grain khong-mo) > $(grain co-mo)))" 1
  ;;
nhanh | nguon)
  tr '\0' '\n' < /proc/$shell/environ | grep -q "^PATH=$PWD/examples/gia:" || exit 1
  spot() { at $((W - 480 + $1)) "$2"; }
  press() { mouse "$1" wait:120 down:272 wait:40 up:272 wait:"${2:-700}"; }
  asked() { grep -c -- "$1" "$dir/goi.txt"; }
  pill=$(spot 410 23)
  cable=$(/usr/bin/nmcli -t -f TYPE,STATE device | grep -cE '^ethernet:(connected|disconnected)' | sed 's/[2-9]/1/')
  line() { echo $((64 + 126 / (2 + cable) * ($1 + cable) + 63 / (2 + cable))); }
  mouse "$pill" wait:200 down:272 wait:40 up:272 wait:20
  for n in 1 2 3; do niri msg action screenshot-screen --path "$dir/mo-$n.png"; sleep 0.06; done
  sleep 1.2 && shot 1-mo
  check "bấm vào cụm bên phải thì mở bảng" "$(flaps)" 1
  if [ "$2" = nhanh ]; then
    edge() { for _ in $(seq 40); do magick identify "$dir/keo-$1.png" > /dev/null 2>&1 && break; sleep 0.05; done; magick "$dir/keo-$1.png" -alpha off -depth 8 -crop 300x1+$((W - 480 + 160))+$(($1 - 12)) +repage txt:- | awk -F'[,:()]' 'NR > 1 && $6 - $4 > 70 { last = $1 } END { print last + 0 }'; }
    for y in 269 317 365; do
      mouse "$(spot 290 $y)" wait:300 down:272 wait:300 "$(spot 380 $y)" wait:60 "run:niri msg action screenshot-screen --path $dir/keo-$y.png" wait:120 up:272 wait:400
      check "thanh ở hàng $y: mép xanh nằm dưới chuột ngay lúc đang kéo" "$([ "$(edge $y)" -ge 210 ] && [ "$(edge $y)" -le 221 ] && echo khớp || edge $y)" khớp
    done
    seq 2 > "$dir/cap-truot"
    mouse "$(spot 290 269)" wait:100 down:272 wait:30 "$(spot 320 269)" wait:30 "$(spot 370 290)" wait:30 "$(spot 426 430)" wait:60 up:272 wait:700
    check "kéo thanh loa thì âm lượng theo" "$(cut -d' ' -f1 "$dir/loa")" 90
    press "$(spot 135 269)" && check "bấm loa thì tắt tiếng" "$(cut -d' ' -f2 "$dir/loa")" 1
    shot 2-tat-tieng
    mouse "$(spot 366 365)" wait:100 down:272 wait:30 "$(spot 340 365)" wait:20 "$(spot 300 365)" wait:20 "$(spot 230 365)" wait:40 up:272 wait:900
    check "kéo độ sáng thì màn theo" "$(cat "$dir/sang")" 25
    check "kéo thì ghi thẳng qua cáp, không gọi ddcutil" "$([ "$(asked i2ctransfer)" -ge 2 ] && echo thẳng) $(asked 'setvcp 10')" "thẳng 0"
    press "$(spot 329 93)" && check "bấm Dark thì sang nền sáng" "$(cat "$dir/gsettings-color-scheme")" "'default'"
    mouse "$(spot 286 220)" wait:120 down:272 wait:40 up:272 wait:70 "run:niri msg action screenshot-screen --path $dir/4-dang-truot.png" wait:300
    check "bấm Balanced thì đổi chế độ" "$(asked 'PlatformProfile u 0')" 1
    press "$(spot 416 93)" && check "bấm Night Light thì được lưu" "$(sed -n '/^\[night\]/,/^\[/p' "$config" | grep -c '^on = true')" 1
    press "$(spot 416 161)" && check "bấm Silent thì được lưu" "$(grep -c '^quiet = true' "$config")" 1
    press "$(spot 329 161)" && shot 5-sau-o
    before=$(asked 'nmcli radio wifi')
    press "$(spot 145 $(line 0))" 300 && check "bấm nút tròn Wi-Fi thì gửi một lệnh" "$(($(asked 'nmcli radio wifi') - before))" 1
    shot 3-dang-doi
    press "$pill" 900 && check "bấm lần nữa thì đóng" "$(flaps)" 0
  else
    press "$(spot 438 414)" && shot 2-ngan
    press "$(spot 356 475)" 300 && shot 3-hoi-lai
    check "bấm Restart một lần thì chưa làm gì" "$(asked systemctl)" 0
    sleep 3.2 && press "$(spot 356 475)" 300
    check "để lâu thì phải bấm lại từ đầu" "$(asked systemctl)" 0
    press "$(spot 356 475)" 900
    check "bấm lần hai thì khởi động lại" "$(asked 'systemctl reboot')" 1
    check "rồi bảng đóng" "$(flaps)" 0
    page() { magick "$dir/$1.png" -crop 400x40+640+80 +repage -format '%#' info:; }
    settings() { niri msg -j windows | jq '[.[] | select(.app_id == "dev.NiriShell.Settings")] | length'; }
    press "$pill" 1000 && press "$(spot 216 $(line 1))" 1800
    check "bấm chữ Bluetooth mở Cài đặt" "$(settings)" 1
    shot 5-bluetooth && press "$pill" 1000 && press "$(spot 216 $(line 0))" 1500 && shot 6-mang
    check "bấm chữ Wi-Fi dùng lại cửa sổ đang mở" "$(settings)" 1
    check "và nhảy sang trang mạng" "$([ "$(page 5-bluetooth)" = "$(page 6-mang)" ] && echo đứng || echo nhảy)" nhảy
    press "$pill" 1000 && press "$(spot 350 414)" 1400 && shot 4-chup
    check "nút máy ảnh mở màn chụp khi bảng đã đóng" "$(flaps) $(niri msg -j layers | jq '[.[] | select(.namespace | test("capture|chup"))] | length > 0')" "0 true"
  fi
  ;;
quay-dau)
  X=$((W - 60)); press="down:272 wait:20 up:272"
  quick="down:272 wait:8 up:272"
  mouse "$(at $X 23)" wait:80 $press wait:400 $quick wait:8 $quick wait:4 "run:niri msg -j layers > $dir/lop.json" "run:niri msg action screenshot-screen --path $dir/1-quay-dau.png" wait:500
  check "bấm mở lại lúc đang ẩn thì vẫn một bảng, không chồng hai lớp" "$(jq '[.[] | select(.namespace == "niri-shell-flap")] | length' "$dir/lop.json")" 1
  check "rồi mở hẳn" "$(flaps)" 1
  mouse $press wait:500; check "đóng được như thường" "$(flaps)" 0
  mouse $press wait:20 $press wait:20 $press wait:20 $press wait:20 $press wait:600
  check "bấm năm lần thật nhanh thì mở, chỉ một bảng" "$(flaps)" 1
  ;;
go)
  shot 0-chua-co
  fcitx5 --disable=clipboard > "$dir/fcitx.log" 2>&1 & typist=$!
  open && sleep 1.2 && shot 1-ban-dau
  before=$(fcitx5-remote -n)
  letters=$(at $((W - 175)) 23)
  mouse "$letters" wait:250 down:272 wait:40 up:272 wait:60 "run:niri msg action screenshot-screen --path $dir/2-dang-doi.png" wait:500
  after=$(fcitx5-remote -n) && shot 3-da-doi
  check "bấm nút ngôn ngữ thì đổi bộ gõ" "$([ "$before" != "$after" ] && echo đổi || echo "$before")" đổi
  wtype -M ctrl -k space -m ctrl && sleep 0.5 && shot 4-phim
  kill $typist && sleep 0.8 && shot 5-tat
  dbus-send --session --print-reply --dest=org.kde.StatusNotifierWatcher /StatusNotifierWatcher org.freedesktop.DBus.Properties.Get string:org.kde.StatusNotifierWatcher string:IsStatusNotifierHostRegistered > "$dir/khay.txt" 2>&1
  check "có khay thì nói là có" "$(grep -c 'boolean true' "$dir/khay.txt")" 1
  ;;
nghi)
  tr '\0' '\n' < /proc/$shell/environ | grep -q "^PATH=$PWD/examples/gia:" || exit 1
  slept() { grep -c 'systemctl suspend' "$dir/goi.txt"; }
  for n in 1 2 3; do mouse "$(at $((400 + n)) 400)" && sleep 1.2; done
  check "còn động chuột thì không ngủ" "$(slept)" 0
  sleep 3 && check "để yên đủ lâu thì ngủ một lần" "$(slept)" 1
  target/release/niri-shell power && sleep 1.2 && shot nut-nguon
  check "nút nguồn mở bảng có sẵn ngăn tắt máy" "$(flaps)" 1
  target/release/niri-shell power && sleep 0.9
  check "bấm lần nữa thì đóng" "$(flaps)" 0
  ;;
lich)
  clock=$(at $((W / 2)) 23)
  mouse "$clock" wait:200 down:272 wait:40 up:272 wait:20
  for n in 1 2 3 4; do niri msg action screenshot-screen --path "$dir/mo-$n.png"; sleep 0.06; done
  sleep 1 && shot 1-mo
  check "bấm vào đồng hồ thì mở lịch" "$(flaps)" 1
  mouse "$(at $((W / 2)) 300)" wait:80 scroll:15 wait:90 "run:niri msg action screenshot-screen --path $dir/2-dang-qua.png" wait:900 "$(at $((W / 2 + 60)) 280)" wait:200 && shot 3-thang-sau
  mouse "$(at $((W / 2 - 23)) 280)" wait:100 down:272 wait:40 up:272 wait:700 && shot 4-chon-ngay
  mouse "$clock" wait:100 down:272 wait:40 up:272 wait:900
  check "bấm lần nữa thì đóng" "$(flaps)" 0
  open && open_view() { niri msg -j overview-state | jq .is_open; }
  mouse "$(at 30 23)" wait:100 down:272 wait:40 up:272 wait:600 && shot 5-danh-sach
  check "bấm vào viên slide đang đứng thì mở danh sách slide" "$(open_view)" true
  mouse "$(at 30 23)" wait:100 down:272 wait:40 up:272 wait:600
  check "bấm lần nữa thì đóng danh sách" "$(open_view)" false
  ;;
the-gioi)
  box=$(at 100 23)
  press() { mouse "$1" wait:200 down:272 wait:40 up:272 wait:"${2:-900}"; }
  shown() { sed -n 's/^shown = "\(.*\)"/\1/p' "$config"; }
  shot 0-o && press "$box" 20
  for n in 1 2 3 4; do niri msg action screenshot-screen --path "$dir/mo-$n.png"; sleep 0.06; done
  sleep 1 && shot 1-mo
  check "bấm vào ô giờ nước ngoài thì mở bảng" "$(flaps)" 1
  press "$(at 200 240)" 60 && shot 2-dang-doi && sleep 0.8 && shot 3-da-doi
  check "bấm một nơi thì nơi đó lên thanh, bảng còn mở" "$(shown) $(flaps)" "Asia/Tokyo 1"
  press "$box"
  check "bấm lần nữa thì đóng" "$(flaps)" 0
  press "$box" && press "$(at 350 76)" 1500 && shot 4-cai-dat
  check "nút bánh răng đóng bảng và mở Cài đặt" "$(flaps) $(niri msg -j windows | jq length)" "0 1"
  sed -i 's/^zones = .*/zones = []/' "$config" && sleep 1 && shot 5-het-noi && press "$box"
  check "không còn nơi nào thì không còn ô" "$(flaps)" 0
  ;;
han-muc)
  rings=$(at $((W - 214)) 23)
  mouse "$rings" wait:200 down:272 wait:40 up:272 wait:20
  for n in 1 2 3 4 5; do niri msg action screenshot-screen --path "$dir/mo-$n.png"; sleep 0.06; done
  sleep 1.2 && shot 1-mo
  check "bấm vào vòng thì bảng thả xuống" "$(flaps)" 1
  mouse "$rings" wait:100 down:272 wait:40 up:272 wait:20
  for n in 1 2 3; do niri msg action screenshot-screen --path "$dir/dong-$n.png"; sleep 0.05; done
  sleep 0.8
  check "bấm lần nữa thì đóng" "$(flaps)" 0
  mouse "$rings" wait:100 down:272 wait:40 up:272 wait:900 "$(at 300 500)" wait:60 down:272 wait:40 up:272 wait:900
  check "bấm ra ngoài thì đóng" "$(flaps)" 0
  mouse "$rings" wait:100 down:272 wait:40 up:272 wait:900
  wtype -k Escape && sleep 0.8
  check "Esc thì đóng" "$(flaps)" 0
  spent() { awk '{print $14 + $15}' "/proc/$shell/stat"; }
  mouse "$rings" wait:100 down:272 wait:40 up:272 wait:2600
  before=$(spent) && sleep 2
  check "bảng mở mà yên thì không tốn CPU" "$(($(spent) - before <= 1))" 1
  ;;
yen)
  sleep 1.5
  [ $((10#$(date +%S))) -gt 51 ] && sleep $((62 - 10#$(date +%S)))
  spent() { awk '{print $14 + $15 + $16 + $17}' "/proc/$shell/stat"; }
  before=$(spent) && sleep 6
  check "đứng yên 6 giây thì không tốn CPU" "$(($(spent) - before <= 1))" 1
  grep -E 'VmRSS|Threads' "/proc/$shell/status"
  ;;
esac
check "không báo lỗi" "$(grep -vcE '^$' "$dir/loi.txt")" 0
cat "$dir/loi.txt"
kids=$(pgrep -P $shell | paste -sd,)
kill $shell && wait $shell 2> /dev/null; sleep 0.2
check "tắt thì tiến trình con cũng tắt" "${kids:+có} $(ps -o pid= -p "${kids:-0}" | wc -l)" "có 0"
echo XONG

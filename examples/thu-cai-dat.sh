#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
niri_config='binds {
    Mod+T hotkey-overlay-title="Terminal" { spawn "alacritty"; }
    Mod+Y { toggle-overview; }
    Mod+Shift+S { spawn "/x/niri-shell" "capture"; }
}'
[ "${1:-}" = ben-trong ] || run_parts ${*:-dock thanh-tren hinh-nen man-hinh chieu am-thanh do-sang mang mang-rieng vpn phat-wifi tieng-bao bluetooth goc khoi kieu dem nguon chuot ban-phim phim-tat thong-bao nguoi-dung dang-nhap ung-dung rieng-tu tu-chay vung doi-tieng ngay-gio may trang-chinh trang-he-thong vua-man vua-man-viet vua-nua vua-hep tim the}

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
app=${CARGO_TARGET_DIR:-target}/debug/niri-shell-settings
config=$XDG_CONFIG_HOME/niri-shell/config.toml
export GIA=$dir PATH=$PWD/examples/gia:$PATH
touch "$dir/goi.txt" "$dir/tin.txt"
read -r W H < <(niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width) \(.height)"')

all_pages="mang bluetooth man-hinh am-thanh nguon chuot ban-phim phim-tat kieu hinh-nen thanh-tren dock cua-so thong-bao ung-dung tu-chay nguoi-dung dang-nhap rieng-tu may vung ngay-gio"
. examples/theo-ten.sh

window() { niri msg -j windows | jq '.[0].id // empty'; }
place() { niri msg -j windows | jq -c '.[0].layout'; }
told() { grep -c "^$1$" "$dir/goi.txt"; }
saved() { grep -c "$1" "$config"; }
scale() { niri msg -j outputs | jq 'to_entries[0].value.logical.scale * 100 | round'; }
shot() { niri msg action screenshot-window --id "$(window)" --path "$dir/$1.png" && sleep 0.3; }
steady() {
  for _ in $(seq 20); do
    last=$(place) && sleep 0.25
    [ "$last" = "$(place)" ] && return
  done
}
size() {
  niri msg action set-window-width --id "$(window)" "$1" && niri msg action set-window-height --id "$(window)" "$2"
  niri msg action center-window --id "$(window)" && sleep 0.4 && steady
}
start() {
  DBUS_SESSION_BUS_ADDRESS=${bus_kept:-unix:path=/khong-co} GTK_A11Y=none "$app" "$1" 2>> "$dir/loi.txt" &
  pid=$!
  for _ in $(seq 60); do [ -n "$(window)" ] && break; sleep 0.1; done
  niri msg action move-window-to-floating --id "$(window)"
  niri msg action focus-window --id "$(window)"
  size 1040 "$2" && niri msg action center-window --id "$(window)" && sleep 1
}
click() {
  read -r x y < <(niri msg -j windows | jq -r --argjson x "$1" --argjson y "$2" '.[0].layout.tile_pos_in_workspace_view | "\(.[0] + $x | round) \(.[1] + $y | round)"')
  target/debug/examples/chuot to:"$x,$((y - 3)),$W,$H" wait:120 to:"$x,$y,$W,$H" wait:120 down:272 wait:40 up:272 wait:"${3:-500}"
}
scroll() {
  read -r x y < <(niri msg -j windows | jq -r '.[0].layout.tile_pos_in_workspace_view | "\(.[0] + '"${2:-560}"' | round) \(.[1] + '"${3:-600}"' | round)"')
  target/debug/examples/chuot to:"$x,$y,$W,$H" wait:80 scroll:"$1" wait:700
}
keeps_up() {
  before=$(told "$1")
  for _ in 1 2 3 4 5; do echo "$2" >> "$dir/tin.txt" && sleep 0.25; done
  [ $(($(told "$1") - before)) -ge 5 ] && echo kịp || echo chậm
}
press() { command -v wtype > /dev/null && wtype -k "$1" && sleep 0.7; }
code() { command -v zbarimg > /dev/null && zbarimg -q "$dir/$1.png" | iconv -f utf8 -t latin1 || echo "chưa có zbarimg"; }
listeners() { pgrep -fc "(tail -n0 -F $dir/tin.txt|$dir parec)$"; }
apply() { on Apply "${1:-500}" -; }
cancel() { on Cancel; }
until_gone() { for _ in $(seq 30); do [ -z "$(window)" ] && return; sleep 0.1; done; window; }
close() { niri msg action close-window --id "$(window)" && sleep 0.7; }

case $2 in
dock)
  start dock 660 && on "Blur what is behind" && shot co-thay-doi
  check "gạt mờ kính thì chưa lưu" "$(saved '^blur = false')" 0
  cancel && shot da-huy
  check "Hủy rồi thì không còn gì để áp dụng" "$(place_of nút Apply)$(saved '^blur = false')" 0
  on "Blur what is behind" && apply && shot da-ap-dung
  check "Áp dụng thì mới lưu" "$(saved '^blur = false')" 1
  check "app ghim còn nguyên" "$(saved '^pinned = \["Alacritty"\]')" 1
  check "niri nạp thêm tệp của Cài đặt" "$(grep -c '^include optional=true "niri-shell.kdl"' "$XDG_CONFIG_HOME/niri/config.kdl")" 1
  check "cấu hình niri vẫn hợp lệ" "$(niri validate -c "$XDG_CONFIG_HOME/niri/config.kdl" 2>&1 | grep -c 'config is valid')" 1
  on "Blur what is behind" && size 380 660 && shot co-thay-doi-hep && size 1040 660 && cancel && close
  check "đã hủy thì đóng luôn" "$(until_gone)" ""
  ;;
kieu)
  start kieu 660 && shot 1-dau
  asked() { grep -c "gsettings set .*$1" "$dir/goi.txt"; }
  check "mở trang thì không đổi gì của máy" "$(asked '')" 0
  gap() { sed -n '/^layout/,/^}/s/^ *gaps //p' "$XDG_CONFIG_HOME/niri/niri-shell.kdl"; }
  other=$(/usr/bin/gsettings get org.gnome.desktop.interface color-scheme | grep -q dark && echo Light || echo Dark)
  on $other && shot 2-chon && check "chọn là thấy ngay" "$(asked 'color-scheme')" 1
  cancel && sleep 0.6 && check "Hủy thì trả lại, không tự đổi nữa" "$(asked 'color-scheme')" 2
  shot da-huy && on $other 900 && shot chon-lai && apply 900 && check "Áp dụng thì giữ, không đặt lại lần nữa" "$(asked 'color-scheme')" 3
  check "con trỏ được ghi cho niri" "$(grep -c "xcursor-theme \"$(/usr/bin/gsettings get org.gnome.desktop.interface cursor-theme | tr -d "'")\"" "$XDG_CONFIG_HOME/niri/niri-shell.kdl")" 1
  check "cấu hình niri vẫn hợp lệ" "$(niri validate -c "$XDG_CONFIG_HOME/niri/config.kdl" 2>&1 | grep -c 'config is valid')" 1
  size 380 660 && shot 3-hep
  ;;
dem)
  start man-hinh 660 && shot 1-tat
  on "Night Light" 700 && shot 2-bat && apply
  check "bật Night Light thì được lưu" "$(sed -n '/^\[night\]/,/^\[/p' "$config" | grep -c '^on = true')" 1
  size 380 660 && scroll 600 190 400 && shot 3-hep
  ;;
nguon)
  kdl=$XDG_CONFIG_HOME/niri/niri-shell.kdl
  start nguon 660 && shot 1-dau
  sent() { grep -c "set-property.*$1" "$dir/goi.txt"; }
  check "mở trang thì không đổi gì của máy" "$(sent '')" 0
  pull "Stop charging at" 0.85 700 && check "kéo mức ngừng sạc thì máy nhận" "$([ "$(cat "$dir/dien-ChargeControlEndThreshold")" -gt 79 ] && echo tăng)" tăng
  on "When on battery" && press End && press Return && shot 2-doi-che-do
  check "đổi chế độ lúc dùng pin" "$(sent 'PlatformProfileOnBattery u')$(sent 'PlatformProfile u')" 10
  on "Turn off the screens after" && press Home && press Return && shot 3-tat-man
  check "chưa Áp dụng thì chưa ghi" "$(saved '^screen_off = 0')" 0
  apply && check "Áp dụng thì ghi giờ tắt màn" "$(saved '^screen_off = 0')" 1
  on "Power button" && press Down && press Return && apply
  check "nút nguồn đổi sang ngủ thì trả lại cho niri" "$(grep -c 'XF86PowerOff\|disable-power-key-handling' "$kdl")" 0
  check "cấu hình niri vẫn hợp lệ" "$(niri validate -c "$XDG_CONFIG_HOME/niri/config.kdl" 2>&1 | grep -c 'config is valid')" 1
  size 380 660 && shot 4-hep && scroll 200 190 400 && shot 5-hep-cuoi
  ;;
chuot)
  kdl=$XDG_CONFIG_HOME/niri/niri-shell.kdl
  start chuot 660 && shot 1-dau
  on "Left-handed" && on "Natural scrolling" && apply && shot 2-da-ap-dung
  check "hai gạt đầu của chuột được ghi cho niri" "$(sed -n '/^    mouse {/,/^    }/p' "$kdl" | grep -cE 'left-handed|natural-scroll')" 2
  check "cấu hình niri vẫn hợp lệ" "$(niri validate -c "$XDG_CONFIG_HOME/niri/config.kdl" 2>&1 | grep -c 'config is valid')" 1
  size 380 660 && shot 3-hep && scroll 60 190 400 && shot 4-hep-cuoi
  ;;
ban-phim)
  kdl=$XDG_CONFIG_HOME/niri/niri-shell.kdl
  start ban-phim 660 && shot 1-dau
  on "Num Lock" && apply && shot 2-da-ap-dung
  check "tắt NumLock được ghi cho niri" "$(grep -c 'numlock false' "$kdl")" 1
  check "cấu hình niri vẫn hợp lệ" "$(niri validate -c "$XDG_CONFIG_HOME/niri/config.kdl" 2>&1 | grep -c 'config is valid')" 1
  size 380 660 && shot 3-hep
  ;;
thanh-tren)
  start thanh-tren 380 && shot dau-trang && top=$(place_of dòng "Show the top bar") && read -r x y w h < <(spot_of Height)
  scroll 60 $((x + w / 2)) $((y + h / 2)) && shot lan-tren-ranh
  check "lăn trên rãnh trượt thì trang cuộn" "$([ "$(place_of dòng "Show the top bar")" = "$top" ] && echo đứng || echo cuộn)" cuộn
  size 1040 660
  check "lăn không làm đổi giá trị" "$(grep -cE '^height = ' "$config")" 0
  on "Remove claude" && shot da-xoa && on "Add by command name, such as claude2" && wtype claude2 && wtype -k Return && sleep 0.5 && shot da-them
  apply
  check "xóa claude, thêm claude2" "$(sed -n '/^\[\[bar.accounts/,$p' "$config" | grep -oE '^name = "[a-z0-9]+"' | tr -d '\n')" 'name = "codex"name = "claude2"'
  ;;
hinh-nen)
  start hinh-nen 660 && pick ô 2 && close && shot hoi-khi-dong
  check "còn thay đổi mà đóng thì hỏi lại" "$([ -n "$(window)" ] && echo hỏi)" hỏi
  check "chưa trả lời thì chưa lưu hình nền" "$(saved '^wallpaper = ')" 0
  on Stay && shot o-lai
  check "chọn Ở lại thì còn đó" "$([ -n "$(window)" ] && echo còn)" còn
  close && on Apply 900
  check "chọn Áp dụng thì lưu rồi đóng" "$(saved '^wallpaper = ') $(window)" "1 "
  start hinh-nen 660 && pick ô 3 && close
  before=$(saved '') && on Discard 900
  check "chọn Bỏ thì đóng mà không lưu" "$([ -d /proc/$pid ] && echo còn || echo thoát) $(saved '')" "thoát $before"
  ;;
chieu)
  python3 -I examples/gia/niri-gia.py "$dir/niri.sock" "$dir/viec.txt" "" "" "$NIRI_SOCKET" 2> "$dir/gia.log" & fake=$!
  real=$NIRI_SOCKET; while [ ! -S "$dir/niri.sock" ]; do sleep 0.05; done
  export NIRI_SOCKET=$dir/niri.sock; start man-hinh 760; export NIRI_SOCKET=$real
  sleep 0.6; shot 0-join; on Mirror 60; shot 1-dang-doi; sleep 0.6; shot 2-mirror
  check "chọn Mirror thì chưa đổi gì ngay" "$(saved 'mirror = ')" 0
  apply 900
  check "Áp dụng thì lưu màn gốc" "$(saved 'mirror = "DP-1"') $(grep -c 'position x=20000\|position x=40000' "$dir/config/niri/niri-shell.kdl")" "1 1"
  on Join 600; shot 3-ve-join; apply 900
  check "về Join thì bỏ" "$(saved 'mirror = ') $(grep -c 'position x=20000\|position x=40000' "$dir/config/niri/niri-shell.kdl")" "0 0"
  close; kill $fake
  ;;
man-hinh)
  start man-hinh 760 && shot dau && on Scale && shot chon-do-phong && press Home && press Down && press Return && shot da-chon
  check "đổi độ phóng thì chưa động tới màn" "$(scale)" 100
  apply 1200 && shot hoi-giu-lai
  check "Áp dụng thì thử độ phóng ngay" "$(scale)" 125
  check "chưa bấm giữ thì chưa lưu" "$(saved 'scale = 1.25')" 0
  close
  check "đang thử mà đóng thì vẫn còn đó" "$([ -n "$(window)" ] && echo còn)" còn
  sleep 12
  check "không bấm giữ thì tự quay về" "$(scale) $(saved 'scale = 1.25')" "100 0"
  steady && shot da-quay-ve && close
  check "quay về rồi thì đóng luôn" "$(window)" ""
  ;;
do-sang)
  start man-hinh 760 && sleep 0.6 && shot dau
  check "mở trang không tự chỉnh độ sáng" "$(grep -c setvcp "$dir/goi.txt")" 0
  asked=$(grep -c getvcp "$dir/goi.txt")
  pull "$(niri msg -j outputs | jq -r "keys[0]")" 0.45 900 && shot sau
  check "kéo thì ghi thẳng đúng màn" "$(grep -cE '^i2ctransfer -y 2 w7@0x37 0x51 0x84 0x03 0x10 ' "$dir/goi.txt") $(grep -c setvcp "$dir/goi.txt")" "1 0"
  check "không hỏi lại màn sau mỗi lần chỉnh" "$(grep -c getvcp "$dir/goi.txt")" "$asked"
  close
  ;;
am-thanh)
  start am-thanh 760 && shot dau
  check "mở trang không tự gửi lệnh nào" "$(grep -c '^pactl set' "$dir/goi.txt")" 0
  check "đang nghe cả loa, mic và tín hiệu" "$(listeners)" 3
  look() { niri msg action screenshot-window --id "$(window)" --path "$dir/muc-$1.png" && sleep 0.2; }
  read -r x y w h < <(place_of dòng "") && level=${w}x$h+$((x + 20))+$((y + 20))
  moves() { [ "$(compare -metric AE "$dir/muc-$1.png[$level]" "$dir/muc-$2.png[$level]" null: 2>&1 | cut -d. -f1 | cut -d' ' -f1)" -gt 50 ] && echo nhảy || echo yên; }
  look 1 && look 2
  check "cột âm lượng nhảy theo tiếng" "$(moves 1 2)" nhảy
  on "LG ULTRAGEAR" 1300 && shot chon-displayport
  check "chọn màn qua DisplayPort thì đổi cổng rồi mới chọn" "$(grep -E '^pactl set-(card|default)' "$dir/goi.txt" | paste -sd'|')" "pactl set-card-profile gpu hdmi-output-0|pactl set-default-sink gpu-hdmi-output-0"
  pull Volume 0.45 900
  check "kéo âm lượng đúng loa đang chọn" "$(grep '^pactl set-sink-volume' "$dir/goi.txt" | tail -1 | grep -cE ' gpu-hdmi-output-0 (4|5)[0-9]%$')" 1
  on Speakers 1300
  check "chọn loa trong máy thì đổi đúng cổng" "$(told 'pactl set-sink-port tai analog-output-speaker') $(told 'pactl set-default-sink tai')" "1 1"
  on Mute 900 && shot cuoi && look 3 && look 4
  check "tắt tiếng" "$(told 'pactl set-sink-mute tai 1')" 1
  check "tắt tiếng thì cột nằm yên" "$(moves 3 4)" yên
  press() { echo "$1%" > "$dir/to" && echo "Event 'change' on sink #1" >> "$dir/tin.txt"; }
  reads() { wc -l < "$dir/da-doc.txt"; }
  before=$(reads) && for level in 10 20 30 40 50; do press $level && sleep 0.2; done
  check "bấm phím âm lượng thì theo kịp từng lần" "$([ $(($(reads) - before)) -ge 5 ] && echo kịp || echo chậm)" kịp
  for level in 15 25 35 45 55 65 75 85; do press $level; done && sleep 0.4 && shot theo-phim
  check "bấm dồn thì vẫn dừng ở mức cuối" "$(tail -1 "$dir/da-doc.txt")" "85%"
  before=$(reads) && sleep 2
  check "yên thì không tự đọc liên tục" "$([ $(($(reads) - before)) -le 2 ] && echo yên || echo "đọc $(($(reads) - before)) lần")" yên
  shot tieng-bao && on "Volume change sound" && apply && shot da-tat-tieng-bao
  check "tắt tiếng báo rồi Áp dụng thì lưu" "$(saved '^on_change = false')" 1
  close && sleep 0.3
  check "đóng rồi thì thôi nghe" "$(listeners)" 0
  ;;
tieng-bao)
  mkdir -p "$dir/data/sounds/freedesktop/stereo" && touch "$dir/data/sounds/freedesktop/stereo/bell.oga"
  export XDG_DATA_HOME=$dir/data
  saved() { grep -c '^alert = .*bell.oga' "$dir/config/niri-shell/config.toml"; }
  start am-thanh 760 && shot dau
  on "Notification sound" 600 && wtype -k Down -k Down -k Down -k Down -k Down -k Down -k Down && sleep 0.3 && shot dang-chon && press Return && sleep 0.5 && shot chon
  check "chọn thì nghe thử ngay" "$(grep -c "^pw-play .*$dir/data/sounds/freedesktop/stereo/bell.oga" "$dir/goi.txt")" 1
  check "chưa áp dụng thì chưa lưu" "$(saved)" 0
  apply 900 && shot ap-dung
  check "áp dụng thì lưu" "$(saved)" 1
  ;;
phat-wifi)
  start mang 900 && shot dau
  make="nmcli --wait 25 device wifi hotspot con-name niri-shell hotspot ssid .*" host=$(cut -c1-32 /etc/hostname)
  on "Nhà & Vườn" 1200
  on "Share This Connection over Wi-Fi" 900 && shot hoi
  check "đang nối Wi-Fi thì hỏi trước khi phát" "$(told "$make")" 0
  press Escape && sleep 0.4 && shot thoi
  check "thôi thì không phát, không ngắt gì" "$(told "$make") $(told 'nmcli connection down .*')" "0 0"
  on "Share This Connection over Wi-Fi" 900 && press Tab && press Return && sleep 1.2 && shot dang-phat
  check "đồng ý thì phát bằng tên máy" "$(told "nmcli --wait 25 device wifi hotspot con-name niri-shell hotspot ssid $host")" 1
  on "Share this network" 900 "Share This Connection over Wi-Fi" && shot ma
  check "mã chia sẻ đúng tên và mật khẩu máy tự đặt" "$(code ma)" 'QR-Code:WIFI:T:WPA;S:may-gia;P:mat\;khau\:nha;;'
  press Escape && on "Share This Connection over Wi-Fi" 900 && shot tat
  check "gạt lại thì tắt" "$(told 'nmcli connection down id niri-shell hotspot')" 1
  on "Share This Connection over Wi-Fi" 1200
  check "lần sau bật lại đúng hồ sơ cũ, không tạo thêm" "$(told 'nmcli --wait 25 connection up id niri-shell hotspot') $(told "$make")" "1 1"
  ;;
vpn)
  echo 'connection-type = password, password-flags = 1, remote = vpn.vn:1194' > "$dir/vpn-kieu"
  joined="nmcli --ask --wait 25 connection up id Công ty"
  start mang 760
  on "Công ty" 900 && shot hoi
  check "VPN cần mật khẩu thì hỏi trước khi nối" "$(told "$joined")" 0
  press Escape && sleep 0.7 && shot thoi
  check "bấm thôi thì không nối cũng không ngắt" "$(told 'nmcli .*connection \(up\|down\) id Công ty')" 0
  on "Công ty" 900 && wtype -d 15 'an@cty' -k Tab && wtype -d 15 saiday && sleep 0.3 && shot du && press Return && sleep 0.3 && shot dang-noi
  sleep 1.6 && shot hoi-lai
  check "sai mật khẩu thì chỉ gửi một lần" "$(told "$joined")" 1
  check "tên được lưu vào VPN" "$(told 'nmcli connection modify id Công ty +vpn.data username=an@cty')" 1
  check "sai thì không nhớ mật khẩu" "$(told 'secret-tool store .*')" 0
  wtype -d 15 dung && press Return && sleep 1.8 && shot vao
  check "hỏi lại rồi nối" "$(told "$joined")" 2
  check "nhớ mật khẩu" "$(cat "$dir/khoa-password")" dung
  on "Công ty" 900 && on "Công ty" 1500 && shot vao-thang
  check "lần sau nối thẳng" "$(told "$joined")" 3
  on Remove 800 "Công ty" && press Tab && press Return && sleep 1.2
  check "xóa VPN thì xóa luôn mật khẩu đã nhớ" "$(ls "$dir" | grep -c '^khoa-')" 0
  check "mật khẩu không nằm trong lệnh" "$(grep -c 'saiday\|dung$' "$dir/goi.txt")" 0
  ;;
mang-rieng)
  start mang 760
  set_ip="nmcli connection modify id Dây ipv4.method"
  on Details 900 enp4s0 && on "DNS servers, separated by commas" 300 && wtype -d 15 '1.1.1.1 9.9.9.9' && sleep 0.4 && shot dns
  check "chưa bấm lưu thì chưa đổi gì" "$(told 'nmcli connection modify .*')" 0
  on "Save Address" 900 && shot dns-luu
  check "đổi riêng DNS" "$(told "$set_ip auto ipv4.addresses  ipv4.gateway  ipv4.dns 1.1.1.1,9.9.9.9 ipv4.ignore-auto-dns yes")" 1
  check "đang nối thì nối lại cho ăn ngay" "$(told 'nmcli --wait 25 connection up id Dây')" 1
  on IPv4 && press Down && press Return && sleep 0.6
  press Tab && wtype -d 15 192.168.1.300 && sleep 0.4 && shot tay-sai && press Return
  check "địa chỉ sai thì không lưu được" "$(told "$set_ip manual .*")" 0
  wtype -k BackSpace -k BackSpace -k BackSpace && wtype -d 15 50 -k Tab && sleep 0.3 && wtype -d 15 192.168.1.1 -k Tab && sleep 0.3
  press Tab && shot tay && press Return && sleep 0.9
  check "địa chỉ đúng thì lưu đủ" "$(told "$set_ip manual ipv4.addresses 192.168.1.50/24 ipv4.gateway 192.168.1.1 ipv4.dns 1.1.1.1,9.9.9.9 ipv4.ignore-auto-dns yes")" 1
  press Escape && sleep 0.6
  on "Join a hidden network" 700 && shot an && wtype -d 15 'Kho ẩn' -k Tab && wtype -d 15 dungmatkhau && sleep 0.3 && shot an-du && wtype -k Return && sleep 1.2
  check "nối mạng ẩn thì báo cho nmcli là mạng ẩn" "$(told 'nmcli --ask --wait 25 device wifi connect Kho ẩn hidden yes')" 1
  check "mật khẩu không nằm trong lệnh" "$(grep -c matkhau "$dir/goi.txt")" 0
  on "Công ty" 900 && shot vpn-bat
  check "bật VPN" "$(told 'nmcli --ask --wait 25 connection up id Công ty')" 1
  on "Công ty" 900
  check "tắt VPN" "$(told 'nmcli connection down id Công ty')" 1
  on Remove 800 "Công ty" && shot vpn-hoi
  check "xóa VPN thì phải hỏi trước" "$(told 'nmcli connection delete id Công ty')" 0
  press Escape && sleep 0.5
  check "bấm thôi thì không xóa" "$(told 'nmcli connection delete id Công ty')" 0
  on Remove 800 "Công ty" && press Tab && press Return && sleep 1.2 && shot vpn-het
  check "đồng ý thì xóa" "$(told 'nmcli connection delete id Công ty')" 1
  ;;
mang)
  start mang 760 && shot dau
  check "mạng đổi thì cập nhật ngay" "$(keeps_up 'nmcli -t radio wifi' 'wlan0: connected')" kịp
  on "Nhà & Vườn" 1200
  check "bấm mạng đã lưu thì nối" "$(told 'nmcli --wait 25 connection up id Nhà & Vườn')" 1
  shot dang-noi && on "Nhà & Vườn" 1200
  check "bấm lần nữa thì ngắt" "$(told 'nmcli connection down id Nhà & Vườn')" 1
  on "Quán cà phê" 700 && shot hoi-mat-khau
  check "mạng mới thì chưa nối khi chưa có mật khẩu" "$(told '.*wifi connect.*')" 0
  if [ -n "$(command -v wtype)" ]; then
    wtype -d 15 saimatkhau -k Return && sleep 1.2 && shot sai-mat-khau
    check "sai mật khẩu thì xóa mạng vừa tạo" "$(told 'nmcli connection delete id Quán cà phê')" 1
    on "Quán cà phê" 700 && wtype -d 15 dungmatkhau -k Return && sleep 1.2 && shot da-noi
    check "đúng mật khẩu thì nối được" "$(cat "$dir/mang")" "Quán cà phê"
    check "mật khẩu không nằm trong lệnh" "$(grep -c matkhau "$dir/goi.txt")" 0
  else
    echo "BỎ QUA nhập mật khẩu: chưa cài wtype"
    click 10 10
  fi
  on "Scan again" 350 && shot dang-do && sleep 1
  check "bấm dò thì quét lại" "$(told 'nmcli -t -f IN-USE device wifi list --rescan yes')" 1
  on Details 900 enp4s0 && shot chi-tiet-day && press Escape && shot dong-day
  on Details 900 "Quán cà phê" && shot chi-tiet
  check "bánh răng mở trang chi tiết, đọc sẵn thói quen" "$(told 'nmcli -g connection.autoconnect,connection.metered connection show id Quán cà phê')" 1
  on "Connect automatically" 700 && shot tat-tu-noi
  check "tắt tự nối thì lưu đúng mạng" "$(cat "$dir/tu-noi" 2> /dev/null)" no
  press Escape && shot dong-chi-tiet
  on "Share this network" 900 "Quán cà phê" && shot chia-se
  check "mã chia sẻ đọc ra đúng mạng" "$(code chia-se)" 'QR-Code:WIFI:T:WPA;S:Quán cà phê;P:mat\;khau\:nha;;'
  press Escape
  on Wi-Fi 1
  for n in 1 2 3 4 5; do niri msg action screenshot-window --id "$(window)" --path "$dir/tat-$n.png" && sleep 0.05; done
  sleep 1 && shot tat-wifi
  check "gạt tắt Wi-Fi" "$(told 'nmcli radio wifi off')" 1
  ;;
bluetooth)
  start bluetooth 760 && shot dau
  check "Bluetooth đổi thì cập nhật ngay" "$(keeps_up 'bluetoothctl show' "/org/bluez/hci0: org.freedesktop.DBus.Properties.PropertiesChanged ('org.bluez.Adapter1', {'Powered': <true>}, @as [])")" kịp
  on Bluetooth 1200 Bluetooth
  check "bật thì mở khóa trước" "$(told 'rfkill unblock bluetooth') $(cat "$dir/bt")" "1 yes"
  on "Tai nghe" 1300 && shot da-noi
  check "bấm thiết bị đã ghép thì nối" "$(told 'bluetoothctl --timeout 20 connect 11:11:11:11:11:11')" 1
  on Search 600 "" 2 && shot dang-tim && sleep 2.8 && shot tim-thay && on "Loa bếp" 1500
  check "thiết bị mới thì ghép rồi nối" "$(grep -oE '(pair|trust|connect) 22:.*' "$dir/goi.txt" | cut -d' ' -f1 | paste -sd' ')" "pair trust connect"
  on Forget 700 "Tai nghe" && shot hoi-bo-ghep
  check "bỏ ghép thì hỏi trước" "$(told 'bluetoothctl remove .*')" 0
  ;;
goc)
  overview() { niri msg -j overview-state | jq .is_open; }
  push() { target/debug/examples/chuot to:"$((W / 2)),$((H / 2)),$W,$H" wait:100 to:"$1,$2,$W,$H" wait:700; }
  start cua-so 660 && shot dau && push 0 0
  check "góc trên trái mở danh sách slide" "$(overview)" true
  push 0 0 && on "Top left" && on "Bottom right" && shot da-tich && apply 900
  check "lưu đúng góc đã tích" "$(saved '^corners = \["bottom-right"\]')" 1
  push 0 0
  check "bỏ tích thì góc cũ thôi" "$(overview)" false
  push $((W - 1)) $((H - 1))
  check "góc mới tích thì mở" "$(overview)" true
  push $((W - 1)) $((H - 1)) && on "Bottom right" && apply 900 && push $((W - 1)) $((H - 1))
  check "bỏ hết thì tắt hẳn" "$(overview) $(grep -A1 hot-corners "$XDG_CONFIG_HOME/niri/niri-shell.kdl" | tail -1 | tr -d ' ')" "false off"
  ;;
khoi)
  asked() { [ -n "$(grep "^$1" "$dir/goi.txt")" ] && echo có || echo chưa; }
  start "" 660 && shot dau
  check "mở ra là vào Mạng" "$(asked nmcli) $(asked bluetoothctl) $(asked pactl)" "có chưa chưa"
  on Bluetooth 900
  check "kế đó là Bluetooth" "$(asked bluetoothctl) $(asked pactl)" "có chưa"
  on Sound 900
  check "mở trang nào mới đọc trang đó" "$(asked pactl)" có
  size 1040 330 && shot thap
  ;;
phim-tat)
  main=$XDG_CONFIG_HOME/niri/config.kdl
  start phim-tat 660 && shot 1-dau
  on Terminal 700 && shot 2-hoi
  wtype -M logo -k y -m logo; sleep 0.5; shot 3-trung
  press Return && check "phím đã có người dùng thì không nhận" "$(grep -c '^ *Mod+T ' "$main")" 1
  wtype -M logo -M shift -k u -m shift -m logo; sleep 0.4; shot 4-moi
  press Return && sleep 0.6 && shot 5-da-doi
  check "đổi phím thì ghi vào cấu hình niri" "$(grep -c '^ *Mod+Shift+U hotkey-overlay-title="Terminal" { spawn "alacritty"; }' "$main") $(grep -c '^ *Mod+T ' "$main")" "1 0"
  check "cấu hình niri vẫn hợp lệ" "$(niri validate -c "$main" 2>&1 | grep -c 'config is valid')" 1
  kept=$XDG_CONFIG_HOME/niri-shell/shortcuts.toml
  check "nhớ phím gốc" "$(cat "$kept")" '"Mod+Shift+U" = "Mod+T"'
  shot 5a-nut-tra
  on "Back to Super T" 900 && shot 5b-da-tra
  check "bấm nút trả thì về phím gốc" "$(grep -c '^ *Mod+T hotkey-overlay-title="Terminal"' "$main") $(wc -c < "$kept")" "1 0"
  on Terminal 600 && wtype -M logo -M shift -k u -m shift -m logo && sleep 0.4 && press Return && sleep 0.7
  on "Toggle overview" 600 && wtype -M logo -k t -m logo && sleep 0.4 && press Return && sleep 0.7
  on "Back to Super T" 900
  check "phím gốc đang có mục khác giữ thì không trả riêng" "$(grep -c '^ *Mod+Shift+U ' "$main") $(grep -c '^ *Mod+T { toggle-overview' "$main")" "1 1"
  shot 5c-bi-giu
  close && start phim-tat 660 && shot 5c2-mo-lai
  on "Reset All Shortcuts…" 800 && shot 5d-hoi-lai && press Tab && press Return && sleep 0.9 && shot 5e-tra-het
  check "trả hết thì cả hai về phím gốc" "$(grep -c '^ *Mod+T hotkey-overlay-title="Terminal"' "$main") $(grep -c '^ *Mod+Y { toggle-overview' "$main") $(wc -c < "$kept")" "1 1 0"
  on Terminal 600 && wtype -M logo -M shift -k u -m shift -m logo && sleep 0.4 && press Return && sleep 0.7
  close && start phim-tat 660 && shot 5f-mo-lai && on "Back to Super T" 900
  check "mở lại vẫn trả được từng mục" "$(grep -c '^ *Mod+T hotkey-overlay-title="Terminal"' "$main")" 1
  on "Search shortcuts" 300 && wtype screenshot; sleep 1; shot 6-tim
  size 380 660 && shot 7-hep
  ;;
thong-bao)
  export XDG_STATE_HOME=$dir/state XDG_DATA_HOME=$dir/data XDG_DATA_DIRS=$dir/trong
  mkdir -p "$dir/state/niri-shell" "$dir/data/applications" "$dir/trong"
  ln -sfn /usr/share/icons /usr/share/glib-2.0 /usr/share/mime "$dir/trong/"
  printf 'mo-noi\nmay-in\n' > "$dir/state/niri-shell/talkers"
  printf '[Desktop Entry]\nType=Application\nName=Talk <b>Talk</b>\nIcon=firefox\nExec=true\n' > "$dir/data/applications/mo-noi.desktop"
  printf '[Desktop Entry]\nType=Application\nName=Alarm\nIcon=firefox\nExec=true\nX-GNOME-UsesNotifications=true\n' > "$dir/data/applications/bao-thuc.desktop"
  start thong-bao 660 && shot 1-dau
  on "Do Not Disturb" 400 && on Alarm && shot 2-tat
  check "chưa Áp dụng thì chưa ghi" "$(saved '^quiet = true')" 0
  apply
  check "bật không làm phiền" "$(saved '^quiet = true')" 1
  check "tắt một app" "$(grep -c 'bao-thuc' "$config")" 1
  on Alarm 400 && cancel && sleep 0.4 && shot 3-huy
  on Alarm 400 && apply
  check "bật lại app" "$(grep -c 'bao-thuc' "$config")" 0
  size 380 660 && shot 4-hep
  ;;
ung-dung)
  export XDG_DATA_HOME=$dir/kho XDG_DATA_DIRS=$dir/may
  mkdir -p "$dir/may/applications" "$dir/kho" && for one in /usr/share/*; do [ "$one" = /usr/share/applications ] || ln -sfn "$one" "$dir/may/"; done
  entry() { printf '[Desktop Entry]\nType=Application\nName=%s\nExec=true %%U\nIcon=%s\nMimeType=%s\n' "$2" "$3" "$4" > "$dir/may/applications/$1.desktop"; }
  entry cao Fox web-browser 'x-scheme-handler/http;x-scheme-handler/https;text/html;application/xhtml+xml;image/png;'
  entry su Lion internet-web-browser 'x-scheme-handler/http;x-scheme-handler/https;text/html;'
  entry anh Viewer image-viewer 'image/png;image/jpeg;image/webp;'
  update-desktop-database "$dir/may/applications"
  list=$XDG_CONFIG_HOME/mimeapps.list
  printf '[Default Applications]\nx-scheme-handler/https=cao.desktop\nx-scheme-handler/http=cao.desktop\ntext/html=su.desktop\nimage/png=cao.desktop\n' > "$list"
  opens() { gio mime "$1" | sed -n '1s/.*: //p'; }
  start ung-dung 700 && shot 1-dau
  on "Use for All" 700 Web && shot 1b-gom
  check "dồn cả nhóm về app đang chọn" "$(opens text/html) $(opens application/xhtml+xml)" "cao.desktop cao.desktop"
  on Photos 700 && shot 1c-danh-sach && press Down && press Return && sleep 0.4 && shot 1d-da-chon
  check "chọn app xem ảnh thì mọi loại ảnh nó mở được đều theo" "$(opens image/png) $(opens image/jpeg) $(opens image/webp)" "anh.desktop anh.desktop anh.desktop"
  check "nhóm khác giữ nguyên" "$(opens x-scheme-handler/https)" cao.desktop
  size 380 700 && shot 2-hep
  ;;
rieng-tu)
  export XDG_DATA_HOME=$dir/kho && mkdir -p "$dir/kho/applications" "$dir/app"
  printf '[Desktop Entry]\nType=Application\nName=Snapshot\nExec=true\nIcon=camera-photo\n' > "$dir/kho/applications/anh.desktop"
  printf '<?xml version="1.0"?>\n<xbel version="1.0">\n  <bookmark href="file:///etc/hostname" added="2026-12-29T10:00:00Z" modified="2026-12-29T10:00:00Z" visited="2026-12-29T10:00:00Z"><info><metadata owner="http://freedesktop.org"><mime:mime-type xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info" type="text/plain"/><bookmark:applications xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks"><bookmark:application name="a" exec="a" modified="2026-12-29T10:00:00Z" count="1"/></bookmark:applications></metadata></info></bookmark>\n</xbel>\n' > "$dir/kho/recently-used.xbel"
  echo 45 > "$dir/rac"
  cp "$app" "$dir/app/" && app=$dir/app/niri-shell-settings
  printf '#!/bin/sh\n[ "$1" = --trash ] && exec cat "%s/rac"\necho "files $*" >> "%s/goi.txt"\necho 0 > "%s/rac"\n' "$dir" "$dir" "$dir" > "$dir/app/niri-shell-files" && chmod +x "$dir/app/niri-shell-files"
  start rieng-tu 700 && shot 1-dau
  yes() { press Tab; press Return; sleep 0.8; }
  check "mở trang thì không đổi gì của máy" "$(grep -cE 'gsettings set|SetPermission|Delete|^files' "$dir/goi.txt")" 0
  on Empty… 700 && shot 1b-hoi && press Escape
  check "hỏi lại rồi thôi thì không xóa" "$(told 'files --empty-trash')" 0
  on Empty… 700 && yes && check "đồng ý thì mới dọn thùng rác" "$(told 'files --empty-trash')" 1
  on Clear… 700 && yes && sleep 0.5 && check "xóa danh sách tệp gần đây, tệp còn nguyên" "$(grep -c '<bookmark ' "$dir/kho/recently-used.xbel") $([ -s /etc/hostname ] && echo còn)" "0 còn"
  shot 1c-da-xoa
  on Forget… 700 && yes && check "quên quyền quay màn" "$(grep -c 'PermissionStore Delete ss screencast' "$dir/goi.txt")" 2
  on "Delete old items by itself" 900 && shot 1d-tu-don && check "bật tự dọn" "$(cat "$dir/gsettings-remove-old-trash-files")" "'true'"
  on After 600 && press Home && press Return && check "chọn số ngày" "$(cat "$dir/gsettings-old-files-age")" "'1'"
  on Snapshot 700 && check "cấm một app dùng camera, mic của nó giữ nguyên" "$(cat "$dir/quyen-camera") $([ -f "$dir/quyen-microphone" ] || echo nguyên)" "no nguyên"
  size 380 700 && shot 2-hep
  ;;
tu-chay)
  mine=$XDG_CONFIG_HOME/autostart && mkdir -p "$mine"
  printf '[Desktop Entry]\nType=Application\nName=My <b>App</b>\nComment=Test & more\nIcon=firefox\nExec=true\n' > "$mine/cua-toi.desktop"
  start tu-chay 660 && shot 1-dau
  on 'My <b>App</b>' 700 && check "gạt tắt thì app không tự chạy nữa" "$(grep -c '^Hidden=true' "$mine/cua-toi.desktop")" 1
  on 'My <b>App</b>' 700 && check "gạt lại thì chạy" "$(grep -c '^Hidden=true' "$mine/cua-toi.desktop")" 0
  on "Add an app" 60 && shot 2-vua-mo && sleep 0.6 && wtype alacritty; sleep 0.8; shot 2-them && press Return && sleep 0.9
  check "thêm app từ danh sách" "$(ls "$mine" | grep -ci alacritty)" 1
  shot 3-da-them && size 380 660 && shot 4-hep
  ;;
vung)
  export LANG=en_US.UTF-8 LC_TIME=vi_VN
  start vung 660 && shot 1-dau
  check "mở trang thì không đổi gì của máy" "$(told 'localectl set-.*')" 0
  on Formats 700 && wtype engl; sleep 0.6; shot 2-tim && press Down && press Return && sleep 0.8
  check "đổi kiểu ngày và số, giữ nguyên ngôn ngữ" "$(told 'localectl set-locale LANG=en_US.UTF-8 LC_NUMERIC=en_US.UTF-8 LC_TIME=en_US.UTF-8 .*')" 1
  shot 3-kieu
  on Language 700 && wtype viet; sleep 0.6; press Down && press Return && sleep 0.8
  check "đổi ngôn ngữ, giữ nguyên kiểu ngày và số" "$(told 'localectl set-locale LANG=vi_VN.UTF-8 LC_NUMERIC=en_US.UTF-8 .*')" 1
  shot 4-ngon-ngu && size 380 660 && shot 5-hep
  check "không tự đổi thêm lần nào" "$(told 'localectl set-.*')" 2
  ;;
doi-tieng)
  export LANG=en_US.UTF-8 LC_TIME=vi_VN
  title() { niri msg -j windows | jq -r '.[0].title'; }
  file=$dir/config/niri-shell/config.toml
  start vung 660 && check "mở bằng tiếng Anh" "$(title)" Settings
  on Language 700 "" 2 && press Down && press Down && press Return && sleep 0.6 && shot 1-chon
  check "chưa bấm Apply thì chưa ghi" "$(grep -c '^language = "vietnamese"' "$file")" 0
  on Apply 1800 && shot 2-mo-lai
  check "Apply thì ghi và mở lại bằng tiếng Việt" "$(grep -c '^language = "vietnamese"' "$file") $(title)" "1 Cài đặt"
  check "chỉ một cửa sổ" "$(niri msg -j windows | jq length)" 1
  ;;
ngay-gio)
  start ngay-gio 660 && shot 1-dau
  check "mở trang thì không đổi gì của máy" "$(told 'timedatectl set-.*')" 0
  on "Set the time automatically" 700 && check "gạt giờ tự động" "$(told 'timedatectl set-ntp false')" 1
  on "Time zone" 700 && wtype tokyo; sleep 0.6; shot 2-tim && press Down && press Return && sleep 0.5
  check "chọn múi giờ có tìm kiếm" "$(told 'timedatectl set-timezone Asia/Tokyo')" 1
  shot 3-da-chon && size 380 660 && shot 4-hep && size 1040 660
  on "Add a place" 700 && wtype netherlands; sleep 0.6; shot 5-tim-nuoc && press Down && press Return && sleep 0.6 && shot 6-da-them
  check "thêm nơi thì chưa lưu" "$(saved '^zones = \["')" 0
  apply && check "Áp dụng thì lưu nơi vừa thêm" "$(saved '^zones = \["Europe/Amsterdam"\]')" 1
  there() { place_of nút "Remove Amsterdam" | wc -l; }
  on "Remove Amsterdam" 700 && check "bấm vào nơi đã thêm thì nó đi" "$(there)" 0
  cancel && sleep 0.5 && check "Hủy thì nó về lại" "$(there)" 1
  on "Remove Amsterdam" 700 && apply && shot 7-het-noi
  check "bỏ rồi Áp dụng thì danh sách trống" "$(saved '^zones = \[\]')" 1
  for turn in 1 2; do
    on "Add a place" 700 && wtype netherlands; sleep 0.6; press Down && press Return && sleep 0.6
    [ $turn = 1 ] && on "Remove Amsterdam" 700
  done
  check "thêm lại đúng nơi vừa bỏ vẫn được" "$(there)" 1
  ;;
dang-nhap)
  export XDG_CACHE_HOME=$dir/dem
  magick -size 1600x900 plasma:'#3060b0'-'#e09060' "$dir/nen.png" && printf 'wallpaper = "%s/nen.png"\n' "$dir" > "$config"
  [ "$(command -v pkexec)" = "$PWD/examples/gia/pkexec" ] || exit 1
  start dang-nhap 660 && sleep 1 && shot 1-dau
  check "mở trang thì chưa xin quyền gì" "$(grep -c '^pkexec' "$dir/goi.txt")" 0
  on "Use This Login Screen" 1200 && shot 2-bat
  check "bật thì cài vào máy" "$(grep '^pkexec' "$dir/goi.txt" | sed "s|$dir|~|g; s|$PWD|.|g")" "pkexec on ~/dem/niri-shell/login ./target/debug/niri-shell"
  check "đã soạn đủ ba tệp" "$(ls "$dir/dem/niri-shell/login" | tr '\n' ' ')" "config.toml niri.kdl shrunk-from wallpaper "
  niri validate -c "$dir/dem/niri-shell/login/niri.kdl" 2> /dev/null; check "cấu hình niri soạn ra hợp lệ, mã" "$?" 0
  size 380 660 && shot 3-hep
  ;;
nguoi-dung)
  fake_system
  start nguoi-dung 660 && shot 1-dau
  check "mở trang thì không đổi gì của máy" "$(grep -c 'busctl.*\(Set\|Create\|Delete\)' "$dir/goi.txt")" 0
  asked() { grep -c "busctl .*$1" "$dir/goi.txt"; }
  on Name 400 && wtype -M ctrl a -m ctrl && wtype "Lan Mới" && press Return
  check "đổi tên" "$(asked 'SetRealName s Lan Mới$')" 1
  on "Log in automatically" 700 && check "bật tự đăng nhập" "$(asked 'SetAutomaticLogin b true$')" 1
  told_passwd() { grep '^passwd ' "$dir/goi.txt" | tail -1; }
  fill() { wtype "$1" && pick dòng 2 250 && wtype "$2" && pick dòng 3 250 && wtype "$3" && sleep 0.2; }
  on Password 700 && shot 2-mat-khau && fill sai-roi moi-ne moi && shot 3-chua-khop && press Return
  check "hai lần gõ chưa khớp thì chưa đổi" "$(told_passwd)" ""
  wtype -- -ne && sleep 0.2 && press Return && sleep 0.4 && shot 4-sai
  check "gõ khớp thì đổi" "$(told_passwd)" "passwd 7 6 khớp"
  on Password 700 && fill dung-roi moi-ne moi-ne && press Return && sleep 0.4 && shot 5-dung
  on 'Minh <3' 800 && shot 6-nguoi-khac && press Escape && sleep 0.5
  on "Add a person" 900 && shot 7-them && wtype "Bé Na" && on "First password" 300 && wtype mo-cua && sleep 0.3 && shot 8-da-go
  on Add 2500 && shot 9-da-them
  check "thêm người với mật khẩu đầu" "$(asked 'CreateUser ssi bena Bé Na 0$') $(said 'mật khẩu 1002 đúng')" "1 1"
  on 'Bé Na' 800 && on "Remove This Person…" 800 && shot 10-hoi-xoa
  check "chưa đồng ý thì chưa xóa" "$(asked DeleteUser)" 0
  on Remove 1500 && shot 11-da-xoa
  check "xóa người, giữ tệp của họ" "$(asked 'DeleteUser xb [0-9]* false$')" 1
  on 'Minh <3' 800 && on "Set a New Password…" 800 && wtype mo-cua && pick dòng 2 250 && wtype mo-cua && sleep 0.2 && shot 12-dat-lai && press Return
  check "đặt lại mật khẩu cho người khác" "$(said 'mật khẩu 1001 đúng')" 1
  press Escape && sleep 0.5; size 380 660 && shot 13-hep
  ;;
may)
  start may 660 && shot 1-dau && on "Copy the details" && wl-paste -n > "$dir/chep.txt" 2>&1
  shot 2-chep
  check "chép thông tin máy" "$(cat "$dir/chep.txt" | grep -c '^Kernel: ')" 1
  size 380 660 && shot 3-hep
  ;;
vua-man | vua-man-viet | vua-nua | vua-hep)
  export LANG=en_US.UTF-8 LC_TIME=vi_VN
  [ "$2" = vua-man ] && : > "$config" || printf 'language = "vietnamese"\n' > "$config"
  printf '[[bar.accounts]]\nname = "%s"\nprovider = "claude"\n' claude claude2 claude3 claude4 >> "$config"
  case $2 in vua-man*) wide=1040 tall=666;; vua-nua) wide=944 tall=666;; *) wide=380 tall=720;; esac
  bus_kept=$DBUS_SESSION_BUS_ADDRESS && start mang $tall && size $wide $tall
  long="" cut="" out="" crooked="" covered="" lost=""
  for page in $all_pages; do
    "$app" "$page" 2> /dev/null; sleep 0.9; map; shot "$page"
    [ $wide = 380 ] || long+=$(awk -F'\t' -v p="$page" '$1 == "trang" { split($2, s, " "); if (s[1] > s[2] + 1) printf "%s(%d>%d) ", p, s[1], s[2] }' "$dir/so-do")
    cut+=$(awk -F'\t' -v p="$page" '$1 == "cụt" && $2 !~ /arch-update|United States|Vietnam/ { printf "%s:%s; ", p, $2 }' "$dir/so-do")
    case " hinh-nen phim-tat kieu cua-so nguoi-dung dang-nhap " in
    *" $page "*) ;;
    *) [ $wide = 380 ] || crooked+=$(awk -F'\t' -v p="$page" '$1 == "dòng" { if (!a) { a = $4; y = $5 } else if ($4 > a + 100 && !b) { b = $5; if (b - y > 2 || y - b > 2) printf "%s(%d/%d) ", p, y, b } }' "$dir/so-do") ;;
    esac
    [ $wide = 380 ] || covered+=$(awk -F'\t' -v p="$page" '$1 == "che" { printf "%s:%s; ", p, $2 }' "$dir/so-do")
    lost+=$(awk -F'\t' -v p="$page" '$1 == "thiếu" && $2 !~ /refresh rate|Tần số/ { printf "%s:%s; ", p, $2 }' "$dir/so-do")
    out+=$(awk -F'\t' -v p="$page" '$1 == "tràn" { printf "%s:%s/%s; ", p, $3, $2 }' "$dir/so-do")
  done
  check "không trang nào phải cuộn" "$long" ""
  check "không chữ nào bị cụt" "$cut" ""
  check "không gì tràn khỏi cửa sổ" "$out" ""
  check "không nút nào bị che" "$covered" ""
  check "mục nào ô tìm nhắc tới cũng có trên trang" "$lost" ""
  check "hàng đầu của hai cột thẳng nhau" "$crooked" ""
  ;;
tim)
  bus_kept=$DBUS_SESSION_BUS_ADDRESS && start mang 660
  glowing() { map && awk -F'\t' '$1 == "sáng" { print $2 }' "$dir/so-do"; }
  rooms() { map && awk -F'\t' '$1 == "mục" && $4 < 200' "$dir/so-do" | wc -l; }
  wtype -M ctrl f -m ctrl && wtype "blur strength" && sleep 0.5 && shot 1-ket-qua
  wtype -k Return && sleep 0.5 && shot 2-toi-noi
  check "gõ rồi Enter thì tới đúng dòng và dòng sáng lên" "$(glowing)" "Blur strength"
  sleep 1.6 && check "sáng một lúc rồi thôi" "$(glowing)" ""
  wtype -M ctrl f -m ctrl && wtype -M ctrl a -m ctrl && wtype "night light" -k Return && sleep 0.5
  check "gõ nhanh rồi Enter ngay vẫn đúng chỗ" "$(glowing)" "Night Light"
  wtype -M ctrl f -m ctrl && wtype -M ctrl a -m ctrl && wtype zzzz && sleep 0.5 && shot 3-khong-co
  check "không có thì nói không có" "$(rooms) $(place_of chữ "Nothing found" | wc -l)" "0 1"
  press Escape && sleep 0.5 && check "Esc thì về danh sách phòng" "$(rooms)" 10
  ;;
the)
  bus_kept=$DBUS_SESSION_BUS_ADDRESS && start mang 660
  on Appearance 500 - && on Dock 500 - && shot 1-dock && here=$(place_of dòng 'Hide automatically')
  on Sound 500 - && on Appearance 500 -
  check "sang phòng khác rồi về thì vẫn ở thẻ cũ" "$([ -n "$here" ] && [ "$(place_of dòng 'Hide automatically')" = "$here" ] && echo đúng)" đúng
  wtype -M ctrl a -m ctrl && size 380 660 && "$app" dau-trang 2> /dev/null; "$app" cua-so && sleep 0.9 && shot 2-hep
  read -r x y w h < <(place_of nút Multitasking || true)
  [ -n "${x:-}" ] || read -r x y w h < <(place_of thẻ Multitasking)
  check "cửa sổ hẹp thì dải thẻ cuộn tới thẻ đang mở" "$([ "${x:--1}" -ge 0 ] && [ $((x + w)) -le 380 ] && echo thấy || echo "$x $w")" thấy
  size 1040 660 && shot 3-rong && check "rộng lại thì thẻ về thanh tiêu đề" "$(place_of nút Dock | awk '{ print ($2 < 46) ? "trên" : "dưới" }')" trên
  ;;
trang-*)
  [ "$2" = trang-chinh ] && pages='hinh-nen man-hinh cua-so' || pages='am-thanh mang phim-tat'
  for page in $pages; do
    start "$page" 660 && shot "$page-rong"
    size 380 660 && shot "$page-hep" && close
    check "$page: đóng là thoát hẳn" "$([ -d /proc/$pid ] && echo còn || echo thoát)" thoát
  done
  ;;
esac
check "không báo lỗi giao diện" "$(grep -E 'CRITICAL|WARNING' "$dir/loi.txt" | grep -vc gdk_frame_timings)" 0
[ -z "${fake:-}" ] || kill $fake $bus
echo XONG
niri msg action quit -s > /dev/null 2>&1

#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
. examples/chung.sh
if [ "${1:-}" != ben-trong ]; then
  command -v sway > /dev/null || { echo "BỎ QUA: không có sway"; exit 0; }
  rm -rf "$root" && mkdir -p "$root"; jobs=()
  for node in /dev/dri/renderD*; do
    dir=$root/$(basename "$node") && mkdir -p "$dir"
    printf 'output HEADLESS-1 mode 1000x700 position 0 0 bg #c02040 solid_color\noutput HEADLESS-2 mode 800x800 position 20000 0 bg #2040c0 solid_color\nexec %s ben-trong %s\n' "$PWD/examples/thu-soi.sh" "$(basename "$node")" > "$dir/sway.conf"
    env -u DISPLAY -u WAYLAND_DISPLAY WLR_RENDERER=gles2 WLR_RENDER_DRM_DEVICE="$node" WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=2 WLR_LIBINPUT_NO_DEVICES=1 timeout 40 sway -c "$dir/sway.conf" > "$dir/sway.log" 2>&1 & jobs+=($!)
  done
  wait "${jobs[@]}"; bad=0
  for dir in "$root"/renderD*; do
    echo "[$(basename "$dir") $(cat "/sys/class/drm/$(basename "$dir")/device/vendor")]" && cat "$dir/ket-qua.txt"
    grep -q '^XONG' "$dir/ket-qua.txt" && ! grep -q '^HỎNG' "$dir/ket-qua.txt" || bad=1
  done
  exit $bad
fi

dir=$root/$2
exec > "$dir/ket-qua.txt" 2>&1
shell=${CARGO_TARGET_DIR:-target}/debug/niri-shell
look() { grim -o HEADLESS-2 "$dir/$1.png" && magick "$dir/$1.png" -format "%[hex:p{${2:-400,400}}]" info: | cut -c1-6; }
until_seen() { for _ in $(seq 40); do seen=$(look tam "$2"); [ "$seen" = "$1" ] && break; sleep 0.05; done; echo "$seen"; }
start() { mkfifo "$dir/ong"; "$shell" mirror "$@" < "$dir/ong" 2>> "$dir/loi.txt" & pid=$!; exec 3> "$dir/ong"; rm "$dir/ong"; }
sleep 0.5
check "lúc đầu mỗi màn một ảnh" "$(look 0-truoc)" 2040C0
start HEADLESS-1 HEADLESS-2
tones=(); for n in 1 2 3 4 5 6 7 8 9 10 11 12; do tones+=("$(look "1-mo-$n")"); done
echo "lúc bật: ${tones[*]}"
check "soi đúng ảnh màn gốc" "$(until_seen C02040)" C02040
check "bật thì mờ dần qua đen" "$(printf '%s\n' "${tones[@]}" | grep -vcE '^(2040C0|C02040)$' | awk '{print ($1 >= 2) ? "mờ dần" : "không"}')" "mờ dần"
check "khác cỡ thì giữ tỉ lệ, viền đen" "$(look 2-dang-soi 400,60) $(look 2-dang-soi 400,125) $(look 2-dang-soi 5,675) $(look 2-dang-soi 400,700)" "000000 C02040 C02040 000000"
swaymsg output HEADLESS-1 bg '#20a040' solid_color > /dev/null
check "màn gốc đổi thì theo ngay" "$(until_seen 20A040)" 20A040
for color in 101010 202020 303030 404040 505050 606060 707070 808080; do swaymsg output HEADLESS-1 bg "#$color" solid_color > /dev/null; sleep 0.05; done
check "đổi dồn dập vẫn tới ảnh cuối" "$(until_seen 808080)" 808080
swaymsg output HEADLESS-1 mode 640x400 > /dev/null
check "màn gốc đổi cỡ thì vẫn soi" "$(sleep 0.6; look 3-doi-co 400,150; look 3-doi-co 400,155)" "$(printf '808080\n808080')"
swaymsg output HEADLESS-1 mode 800x800 > /dev/null; sleep 0.4
check "cùng cỡ thì phủ kín" "$(look 3-kin 0,0) $(look 3-kin 799,799)" "808080 808080"
check "đang soi mà không gì đổi thì không tốn sức" "$(a=$(awk '{print $14+$15}' /proc/$pid/stat); sleep 1.5; b=$(awk '{print $14+$15}' /proc/$pid/stat); echo $((b - a)))" 0
exec 3>&-
tones=(); for n in 1 2 3 4 5 6 7 8 9 10 11 12; do tones+=("$(look "4-tat-$n")"); done
echo "lúc tắt: ${tones[*]}"
for _ in $(seq 30); do [ -d /proc/$pid ] || break; sleep 0.05; done
wait $pid; check "đóng ống thì thoát êm, trả lại ảnh cũ" "$? $(look 5-sau)" "0 2040C0"
start HEADLESS-1 HEADLESS-2
check "bật lại lúc cùng cỡ vẫn lên hình" "$(until_seen 808080)" 808080
exec 3>&-; wait $pid
check "sai tên màn thì báo" "$("$shell" mirror HEADLESS-1 KHONG-CO < /dev/null 2>&1 | grep -c 'no display')" 1
check "không báo lỗi" "$(grep -vc '^$' "$dir/loi.txt")" 0
echo XONG
swaymsg exit

export SHELL=$PWD/examples/gia/vo
root=$PWD/target/$(basename "$0" .sh)${NHANH:-}

hidden_screen() {
  export WAYLAND_DISPLAY=niri-shell-thu-$$
  dbus-run-session -- mutter --headless --wayland --no-x11 --wayland-display "$WAYLAND_DISPLAY" --virtual-monitor 4000x2600@60 > "$root/man-ao.log" 2>&1 &
  screen=$!
  for _ in $(seq 80); do [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && return; sleep 0.1; done
  echo "không mở được màn ảo" && exit 1
}

prepare() { :; }
after() { :; }

run_part() {
  dir=$root/$1
  mkdir -p "$dir/config/niri" "$dir/config/niri-shell"
  ln -sfn "${XDG_CONFIG_HOME:-$HOME/.config}/dconf" "$dir/config/dconf"
  printf 'prefer-no-csd\nhotkey-overlay { skip-at-startup; }\n%s\n' "$niri_config" > "$dir/config/niri/config.kdl"
  printf 'pinned = ["Alacritty"]\n' > "$dir/config/niri-shell/config.toml"
  prepare "$1"
  export DBUS_SESSION_BUS_ADDRESS=unix:path=$dir/bus
  dbus-daemon --config-file=examples/gia/bus.conf --address="$DBUS_SESSION_BUS_ADDRESS" --nofork --nopidfile & bus=$!
  env -u DISPLAY -u NIRI_SOCKET XDG_CONFIG_HOME="$dir/config" niri -c "$dir/config/niri/config.kdl" -- "$PWD/examples/$(basename "$0")" ben-trong "$1" > "$dir/niri.log" 2>&1 &
  pid=$!
  for _ in $(seq 290); do
    [ -d /proc/$pid ] && ! grep -qs '^XONG' "$dir/ket-qua.txt" || break
    sleep 0.2
  done
  kill $pid $bus 2> /dev/null
  after "$1" >> "$dir/ket-qua.txt"
}

run_parts() {
  rm -rf "$root" && mkdir -p "$root"
  hidden_screen
  parts=()
  for part in "$@"; do
    while [ "$(jobs -rp | wc -l)" -gt 5 ]; do sleep 0.2; done
    run_part "$part" & parts+=($!)
  done
  wait "${parts[@]}"
  pkill -P $screen; wait $screen 2> /dev/null
  bad=0
  for part in "$@"; do
    echo "[$part]" && cat "$root/$part/ket-qua.txt"
    grep -q '^XONG' "$root/$part/ket-qua.txt" && ! grep -q '^HỎNG' "$root/$part/ket-qua.txt" || bad=1
  done
  exit $bad
}

check() { [ "$2" = "$3" ] && echo "ĐẠT  $1" || echo "HỎNG $1: được $2, cần $3"; }

fake_system() {
  export DBUS_SYSTEM_BUS_ADDRESS=unix:path=$dir/he-thong
  dbus-daemon --config-file=examples/gia/bus.conf --address="$DBUS_SYSTEM_BUS_ADDRESS" --nofork --nopidfile & bus=$!
  for _ in $(seq 40); do [ -S "$dir/he-thong" ] && break; sleep 0.05; done
  python3 -I examples/gia/he-thong.py "$dir" 2> "$dir/he-thong.txt" & fake=$!
  trap 'kill $fake $bus 2> /dev/null' EXIT
  for _ in $(seq 40); do [ -S "$dir/polkit/agent-helper.socket" ] && break; sleep 0.05; done
  sleep 0.3
}
order() { /usr/bin/busctl --address="$DBUS_SYSTEM_BUS_ADDRESS" call org.freedesktop.PolicyKit1 /org/freedesktop/PolicyKit1/Authority thu.Hoi "$@"; }
said() { grep -c "^$1$" "$dir/tra-loi.txt"; }
until_so() { for _ in $(seq 80); do eval "$1" > /dev/null 2>&1 && return; sleep 0.05; done; }
until_windows() { until_so "[ \$(niri msg -j windows | jq length) -ge $1 ]"; sleep 0.5; }
ringed() { [ "$(magick "$dir/$1.png" -alpha off -fuzz 14% -fill black +opaque '#8fd3ff' -threshold 0 -format '%[fx:round(mean*w*h)]' info:)" -gt 500 ] && echo viền || echo không; }
blinks() {
  local n
  for n in $(seq -w 14); do grim "$dir/nhay-$n.png"; sleep 0.08; done
  [ "$(magick "$dir"/nhay-*.png -format '%#\n' info: | sort -u | wc -l)" -ge 3 ] && echo nháy || echo đứng
}

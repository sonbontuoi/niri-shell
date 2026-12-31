#!/usr/bin/env bash
cd "$(dirname "$(readlink -f "$0")")/.." || exit 1
repo=$PWD
root=$repo/target/thu-files
nha=/dev/shm/niri-shell-files-thu
app=${APP:-$repo/target/debug/niri-shell-files}
tay=$repo/target/debug/examples/tay
all=(khung cot tim menu chep trung ten keo mo tieu-diem nen quyen sap-xep nautilus lon cua-so rac viec-lau dia-chi)

check() {
  local got
  for _ in $(seq 60); do got=$("${@:3}" 2> /dev/null); [ "$got" = "$2" ] && break; sleep 0.1; done
  [ "$got" = "$2" ] && echo "ĐẠT  $1" && return
  echo "HỎNG $1: được «$got», cần «$2»"
  hong=$((hong + 1)); grim "$dir/hong-$hong.png"
}
names() { for folder in "$@"; do (cd "$folder" && ls -A | paste -sd' '); done | paste -sd'|'; }
text() { cat "$@" | paste -sd'|'; }
windows() { niri msg -j windows | jq -rc "$1"; }
until_true() { for _ in $(seq "$1"); do "${@:2}" > /dev/null 2>&1 && return; sleep 0.05; done; }

win() { windows 'max_by(.id).id // empty'; }
at() { niri msg -j windows | jq -r --argjson x "$1" --argjson y "$2" 'max_by(.id).layout | "\(.tile_pos_in_workspace_view[0] + .window_offset_in_tile[0] + $x | round),\(.tile_pos_in_workspace_view[1] + .window_offset_in_tile[1] + $y | round)"'; }
screen() { niri msg -j outputs | jq -r 'to_entries[0].value.logical | "\(.width),\(.height)"'; }
click() { "$tay" to:"$(at $(($1 + 2)) "$2"),$(screen)" wait:40 to:"$(at "$1" "$2"),$(screen)" wait:80 down:"${3:-272}" wait:40 up:"${3:-272}" wait:"${4:-450}"; }
keys() { "$tay" "$@" wait:450; }
size() { for _ in 1 2; do niri msg action set-window-width --id "$(win)" "$1"; niri msg action set-window-height --id "$(win)" "$2"; done; sleep 0.5; }
open() {
  local before; before=$(win)
  "$@" >> "$dir/app.log" 2>&1 &
  for _ in $(seq 150); do [ "$(win)" != "$before" ] && break; sleep 0.1; done
  niri msg action move-window-to-floating --id "$(win)"; sleep 0.6; size 890 640
}
shot() { niri msg action screenshot-window --id "$(win)" --path "$dir/$1.png" > /dev/null; until_true 60 test -s "$dir/$1.png"; }
full() { grim "$dir/$1.png"; }
go() { keys key:ctrl+l wait:350 type:"$1" key:Return wait:400; }
pick() { keys key:ctrl+s wait:600 type:"$1" key:Return wait:400; }
shut() { "$tay" key:Escape wait:250; click 520 625; }
drag() {
  local place; place=$(screen)
  "$tay" to:"$(at "$1" "$2"),$place" wait:100 down:272 wait:150 to:"$(at $(($1 + 14)) $(($2 + 10))),$place" wait:80 \
    to:"$(at $((($1 + $3) / 2)) $((($2 + $4) / 2))),$place" wait:100 to:"$(at "$3" "$4"),$place" wait:100 \
    to:"$(at $(($3 + 3)) $(($4 + 2))),$place" wait:100 to:"$(at "$3" "$4"),$place" wait:250 run:"grim $dir/$5.png" up:272 wait:700
}

part_khung() {
  open "$app"; shot luoi
  keys key:ctrl+1; shot danh-sach
  click 420 115; keys key:Down key:shift+Down; shot danh-sach-chon
  size 500 600; shot hep-500; size 360 550; shot hep
  check "thu được tới 360 px" 360 windows '.[0].layout.window_size[0]'
  click 23 23; shot hep-thanh-ben; keys key:Escape key:ctrl+2; shot hep-luoi
  size 1300 800; shot rong
}

part_cot() {
  open "$app"; click 759 23; full menu-luoi; shut
  keys key:ctrl+1; click 759 23; full menu-danh-sach; keys key:Up key:Return wait:400; full hop
  own() { grep -h '^columns' "$XDG_CONFIG_HOME/niri-shell/files.ini"; }
  keys key:Down key:space key:Down key:space key:Down key:Down key:space wait:300; full hop-bat
  check "bật cột thì nhớ ngay" "columns=size;type;owner;permissions;modified;star" own
  keys key:Escape wait:300; shot nhieu-cot
  size 1300 640; shot nhieu-cot-rong
  click 830 60; shot xep-theo-loai
  check "bấm đầu cột thì xếp theo cột đó" "sort=type" grep -h '^sort' "$XDG_CONFIG_HOME/niri-shell/files.ini"
  size 620 640; shot nhieu-cot-hep; size 360 640; shot mot-cot
  check "nhiều cột vẫn thu được tới 360 px" 360 windows '.[0].layout.window_size[0]'
}

part_tim() {
  mkdir -p "$HOME/Documents/a" && echo 'Mai họp nhóm lúc chín giờ' > "$HOME/Documents/a/ghi chu.md"
  echo x > "$HOME/Documents/hop nhom.txt"
  open "$app"; go "$HOME/Documents"; keys type:"hop nhom" wait:900; shot ten
  click 647 23; full loc; keys key:Tab key:Tab key:space wait:300 key:Down key:Return wait:900; full loc-chon; keys key:Escape wait:300; shot noi-dung
  click 400 400; keys key:ctrl+a key:Delete
  check "tìm được cả chữ trong tệp" "ghi chu.md hop nhom.txt" names "$XDG_DATA_HOME/Trash/files"
}

part_menu() {
  open "$app"
  click 759 23; full menu-xem; shut
  click 157 23; full menu-chinh; click 157 23
  click 646 23; full menu-duong; shut
  click 700 590 273; full menu-nen; shut
  click 264 250 273; full menu-tep; shut
  click 400 250 273; full menu-thu-muc; shut
  click 264 250; keys key:alt+Return wait:400; full thuoc-tinh; keys key:Escape
  keys key:ctrl+comma wait:300; full tuy-chon; keys key:Escape
  keys key:ctrl+question wait:300; full phim; keys key:Escape
}

part_chep() {
  open "$app"; pick 'notes*'; keys key:ctrl+c; go "$HOME/Documents"; keys key:ctrl+v wait:500 key:ctrl+c wait:200 key:ctrl+v
  check "dán rồi nhân đôi tại chỗ" "notes (Copy).txt notes.txt" names "$HOME/Documents"
  pick '*Copy*'; keys key:Delete; check "bỏ vào thùng rác" "notes (Copy).txt" names "$XDG_DATA_HOME/Trash/files"
  keys key:ctrl+z; check "Ctrl+Z lấy lại" "notes (Copy).txt notes.txt" names "$HOME/Documents"
  keys key:ctrl+shift+z; check "Ctrl+Shift+Z làm lại" "notes.txt" names "$HOME/Documents"
  pick '*'; keys key:ctrl+x; go "$HOME/Music"; keys key:ctrl+v
  check "cắt rồi dán" "|notes.txt" names "$HOME/Documents" "$HOME/Music"
}

part_trung() {
  mkdir -p "$HOME/A/chung" "$HOME/B/chung"; echo moi > "$HOME/A/t1.txt"; echo moi > "$HOME/A/t2.txt"; echo a > "$HOME/A/chung/a"
  echo cu > "$HOME/B/t1.txt"; echo cu > "$HOME/B/t2.txt"; echo b > "$HOME/B/chung/b"
  open "$app" "$HOME/A"; keys key:ctrl+a key:ctrl+c; go "$HOME/B"; keys key:ctrl+v wait:800; full hoi-gop
  click 445 397 272 800; check "gộp thư mục" "a b" names "$HOME/B/chung"; full hoi-thay
  click 445 386 272 800; check "thay tệp" moi text "$HOME/B/t1.txt"
  keys key:Return wait:600; check "giữ cả hai" "chung t1.txt t2 (1).txt t2.txt" names "$HOME/B"
  check "không ghi đè khi giữ cả hai" "moi|cu" text "$HOME/B/t2 (1).txt" "$HOME/B/t2.txt"
  check "không mất tệp nào" "chung t1.txt t2.txt" names "$HOME/A"; shot sau
}

part_ten() {
  mkdir "$HOME/D"; echo 1 > "$HOME/D/x1.txt"; echo 2 > "$HOME/D/x2.txt"
  open "$app" "$HOME/D"; pick 'x1*'; keys key:F2 wait:400 type:dau key:Return
  check "F2 giữ đuôi tệp" "dau.txt x2.txt" names "$HOME/D"
  keys key:ctrl+shift+n wait:400; full thu-muc-moi; keys type:"Thư mục" key:Return
  check "thư mục mới" "dau.txt Thư mục x2.txt" names "$HOME/D"
  pick '*.txt'; keys key:F2 wait:500; keys key:End type:" cuối"; full doi-nhieu; keys key:Return
  check "đổi nhiều tên" "dau cuối.txt Thư mục x2 cuối.txt" names "$HOME/D"
  keys key:ctrl+z; check "undo đổi nhiều tên" "dau.txt Thư mục x2.txt" names "$HOME/D"
}

part_keo() {
  open "$app"
  drag 264 240 535 100 keo-vao; check "kéo vào thư mục" notes.txt names "$HOME/Documents"; shot sau-keo
  drag 330 500 480 250 khung-chon; shot da-chon
  keys key:Escape; drag 670 240 80 223 keo-rac; check "kéo vào Trash" README.md names "$XDG_DATA_HOME/Trash/files"
  keys key:ctrl+z wait:500 key:ctrl+z; check "undo cả hai" "notes.txt|README.md" bash -c 'cd; ls -d notes.txt README.md | paste -sd"|"'
}

part_mo() {
  open "$app"; pick 'notes*'; keys key:Return; check "Enter mở bằng app mặc định" "$HOME/notes.txt" text "$dir/da-mo"
  click 264 250 273; keys key:Down key:Return wait:600; full mo-bang
  keys type:"thu hai" wait:300 key:Return; check "Open With mở app khác" "hai $HOME/notes.txt" text "$dir/da-mo-hai"
}

part_tieu_diem() {
  open "$app"; click 264 250 273; keys key:Escape; keys key:F2 wait:400 type:doi key:Return
  check "đóng menu xong phím vẫn vào tệp" hello text "$HOME/doi.txt"
  pick 'doi*'; keys key:F2 wait:400 key:Escape; keys key:Delete
  check "thôi đổi tên xong phím vẫn vào tệp" doi.txt names "$XDG_DATA_HOME/Trash/files"
}

part_dia_chi() {
  marks() { text "$XDG_CONFIG_HOME/gtk-3.0/bookmarks"; }
  shown() { grim -g "$(at 262 6 | tr , ' ' | awk '{print $1","$2}') 330x34" - | magick - -colorspace gray -threshold 60% -format '%[fx:round(mean*1000)]' info:; }
  open "$app"; before=$(shown)
  wl-copy "$HOME/Projects/alpha"; click 500 23; full mo-dia-chi
  keys key:ctrl+v wait:200 key:Return wait:400; keys key:ctrl+d wait:300; shot toi-noi
  check "bấm chỗ trống thanh địa chỉ rồi dán thì tới đúng thư mục" "file://$HOME/Projects Projects|file://$HOME/Projects/alpha" marks
  keys key:ctrl+d wait:200
  wl-copy "$HOME/notes.txt"; click 472 23; keys key:ctrl+v wait:200 key:Return wait:400; keys key:Return
  check "bấm tên thư mục đang đứng rồi dán đường dẫn tệp thì chọn đúng tệp" "$HOME/notes.txt" text "$dir/da-mo"
  click 500 23; full mo-lai; click 520 500; sleep 0.3; full bam-ra-ngoai
  check "bấm ra ngoài thì ô nhập đóng lại" "$before" shown
  windows 'max_by(.id).layout.tile_pos_in_workspace_view | map(round) | join(",")' > "$dir/truoc"
  "$tay" to:"$(at 500 23),$(screen)" wait:100 down:272 wait:120 to:"$(at 515 35),$(screen)" wait:80 to:"$(at 540 63),$(screen)" wait:120 up:272 wait:500
  check "kéo ở đó vẫn dời được cửa sổ" khác bash -c '[ "$(niri msg -j windows | jq -r "max_by(.id).layout.tile_pos_in_workspace_view | map(round) | join(\",\")")" != "$(cat "'"$dir"'/truoc")" ] && echo khác'
}

part_nen() {
  open "$app"; pick 'stuff*'; keys key:Return; check "Enter giải nén" "notes.txt README.md" names "$HOME/stuff"; shot giai-nen
  pick 'README*'; keys key:shift+F10 wait:300; keys key:Down key:Down key:Down key:Down key:Down key:Down key:Down key:Return wait:600; full hoi-nen
  keys type:goi key:Return; check "nén thành zip" README.md bash -c 'bsdtar -tf "$HOME/goi.zip"'
  go "$HOME/Projects/alpha"; keys key:ctrl+d wait:300; shot dau-trang
  check "Ctrl+D thêm dấu trang" "file://$HOME/Projects Projects|file://$HOME/Projects/alpha" text "$XDG_CONFIG_HOME/gtk-3.0/bookmarks"
  keys key:ctrl+d; check "Ctrl+D bỏ dấu trang" "file://$HOME/Projects Projects" text "$XDG_CONFIG_HOME/gtk-3.0/bookmarks"
}

part_quyen() {
  chmod 644 "$HOME/notes.txt"; open "$app"; pick 'notes*'; keys key:alt+Return wait:500; full thuoc-tinh
  check "thấy ảnh thu nhỏ" 2 bash -c 'find "$XDG_CACHE_HOME/thumbnails" -name "*.png" | wc -l'
  "$tay" to:"$(at 440 400),$(screen)" wait:60 to:"$(at 445 400),$(screen)" wait:60 scroll:600 wait:100 scroll:600 wait:500
  click 630 549; check "bật chạy như chương trình" 755 stat -c %a "$HOME/notes.txt"
  click 434 494 272 700; full quyen; click 434 192 272 500; keys key:Up key:Return
  check "đổi quyền chủ tệp thành None" 155 stat -c %a "$HOME/notes.txt"; full quyen-sau
}

part_sap_xep() {
  open "$app"; keys key:ctrl+1; click 672 62; shot theo-co
  check "bấm cột Size thì xếp theo cỡ" 1 grep -cE '^sort=(size|largest|smallest)' "$XDG_CONFIG_HOME/niri-shell/files.ini"
  click 672 62; shot theo-co-nguoc; click 755 62; shot theo-ngay
  click 672 62; click 420 115; keys key:Delete; check "xếp lại xong về đầu danh sách" notes.txt names "$XDG_DATA_HOME/Trash/files"
  click 755 62; check "bấm cột Modified thì xếp theo ngày" 1 grep -cE '^sort=(newest|oldest)' "$XDG_CONFIG_HOME/niri-shell/files.ini"
}

part_nautilus() {
  command -v nautilus > /dev/null || { echo "BỎ   không có nautilus"; return; }
  mkdir "$HOME/N" "$HOME/M"; echo 1 > "$HOME/N/tu-nautilus.txt"; echo 2 > "$HOME/N/tu-toi.txt"
  open nautilus --new-window "$HOME/N"; sleep 1; click 600 500; keys key:ctrl+a key:ctrl+c; full nautilus-chep
  open "$app" "$HOME/Documents"; keys key:ctrl+v
  check "Nautilus chép, app dán" "tu-nautilus.txt tu-toi.txt" names "$HOME/Documents"
  pick 'tu-toi*'; keys key:ctrl+x
  open nautilus --new-window "$HOME/M"; sleep 1; click 600 500; keys key:ctrl+v
  check "app cắt, Nautilus dán" "tu-nautilus.txt|tu-toi.txt" names "$HOME/Documents" "$HOME/M"; full nautilus-dan
}

part_lon() {
  mkdir "$HOME/Lon"; (cd "$HOME/Lon" && seq -f 'tep %06.0f.txt' 1 6900 | shuf | xargs -d '\n' touch)
  open "$app"; go "$HOME/Lon"; sleep 0.8; shot lon
  keys key:End; shot lon-cuoi
  touch "$HOME/Lon/0 mới.txt"; keys key:Home wait:600; shot tu-hien
  keys type:"tep 001234" wait:1000; shot tim; keys key:Down key:ctrl+a key:Delete
  check "tìm rồi xóa đúng một tệp" "tep 001234.txt" names "$XDG_DATA_HOME/Trash/files"
  keys key:Escape; go "$HOME"; keys type:deep wait:800; shot tim-sau
}

part_cua_so() {
  open "$app"; "$app" "$HOME/notes.txt" >> "$dir/app.log" 2>&1
  check "một tiến trình hai cửa sổ" "[2,1]" windows '[length, (map(.pid) | unique | length)]'
  sleep 0.5; shot tham-so; niri msg action close-window; sleep 0.5
  keys key:ctrl+t wait:400; go "$HOME/Documents"; shot the; keys key:ctrl+w wait:300 key:ctrl+shift+t
  check "đóng rồi mở lại thẻ" Documents windows '.[0].title'
  keys key:ctrl+shift+o wait:600; shot tong-quan; keys key:Escape
  keys key:alt+Up wait:300; keys key:ctrl+h wait:300; shot tep-an; keys key:ctrl+plus wait:300; shot phong-to
  keys key:ctrl+w wait:300 key:ctrl+w; check "đóng hết thẻ thì đóng cửa sổ" 0 windows length
  check "nhớ thiết lập" "grid_zoom=2|hidden=true" bash -c 'grep -E "^(hidden|grid_zoom)" "$XDG_CONFIG_HOME/niri-shell/files.ini" | sort | paste -sd"|"'
}

part_rac() {
  open "$app"; for name in 'n*' 'R*' 's*.zip'; do pick "$name"; keys key:Delete wait:300; done
  check "ba tệp vào thùng rác" "notes.txt README.md stuff.zip" names "$XDG_DATA_HOME/Trash/files"
  go trash:///; shot luoi; keys key:ctrl+1 wait:300; shot danh-sach
  pick 'n*'; click 300 145 273; full menu-rac; keys key:Escape; go trash:///
  pick 'n*'; keys key:shift+F10 wait:400 key:Return; shot khoi-phuc
  check "khôi phục" hello text "$HOME/notes.txt"
  pick 'R*'; keys key:Delete wait:600; full hoi-xoa; keys key:Tab key:Return
  check "xóa hẳn một mục" "stuff.zip|stuff.zip.trashinfo" names "$XDG_DATA_HOME/Trash/files" "$XDG_DATA_HOME/Trash/info"
}

part_viec_lau() {
  mkdir "$HOME/Nhieu"; (cd "$HOME/Nhieu" && seq 1 1500 | xargs touch); head -c 150000000 /dev/urandom > "$HOME/nang.bin"
  open "$app"; pick Nhieu; keys key:ctrl+c; go "$HOME/Documents"; keys key:ctrl+v
  check "chép đủ 1500 tệp" 1500 bash -c 'ls "$HOME/Documents/Nhieu" | wc -l'
  go "$HOME"; pick 'nang*'; keys key:shift+F10 wait:300; keys key:Down key:Down key:Down key:Down key:Down key:Down key:Down key:Return wait:500
  "$tay" key:Return wait:1300; full tien-trinh; click 90 610 272 500; full bang-viec; keys key:Return; full da-huy
  check "hủy thì không để lại tệp dở" "" bash -c 'ls -A "$HOME" | grep -v "^nang.bin$" | grep -iE "nang|part|zip$" | grep -v stuff.zip'
  check "hủy thì dừng hẳn bsdtar" "" pgrep bsdtar; full sau-huy
}

fill_home() {
  mkdir -p "$HOME"/{Desktop,Documents,Downloads,Music,Pictures,Public,Templates,Videos,.an,Projects/alpha/deep}
  mkdir -p "$XDG_CONFIG_HOME"/{niri,gtk-3.0} "$XDG_DATA_HOME/applications" "$XDG_CACHE_HOME" "$XDG_STATE_HOME"
  local kinds="DESKTOP:Desktop DOWNLOAD:Downloads TEMPLATES:Templates PUBLICSHARE:Public DOCUMENTS:Documents MUSIC:Music PICTURES:Pictures VIDEOS:Videos"
  for kind in $kinds; do echo "XDG_${kind%:*}_DIR=\"\$HOME/${kind#*:}\""; done > "$XDG_CONFIG_HOME/user-dirs.dirs"
  echo "file://$HOME/Projects Projects" > "$XDG_CONFIG_HOME/gtk-3.0/bookmarks"
  echo hello > "$HOME/notes.txt"; echo '# readme' > "$HOME/README.md"; echo x > "$HOME/.dot"; echo deep > "$HOME/Projects/alpha/deep/notes-deep.txt"
  head -c 3500000 /dev/zero > "$HOME/big archive file with a rather long name.bin"
  magick -size 640x400 gradient:orange-purple "$HOME/sunset.png"; magick -size 300x500 gradient:green-blue "$HOME/tall.jpg"
  (cd "$HOME" && bsdtar -a -cf stuff.zip notes.txt README.md)
  printf '#!/bin/sh\necho "$1" >> %q/da-mo\n' "$dir" > "$dir/mo"; printf '#!/bin/sh\necho "hai $1" >> %q/da-mo-hai\n' "$dir" > "$dir/mo-hai"; chmod +x "$dir/mo" "$dir/mo-hai"
  printf '[Desktop Entry]\nType=Application\nName=Thu Mot\nExec=%s %%f\nMimeType=text/plain;\n' "$dir/mo" > "$XDG_DATA_HOME/applications/thu-mot.desktop"
  printf '[Desktop Entry]\nType=Application\nName=Thu Hai\nExec=%s %%f\nMimeType=text/plain;\n' "$dir/mo-hai" > "$XDG_DATA_HOME/applications/thu-hai.desktop"
  printf '[Default Applications]\ntext/plain=thu-mot.desktop\n' > "$XDG_CONFIG_HOME/mimeapps.list"
  printf 'prefer-no-csd\nhotkey-overlay { skip-at-startup; }\nanimations { off; }\n' > "$XDG_CONFIG_HOME/niri/config.kdl"
}

write_bus() {
  mkdir -p "$dir/dich-vu"
  local names=(ca.desrt.dconf org.gtk.vfs.Daemon org.gtk.vfs.Metadata)
  case $1 in khung | menu) names+=(org.gtk.vfs.UDisks2VolumeMonitor) ;; esac
  for name in "${names[@]}"; do ln -s "/usr/share/dbus-1/services/$name.service" "$dir/dich-vu/"; done
  cat > "$dir/bus.conf" << BUS
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><servicedir>$dir/dich-vu</servicedir>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
BUS
}

outside() {
  local mine= start=$SECONDS
  trap 'kill $mine 2> /dev/null; wait $mine 2> /dev/null; keep_results '"$1" EXIT
  trap 'exit 1' INT TERM
  dir=$nha/$1
  real=${XDG_CONFIG_HOME:-$HOME/.config}
  export HOME=$dir/home XDG_CONFIG_HOME=$dir/config XDG_DATA_HOME=$dir/data XDG_CACHE_HOME=$dir/cache XDG_STATE_HOME=$dir/state
  mkdir -p "$XDG_CONFIG_HOME" && cp -r "$real/dconf" "$XDG_CONFIG_HOME/dconf"
  fill_home; write_bus "$1"
  export XDG_RUNTIME_DIR=/run/user/$UID GVFS_DISABLE_FUSE=1 GTK_A11Y=none GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1 GTK_USE_PORTAL=0
  export XCURSOR_PATH=/usr/share/icons LIBGL_ALWAYS_SOFTWARE=1 GSK_RENDERER=cairo
  unset DISPLAY NIRI_SOCKET WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS DBUS_STARTER_ADDRESS
  nice -n 10 timeout 120 bwrap --ro-bind / / --dev-bind /dev /dev --proc /proc --tmpfs /tmp --tmpfs /run/media \
    --perms 0700 --tmpfs "$XDG_RUNTIME_DIR" --bind "$dir" "$dir" --chdir "$HOME" --unshare-pid --unshare-net --die-with-parent -- \
    dbus-run-session --config-file="$dir/bus.conf" -- "$repo/examples/thu-files.sh" ben-trong "$1" > "$dir/log" 2>&1 &
  mine=$!
  wait $mine
  echo $((SECONDS - start)) > "$dir/giay.txt"
}

keep_results() {
  mkdir -p "$root/$1"
  cp "$nha/$1"/{*.png,*.txt,*.log,log} "$root/$1/" 2> /dev/null
  rm -rf "${nha:?}/$1"
}

inside() {
  dir=$nha/$1; hong=0
  dbus-run-session --config-file="$dir/bus.conf" -- mutter --headless --wayland --no-x11 --wayland-display man --virtual-monitor 1400x900@60 > "$dir/mutter.log" 2>&1 &
  until_true 200 test -S "$XDG_RUNTIME_DIR/man"
  WAYLAND_DISPLAY=man niri -c "$XDG_CONFIG_HOME/niri/config.kdl" > "$dir/niri.log" 2>&1 &
  for _ in $(seq 200); do NIRI_SOCKET=$(ls "$XDG_RUNTIME_DIR"/niri.*.sock 2> /dev/null | head -1); [ -n "$NIRI_SOCKET" ] && break; sleep 0.05; done
  WAYLAND_DISPLAY=$(basename "$NIRI_SOCKET" | cut -d. -f2); export NIRI_SOCKET WAYLAND_DISPLAY
  "part_${1//-/_}" >> "$dir/ket-qua.txt" 2>> "$dir/loi.txt"
  grep -E 'CRITICAL|WARNING \*\*|panicked' "$dir/app.log" | grep -v 'org.gnome.Nautilus' | cut -c1-240 | sort | uniq -c | sort -rn | sed 's/^/NHẮC /' >> "$dir/ket-qua.txt"
  echo XONG >> "$dir/ket-qua.txt"
}

[ "$1" = ben-trong ] && { inside "$2"; exit; }

here() {
  for process in /proc/[0-9]*; do
    case $(readlink "$process/cwd") in "$repo"* | "$nha"*) ;; *) continue ;; esac
    grep -qz 'thu-files.sh$' "$process/cmdline" || echo "${process#/proc/} $(tr '\0' ' ' < "$process/cmdline")"
  done 2> /dev/null | sort
}

[ $# -gt 0 ] || set -- "${all[@]}"
before=$(here)
nice -n 15 cargo build -p niri-shell-files --bin niri-shell-files --example tay -j 3 2>&1 | tail -1
clean() { trap - EXIT; kill $(jobs -rp) 2> /dev/null; wait; rmdir "$nha" 2> /dev/null; }
trap clean EXIT
trap 'exit 1' INT TERM
mkdir -p "$root" "$nha"
for part in "$@"; do
  while [ "$(jobs -rp | wc -l)" -ge "${CUNG_LUC:-3}" ]; do sleep 0.1; done
  rm -rf "${root:?}/$part" "${nha:?}/$part"
  (outside "$part") &
done
wait
bad=0
for part in "$@"; do
  echo "[$part] $(cat "$root/$part/giay.txt") giây"; cat "$root/$part/ket-qua.txt"
  grep -q '^XONG' "$root/$part/ket-qua.txt" && ! grep -q '^HỎNG' "$root/$part/ket-qua.txt" || bad=1
done
after=$(here)
left=$(comm -13 <(echo "$before") <(echo "$after") | grep -E 'mutter|/niri|dbus|nautilus|examples/tay|bwrap')
[ -z "$left" ] && echo "ĐẠT  không sót tiến trình" || { echo "HỎNG còn sót tiến trình:"; echo "$left"; bad=1; }
exit $bad

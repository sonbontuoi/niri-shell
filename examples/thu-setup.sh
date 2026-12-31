#!/usr/bin/env bash
cd "$(dirname "$(realpath "$0")")/.." || exit 1
root=$PWD/target/thu-setup; rm -rf "$root"; mkdir -p "$root/bin"
bad=0
check() { [ "$2" = "$3" ] && echo "ĐẠT  $1" || { echo "HỎNG $1: được «$2», cần «$3»"; bad=1; }; }
cat > "$root/bin/pacman" <<'X'
#!/usr/bin/env bash
echo "pacman $*" >> "$NHAT_KY"
case $1 in
  -T) shift; for p in "$@"; do grep -qx "${p%%[<>=]*}" "$DA_CO" || echo "$p"; done; exit 0 ;;
  -Qq) shift; for p in "$@"; do grep -x "$p" "$DA_CO" || exit 1; done ;;
  -S) for p in "$@"; do case $p in -*) ;; *) echo "$p" >> "$DA_CO" ;; esac; done ;;
  -R*) for p in "$@"; do sed -i "/^$p\$/d" "$DA_CO"; done ;;
esac
X
cat > "$root/bin/makepkg" <<'X'
#!/usr/bin/env bash
echo "makepkg $(basename "$PWD") $*" >> "$NHAT_KY"
sed -n 's/^pkgname=//p' PKGBUILD >> "$DA_CO"
X
printf '#!/usr/bin/env bash\nexec "$@"\n' > "$root/bin/sudo"
printf '#!/usr/bin/env bash\nexec "%s/target/release/niri-shell" "$@"\n' "$PWD" > "$root/bin/niri-shell"
chmod +x "$root"/bin/*
home() { h=$root/$1; mkdir -p "$h/.config"; : > "$h/da-co"; : > "$h/nhat-ky"; cd_niri=$h/.config/niri; }
setup() { env -u NIRI_SOCKET -u XDG_CONFIG_HOME HOME="$h" DA_CO="$h/da-co" NHAT_KY="$h/nhat-ky" PATH="$root/bin:$PATH" bash setup.sh "$@" > "$h/noi" 2>&1; echo $?; }
valid() { HOME=$h XDG_CONFIG_HOME=$h/.config niri validate -c "$cd_niri/config.kdl" 2>&1 | grep -c 'config is valid'; }
sum() { (cd "$h/.config" && find . -type f ! -name '*.toml' -exec md5sum {} + | sort -k2 | md5sum | cut -c1-8); }

home moi
check "máy trắng: chạy xong" "$(setup --yes --typing vi)" 0
check "cấu hình niri dùng được" "$(valid)" 1
check "đủ phím của shell" "$(grep -c '"niri-shell"' "$cd_niri/config.kdl")" 25
check "có lưu lịch sử clipboard" "$(grep -c '^spawn-at-startup "wl-paste"' "$cd_niri/config.kdl")" 2
check "dựng niri rồi tới shell" "$(grep -o '^makepkg [a-z]*' "$h/nhat-ky" | tr '\n' ' ')" "makepkg niri makepkg arch "
check "cài bộ gõ tiếng Việt" "$(grep -cxE 'fcitx5|fcitx5-bamboo|fcitx5-gtk|fcitx5-qt' "$h/da-co")" 4
check "bộ gõ có sẵn trong danh sách" "$(grep -c '^Name=bamboo\|^DefaultIM=bamboo' "$h/.config/fcitx5/profile")" 2
check "niri đặt biến cho bộ gõ" "$(cat "$cd_niri"/*.kdl | grep -c 'XMODIFIERS "@im=fcitx"')" 1
before=$(sum); : > "$h/nhat-ky"
check "chạy lại vẫn xong" "$(setup --yes --typing vi)" 0
check "chạy lại không đổi gì" "$(sum) $(grep -c makepkg "$h/nhat-ky")" "$before 0"

home cu
mkdir -p "$cd_niri" "$h/.config/fcitx5"; echo 'giữ nguyên' > "$h/.config/fcitx5/profile"
printf 'binds {\n    Mod+T { spawn "kitty"; }\n    Mod+Q { close-window; }\n}\n' > "$cd_niri/config.kdl"; cp "$cd_niri/config.kdl" "$h/goc"
check "đang dùng niri: giữ cấu hình của mình" "$(setup --yes --config mine --typing vi)" 0
check "dùng được" "$(valid)" 1
check "phím riêng còn nguyên" "$(grep -c 'spawn "kitty"' "$cd_niri/config.kdl")" 1
check "phím shell nằm ở tệp riêng" "$(grep -c '"niri-shell"' "$cd_niri/niri-shell-keys.kdl")" 25
check "bản cũ được sao lưu" "$(cmp "$h/goc" "$cd_niri/config.kdl.before-niri-shell" && echo giống)" giống
check "không ghi đè bộ gõ đã chỉnh" "$(cat "$h/.config/fcitx5/profile")" "giữ nguyên"
check "gỡ ra" "$(setup --yes --remove)" 0
check "về đúng như trước" "$(cmp "$h/goc" "$cd_niri/config.kdl" && ls "$cd_niri")" config.kdl
check "gỡ gói shell, để lại niri" "$(grep -cx niri-shell "$h/da-co") $(grep -cx niri-minimize "$h/da-co")" "0 1"

home khac
mkdir -p "$cd_niri"; cp "$root/cu/goc" "$cd_niri/config.kdl"
check "thay bằng cấu hình mẫu, không cần bộ gõ" "$(setup --yes --config ours --typing none)" 0
check "không cài bộ gõ, có bản sao lưu" "$(grep -c fcitx "$h/da-co") $(cmp "$root/cu/goc" "$cd_niri/config.kdl.before-niri-shell" && echo giống)" "0 giống"
check "sai tùy chọn thì báo, không làm gì" "$(setup --typing xx) $(setup --la)" "2 2"
[ $bad = 0 ] && echo XONG
exit $bad

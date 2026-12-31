#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"

niri=${XDG_CONFIG_HOME:-$HOME/.config}/niri
own=${XDG_CONFIG_HOME:-$HOME/.config}/niri-shell
fcitx=${XDG_CONFIG_HOME:-$HOME/.config}/fcitx5
main=$niri/config.kdl
saved=$niri/config.kdl.before-niri-shell
keys=niri-shell-keys.kdl
typing_file=niri-shell-typing.kdl
extras=(alacritty ddcutil power-profiles-daemon xdg-desktop-portal-gnome xwayland-satellite)
yes='' config='' typing='' remove=''

usage() {
  cat << END
usage: ./setup.sh [options]

  --config ours|mine          use the niri config made for niri-shell, or keep yours and add to it
  --typing none|vi|zh|ja|ko   set up typing in Vietnamese, Chinese, Japanese or Korean
  --yes                       do not ask
  --remove                    put your niri config back and remove niri-shell
END
}

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
stop() { echo "setup: $*" >&2; exit "${2:-1}"; }

ask() {
  [ -n "$yes" ] && { echo "$2"; return; }
  local answer
  read -rp "$1 [$2] " answer < /dev/tty
  echo "${answer:-$2}"
}

while [ $# -gt 0 ]; do
  case $1 in
    --yes) yes=1 ;;
    --remove) remove=1 ;;
    --config) config=${2:-} && shift ;;
    --typing) typing=${2:-} && shift ;;
    -h | --help) usage && exit ;;
    *) usage >&2 && exit 2 ;;
  esac
  shift
done
case $config in '' | ours | mine) ;; *) usage >&2 && exit 2 ;; esac
case $typing in '' | none | vi | zh | ja | ko) ;; *) usage >&2 && exit 2 ;; esac

[ "$(id -u)" != 0 ] || stop 'run this as yourself, not as root'
command -v pacman > /dev/null || stop 'only Arch Linux and its relatives are supported for now'

take_out() {
  say 'Putting your niri config back'
  mkdir -p "$own"
  [ -f "$main" ] && cp "$main" "$own/config.kdl.removed"
  if [ -f "$saved" ]; then mv "$saved" "$main"; else rm -f "$main"; fi
  rm -f "$niri"/niri-shell.kdl "$niri"/niri-shell-mode.kdl "$niri/$keys" "$niri/$typing_file"
  pacman -Qq niri-shell > /dev/null 2>&1 && sudo pacman -Rns ${yes:+--noconfirm} niri-shell
  say 'Done. niri itself is still installed. The config you had until now is in '"$own/config.kdl.removed"
}

missing() { pacman -T "$@" || true; }

add_packages() {
  local list
  mapfile -t list < <(missing "$@")
  [ ${#list[@]} = 0 ] && return
  say "Installing: ${list[*]}"
  sudo pacman -S --needed ${yes:+--noconfirm} "${list[@]}"
}

build() {
  pacman -Qq "$1" > /dev/null 2>&1 && return
  say "Building $1. This takes a while."
  (cd "$2" && makepkg -si --needed ${yes:+--noconfirm})
}

include() {
  grep -qF "\"$1\"" "$main" || printf '\ninclude optional=true "%s"\n' "$1" >> "$main"
}

write_keys() {
  {
    echo 'binds {'
    grep -E '^ +[A-Za-z0-9+_]+ .*("niri-shell(-settings)?"|"cliphist"|close-window|focus-workspace [0-9])' setup/config.kdl
    printf '}\n\n'
    grep '^spawn-at-startup' setup/config.kdl
  } > "$niri/$keys"
}

set_config() {
  mkdir -p "$niri"
  if [ ! -f "$main" ]; then
    cp setup/config.kdl "$main"
  elif [ ! -f "$saved" ] && ! grep -q 'niri-shell' "$main"; then
    if [ -z "$config" ]; then
      echo 'You already have a niri config. It is saved first either way.'
      echo '  ours  use the config made for niri-shell'
      echo '  mine  keep yours, start niri-shell with it and add its shortcuts'
      config=$(ask 'Which one?' mine)
    fi
    cp "$main" "$saved"
    if [ "$config" = ours ]; then cp setup/config.kdl "$main"; else write_keys && include "$keys"; fi
  fi
}

set_typing() {
  local package name
  if [ -z "$typing" ]; then
    typing=$(ask 'Type in another language? none, vi (Vietnamese), zh (Chinese), ja (Japanese), ko (Korean)' none)
  fi
  case $typing in
    vi) package=fcitx5-bamboo name=bamboo ;;
    zh) package=fcitx5-chinese-addons name=pinyin ;;
    ja) package=fcitx5-mozc name=mozc ;;
    ko) package=fcitx5-hangul name=hangul ;;
    *) return 0 ;;
  esac
  add_packages fcitx5 fcitx5-gtk fcitx5-qt fcitx5-configtool "$package"
  if [ ! -f "$fcitx/profile" ]; then
    mkdir -p "$fcitx"
    printf '%s\n' '[Groups/0]' 'Name=Default' 'Default Layout=us' "DefaultIM=$name" '' \
      '[Groups/0/Items/0]' 'Name=keyboard-us' 'Layout=' '' \
      '[Groups/0/Items/1]' "Name=$name" 'Layout=' '' '[GroupOrder]' '0=Default' > "$fcitx/profile"
  fi
  printf 'environment {\n    XMODIFIERS "@im=fcitx"\n    QT_IM_MODULE "fcitx"\n}\n' > "$niri/$typing_file"
  include "$typing_file"
}

if [ -n "$remove" ]; then
  take_out
  exit
fi

build niri-minimize niri
build niri-shell arch
add_packages "${extras[@]}"
set_config
set_typing
niri-shell write-niri
niri validate -c "$main" > /dev/null 2>&1 || stop "niri does not accept $main, run: niri validate"

say 'Done. Log out and choose niri at the login screen.'
echo 'Super+I opens Settings, Super+D shows all apps, Super+T opens a terminal.'
[ "$typing" = none ] || [ -z "$typing" ] || echo 'Ctrl+Space switches between English and your language.'

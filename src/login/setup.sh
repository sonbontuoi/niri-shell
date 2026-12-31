set -eu
root=${ROOT:-}
etc=$root/etc/niri-shell
units=$root/etc/systemd/system

look() {
  for file in niri.kdl config.toml wallpaper; do
    [ -f "$1/$file" ] && [ ! -L "$1/$file" ] || { echo "The look to copy is incomplete" >&2; exit 3; }
  done
  niri validate --config "$1/niri.kdl" > /dev/null
  install -Dm644 "$1/niri.kdl" "$etc/niri.kdl"
  install -Dm644 "$1/config.toml" "$etc/niri-shell/config.toml"
  install -Dm644 "$1/wallpaper" "$etc/wallpaper"
}

write() {
  mkdir -p "$(dirname "$1")"
  cat > "$1"
}

on() {
  look "$1"
  command -v greetd > /dev/null || pacman -S --needed --noconfirm greetd
  install -Dm755 "$2" "$root/usr/local/lib/niri-shell/niri-shell"
  mkdir -p "$root/var/lib/niri-shell-login"
  chown greeter:greeter "$root/var/lib/niri-shell-login"
  settings=$root/etc/greetd/config.toml
  [ ! -e "$settings" ] || [ -e "$settings.before-niri-shell" ] || cp "$settings" "$settings.before-niri-shell"
  write "$settings" << 'END'
[terminal]
vt = 1

[default_session]
command = "niri --config /etc/niri-shell/niri.kdl"
user = "greeter"
END
  write "$root/etc/pam.d/greetd" << 'END'
#%PAM-1.0
auth       include   system-local-login
-auth      optional  pam_gnome_keyring.so
-auth      optional  pam_oo7.so
account    include   system-local-login
password   include   system-local-login
session    include   system-local-login
-session   optional  pam_gnome_keyring.so auto_start
-session   optional  pam_oo7.so auto_start
END
  write "$root/etc/pam.d/greetd-greeter" << 'END'
#%PAM-1.0
auth       required  pam_succeed_if.so quiet user = greeter
auth       optional  pam_permit.so
account    required  pam_succeed_if.so quiet user = greeter
account    optional  pam_permit.so
password   required  pam_deny.so
session    optional  pam_loginuid.so
session    optional  pam_keyinit.so force revoke
session    required  pam_env.so
session    required  pam_succeed_if.so quiet user = greeter
session    optional  pam_permit.so
-session   optional  pam_systemd.so
END
  now=$(basename "$(readlink "$units/display-manager.service" || echo gdm.service)")
  [ "$now" = greetd.service ] || echo "$now" | write "$etc/previous"
  write "$units/greetd.service.d/niri-shell.conf" << END
[Unit]
OnFailure=$(cat "$etc/previous")
StartLimitIntervalSec=180
StartLimitBurst=4

[Service]
RestartMode=direct
END
  systemctl daemon-reload
  systemctl enable --force greetd.service
}

off() {
  systemctl enable --force "$(cat "$etc/previous" 2> /dev/null || echo gdm.service)"
}

"$@"

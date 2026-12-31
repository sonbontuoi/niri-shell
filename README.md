# niri-shell

A light desktop shell for [niri](https://github.com/niri-wm/niri), written in Rust. It gives niri the parts of a full desktop: a dock, a top bar, quick settings, notifications, a lock screen, a settings app and a file manager, all with the same glass look and the same motion.

![Opening quick settings, the calendar, all apps and a window from the dock](assets/demo.webp)

[Tiếng Việt](README.vi.md)

## What you get

**Every day**
- A dock with your pinned apps. Hold the pointer over an icon to pick one of its windows, and click to bring back a minimized one.
- A top bar with workspaces, the clock, tray icons, the input language, network, sound and battery.
- Quick settings for Wi-Fi, Bluetooth, sound, brightness, dark style, night light and silent mode.
- Notifications and a calendar in one panel, with controls for the music that is playing.
- An app launcher that also does sums.
- Clipboard history, for text and images.

**Windows**
- Tile the windows of a workspace or set them free with one shortcut.
- Real minimize, from the keyboard or the window's own button.
- Screenshots and screen recording of an area, a window or a display.
- Join, mirror or switch displays with `Super+P`.

**Apps of its own**
- Settings: network, VPN, Bluetooth, displays, sound, power, keyboard and shortcuts, looks, default apps, users and more.
- Files: tabs, search, archives, trash and undo.
- A lock screen, a password prompt and an optional login screen.

It is small, too: the shell uses about 50 MB of memory and no processor time while nothing moves.

## A closer look

| | |
|---|---|
| ![Windows set free](assets/desktop.webp) Windows set free | ![Windows tiled](assets/tiled.webp) Windows tiled |
| ![Quick settings](assets/quick-settings.webp) Quick settings | ![Notifications and calendar](assets/calendar.webp) Notifications and calendar |
| ![App launcher](assets/apps.webp) App launcher | ![Window list on the dock](assets/windows.webp) Pick a window from the dock |
| ![Settings](assets/settings.webp) Settings | ![Lock screen](assets/lock.webp) Lock screen |

## Install

For Arch Linux and distributions based on it.

```sh
git clone https://github.com/sonbontuoi/niri-shell
cd niri-shell
./setup.sh
```

Then log out and choose **niri** at the login screen.

The script builds two packages, so the first run takes a while: niri 26.12 with a small patch, and niri-shell itself. It asks before it installs anything, and it also sets up:

- **Your niri config.** If you already have one, it is saved first, and you choose between ours and keeping yours with our shortcuts added.
- **Typing in your language.** Vietnamese, Chinese, Japanese or Korean through Fcitx 5. Switch with `Ctrl+Space`.
- **Clipboard history**, a terminal, screen sharing and support for X11 apps.

To go back to how things were:

```sh
./setup.sh --remove
```

## Shortcuts

| Keys | |
|---|---|
| `Super` | Overview of all workspaces |
| `Super+D` | All apps |
| `Super+T` | Terminal |
| `Super+1` … `Super+9` | Open or switch to an app on the dock |
| `Super+G` | Tile the windows or set them free |
| `Super+Q` / `Super+Shift+Q` | Minimize / bring back |
| `Super+M` | Maximize |
| `Alt+F4` | Close |
| `Super+V` | Clipboard history |
| `Super+Shift+S` | Screenshot or recording |
| `Super+P` | Displays |
| `Super+L` | Lock |
| `Super+I` | Settings |

All of them can be changed in Settings › Mouse & Keyboard.

## Good to know

- This is a young project, used every day on one desktop with two displays and an NVIDIA card. Laptops and other cards have had less testing.
- With an unpatched niri the shell still runs, but the minimize button of windows does nothing.
- The interface is in English and Vietnamese.

## License

[GPL-3.0-or-later](LICENSE), like niri.

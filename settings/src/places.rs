use crate::{
    about, bar, bluetooth, clock, displays, dock, keyboard, login, network, notices, openers, pointer, power, privacy,
    region, rows::renewing, shortcuts, sound, startup, store::Store, style, users, wallpaper, windows,
};
use niri_shell_tongue::word;
use std::rc::Rc;

pub struct Place {
    pub id: &'static str,
    pub title: &'static str,
    pub build: fn(&Rc<Store>) -> gtk::Widget,
    pub holds: &'static [&'static str],
}

pub struct Room {
    pub title: &'static str,
    pub icon: &'static str,
    pub places: &'static [Place],
}

pub fn all() -> impl Iterator<Item = (usize, &'static Place)> {
    ROOMS.iter().enumerate().flat_map(|(room, one)| one.places.iter().map(move |place| (room, place)))
}

pub fn at(id: &str) -> Option<usize> {
    all().position(|(_, place)| place.id == id)
}

const fn place(
    id: &'static str,
    title: &'static str,
    build: fn(&Rc<Store>) -> gtk::Widget,
    holds: &'static [&'static str],
) -> Place {
    Place { id, title, build, holds }
}

pub static ROOMS: [Room; 10] = [
    Room {
        title: word!("Network"),
        icon: "network-wireless-symbolic",
        places: &[place(
            "mang",
            word!("Network"),
            network::page,
            &[word!("Wi-Fi"), word!("Wired"), "VPN", word!("Hotspot"), word!("Share This Connection over Wi-Fi")],
        )],
    },
    Room {
        title: word!("Bluetooth"),
        icon: "bluetooth-symbolic",
        places: &[place("bluetooth", word!("Bluetooth"), bluetooth::page, &[word!("Paired"), word!("Nearby")])],
    },
    Room {
        title: word!("Displays"),
        icon: "video-display-symbolic",
        places: &[place(
            "man-hinh",
            word!("Displays"),
            displays::page,
            &[
                word!("Brightness"),
                word!("Arrangement"),
                word!("Main display"),
                word!("Resolution"),
                word!("Refresh rate"),
                word!("Scale"),
                word!("Variable refresh rate"),
                word!("Night Light"),
            ],
        )],
    },
    Room {
        title: word!("Sound"),
        icon: "audio-volume-high-symbolic",
        places: &[place(
            "am-thanh",
            word!("Sound"),
            sound::page,
            &[word!("Output"), word!("Input"), word!("Notification sound"), word!("Volume change sound")],
        )],
    },
    Room {
        title: word!("Power"),
        icon: "battery-full-charged-symbolic",
        places: &[place(
            "nguon",
            word!("Power"),
            power::page,
            &[
                word!("Battery"),
                word!("Stop charging at"),
                word!("Power Mode"),
                word!("Turn off the screens after"),
                word!("Lock after"),
                word!("Lock before suspending"),
                word!("Suspend on battery after"),
                word!("Suspend when plugged in after"),
                word!("Power button"),
                word!("Closing the lid"),
            ],
        )],
    },
    Room {
        title: word!("Mouse & Keyboard"),
        icon: "input-keyboard-symbolic",
        places: &[
            place(
                "chuot",
                word!("Mouse & Touchpad"),
                |store| renewing(store, pointer::page),
                &[
                    word!("Left-handed"),
                    word!("Natural scrolling"),
                    word!("Acceleration"),
                    word!("Pointer speed"),
                    word!("Touchpad"),
                    word!("Gestures"),
                ],
            ),
            place(
                "ban-phim",
                word!("Keyboard"),
                |store| renewing(store, keyboard::page),
                &[word!("Wait before repeating"), word!("Repeat speed"), word!("Num Lock"), word!("Key Backlight")],
            ),
            place("phim-tat", word!("Shortcuts"), shortcuts::page, &[word!("Reset All Shortcuts…")]),
        ],
    },
    Room {
        title: word!("Appearance"),
        icon: "applications-graphics-symbolic",
        places: &[
            place(
                "kieu",
                word!("Style"),
                |store| renewing(store, style::page),
                &[
                    word!("Light"),
                    word!("Dark"),
                    word!("Icons"),
                    word!("Pointer"),
                    word!("Size"),
                    word!("Text size"),
                    word!("Animations"),
                ],
            ),
            place("hinh-nen", word!("Wallpaper"), wallpaper::page, &[word!("Pictures")]),
            place(
                "thanh-tren",
                word!("Top Bar"),
                |store| renewing(store, bar::page),
                &[
                    word!("Show the top bar"),
                    word!("Only on the main display"),
                    word!("Input language button"),
                    word!("Background apps"),
                    word!("Shape"),
                    word!("Height"),
                    word!("Corner radius"),
                    word!("Gap above"),
                    word!("Gap at the sides"),
                    word!("Text size"),
                    word!("Opacity"),
                    word!("Blur what is behind"),
                    word!("Blur strength"),
                    word!("AI Accounts"),
                ],
            ),
            place(
                "dock",
                word!("Dock"),
                |store| renewing(store, dock::page),
                &[
                    word!("Icon size"),
                    word!("Corner radius"),
                    word!("Text size"),
                    word!("Font"),
                    word!("Opacity"),
                    word!("Blur what is behind"),
                    word!("Only on the main display"),
                    word!("Hide automatically"),
                    word!("Show Apps button"),
                    word!("Show app names"),
                ],
            ),
            place(
                "cua-so",
                word!("Multitasking"),
                |store| renewing(store, windows::page),
                &[
                    word!("Hot Corners"),
                    word!("Floating"),
                    word!("Between windows"),
                    word!("To the screen edge"),
                    word!("Corner radius"),
                    word!("Tilt windows as they open and close"),
                    word!("Outline the selected window"),
                ],
            ),
        ],
    },
    Room {
        title: word!("Apps"),
        icon: "view-app-grid-symbolic",
        places: &[
            place(
                "thong-bao",
                word!("Notifications"),
                |store| renewing(store, notices::page),
                &[word!("Do Not Disturb"), word!("Allow Notifications From")],
            ),
            place(
                "ung-dung",
                word!("Default Apps"),
                openers::page,
                &[
                    word!("Web"),
                    word!("Mail"),
                    word!("Calendar"),
                    word!("Files"),
                    word!("Text"),
                    "PDF",
                    word!("Photos"),
                    word!("Music"),
                    word!("Video"),
                ],
            ),
            place("tu-chay", word!("Startup Apps"), startup::page, &[word!("Your Apps"), word!("System")]),
        ],
    },
    Room {
        title: word!("Accounts"),
        icon: "system-users-symbolic",
        places: &[
            place(
                "nguoi-dung",
                word!("Users"),
                users::page,
                &[
                    word!("Name"),
                    word!("Password"),
                    word!("Log in automatically"),
                    word!("Administrator"),
                    word!("Other People"),
                ],
            ),
            place(
                "dang-nhap",
                word!("Login Screen"),
                login::page,
                &[word!("Use This Login Screen"), word!("Picture"), word!("Wallpaper, Displays and Clock")],
            ),
            place(
                "rieng-tu",
                word!("Privacy"),
                privacy::page,
                &[
                    word!("Remember recent files"),
                    word!("Trash"),
                    word!("Delete old items by itself"),
                    word!("Screen Recording"),
                    word!("Camera and Microphone"),
                ],
            ),
        ],
    },
    Room {
        title: word!("System"),
        icon: "preferences-system-symbolic",
        places: &[
            place("may", word!("About"), about::page, &[word!("Device"), word!("System")]),
            place(
                "vung",
                word!("Region & Language"),
                region::page,
                &[word!("Language"), word!("Formats"), word!("This Desktop")],
            ),
            place(
                "ngay-gio",
                word!("Date & Time"),
                clock::page,
                &[
                    word!("Set the time automatically"),
                    word!("Time zone"),
                    word!("Clock"),
                    word!("World Clock"),
                    word!("Add a place"),
                ],
            ),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: &str = "mang bluetooth am-thanh man-hinh nguon chuot ban-phim phim-tat kieu hinh-nen thanh-tren dock cua-so thong-bao rieng-tu nguoi-dung dang-nhap ung-dung tu-chay vung ngay-gio may";

    #[test]
    fn every_page_has_exactly_one_place() {
        let mut ids: Vec<&str> = all().map(|(_, place)| place.id).collect();
        let mut known: Vec<&str> = KNOWN.split(' ').collect();
        ids.sort_unstable();
        known.sort_unstable();
        assert_eq!(ids, known);
        assert!(ids.iter().all(|id| all().nth(at(id).unwrap()).unwrap().1.id == *id));
        assert_eq!(at("khong-co"), None);
    }

    #[test]
    fn the_first_place_is_the_network() {
        assert_eq!(all().next().unwrap().1.id, "mang");
    }
}

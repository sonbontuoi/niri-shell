use smithay_client_toolkit::reexports::{
    client::{
        Connection, Dispatch, Proxy, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::{
            wl_keyboard::KeymapFormat,
            wl_pointer::{Axis, ButtonState},
            wl_registry::WlRegistry,
            wl_seat::WlSeat,
        },
    },
    protocols_misc::zwp_virtual_keyboard_v1::client::{
        zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
    },
    protocols_wlr::virtual_pointer::v1::client::{
        zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
    },
};
use std::{fs::File, io::Write, os::fd::AsFd, process::Command, thread::sleep, time::Duration};

struct Nothing;

macro_rules! ignore {
    ($($type:ty => $data:ty),*) => {$(
        impl Dispatch<$type, $data> for Nothing {
            fn event(_: &mut Self, _: &$type, _: <$type as Proxy>::Event, _: &$data, _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
ignore!(
    WlRegistry => GlobalListContents, WlSeat => (),
    ZwlrVirtualPointerManagerV1 => (), ZwlrVirtualPointerV1 => (),
    ZwpVirtualKeyboardManagerV1 => (), ZwpVirtualKeyboardV1 => ()
);

const HOLDS: [(&str, u32); 4] = [("shift", 1), ("ctrl", 4), ("alt", 8), ("super", 64)];

fn symbols(step: &str) -> Vec<String> {
    match step.split_once(':') {
        Some(("type", text)) => text.chars().map(|c| format!("U{:04X}", c as u32)).collect(),
        Some(("key", keys)) => keys.rsplit('+').take(1).map(str::to_owned).collect(),
        _ => vec![],
    }
}

fn levels(name: &str) -> String {
    match name.as_bytes() {
        [letter] if letter.is_ascii_lowercase() => format!("{name}, {}", name.to_uppercase()),
        _ => name.to_owned(),
    }
}

fn keymap(names: &[String]) -> String {
    let codes: String = (0..names.len()).map(|n| format!("<K{n}> = {};\n", n + 9)).collect();
    let keys: String =
        names.iter().enumerate().map(|(n, name)| format!("key <K{n}> {{[ {} ]}};\n", levels(name))).collect();
    format!(
        "xkb_keymap {{\nxkb_keycodes \"tay\" {{\nminimum = 8;\nmaximum = {};\n{codes}}};\n\
         xkb_types \"tay\" {{ include \"complete\" }};\nxkb_compatibility \"tay\" {{ include \"complete\" }};\n\
         xkb_symbols \"tay\" {{\n{keys}}};\n}};\n\0",
        names.len() + 9
    )
}

fn main() {
    let steps: Vec<String> = std::env::args().skip(1).collect();
    let mut names: Vec<String> = steps.iter().flat_map(|step| symbols(step)).collect();
    names.sort();
    names.dedup();

    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<Nothing>(&connection).unwrap();
    let qh = queue.handle();
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).unwrap();
    let mouse = globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(&qh, 1..=1, ()).unwrap();
    let mouse = mouse.create_virtual_pointer(None, &qh, ());
    let typing = !names.is_empty() || steps.iter().any(|step| step.starts_with("hold"));
    let board = typing.then(|| {
        let board = globals.bind::<ZwpVirtualKeyboardManagerV1, _, _>(&qh, 1..=1, ()).unwrap();
        let board = board.create_virtual_keyboard(&seat, &qh, ());
        let path = std::env::temp_dir().join(format!("tay-{}", std::process::id()));
        let map = keymap(&names);
        File::create(&path).unwrap().write_all(map.as_bytes()).unwrap();
        board.keymap(KeymapFormat::XkbV1 as u32, File::open(&path).unwrap().as_fd(), map.len() as u32);
        queue.roundtrip(&mut Nothing).unwrap();
        std::fs::remove_file(path).unwrap();
        sleep(Duration::from_millis(60));
        board
    });

    let mut time = 0;
    for step in &steps {
        time += 10;
        let (what, value) = step.split_once(':').unwrap();
        let numbers = || value.split(',').map(|n| n.parse::<u32>().unwrap()).collect::<Vec<_>>();
        match what {
            "to" => {
                let n = numbers();
                mouse.motion_absolute(time, n[0], n[1], n[2], n[3]);
            }
            "down" => mouse.button(time, numbers()[0], ButtonState::Pressed),
            "up" => mouse.button(time, numbers()[0], ButtonState::Released),
            "scroll" => mouse.axis(time, Axis::VerticalScroll, value.parse().unwrap()),
            "wait" => sleep(Duration::from_millis(numbers()[0].into())),
            "run" => drop(Command::new("sh").args(["-c", value]).status()),
            "hold" | "key" | "type" => {
                let board = board.as_ref().unwrap();
                let held = value.split('+').filter_map(|key| HOLDS.iter().find(|(name, _)| *name == key));
                let held = if what == "type" { 0 } else { held.map(|(_, bit)| bit).sum() };
                board.modifiers(held, 0, 0, 0);
                for name in symbols(step) {
                    let code = names.iter().position(|known| *known == name).unwrap() as u32 + 1;
                    for state in [1, 0] {
                        board.key(time, code, state);
                        queue.roundtrip(&mut Nothing).unwrap();
                        sleep(Duration::from_millis(12));
                    }
                }
                if what != "hold" {
                    board.modifiers(0, 0, 0, 0);
                }
            }
            _ => panic!("{what}?"),
        }
        mouse.frame();
        queue.roundtrip(&mut Nothing).unwrap();
    }
}

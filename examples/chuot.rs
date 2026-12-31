use smithay_client_toolkit::reexports::{
    client::{
        Connection, Dispatch, Proxy, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::{
            wl_pointer::{Axis, ButtonState},
            wl_registry::WlRegistry,
        },
    },
    protocols_wlr::virtual_pointer::v1::client::{
        zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
    },
};
use std::{thread::sleep, time::Duration};

struct Nothing;

macro_rules! ignore {
    ($($type:ty => $data:ty),*) => {$(
        impl Dispatch<$type, $data> for Nothing {
            fn event(_: &mut Self, _: &$type, _: <$type as Proxy>::Event, _: &$data, _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
ignore!(WlRegistry => GlobalListContents, ZwlrVirtualPointerManagerV1 => (), ZwlrVirtualPointerV1 => ());

fn main() {
    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<Nothing>(&connection).unwrap();
    let qh = queue.handle();
    let manager: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=1, ()).unwrap();
    let mouse = manager.create_virtual_pointer(None, &qh, ());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numbers = |s: &str| s.split(',').map(|n| n.parse::<u32>().unwrap()).collect::<Vec<_>>();
    let mut time = 0;
    for step in &args {
        time += 10;
        let (what, value) = step.split_once(':').unwrap();
        let n = if matches!(what, "run" | "scroll") { vec![] } else { numbers(value) };
        match what {
            "to" => mouse.motion_absolute(time, n[0], n[1], n[2], n[3]),
            "down" => mouse.button(time, n[0], ButtonState::Pressed),
            "up" => mouse.button(time, n[0], ButtonState::Released),
            "scroll" => mouse.axis(time, Axis::VerticalScroll, value.parse().unwrap()),
            "wait" => sleep(Duration::from_millis(n[0].into())),
            "run" => drop(std::process::Command::new("sh").args(["-c", value]).status()),
            _ => panic!("{what}?"),
        }
        mouse.frame();
        queue.roundtrip(&mut Nothing).unwrap();
    }
}

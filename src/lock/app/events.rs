use super::*;
use crate::lock::secret::wipe;
use smithay_client_toolkit::{
    compositor::CompositorHandler,
    delegate_dispatch2, delegate_registry,
    output::OutputHandler,
    reexports::client::protocol::{wl_output, wl_pointer::WlPointer, wl_seat::WlSeat},
    registry::ProvidesRegistryState,
    registry_handlers,
    seat::{
        Capability, SeatHandler,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, RawModifiers},
        pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec},
    },
    session_lock::{SessionLockHandler, SessionLockSurfaceConfigure},
    shell::wlr_layer::{LayerShellHandler, LayerSurfaceConfigure},
    shm::ShmHandler,
};
use std::io::Write;

impl SessionLockHandler for App {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        let _ = std::io::stdout().write_all(b"\n");
    }

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.denied = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: SessionLockSurface,
        config: SessionLockSurfaceConfigure,
        _: u32,
    ) {
        self.configure(surface.wl_surface(), config.new_size);
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.remove(layer.wl_surface());
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        config: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.configure(layer.wl_surface(), config.new_size);
    }
}

impl App {
    fn activate(&mut self, surface: &WlSurface) {
        if self.active.as_ref() != Some(surface) {
            self.active = Some(surface.clone());
            self.pressed = None;
            self.hide_text();
            self.hover(None);
        }
    }

    fn hide_text(&mut self) {
        self.form.hide();
        self.dirty = true;
    }

    fn remove(&mut self, surface: &WlSurface) {
        self.screens.retain(|s| s.surface.wl() != surface);
        if self.focus.as_ref() == Some(surface) {
            self.focus = None;
        }
        if self.active.as_ref() == Some(surface) {
            self.active = None;
            self.hide_text();
            if let Some(next) = self.focus.clone().or_else(|| self.screens.first().map(|s| s.surface.wl().clone())) {
                self.activate(&next);
            }
        }
        if self.screens.is_empty() && self.art.prompt.is_some() {
            self.form.cancel();
        }
    }

    fn hover(&mut self, button: Option<Button>) {
        for (index, spring) in self.form.hover.iter_mut().enumerate() {
            let target = f32::from(button.map(|b| b as usize) == Some(index));
            self.dirty |= target != spring.target();
            spring.to(target);
        }
    }

    fn click(&mut self, button: Button) {
        if self.form.swing.is_closing() {
            return;
        }
        match button {
            Button::Eye if !self.form.busy() => self.form.reveal = !self.form.reveal,
            Button::Submit => self.form.submit(),
            Button::Cancel => self.form.cancel(),
            _ if button.asks_twice() && self.corner.confirm(button) => self.power(match button {
                Button::Restart => "reboot",
                Button::PowerOff => "poweroff",
                _ => "suspend",
            }),
            Button::Session if !self.form.busy() => self.art.door.next_session(),
            Button::Before => self.turn(-1),
            Button::After => self.turn(1),
            _ => {}
        }
        self.dirty = true;
    }

    fn power(&mut self, order: &'static str) {
        if self.form.busy() || matches!(&self.mode, Mode::Lock(lock) if !lock.is_locked()) {
            return;
        }
        self.form.erase();
        let _ = std::thread::Builder::new().spawn(move || {
            if let Err(error) = crate::system::tell(&crate::system::words(&["systemctl", order])) {
                eprintln!("systemctl {order}: {error}");
            }
        });
    }

    fn turn(&mut self, by: isize) {
        if !self.form.busy() && self.art.door.many_people() {
            self.form.erase();
            self.art.door.turn(by);
        }
    }

    fn key(&mut self, mut event: KeyEvent) {
        if let Some(surface) = self.focus.clone() {
            self.activate(&surface);
        }
        self.corner.calm();
        if !self.form.swing.is_closing() {
            match event.keysym {
                Keysym::Escape if self.art.prompt.is_some() => self.form.cancel(),
                Keysym::Escape => self.form.erase(),
                Keysym::Return | Keysym::KP_Enter => self.form.submit(),
                Keysym::Up => self.turn(-1),
                Keysym::Down => self.turn(1),
                Keysym::BackSpace => {
                    self.form.secret.pop();
                    self.form.caret.touch();
                }
                Keysym::u if self.modifiers.ctrl => self.form.erase(),
                _ if !self.modifiers.ctrl && !self.modifiers.logo && !self.modifiers.alt => {
                    if let Some(text) = event.utf8.as_deref().filter(|s| !s.is_empty()) {
                        self.form.type_text(text);
                    }
                }
                _ => {}
            }
        }
        if let Some(text) = &mut event.utf8 {
            wipe(unsafe { text.as_bytes_mut() });
        }
        self.dirty = true;
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, factor: i32) {
        if let Some(screen) = self.screens.iter_mut().find(|s| s.surface.wl() == surface) {
            screen.scale = factor.max(1) as f32;
            screen.fresh = true;
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.add(output);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        if let Some(screen) = self.screens.iter_mut().find(|s| s.output == output)
            && let Some(info) = self.outputs.info(&output)
        {
            screen.scale = info.scale_factor.max(1) as f32;
            screen.fresh = true;
        }
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        if let Some(screen) = self.screens.iter().find(|s| s.output == output) {
            self.remove(&screen.surface.wl().clone());
        }
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat, capability: Capability) {
        match capability {
            Capability::Pointer if self.pointer.is_none() => {
                self.pointer = self
                    .seats
                    .get_pointer_with_theme::<_, ()>(
                        qh,
                        &seat,
                        self.shm.wl_shm(),
                        self.compositor.create_surface(qh),
                        ThemeSpec::System,
                    )
                    .ok();
            }
            Capability::Keyboard if self.keyboard.is_none() => {
                self.keyboard = self.seats.get_keyboard(qh, &seat, None).ok();
            }
            _ => {}
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, capability: Capability) {
        match capability {
            Capability::Pointer => self.pointer = None,
            Capability::Keyboard => {
                if let Some(keyboard) = self.keyboard.take() {
                    keyboard.release();
                }
                self.focus = None;
                self.hide_text();
            }
            _ => {}
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.focus = Some(surface.clone());
        self.form.caret.touch();
        self.dirty = true;
        self.activate(surface);
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: &WlSurface, _: u32) {
        self.focus = None;
        self.hide_text();
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, key: KeyEvent) {
        self.key(key);
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, key: KeyEvent) {
        self.key(key);
    }
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.modifiers = modifiers;
        self.form.caps.to(f32::from(modifiers.caps_lock));
        self.dirty = true;
    }
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, conn: &Connection, _: &QueueHandle<Self>, _: &WlPointer, events: &[PointerEvent]) {
        for event in events {
            let Some(screen) = self.screens.iter().find(|s| s.surface.wl() == &event.surface) else { continue };
            let (x, y) = event.position;
            let hit = screen.layout.and_then(|l| {
                let (x, y, fit) = (x as f32, y as f32, l.corner.w / AREA.0);
                l.hit(x, y, !self.form.secret.text().is_empty())
                    .or_else(|| self.corner.hit((x - l.corner.x) / fit, (y - l.corner.y) / fit))
            });
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    self.activate(&event.surface);
                    self.hover(hit);
                    if let Some(pointer) = &self.pointer {
                        let _ = pointer
                            .set_cursor(conn, if hit.is_some() { CursorIcon::Pointer } else { CursorIcon::Default });
                    }
                }
                PointerEventKind::Leave { .. } => {
                    self.pressed = None;
                    self.hover(None);
                }
                PointerEventKind::Press { button: 0x110, .. } => {
                    self.activate(&event.surface);
                    self.pressed = hit;
                    if !hit.is_some_and(Button::asks_twice) {
                        self.corner.calm();
                        self.dirty = true;
                    }
                }
                PointerEventKind::Release { button: 0x110, .. } => {
                    if let Some(button) = self.pressed.take().filter(|b| Some(*b) == hit) {
                        self.click(button);
                    }
                }
                _ => {}
            }
        }
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_registry!(App);
delegate_dispatch2!(App);

use super::{
    Shell,
    docks::{LEFT, MIDDLE, RIGHT},
    panels::Moment,
};
use smithay_client_toolkit::{
    compositor::CompositorHandler,
    delegate_dispatch2, delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    reexports::{
        client::{
            Connection, QueueHandle,
            protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface::WlSurface},
        },
        protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    },
    shm::{Shm, ShmHandler},
};

pub(super) struct ScaleOf(pub WlSurface);

impl Dispatch2<WpFractionalScaleV1, Shell> for ScaleOf {
    fn event(
        &self,
        shell: &mut Shell,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<Shell>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            shell.rescaled(&self.0, scale as f32 / 120.0);
        }
    }
}

impl CompositorHandler for Shell {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: i32) {}

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        if let Some(index) = self.dock_of(surface) {
            self.docks[index].waiting_frame = false;
            self.draw(index);
        } else {
            self.panel_moment(surface, Moment::Framed);
        }
    }

    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}

    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Shell {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add_output(output);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add_output(output);
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if let Some(index) = self.docks.iter().position(|d| d.output == output) {
            let name = self.docks[index].name.clone();
            self.bars.retain(|panel| panel.output != name);
            self.flaps.retain(|panel| panel.output != name);
            self.shelf.panel.take_if(|panel| panel.output == name);
            self.clips.panel.take_if(|panel| panel.output == name);
            self.remove_dock(index);
        }
        self.backdrops.retain(|b| b.output != output);
        self.edges.retain(|e| e.output != output);
        self.fill_backdrops();
        self.rehost();
        self.displays_changed();
    }
}

impl LayerShellHandler for Shell {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if let Some(index) = self.dock_of(layer.wl_surface()) {
            self.remove_dock(index);
        } else {
            self.panel_moment(layer.wl_surface(), Moment::Closed);
        }
        self.backdrops.retain(|b| b.layer.wl_surface() != layer.wl_surface());
        self.edges.retain(|e| e.layer.wl_surface() != layer.wl_surface());
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let (width, height) = configure.new_size;
        let surface = layer.wl_surface();
        if let Some(index) = self.dock_of(surface) {
            self.dock_resized(index, width);
        } else if let Some(backdrop) = self.backdrops.iter_mut().find(|b| b.layer.wl_surface() == surface) {
            backdrop.logical = (width, height);
            self.fill_backdrops();
        } else if !self.panel_moment(surface, Moment::Configured(width)) {
            self.fill_blank(surface, width, height);
        }
    }
}

impl SeatHandler for Shell {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, what: Capability) {
        match what {
            Capability::Pointer if self.pointer.is_none() => {
                let surface = self.compositor.create_surface(qh);
                self.pointer = self
                    .seats
                    .get_pointer_with_theme::<_, ()>(qh, &seat, self.shm.wl_shm(), surface, ThemeSpec::System)
                    .ok();
            }
            Capability::Keyboard if self.keyboard.is_none() => {
                let again = Box::new(|shell: &mut Shell, _: &wl_keyboard::WlKeyboard, event| {
                    let _ = shell.launcher_key(&event) || shell.clips_key(&event);
                });
                self.keyboard = self.seats.get_keyboard_with_repeat(qh, &seat, None, self.handle.clone(), again).ok();
            }
            _ => {}
        }
        self.follow_idle();
    }

    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, what: Capability) {
        match what {
            Capability::Pointer => self.pointer = None,
            Capability::Keyboard => {
                if let Some(keyboard) = self.keyboard.take() {
                    keyboard.release();
                }
            }
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Shell {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            let (x, y) = (event.position.0 as f32, event.position.1 as f32);
            if matches!(event.kind, PointerEventKind::Enter { .. })
                && let Some(pointer) = &self.pointer
            {
                let _ = pointer.set_cursor(&self.connection, CursorIcon::Default);
            }
            if self.picker.as_ref().is_some_and(|panel| panel.is(&event.surface)) {
                match event.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        self.picker_pointed(Some((x, y)))
                    }
                    PointerEventKind::Leave { .. } => self.picker_pointed(None),
                    PointerEventKind::Release { button: LEFT, .. } => self.picker_clicked(x, y),
                    _ => {}
                }
                continue;
            }
            if self.is_launcher(&event.surface) {
                match event.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => self.launcher_pointed(x, y),
                    PointerEventKind::Release { button: LEFT, .. } => self.launcher_clicked(x, y),
                    PointerEventKind::Axis { vertical, .. } => self.launcher_scrolled(vertical.absolute),
                    _ => {}
                }
                continue;
            }
            if self.is_clips(&event.surface) {
                match event.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        self.clips_pointed(Some((x, y)))
                    }
                    PointerEventKind::Leave { .. } => self.clips_pointed(None),
                    PointerEventKind::Release { button: LEFT, .. } => self.clips_clicked(x, y),
                    PointerEventKind::Axis { vertical, .. } => self.clips_scrolled(vertical.absolute),
                    _ => {}
                }
                continue;
            }
            if let Some(index) = self.peeks.of(&event.surface) {
                match event.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        self.peek_pointed(index, Some((x, y)))
                    }
                    PointerEventKind::Leave { .. } => self.peek_pointed(index, None),
                    PointerEventKind::Release { button: LEFT, .. } => self.peek_clicked(index, x, y),
                    _ => {}
                }
                continue;
            }
            if let Some(index) = self.bubble_of(&event.surface) {
                match event.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        self.bubble_pointed(index, Some((x, y)))
                    }
                    PointerEventKind::Leave { .. } => self.bubble_pointed(index, None),
                    PointerEventKind::Release { button: LEFT, .. } => self.bubble_clicked(index, x, y),
                    _ => {}
                }
                continue;
            }
            if let Some(index) = self.flap_of(&event.surface) {
                match event.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        self.flap_pointed(index, Some((x, y)))
                    }
                    PointerEventKind::Leave { .. } => self.flap_pointed(index, None),
                    PointerEventKind::Press { button: LEFT, .. } => self.flap_pressed(index, x, y),
                    PointerEventKind::Release { button: LEFT, .. } => self.flap_clicked(index, x, y),
                    PointerEventKind::Axis { vertical, .. } => self.flap_scrolled(index, (x, y), vertical.absolute),
                    _ => {}
                }
                continue;
            }
            if matches!(event.kind, PointerEventKind::Press { .. }) {
                self.close_picker();
                self.close_clips();
                if !self.is_apps_button(&event.surface, x, y) {
                    self.close_launcher();
                }
                if self.bar_of(&event.surface).is_none() {
                    self.close_flaps();
                }
            }
            if let Some(index) = self.bar_of(&event.surface) {
                match event.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        self.bar_pointed(index, Some((x, y)))
                    }
                    PointerEventKind::Leave { .. } => self.bar_pointed(index, None),
                    PointerEventKind::Press { button: LEFT, .. } => {
                        self.close_menus();
                        self.bar_pressed(index, x, y);
                    }
                    PointerEventKind::Release { button: LEFT, .. } => self.bar_released(index, x, y),
                    PointerEventKind::Release { button: RIGHT, .. } => self.guest_asked(index, x, y),
                    PointerEventKind::Release { button: MIDDLE, .. } => self.guest_poked(index, x, y),
                    PointerEventKind::Axis { vertical, .. } => self.bar_scrolled(index, (x, y), vertical.absolute),
                    _ => {}
                }
                continue;
            }
            let Some(index) = self.dock_of(&event.surface) else {
                if matches!(event.kind, PointerEventKind::Press { .. }) {
                    self.close_menus();
                }
                continue;
            };
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => self.pointer_moved(index, x, y),
                PointerEventKind::Leave { .. } => self.pointer_left(index),
                PointerEventKind::Press { button, .. } => self.pressed(index, button, x, y),
                PointerEventKind::Release { button: LEFT, .. } => self.released(index, x, y),
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for Shell {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &WlSurface, _: u32) {}

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if self.launcher_key(&event) || self.clips_key(&event) {
            return;
        }
        if event.keysym == Keysym::Escape {
            self.close_menus();
            self.close_flaps();
        }
        self.picker_key(event.keysym);
    }

    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}

    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.ctrl = modifiers.ctrl;
        self.super_changed(modifiers.logo);
    }
}

impl ShmHandler for Shell {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Shell {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(Shell);
delegate_dispatch2!(Shell);

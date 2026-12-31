use super::{Bar, GUEST_GAP, ICON};
use crate::{
    anim::{Fade, Spring, clear},
    render::{self, ACCENT, WHITE, rgba},
    tray::Guest,
    view::Rect,
};
use std::sync::Arc;
use tiny_skia::{Pixmap, PixmapMut};

const ROOM: f32 = 5.0;
const DOT: f32 = 6.0;

#[derive(Debug)]
pub(super) struct Seat {
    pub guest: Guest,
    look: Fade<Option<Arc<Pixmap>>>,
    pub presence: Spring,
    press: Spring,
    calls: Spring,
}

impl Seat {
    fn new(guest: Guest) -> Self {
        let mut presence = super::quick(0.0);
        presence.to(1.0);
        let look = Fade::new(guest.look.clone());
        Self { guest, look, presence, press: Spring::new(0.0, 30.0), calls: super::quick(0.0) }
    }

    fn follow(&mut self, guest: &Guest) {
        self.presence.to(1.0);
        self.calls.to(f32::from(guest.calls));
        self.look.set(guest.look.clone());
        self.guest = guest.clone();
    }

    fn share(&self) -> f32 {
        self.presence.value.clamp(0.0, 1.0)
    }

    pub fn springs(&mut self) -> [&mut Spring; 3] {
        [&mut self.presence, &mut self.press, &mut self.calls]
    }

    pub fn step(&mut self, dt: f32, motion: bool) -> bool {
        self.look.step(dt, motion)
    }

    pub fn is_gone(&self) -> bool {
        self.presence.target() == 0.0 && self.presence.value == 0.0
    }
}

impl Bar {
    pub fn set_guests(&mut self, guests: &[&Guest]) {
        for seat in &mut self.seats {
            if guests.iter().all(|guest| guest.key != seat.guest.key) {
                seat.presence.to(0.0);
            }
        }
        for guest in guests {
            match self.seats.iter_mut().find(|seat| seat.guest.key == guest.key) {
                Some(seat) => seat.follow(guest),
                None => {
                    let mut seat = Seat::new((*guest).clone());
                    seat.follow(guest);
                    self.seats.push(seat);
                }
            }
        }
        self.tray.to(f32::from(!guests.is_empty()));
        self.awake = true;
    }

    pub(super) fn tray_width(&self) -> f32 {
        let taken: f32 = self.seats.iter().map(|seat| (ICON + GUEST_GAP) * seat.share()).sum();
        (taken - GUEST_GAP).max(0.0)
    }

    pub(super) fn seat_places(&self) -> Vec<Rect> {
        let Some(place) = self.place(super::Piece::Tray) else { return Vec::new() };
        let mut x = place.x + super::PAD;
        let mut places = Vec::new();
        for seat in &self.seats {
            let share = seat.share();
            places.push(Rect { x, y: place.y + (place.h - ICON) / 2.0, w: ICON * share, h: ICON });
            x += (ICON + GUEST_GAP) * share;
        }
        places
    }

    pub(super) fn seat_at(&self, x: f32) -> Option<usize> {
        let far = |at: &Rect| (at.x + at.w / 2.0 - x).abs();
        let seats = self.seat_places().into_iter().enumerate().filter(|(index, _)| !self.is_leaving(*index));
        seats.min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))).map(|(index, _)| index)
    }

    fn is_leaving(&self, index: usize) -> bool {
        self.seats[index].presence.target() == 0.0
    }

    pub(super) fn seat_spot(&self, index: usize) -> Option<Rect> {
        let place = self.place(super::Piece::Tray)?;
        let at = *self.seat_places().get(index)?;
        Some(Rect { x: at.x - ROOM, y: place.y + 3.0, w: at.w + ROOM * 2.0, h: place.h - 6.0 })
    }

    pub fn guest(&self, index: usize) -> Option<&Guest> {
        self.seats.get(index).map(|seat| &seat.guest)
    }

    pub fn guest_middle(&self, key: &str) -> Option<f32> {
        let index = self.seats.iter().position(|seat| seat.guest.key == key)?;
        self.seat_places().get(index).map(|at| at.x + at.w / 2.0)
    }

    pub fn press_guest(&mut self, pressed: Option<usize>) {
        for (index, seat) in self.seats.iter_mut().enumerate() {
            seat.press.to(f32::from(pressed == Some(index)));
        }
        self.awake = true;
    }

    pub(super) fn paint_tray(&self, canvas: &mut PixmapMut, shown: f32, scale: f32) {
        for (index, (seat, at)) in self.seats.iter().zip(self.seat_places()).enumerate() {
            let share = seat.share();
            let seen = shown * clear(1.0 - share);
            if let Some(spot) = self.seat_spot(index) {
                let lit = rgba(WHITE, 0.1 * seat.press.value * seen);
                render::fill(canvas, spot, self.style.radius - 3.0, lit, scale);
            }
            let small = ICON * (0.6 + 0.4 * share);
            let middle = (at.x + at.w / 2.0, at.y + at.h / 2.0);
            let icon = Rect { x: middle.0 - small / 2.0, y: middle.1 - small / 2.0, w: small, h: small };
            let new = seat.look.amount();
            if let Some(Some(before)) = &seat.look.before {
                render::stamp(canvas, before, icon, seen * clear(new), scale);
            }
            if let Some(now) = &seat.look.now {
                render::stamp(canvas, now, icon, seen * clear(1.0 - new), scale);
            }
            let side = DOT * seat.calls.value;
            let dot = Rect { x: at.x + at.w - side / 2.0 - 1.0, y: at.y - side / 2.0 + 1.0, w: side, h: side };
            render::fill(canvas, dot, side / 2.0, rgba(ACCENT, seat.calls.value * seen), scale);
        }
    }
}

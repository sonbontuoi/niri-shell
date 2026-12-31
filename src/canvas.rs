use crate::render::to_argb;
use ab_glyph::FontVec;
use smithay_client_toolkit::{
    dispatch2::Dispatch2,
    reexports::{
        client::{
            Connection, Proxy, QueueHandle,
            protocol::{wl_shm, wl_surface::WlSurface},
        },
        protocols::wp::viewporter::client::wp_viewport::WpViewport,
    },
    shm::slot::{Buffer, CreateBufferError, SlotPool},
};
use std::process::Command;
use tiny_skia::PixmapMut;

pub(crate) struct Quiet;

impl<I: Proxy, D> Dispatch2<I, D> for Quiet {
    fn event(&self, _: &mut D, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<D>) {}
}

pub(crate) fn onto(
    pool: &mut SlotPool,
    surface: &WlSurface,
    viewport: &WpViewport,
    (width, height): (f32, f32),
    scale: f32,
    paint: impl FnOnce(&mut PixmapMut),
) {
    let pixels = |side: f32| (side * scale).round() as i32;
    let (across, down) = (pixels(width), pixels(height));
    let (buffer, bytes) = match pool.create_buffer(across, down, across * 4, wl_shm::Format::Argb8888) {
        Ok(made) => made,
        Err(error) => return eprintln!("could not create a buffer: {error}"),
    };
    bytes.fill(0);
    if let Some(mut canvas) = PixmapMut::from_bytes(bytes, across as u32, down as u32) {
        paint(&mut canvas);
    }
    to_argb(bytes);
    viewport.set_destination(width as i32, height as i32);
    surface.damage_buffer(0, 0, across, down);
    if let Err(error) = buffer.attach_to(surface) {
        eprintln!("could not attach a buffer: {error}");
    }
}

pub(crate) fn font(family: &str) -> Option<FontVec> {
    let found = Command::new("fc-match").args(["-f", "%{index} %{file}", family]).output().ok()?;
    let found = String::from_utf8(found.stdout).ok()?;
    let (index, file) = found.split_once(' ')?;
    FontVec::try_from_vec_and_index(std::fs::read(file).ok()?, index.parse::<u32>().ok()? & 0xffff).ok()
}

pub(crate) fn plain(pool: &mut SlotPool, pixel: [u8; 4]) -> Result<Buffer, CreateBufferError> {
    let (buffer, bytes) = pool.create_buffer(1, 1, 4, wl_shm::Format::Argb8888)?;
    bytes[..4].copy_from_slice(&pixel);
    Ok(buffer)
}

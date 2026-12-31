use crate::{canvas::Quiet, view::Rect};
use smithay_client_toolkit::{
    compositor::{CompositorState, Region, SurfaceData},
    reexports::{
        client::{
            Dispatch, QueueHandle,
            protocol::{wl_buffer::WlBuffer, wl_subsurface::WlSubsurface, wl_surface::WlSurface},
        },
        protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
    subcompositor::{SubcompositorState, SubsurfaceData},
};

pub struct Piece {
    pub place: WlSubsurface,
    pub surface: WlSurface,
    pub viewport: WpViewport,
    now: Option<([i32; 4], WlBuffer)>,
}

pub struct Cutter<'a> {
    pub compositor: &'a CompositorState,
    pub subcompositor: &'a SubcompositorState,
    pub viewporter: &'a WpViewporter,
}

impl Cutter<'_> {
    pub fn piece<D>(&self, parent: &WlSurface, qh: &QueueHandle<D>) -> Piece
    where
        D: Dispatch<WlSurface, SurfaceData<()>> + Dispatch<WlSubsurface, SubsurfaceData> + 'static,
        D: Dispatch<WpViewport, Quiet>,
    {
        let (place, surface) = self.subcompositor.create_subsurface(parent.clone(), qh);
        if let Ok(nowhere) = Region::new(self.compositor) {
            surface.set_input_region(Some(nowhere.wl_region()));
        }
        let viewport = self.viewporter.get_viewport(&surface, qh, Quiet);
        Piece { place, surface, viewport, now: None }
    }
}

impl Piece {
    pub fn put(&mut self, at: Rect, buffer: Option<&WlBuffer>) {
        let (x, y) = (at.x.round() as i32, at.y.round() as i32);
        let (w, h) = ((at.x + at.w).round() as i32 - x, (at.y + at.h).round() as i32 - y);
        let next = buffer.filter(|_| w > 0 && h > 0).map(|buffer| ([x, y, w, h], buffer.clone()));
        if next == self.now {
            return;
        }
        match &next {
            Some((_, buffer)) => {
                self.place.set_position(x, y);
                self.viewport.set_destination(w, h);
                self.surface.attach(Some(buffer), 0, 0);
                self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
            }
            None => self.surface.attach(None, 0, 0),
        }
        self.surface.commit();
        self.now = next;
    }
}

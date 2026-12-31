use super::Shell;
use crate::{canvas::Quiet, flip, glass::Row};
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    reexports::{
        client::protocol::wl_surface::WlSurface,
        protocols::{
            ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
            wp::alpha_modifier::v1::client::wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1,
        },
    },
};

pub(super) struct Blur {
    effect: Option<ExtBackgroundEffectSurfaceV1>,
    rows: Vec<Row>,
}

pub(super) fn region(compositor: &CompositorState, rows: &[Row]) -> Option<Region> {
    let region = Region::new(compositor).ok()?;
    for (x, y, w, h) in rows {
        region.add(*x, *y, *w, *h);
    }
    Some(region)
}

impl Blur {
    pub fn follow(&mut self, compositor: &CompositorState, rows: Vec<Row>) {
        let Some(effect) = self.effect.as_ref().filter(|_| rows != self.rows) else { return };
        let region = region(compositor, &rows).filter(|_| !rows.is_empty());
        effect.set_blur_region(region.as_ref().map(Region::wl_region));
        self.rows = rows;
    }
}

impl Drop for Blur {
    fn drop(&mut self) {
        if let Some(effect) = &self.effect {
            effect.destroy();
        }
    }
}

pub(super) struct Fade(Option<WpAlphaModifierSurfaceV1>);

impl Fade {
    pub fn follow(&self, seen: f32) {
        if let Some(surface) = &self.0 {
            surface.set_multiplier((f64::from(seen.clamp(0.0, 1.0)) * f64::from(u32::MAX)) as u32);
        }
    }
}

impl Drop for Fade {
    fn drop(&mut self) {
        if let Some(surface) = &self.0 {
            surface.destroy();
        }
    }
}

impl Shell {
    pub(super) fn fade_of(&self, surface: &WlSurface) -> Fade {
        let manager = self.alpha.as_ref().filter(|_| flip::fades());
        Fade(manager.map(|manager| manager.get_surface(surface, &self.qh, Quiet)))
    }

    pub(super) fn blur_behind(&self, surface: &WlSurface) -> Blur {
        let effect = self.blur.as_ref().map(|blur| blur.get_background_effect(surface, &self.qh, Quiet));
        Blur { effect, rows: Vec::new() }
    }
}

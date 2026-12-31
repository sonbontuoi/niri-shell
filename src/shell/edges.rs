use super::{Fit, Shell};
use crate::view::{BOTTOM, dock_height};
use smithay_client_toolkit::{
    compositor::Region,
    reexports::client::protocol::wl_output::WlOutput,
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, Layer, LayerSurface},
    },
};

pub(super) struct Edge {
    pub layer: LayerSurface,
    pub output: WlOutput,
    name: String,
    pub fit: Fit,
    side: Anchor,
}

impl Shell {
    fn reserved(&self, side: Anchor, output: &str) -> f32 {
        let (dock, bar) = (&self.config.dock, &self.config.bar);
        let taken = match side {
            Anchor::BOTTOM if !dock.auto_hide && self.is_host(dock.only_main, output) => {
                dock_height(dock.icon) + BOTTOM
            }
            Anchor::TOP if bar.on && self.is_host(bar.only_main, output) => bar.margin + bar.height,
            _ => 0.0,
        };
        self.config.windows.edge + taken
    }

    pub(super) fn add_edges(&mut self, output: &WlOutput, name: &str) {
        for side in [Anchor::TOP, Anchor::BOTTOM, Anchor::LEFT, Anchor::RIGHT] {
            let surface = self.compositor.create_surface(&self.qh);
            let fit = self.fit(&surface);
            if let Ok(nowhere) = Region::new(&self.compositor) {
                surface.set_input_region(Some(nowhere.wl_region()));
            }
            let space = Some("niri-shell-edge");
            let layer = self.layers.create_layer_surface(&self.qh, surface, Layer::Background, space, Some(output));
            let upright = side == Anchor::LEFT || side == Anchor::RIGHT;
            layer.set_anchor(side | if upright { Anchor::TOP | Anchor::BOTTOM } else { Anchor::LEFT | Anchor::RIGHT });
            layer.set_size(u32::from(upright), u32::from(!upright));
            layer.set_exclusive_zone(self.reserved(side, name) as i32);
            layer.commit();
            self.edges.push(Edge { layer, output: output.clone(), name: name.to_owned(), fit, side });
        }
    }

    pub(super) fn resize_edges(&self) {
        for edge in &self.edges {
            edge.layer.set_exclusive_zone(self.reserved(edge.side, &edge.name) as i32);
            edge.layer.commit();
        }
    }

    pub(super) fn room(&self, output: &str) -> Option<(f64, f64)> {
        let (width, height) = self.screen(output)?;
        let taken = |side| f64::from(self.reserved(side, output).trunc());
        Some((width - taken(Anchor::LEFT) - taken(Anchor::RIGHT), height - taken(Anchor::TOP) - taken(Anchor::BOTTOM)))
    }
}

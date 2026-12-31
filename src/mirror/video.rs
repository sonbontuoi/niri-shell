use super::app::App;
use gbm::{BufferObject, BufferObjectFlags, Device, Format, Modifier};
use smithay_client_toolkit::{
    dmabuf::{DmabufFeedback, DmabufState},
    reexports::{
        client::{QueueHandle, protocol::wl_buffer::WlBuffer},
        protocols::wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::Flags,
    },
};
use std::{
    error::Error,
    fs::File,
    os::{fd::AsFd, unix::fs::MetadataExt},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub format: u32,
    pub width: u32,
    pub height: u32,
}

pub struct Shown {
    pub buffer: WlBuffer,
    pub busy: bool,
}

pub struct Picture {
    pub taken: WlBuffer,
    pub shown: Vec<Shown>,
    _memory: BufferObject<()>,
}

impl Picture {
    pub fn is_free(&self) -> bool {
        self.shown.iter().all(|shown| !shown.busy)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        self.taken.destroy();
        self.shown.iter().for_each(|shown| shown.buffer.destroy());
    }
}

pub struct Card {
    device: Device<File>,
    formats: Vec<(u32, u64)>,
}

impl Card {
    pub fn open(feedback: &DmabufFeedback) -> Result<Self> {
        let table = feedback.format_table();
        let listed = feedback.tranches().iter().flat_map(|tranche| &tranche.formats);
        let formats = listed.filter_map(|at| table.get(usize::from(*at))).map(|f| (f.format, f.modifier)).collect();
        Ok(Self { device: Device::new(render_node(feedback.main_device())?)?, formats })
    }

    pub fn picture(
        &self,
        shape: Shape,
        screens: usize,
        dmabuf: &DmabufState,
        qh: &QueueHandle<App>,
    ) -> Result<Picture> {
        let Shape { format, width, height } = shape;
        let fourcc = Format::try_from(format)?;
        let implicit = u64::from(Modifier::Invalid);
        let modifiers: Vec<Modifier> = self
            .formats
            .iter()
            .filter(|(known, modifier)| *known == format && *modifier != implicit)
            .map(|(_, modifier)| Modifier::from(*modifier))
            .collect();
        let usage = BufferObjectFlags::RENDERING;
        let memory: BufferObject<()> = if modifiers.is_empty() {
            self.device.create_buffer_object(width, height, fourcc, usage)?
        } else {
            let modifiers = modifiers.into_iter();
            self.device.create_buffer_object_with_modifiers2(width, height, fourcc, modifiers, usage)?
        };
        let buffer = || -> Result<WlBuffer> {
            let params = dmabuf.create_params(qh)?;
            for plane in 0..memory.plane_count() {
                let fd = memory.fd_for_plane(plane as i32)?;
                let (offset, stride) = (memory.offset(plane as i32), memory.stride_for_plane(plane as i32));
                params.add(fd.as_fd(), plane, offset, stride, memory.modifier().into());
            }
            Ok(params.create_immed(width as i32, height as i32, format, Flags::empty(), qh).0)
        };
        let shown = (0..screens).map(|_| Ok(Shown { buffer: buffer()?, busy: false })).collect::<Result<_>>()?;
        Ok(Picture { taken: buffer()?, shown, _memory: memory })
    }
}

fn render_node(device: u64) -> Result<File> {
    let nodes = |dir: &str| -> Vec<std::path::PathBuf> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries.map(|e| e.path()).filter(|p| p.to_string_lossy().contains("renderD")).collect()
    };
    let (major, minor) = (rustix::fs::major(device), rustix::fs::minor(device));
    let same = nodes("/dev/dri").into_iter().find(|p| p.metadata().is_ok_and(|m| m.rdev() == device));
    let sibling = || {
        let names = nodes(&format!("/sys/dev/char/{major}:{minor}/device/drm"));
        names.first().and_then(|p| p.file_name()).map(|name| std::path::Path::new("/dev/dri").join(name))
    };
    let path = same.or_else(sibling).ok_or("no graphics card found")?;
    Ok(File::options().read(true).write(true).open(path)?)
}

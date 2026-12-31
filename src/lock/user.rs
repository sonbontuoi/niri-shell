use crate::picture;
use std::{
    path::{Path, PathBuf},
    process::Command,
};
use tiny_skia::Pixmap;

pub(crate) struct User {
    pub login: String,
    pub name: String,
    pub face: Option<Pixmap>,
}

impl User {
    pub fn lookup(uid: u32) -> Option<Self> {
        let output = Command::new("/usr/bin/getent").arg("passwd").arg(uid.to_string()).output().ok()?;
        let (found, user) = Self::parse(std::str::from_utf8(&output.stdout).ok()?.lines().next()?)?;
        (found == uid).then_some(user)
    }

    pub fn parse(line: &str) -> Option<(u32, Self)> {
        let fields: Vec<_> = line.split(':').collect();
        let login = *fields.first()?;
        if login.is_empty() || login.contains('/') {
            return None;
        }
        let uid = fields.get(2)?.parse().ok()?;
        let full = fields.get(4)?.split(',').next()?.trim();
        let name = if full.is_empty() { login } else { full }.to_owned();
        let home = PathBuf::from(fields.get(5)?);
        let faces = [home.join(".face"), Path::new("/var/lib/AccountsService/icons").join(login)];
        Some((uid, Self { login: login.to_owned(), name, face: faces.iter().find_map(|file| portrait(file)) }))
    }
}

fn portrait(file: &Path) -> Option<Pixmap> {
    if !file.is_file() {
        return None;
    }
    let mut reader = image::ImageReader::open(file).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_rgba8();
    picture::from_rows(image.width() as usize, image.height() as usize, |x, y| image.get_pixel(x as u32, y as u32).0)
}

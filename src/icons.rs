use resvg::usvg;
use std::path::{Path, PathBuf};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

const TOO_SMALL: u32 = 10_000;

struct Dir {
    path: String,
    size: u32,
    scalable: bool,
}

struct Theme {
    parents: Vec<String>,
    dirs: Vec<Dir>,
}

fn read_theme(roots: &[PathBuf], name: &str) -> Option<Theme> {
    let text = roots.iter().find_map(|r| std::fs::read_to_string(r.join(name).join("index.theme")).ok())?;
    let mut theme = Theme { parents: Vec::new(), dirs: Vec::new() };
    let mut scale = 1;
    for line in text.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            theme.dirs.push(Dir { path: section.to_owned(), size: 0, scalable: false });
            scale = 1;
            continue;
        }
        let (Some((key, value)), Some(dir)) = (line.split_once('='), theme.dirs.last_mut()) else { continue };
        match key.trim() {
            "Inherits" => theme.parents = value.split(',').map(|p| p.trim().to_owned()).collect(),
            "Size" => dir.size = value.trim().parse().unwrap_or(0) * scale,
            "Scale" => {
                scale = value.trim().parse().unwrap_or(1);
                dir.size *= scale;
            }
            "Type" => dir.scalable = value.trim() == "Scalable",
            _ => {}
        }
    }
    theme.dirs.retain(|d| d.size > 0);
    Some(theme)
}

fn best_in(roots: &[PathBuf], theme_name: &str, theme: &Theme, name: &str, size: u32) -> Option<(u32, PathBuf)> {
    let mut best: Option<(u32, PathBuf)> = None;
    for dir in &theme.dirs {
        let vector = if dir.scalable { 0 } else { size.saturating_sub(dir.size) };
        let raster = if dir.size >= size { dir.size - size } else { TOO_SMALL + size - dir.size };
        for (ext, score) in [("svg", vector), ("png", raster)] {
            if best.as_ref().is_some_and(|(s, _)| *s <= score) {
                continue;
            }
            let file = format!("{theme_name}/{}/{name}.{ext}", dir.path);
            if let Some(path) = roots.iter().map(|r| r.join(&file)).find(|p| p.exists()) {
                best = Some((score, path));
            }
        }
    }
    best
}

pub fn find(roots: &[PathBuf], theme: &str, name: &str, size: u32) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name)).filter(|p| p.exists());
    }
    let mut queue = vec![theme.to_owned()];
    let mut fallback: Option<(u32, PathBuf)> = None;
    let mut next = 0;
    loop {
        if next == queue.len() {
            if queue.iter().any(|t| t == "hicolor") {
                break;
            }
            queue.push("hicolor".to_owned());
        }
        let current = queue[next].clone();
        next += 1;
        let Some(theme) = read_theme(roots, &current) else { continue };
        match best_in(roots, &current, &theme, name, size) {
            Some((score, path)) if score < TOO_SMALL => return Some(path),
            Some(found) if fallback.as_ref().is_none_or(|f| found.0 < f.0) => fallback = Some(found),
            _ => {}
        }
        for parent in theme.parents {
            if parent != "hicolor" && !queue.contains(&parent) {
                queue.push(parent);
            }
        }
    }
    fallback.map(|(_, path)| path).or_else(|| {
        let loose = roots.iter().flat_map(|r| ["svg", "png"].map(|ext| r.join(format!("{name}.{ext}"))));
        loose.into_iter().find(|p| p.exists())
    })
}

pub fn load(path: &Path, size: u32) -> Option<Pixmap> {
    if path.extension().is_some_and(|e| e == "svg") {
        return drawn(&std::fs::read(path).ok()?, size);
    }
    let image = Pixmap::load_png(path).ok()?;
    let mut out = Pixmap::new(size, size)?;
    let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
    let transform = fit(size, image.width() as f32, image.height() as f32);
    out.draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
    Some(out)
}

pub fn drawn(svg: &[u8], size: u32) -> Option<Pixmap> {
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let mut out = Pixmap::new(size, size)?;
    resvg::render(&tree, fit(size, tree.size().width(), tree.size().height()), &mut out.as_mut());
    Some(out)
}

fn fit(size: u32, w: f32, h: f32) -> Transform {
    let scale = size as f32 / w.max(h);
    let center = |side: f32| (size as f32 - side * scale) / 2.0;
    Transform::from_scale(scale, scale).post_translate(center(w), center(h))
}

pub fn symbolic(roots: &[PathBuf], theme: &str, name: &str, size: u32) -> Option<Pixmap> {
    let path = find(roots, theme, name, size).or_else(|| find(roots, "Adwaita", name, size))?;
    let mut glyph = load(&path, size)?;
    for pixel in glyph.data_mut().chunks_exact_mut(4) {
        let seen = pixel[3];
        pixel[..3].fill(seen);
    }
    Some(glyph)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Themes(PathBuf);

    impl Themes {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("niri-shell-{name}-{}", std::process::id()));
            let t = Self(root);
            t.write(
                "con/index.theme",
                "[Icon Theme]\nInherits=cha\nDirectories=apps/16\n[apps/16]\nSize=16\nType=Fixed\n",
            );
            t.write(
                "cha/index.theme",
                "[Icon Theme]\nDirectories=apps/16,apps/64,apps/scalable\n[apps/16]\nSize=16\nType=Fixed\n[apps/64]\nSize=64\nType=Fixed\n[apps/scalable]\nSize=48\nMinSize=8\nMaxSize=512\nType=Scalable\n",
            );
            t.write("hicolor/index.theme", "[Icon Theme]\nDirectories=48x48/apps\n[48x48/apps]\nSize=48\n");
            t
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn find(&self, name: &str) -> Option<String> {
            let path = find(std::slice::from_ref(&self.0), "con", name, 56)?;
            Some(path.strip_prefix(&self.0).unwrap().to_str().unwrap().to_owned())
        }
    }

    impl Drop for Themes {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn prefers_scalable_from_inherited_theme() {
        let t = Themes::new("scalable");
        t.write("cha/apps/64/a.png", "");
        t.write("cha/apps/scalable/a.svg", "");
        assert_eq!(t.find("a").unwrap(), "cha/apps/scalable/a.svg");
    }

    #[test]
    fn picks_size_closest_without_being_smaller() {
        let t = Themes::new("closest");
        t.write("cha/apps/16/b.png", "");
        t.write("cha/apps/64/b.png", "");
        assert_eq!(t.find("b").unwrap(), "cha/apps/64/b.png");
    }

    #[test]
    fn falls_back_to_hicolor() {
        let t = Themes::new("hicolor");
        t.write("hicolor/48x48/apps/c.png", "");
        assert_eq!(t.find("c").unwrap(), "hicolor/48x48/apps/c.png");
        assert!(t.find("không-có").is_none());
    }

    #[test]
    fn draws_svg_at_requested_size() {
        let t = Themes::new("svg");
        t.write("a.svg", r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#f00"/></svg>"##);
        let pix = load(&t.0.join("a.svg"), 32).unwrap();
        assert_eq!((pix.width(), pix.height()), (32, 32));
        let c = pix.pixel(16, 16).unwrap();
        assert_eq!((c.red(), c.green(), c.alpha()), (255, 0, 255));
    }
}

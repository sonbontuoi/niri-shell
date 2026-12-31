use gtk::gio;
use niri_shell::system::Words;
use std::ffi::OsStr;

pub struct Ear(gio::Subprocess);

impl Ear {
    pub fn open(words: &Words) -> Option<(Self, gio::InputStream)> {
        let pipes = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE;
        let launcher = gio::SubprocessLauncher::new(pipes);
        launcher.setenv("LC_ALL", "C.UTF-8", true);
        let words: Vec<&OsStr> = words.iter().map(OsStr::new).collect();
        let child = launcher.spawn(&words).ok()?;
        let sound = child.stdout_pipe()?;
        Some((Self(child), sound))
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.0.force_exit();
    }
}

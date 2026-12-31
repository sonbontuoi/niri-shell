use std::ffi::c_void;

unsafe extern "C" {
    fn explicit_bzero(data: *mut c_void, size: usize);
    fn mlock(data: *const c_void, size: usize) -> i32;
    fn munlock(data: *const c_void, size: usize) -> i32;
}

pub(crate) fn wipe(data: &mut [u8]) {
    unsafe { explicit_bzero(data.as_mut_ptr().cast(), data.len()) }
}

#[repr(align(4096))]
struct Page([u8; 512]);

pub(crate) struct Secret {
    bytes: Box<Page>,
    len: usize,
    excess: usize,
    pub(super) locked: bool,
}

impl Default for Secret {
    fn default() -> Self {
        let bytes = Box::new(Page([0; 512]));
        let locked = unsafe { mlock(bytes.0.as_ptr().cast(), bytes.0.len()) } == 0;
        Self { bytes, len: 0, excess: 0, locked }
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
        if self.locked {
            unsafe { munlock(self.bytes.0.as_ptr().cast(), self.bytes.0.len()) };
        }
    }
}

impl Secret {
    pub(crate) fn text(&self) -> &str {
        std::str::from_utf8(&self.bytes.0[..self.len]).unwrap_or_default()
    }

    pub(super) fn terminated(&self) -> *const std::ffi::c_char {
        self.bytes.0.as_ptr().cast()
    }

    pub(super) fn too_long(&self) -> bool {
        self.excess > 0
    }

    pub(crate) fn push(&mut self, text: &str) {
        if !self.locked || text.chars().any(char::is_control) {
            return;
        }
        let end = self.len + text.len();
        if self.too_long() || end >= self.bytes.0.len() {
            self.excess += text.chars().count();
            return;
        }
        self.bytes.0[self.len..end].copy_from_slice(text.as_bytes());
        self.len = end;
    }

    pub(super) fn pop(&mut self) {
        if self.too_long() {
            self.excess -= 1;
        } else if let Some((at, _)) = self.text().char_indices().next_back() {
            wipe(&mut self.bytes.0[at..self.len]);
            self.len = at;
        }
    }

    pub(crate) fn clear(&mut self) {
        wipe(&mut self.bytes.0);
        self.len = 0;
        self.excess = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn erasing_scrubs_complete_unicode_characters() {
        let mut secret = Secret::default();
        secret.push("aế🦀");
        secret.pop();
        assert_eq!(secret.text(), "aế");
        assert!(secret.bytes.0[4..].iter().all(|b| *b == 0));
        secret.push("\n");
        secret.push("\0");
        secret.push(&"x".repeat(1024));
        assert_eq!(secret.text(), "aế");
        secret.clear();
        assert!(secret.bytes.0.iter().all(|b| *b == 0));
    }
}

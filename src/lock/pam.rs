use super::{Check, Secret, Verdict};
use std::{
    ffi::{CString, c_char, c_int, c_void},
    path::Path,
    ptr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Response {
    text: *mut c_char,
    code: c_int,
}

#[repr(C)]
struct Conversation {
    reply: unsafe extern "C" fn(c_int, *const *const Message, *mut *mut Response, *mut c_void) -> c_int,
    data: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_acct_mgmt(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn strdup(text: *const c_char) -> *mut c_char;
    fn free(data: *mut c_void);
}

const CONV_ERR: c_int = 19;
const ECHO_OFF: c_int = 1;
const ERROR_MSG: c_int = 3;
const TEXT_INFO: c_int = 4;

unsafe extern "C" fn reply(
    count: c_int,
    messages: *const *const Message,
    out: *mut *mut Response,
    data: *mut c_void,
) -> c_int {
    if !(1..=32).contains(&count) || messages.is_null() || out.is_null() || data.is_null() {
        return CONV_ERR;
    }
    let mut prompt = None;
    let secret = unsafe { &mut *data.cast::<Secret>() };
    for i in 0..count as usize {
        let Some(message) = (unsafe { (*messages.add(i)).as_ref() }) else { return CONV_ERR };
        match message.style {
            ECHO_OFF if prompt.is_none() && !secret.text().is_empty() => prompt = Some(i),
            ERROR_MSG | TEXT_INFO => {}
            _ => return CONV_ERR,
        }
    }
    let answers = unsafe { calloc(count as usize, size_of::<Response>()).cast::<Response>() };
    if answers.is_null() {
        return CONV_ERR;
    }
    if let Some(i) = prompt {
        let text = unsafe { strdup(secret.terminated()) };
        secret.clear();
        if text.is_null() {
            unsafe { free(answers.cast()) };
            return CONV_ERR;
        }
        unsafe { (*answers.add(i)).text = text };
    }
    unsafe { *out = answers };
    0
}

pub(super) struct Pam {
    pub user: CString,
    pub released: Arc<AtomicBool>,
}

impl Check for Pam {
    fn released(&self) -> bool {
        self.released.load(Ordering::Acquire)
    }

    fn check(&self, mut secret: Secret) -> Verdict {
        let service = if Path::new("/etc/pam.d/niri-shell").is_file() { c"niri-shell" } else { c"system-auth" };
        let conversation = Conversation { reply, data: ptr::from_mut(&mut secret).cast() };
        let mut handle = ptr::null_mut();
        unsafe {
            if pam_start(service.as_ptr(), self.user.as_ptr(), &conversation, &mut handle) != 0 {
                return Verdict::Unavailable;
            }
            let mut status = pam_authenticate(handle, 1);
            if status == 0 {
                status = pam_acct_mgmt(handle, 0);
            }
            if pam_end(handle, status) != 0 {
                return Verdict::Unavailable;
            }
            match status {
                0 => Verdict::Accepted,
                7 | 10 | 11 => Verdict::Rejected,
                _ => Verdict::Unavailable,
            }
        }
    }
}

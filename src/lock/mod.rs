mod app;
mod corner;
pub(crate) use app::show;
mod door;
mod form;
pub(crate) mod guard;
mod paint;
mod pam;
mod secret;
mod user;

use crate::message::Message;
pub(crate) use door::Door;
use form::Form;
pub(crate) use form::{Check, Verdict};
pub(crate) use secret::{Secret, wipe};
use std::sync::{Arc, atomic::AtomicBool};
pub(crate) use user::User;

pub(crate) struct Prompt {
    pub application: String,
    pub message: String,
    pub cancelled: Arc<AtomicBool>,
}

pub(crate) fn protect() -> Result<(), Box<dyn std::error::Error>> {
    rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
        .map_err(|_| "could not turn off core dumps")?;
    Ok(())
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    protect()?;
    let user = User::lookup(rustix::process::getuid().as_raw()).ok_or("could not find the current user")?;
    let released = Arc::new(AtomicBool::new(false));
    guard::until_released(released.clone());
    let check = Arc::new(pam::Pam { user: std::ffi::CString::new(user.login.as_str())?, released });
    let _ = Message::Locking.send();
    show(Door::of(user), None, check).map_err(|error| format!("could not finish locking: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;

    impl Check for Fake {
        fn check(&self, secret: Secret) -> Verdict {
            if secret.text() == "sample" { Verdict::Accepted } else { Verdict::Rejected }
        }
    }

    #[test]
    fn only_success_opens_and_only_after_the_exit_animation() {
        let mut form = Form::new(Arc::new(Fake));
        form.type_text("wrong");
        form.reveal = true;
        form.submit();
        assert!(form.busy() && !form.reveal && form.secret.text().is_empty());
        form.type_text("sample");
        form.submit();
        assert!(form.secret.text().is_empty());
        form.wait();
        form.step(0.08, true);
        assert!(form.error.value > 0.0 && form.shake() != 0.0);
        assert!(!form.finished());
        form.step(4.0, true);
        assert_eq!(form.error.value, 0.0);
        form.type_text("sample");
        form.submit();
        form.wait();
        form.step(0.02, true);
        assert!(!form.finished());
        form.step(0.5, true);
        assert!(form.finished() && form.accepted());
    }

    #[test]
    fn the_system_may_open_it_without_a_password() {
        struct Open;
        impl Check for Open {
            fn check(&self, _: Secret) -> Verdict {
                Verdict::Rejected
            }
            fn released(&self) -> bool {
                true
            }
        }
        let mut form = Form::new(Arc::new(Open));
        form.step(0.01, true);
        assert!(!form.finished());
        form.step(1.0, true);
        assert!(form.finished() && form.accepted());
    }

    #[test]
    fn an_empty_password_is_tried_only_where_it_may_be() {
        struct Asked;
        impl Check for Asked {
            fn check(&self, _: Secret) -> Verdict {
                Verdict::Said("Type your password first".into())
            }
            fn may_be_empty(&self) -> bool {
                true
            }
        }
        let mut form = Form::new(Arc::new(Fake));
        form.submit();
        assert!(!form.busy());
        let mut form = Form::new(Arc::new(Asked));
        form.submit();
        form.wait();
        form.step(0.0, false);
        assert_eq!((form.reason.as_str(), form.error.value), ("Type your password first", 1.0));
        assert!(!form.accepted());
    }

    #[test]
    fn the_field_shows_when_it_takes_the_keys() {
        struct Slow;
        impl Check for Slow {
            fn check(&self, _: Secret) -> Verdict {
                std::thread::sleep(std::time::Duration::from_secs(9));
                Verdict::Rejected
            }
        }
        let settled = |form: &mut Form| {
            for _ in 0..30 {
                form.step(0.02, true);
            }
            (form.ring.value, form.caret.seen(), form.caret.place())
        };
        let mut form = Form::new(Arc::new(Slow));
        assert_eq!(settled(&mut form), (0.0, 0.0, 0.0));
        form.focused = true;
        assert_eq!(settled(&mut form), (1.0, 1.0, 0.0));
        form.type_text("abc");
        assert_eq!(settled(&mut form), (1.0, 1.0, 3.0));
        form.focused = false;
        assert_eq!(settled(&mut form), (0.0, 0.0, 3.0));
        form.focused = true;
        form.submit();
        settled(&mut form);
        assert!(form.busy());
        assert_eq!((form.ring.value, form.caret.seen()), (1.0, 0.0));
    }

    #[test]
    fn cancellation_discards_a_late_success() {
        let mut form = Form::new(Arc::new(Fake));
        form.type_text("sample");
        form.submit();
        form.cancel();
        form.step(1.0, true);
        assert!(form.finished() && !form.accepted());
        assert!(!form.busy() && form.secret.text().is_empty());
    }

    #[test]
    fn disabled_animations_keep_the_error_stationary() {
        let mut form = Form::new(Arc::new(Fake));
        form.type_text("wrong");
        form.submit();
        form.wait();
        form.step(0.08, false);
        assert_eq!(form.error.value, 1.0);
        assert_eq!(form.shake(), 0.0);
        form.step(3.0, false);
        assert_eq!(form.error.value, 0.0);
    }

    #[test]
    fn an_overlong_password_is_never_submitted_as_a_shorter_one() {
        let mut form = Form::new(Arc::new(Fake));
        form.type_text("sample");
        form.type_text(&"x".repeat(512));
        form.submit();
        assert!(!form.busy() && !form.accepted());
        form.step(0.0, false);
        assert_eq!(form.error.value, 1.0);
        form.erase();
        form.type_text("sample");
        form.submit();
        form.wait();
        assert!(form.accepted());
    }

    #[test]
    fn escape_does_not_reveal_new_input_while_the_eye_fades() {
        let mut form = Form::new(Arc::new(Fake));
        form.type_text("sample");
        form.reveal = true;
        form.step(1.0, true);
        form.erase();
        form.type_text("other");
        form.step(0.01, true);
        assert_eq!(form.visible.value, 0.0);
    }

    #[test]
    fn both_panels_paint_with_round_corners_and_fade_out_in_memory() {
        use super::paint::{Art, Layout, fade};
        for ask in [false, true] {
            let user = User { login: "test".to_owned(), name: "Sample User".to_owned(), face: None };
            let prompt = ask.then(|| Prompt {
                application: "System Settings".to_owned(),
                message: "Authentication is required to change the system time.".to_owned(),
                cancelled: Arc::default(),
            });
            let art = Art::new(Door::of(user), prompt, 0.92);
            let mut form = Form::new(Arc::new(Fake));
            form.type_text("ab");
            form.step(0.0, false);
            let layout = Layout::new(1440.0, 900.0, art.shape());
            let (zoom, at) = (layout.zoom, |part: u32| (part as f32 * layout.zoom).round() as u32);
            let mut image = tiny_skia::Pixmap::new(layout.panel.w as u32, layout.panel.h as u32).unwrap();
            art.panel(&mut image.as_mut(), layout, &form, zoom, true);
            assert_eq!(image.pixel(0, 0).unwrap().alpha(), 0);
            assert!(image.pixel(at(220), at(60)).unwrap().alpha() > 200);
            let (x, y) = if ask { (56, 286) } else { (68, 193) };
            assert_eq!(image.pixel(at(x), at(y)).unwrap().red(), 255);
            fade(&mut image.as_mut(), 0.0);
            assert!(image.data().iter().all(|b| *b == 0));
        }
    }

    #[test]
    fn without_motion_dots_and_exit_snap() {
        let mut form = Form::new(Arc::new(Fake));
        form.type_text("sample");
        form.step(0.0, false);
        assert!(form.dots.len() == 6 && form.dots.iter().all(|dot| dot.value == 1.0));
        form.erase();
        form.step(0.0, false);
        assert!(form.dots.is_empty() && form.secret.text().is_empty());
        form.type_text("sample");
        form.submit();
        form.wait();
        form.step(0.0, false);
        assert!(form.finished() && form.accepted());
    }
}

#[cfg(test)]
mod layout_tests {
    use super::paint::{Button, Layout, Shape};
    #[test]
    fn scaled_controls_stay_on_screen_and_match_clicks() {
        for (w, h) in [(320.0, 360.0), (1920.0, 1080.0), (800.0, 600.0)] {
            let login = |people, sessions| Shape::Login { people, sessions };
            for shape in [Shape::Lock, Shape::Ask, login(false, false), login(true, false), login(true, true)] {
                let layout = Layout::new(w, h, shape);
                let r = layout.panel;
                assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w && r.y + r.h <= h);
                for (button, rect) in layout.buttons() {
                    let x = r.x + (rect.x + rect.w / 2.0) * layout.zoom;
                    let y = r.y + (rect.y + rect.h / 2.0) * layout.zoom;
                    assert_eq!(layout.hit(x, y, true), Some(button));
                    let hidden = button == Button::Eye || (button == Button::Submit && shape != Shape::Ask);
                    assert_eq!(layout.hit(x, y, false), (!hidden).then_some(button));
                }
                let has = |wanted| layout.buttons().iter().any(|(button, _)| *button == wanted);
                assert!(!has(Button::Suspend) && !has(Button::Restart) && !has(Button::PowerOff));
                assert_eq!(
                    has(Button::Before) && has(Button::After),
                    matches!(shape, Shape::Login { people: true, .. })
                );
                assert_eq!(has(Button::Session), shape == login(true, true));
                assert_eq!(layout.hit(0.0, 0.0, true), None);
            }
        }
    }

    #[test]
    fn everything_stands_together_in_one_small_block() {
        for shape in [Shape::Lock, Shape::Login { people: true, sessions: true }] {
            let Layout { clock, panel, .. } = Layout::new(1920.0, 1080.0, shape);
            let (top, bottom) = (clock.y, panel.y + panel.h);
            assert!(bottom - top <= 1080.0 * 0.38, "cao {}", bottom - top);
            assert!(((top + bottom) / 2.0 - 540.0).abs() <= 30.0, "giữa ở {}", (top + bottom) / 2.0);
            assert!((0.0..=24.0).contains(&(panel.y - clock.y - clock.h)), "hở {}", panel.y - clock.y - clock.h);
            assert!(panel.w <= 340.0, "rộng {}", panel.w);
        }
    }
}

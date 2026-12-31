use adw::prelude::*;
use gtk::{glib, subclass::prelude::*};

const GAP: i32 = 28;
const LEAST: i32 = 300;
const MOST: i32 = 480;
const EDGE: i32 = 24;
const THIN: i32 = 12;
const ENDS: i32 = 16;
const FRAME: i32 = 250;

#[derive(Debug, PartialEq, Eq)]
struct Cut {
    sides: [i32; 2],
    width: i32,
    paired: bool,
}

fn cut(room: i32, alone: bool) -> Cut {
    let each = (room - 2 * EDGE - GAP) / 2;
    if each >= LEAST && !alone {
        let width = each.min(MOST);
        let left = (room - 2 * width - GAP) / 2;
        return Cut { sides: [left, left + width + GAP], width, paired: true };
    }
    let (edge, most) = if alone && each >= LEAST { (EDGE, 2 * MOST + GAP) } else { (THIN, MOST) };
    let width = (room - 2 * edge).min(most);
    Cut { sides: [(room - width) / 2; 2], width, paired: false }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Pair;

    #[glib::object_subclass]
    impl ObjectSubclass for Pair {
        const NAME: &'static str = "NiriShellPair";
        type Type = super::Pair;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for Pair {}

    fn sides(widget: &gtk::Widget) -> Vec<gtk::Widget> {
        std::iter::successors(widget.first_child(), gtk::Widget::next_sibling).collect()
    }

    impl LayoutManagerImpl for Pair {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, widget: &gtk::Widget, way: gtk::Orientation, room: i32) -> (i32, i32, i32, i32) {
            let sides = sides(widget);
            if way == gtk::Orientation::Horizontal {
                let least = sides.iter().map(|side| side.measure(way, -1).0).max().unwrap_or(0);
                return (least + 2 * THIN, (least + 2 * THIN).max(2 * (MOST + EDGE) + GAP), -1, -1);
            }
            let cut = cut(if room < 0 { 2 * (MOST + EDGE) + GAP } else { room }, sides.len() == 1);
            let tall = sides.iter().map(|side| side.measure(way, cut.width));
            let (least, most) = if cut.paired {
                tall.fold((0, 0), |all, one| (all.0.max(one.0), all.1.max(one.1)))
            } else {
                tall.fold((0, 0), |all, one| (all.0 + one.0, all.1 + one.1))
            };
            (least + 2 * ENDS, most + 2 * ENDS, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _: i32) {
            let sides = sides(widget);
            let cut = cut(width, sides.len() == 1);
            let room = height - 2 * ENDS;
            let last = sides.len().saturating_sub(1);
            let mut top = ENDS;
            for (at, side) in sides.iter().enumerate() {
                let least = side.measure(gtk::Orientation::Vertical, cut.width).0;
                let tall = if cut.paired || at == last { (room + ENDS - top).max(least) } else { least };
                let place = gtk::Allocation::new(cut.sides[at.min(1)], top, cut.width, tall);
                side.size_allocate(&place, -1);
                if !cut.paired {
                    top += tall;
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct Pair(ObjectSubclass<imp::Pair>) @extends gtk::LayoutManager;
}

pub fn stacked(blocks: &[gtk::Widget]) -> gtk::Box {
    let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for block in blocks {
        block.add_css_class("block");
        side.append(block);
    }
    side
}

pub fn pair(left: &[gtk::Widget], right: &[gtk::Widget]) -> gtk::Box {
    let both = gtk::Box::builder().css_classes(["pair"]).build();
    for side in [left, right].into_iter().filter(|side| !side.is_empty()) {
        both.append(&stacked(side));
    }
    both.set_layout_manager(Some(glib::Object::new::<Pair>()));
    both
}

pub fn page(left: &[gtk::Widget], right: &[gtk::Widget]) -> gtk::Widget {
    let look = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).css_classes(["page"]);
    look.child(&pair(left, right)).build().upcast()
}

pub fn framed(inside: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let inside = inside.as_ref();
    inside.set_valign(gtk::Align::Start);
    let roomy = inside.has_css_class("roomy");
    inside.remove_css_class("roomy");
    let classes: &[&str] = if roomy { &["framed", "roomy"] } else { &["framed"] };
    let look = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).css_classes(classes);
    let frame = look.propagate_natural_height(true).min_content_height(FRAME).vexpand(true).child(inside);
    frame.build().upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_screen_window_still_has_two_columns() {
        let cut = cut(944 - 210, false);
        assert!(cut.paired && cut.width >= LEAST);
        assert_eq!(cut.sides, [EDGE, EDGE + cut.width + GAP]);
    }

    #[test]
    fn a_wide_window_keeps_both_columns_readable_and_centered() {
        let cut = cut(1700, false);
        assert_eq!(cut.width, MOST);
        assert_eq!(cut.sides[0], 1700 - cut.sides[1] - MOST);
    }

    #[test]
    fn a_narrow_window_has_one_column() {
        assert_eq!(cut(360, false), Cut { sides: [THIN; 2], width: 360 - 2 * THIN, paired: false });
    }

    #[test]
    fn a_lone_column_uses_the_room_of_both() {
        let cut = cut(1000, true);
        assert_eq!((cut.sides[0], cut.width, cut.paired), (EDGE, 1000 - 2 * EDGE, false));
    }
}

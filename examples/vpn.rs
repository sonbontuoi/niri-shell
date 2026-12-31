use niri_shell::system::vpn::{self, Key};

fn main() {
    let mut words = std::env::args().skip(1);
    let door = vpn::door(&words.next().expect("vpn <tên> <tài khoản> [mật khẩu]..."));
    println!("hỏi: {:?} {:?}", door.user, door.secrets);
    let kept = vpn::remembered(&door);
    println!("đã nhớ: {}", kept.is_some());
    let user = words.next().unwrap_or_default();
    let key = kept.unwrap_or(Key { user, secrets: words.collect(), keep: true });
    println!("vào: {:?}", vpn::enter(&door, &key));
}

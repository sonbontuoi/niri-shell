use super::{Words, ask, plain_error, tell, words};
use niri_shell_tongue::say;
use rustix::process::getuid;
use std::{
    ffi::{CStr, CString, c_char, c_int, c_ulong},
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    ptr,
    sync::Mutex,
};

const SERVICE: &str = "org.freedesktop.Accounts";
const ROOT: &str = "/org/freedesktop/Accounts";
const LONGEST_LOGIN: usize = 32;
const PLAIN: [(&str, char); 7] = [
    ("àáảãạăằắẳẵặâầấẩẫậ", 'a'),
    ("èéẻẽẹêềếểễệ", 'e'),
    ("ìíỉĩị", 'i'),
    ("òóỏõọôồốổỗộơờớởỡợ", 'o'),
    ("ùúủũụưừứửữự", 'u'),
    ("ỳýỷỹỵ", 'y'),
    ("đ", 'd'),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub path: String,
    pub login: String,
    pub name: String,
    pub face: Option<PathBuf>,
    pub uid: u32,
    pub admin: bool,
    pub automatic: bool,
    pub own: bool,
}

impl User {
    pub fn shown(&self) -> &str {
        if self.name.is_empty() { &self.login } else { &self.name }
    }
}

fn call(path: &str, kind: &str, rest: &[&str]) -> Words {
    words(&[&["busctl", "--system", "--json=short", "call", SERVICE, path, kind], rest].concat())
}

fn change(path: &str, rest: &[&str]) -> Words {
    call(path, "org.freedesktop.Accounts.User", rest)
}

pub fn read() -> Option<Vec<User>> {
    let list = call(ROOT, SERVICE, &["ListCachedUsers"]);
    let own = getuid().as_raw();
    let list: Vec<&str> = list.iter().map(String::as_str).collect();
    let mut users: Vec<User> = paths(&ask(&list)?)?
        .iter()
        .filter_map(|path| {
            let kind = "org.freedesktop.Accounts.User";
            let asked = ["busctl", "--system", "--json=short", "get-property", SERVICE, path, kind];
            let wanted = ["UserName", "RealName", "IconFile", "AccountType", "AutomaticLogin", "Uid"];
            parse(path, &ask(&[&asked[..], &wanted[..]].concat())?, own)
        })
        .collect();
    users.sort_by_key(|user| (!user.own, user.shown().to_lowercase()));
    Some(users)
}

fn paths(said: &str) -> Option<Vec<String>> {
    let said: serde_json::Value = serde_json::from_str(said).ok()?;
    let list = said["data"][0].as_array()?;
    Some(list.iter().filter_map(|path| path.as_str().map(str::to_owned)).collect())
}

fn parse(path: &str, said: &str, own: u32) -> Option<User> {
    let mut facts = said.lines().map_while(|line| serde_json::from_str::<serde_json::Value>(line).ok());
    let mut next = || facts.next().map(|mut fact| fact["data"].take());
    let text = |value: serde_json::Value| value.as_str().map(str::to_owned);
    let (login, name) = (text(next()?)?, text(next()?)?);
    let face = text(next()?).map(PathBuf::from).filter(|file| file.is_file());
    let (admin, automatic) = (next()? == 1, next()? == true);
    let uid = u32::try_from(next()?.as_u64()?).ok()?;
    Some(User { path: path.to_owned(), login, name, face, uid, admin, automatic, own: uid == own })
}

pub fn set_name(path: &str, name: &str) -> Words {
    change(path, &["SetRealName", "s", name])
}

pub fn set_face(path: &str, file: &str) -> Words {
    change(path, &["SetIconFile", "s", file])
}

pub fn set_admin(path: &str, on: bool) -> Words {
    change(path, &["SetAccountType", "i", if on { "1" } else { "0" }])
}

pub fn set_automatic(path: &str, on: bool) -> Words {
    change(path, &["SetAutomaticLogin", "b", if on { "true" } else { "false" }])
}

pub fn remove(uid: u32, files: bool) -> Words {
    call(ROOT, SERVICE, &["DeleteUser", "xb", &uid.to_string(), if files { "true" } else { "false" }])
}

pub fn create(login: &str, name: &str, admin: bool, password: &str) -> Result<(), String> {
    let order = call(ROOT, SERVICE, &["CreateUser", "ssi", login, name, if admin { "1" } else { "0" }]);
    tell(&order)?;
    let order = call(ROOT, SERVICE, &["FindUserByName", "s", login]);
    let found = ask(&order.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default();
    let found: serde_json::Value = serde_json::from_str(&found).unwrap_or_default();
    let path = found["data"][0].as_str().ok_or(say!("The new user could not be found"))?;
    give_password(path, password)
}

pub fn give_password(path: &str, password: &str) -> Result<(), String> {
    let secret = scrambled(password).ok_or(say!("That password cannot be used"))?;
    let sent = zbus::block_on(async {
        let bus = zbus::Connection::system().await?;
        let person = zbus::Proxy::new(&bus, SERVICE, path, "org.freedesktop.Accounts.User").await?;
        person.call_method("SetPassword", &(secret, "")).await
    });
    sent.map(drop).map_err(|error| plain_error(&error.to_string()))
}

fn scrambled(password: &str) -> Option<String> {
    let password = CString::new(password).ok()?;
    let _one_at_a_time = CRYPT.lock().unwrap();
    let recipe = unsafe { crypt_gensalt(ptr::null(), 0, ptr::null(), 0).as_ref().map(|text| CStr::from_ptr(text)) }?;
    salted(&password, recipe)
}

fn salted(password: &CStr, recipe: &CStr) -> Option<String> {
    let made = unsafe { crypt(password.as_ptr(), recipe.as_ptr()).as_ref().map(|text| CStr::from_ptr(text)) }?;
    made.to_str().ok().filter(|text| text.starts_with('$')).map(str::to_owned)
}

static CRYPT: Mutex<()> = Mutex::new(());

#[link(name = "crypt")]
unsafe extern "C" {
    fn crypt(phrase: *const c_char, setting: *const c_char) -> *const c_char;
    fn crypt_gensalt(prefix: *const c_char, count: c_ulong, random: *const c_char, size: c_int) -> *const c_char;
}

pub fn is_login(name: &str) -> bool {
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_');
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name.len() <= LONGEST_LOGIN && name.chars().all(fine)
}

pub fn login_for(name: &str) -> String {
    let plain = |c: char| PLAIN.iter().find(|(marked, _)| marked.contains(c)).map_or(c, |(_, plain)| *plain);
    let letters = name.to_lowercase().chars().map(plain).filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    letters.trim_start_matches(|c: char| c.is_ascii_digit()).chars().take(LONGEST_LOGIN).collect()
}

fn answers(old: &str, new: &str) -> Option<String> {
    let whole = |text: &str| !text.contains(['\n', '\0']);
    (whole(old) && whole(new)).then(|| format!("{old}\n{new}\n{new}\n"))
}

pub fn change_password(old: &str, new: &str) -> Result<(), String> {
    let answers = answers(old, new).ok_or(say!("That password cannot be used"))?;
    let mut order = Command::new("passwd");
    order.env("LC_ALL", "C.UTF-8").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = order.spawn().map_err(|error| format!("passwd: {error}"))?;
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(answers.as_bytes());
    }
    let done = child.wait_with_output().map_err(|error| format!("passwd: {error}"))?;
    if done.status.success() {
        return Ok(());
    }
    Err(why(&[done.stdout, done.stderr].map(|text| String::from_utf8_lossy(&text).into_owned()).join("\n")))
}

fn why(said: &str) -> String {
    let reason = said.lines().find_map(|line| {
        let bad = line.split_once("BAD PASSWORD: ").map(|(_, reason)| reason);
        bad.or_else(|| (line.contains("You must") || line.contains("Password unchanged")).then(|| line.trim()))
    });
    reason.unwrap_or(say!("The current password is not right")).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str =
        r#"{"type":"ao","data":[["/org/freedesktop/Accounts/User1001","/org/freedesktop/Accounts/User1000"]]}"#;
    const LAN: &str = "{\"type\":\"s\",\"data\":\"lan\"}\n{\"type\":\"s\",\"data\":\"Lan <3\"}\n{\"type\":\"s\",\"data\":\"/khong/co\"}\n{\"type\":\"i\",\"data\":1}\n{\"type\":\"b\",\"data\":true}\n{\"type\":\"t\",\"data\":1000}\n";

    #[test]
    fn the_account_service_is_understood() {
        assert_eq!(paths(TWO).unwrap().len(), 2);
        let lan = parse("/x/User1000", LAN, 1000).unwrap();
        assert_eq!((lan.login.as_str(), lan.shown(), lan.uid), ("lan", "Lan <3", 1000));
        assert!(lan.admin && lan.automatic && lan.own && lan.face.is_none());
        assert!(!parse("/x/User1000", LAN, 1001).unwrap().own);
        assert!(parse("/x", "", 1).is_none() && paths("").is_none());
    }

    #[test]
    fn a_login_name_comes_from_the_full_name() {
        assert_eq!(login_for("Nguyễn Văn Đạt"), "nguyenvandat");
        assert_eq!(login_for("  2 Bé Na! "), "bena");
        assert_eq!(login_for("***"), "");
        assert!(is_login("lan_2") && is_login("a-b"));
        for bad in ["", "2lan", "Lan", "lan ơi", "-a", &"a".repeat(33)] {
            assert!(!is_login(bad), "{bad}");
        }
    }

    #[test]
    fn orders_name_the_person_and_nothing_else() {
        let ends = |words: Words, end: &str| assert!(words.join(" ").ends_with(end), "{words:?}");
        ends(set_name("/x/User1", "Lan Anh"), "/x/User1 org.freedesktop.Accounts.User SetRealName s Lan Anh");
        ends(set_admin("/x/User1", false), "SetAccountType i 0");
        ends(set_automatic("/x/User1", true), "SetAutomaticLogin b true");
        ends(remove(1001, true), "org.freedesktop.Accounts DeleteUser xb 1001 true");
    }

    #[test]
    fn the_password_tool_is_told_line_by_line() {
        assert_eq!(answers("cũ", "mới").unwrap(), "cũ\nmới\nmới\n");
        assert!(answers("a\nb", "c").is_none() && answers("a", "c\n").is_none());
        assert_eq!(
            why("Current password: passwd: Authentication token manipulation error"),
            "The current password is not right"
        );
        assert_eq!(
            why(
                "New password: BAD PASSWORD: The password is shorter than 8 characters\npasswd: Have exhausted maximum number of retries"
            ),
            "The password is shorter than 8 characters"
        );
        assert_eq!(
            why("You must choose a longer password.\npasswd: Authentication token manipulation error"),
            "You must choose a longer password."
        );
    }

    #[test]
    fn a_password_is_only_sent_scrambled_and_each_time_differently() {
        let (one, two) = (scrambled("mật khẩu").unwrap(), scrambled("mật khẩu").unwrap());
        assert!(one.starts_with("$y$") && one != two && !one.contains("mật"));
        assert!(scrambled("a\0b").is_none());
        let again = CString::new("mật khẩu").unwrap();
        assert_eq!(salted(&again, &CString::new(one.as_str()).unwrap()), Some(one));
    }
}

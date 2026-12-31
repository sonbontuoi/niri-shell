use super::{
    Words, ask,
    network::{self, table},
    reason, tell, words,
};
use niri_shell_tongue::{say, word};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tunnel {
    pub name: String,
    pub on: bool,
}

pub fn parse(saved: &str) -> Vec<Tunnel> {
    let ours = table(saved).filter(|[kind, _, _]| kind == "vpn" || kind == "wireguard");
    let mut all: Vec<Tunnel> = ours.map(|[_, name, on]| Tunnel { name, on: on == "yes" }).collect();
    all.sort_by_key(|tunnel| tunnel.name.to_lowercase());
    all
}

fn kind(file: &Path) -> Option<&'static str> {
    match file.extension()?.to_str()?.to_lowercase().as_str() {
        "ovpn" => Some("openvpn"),
        "conf" => Some("wireguard"),
        _ => None,
    }
}

pub fn import(file: &Path) -> Result<Words, String> {
    let kind = kind(file).ok_or(say!("Pick an OpenVPN (.ovpn) or WireGuard (.conf) file"))?;
    Ok(words(&["nmcli", "connection", "import", "type", kind, "file", &file.to_string_lossy()]))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Door {
    pub name: String,
    pub user: Option<String>,
    pub secrets: Vec<&'static str>,
    id: String,
    unready: bool,
}

#[derive(Clone, Default)]
pub struct Key {
    pub user: String,
    pub secrets: Vec<String>,
    pub keep: bool,
}

pub const PASSWORD: &str = "password";
const KEY_PASSWORD: &str = "cert-pass";
const ONE_TIME: &str = word!("This VPN asks for a one-time code, which is not supported yet");
const SILENT: &str = word!("The VPN server did not answer");
const TIMED_OUT: i32 = 3;

pub fn door(name: &str) -> Door {
    let asked = ["nmcli", "-e", "no", "-g", "connection.uuid,vpn.data", "connection", "show", "id", name];
    describe(name, &ask(&asked).unwrap_or_default(), |key| {
        std::fs::read_to_string(key).is_ok_and(|text| text.contains("ENCRYPTED"))
    })
}

fn describe(name: &str, said: &str, locked: impl Fn(&Path) -> bool) -> Door {
    let (id, data) = said.trim_end_matches('\n').split_once('\n').unwrap_or((said.trim(), ""));
    let options = options(data);
    let option = |name: &str| options.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str());
    let typed = option("connection-type").is_some_and(|kind| kind.starts_with("password"))
        && matches!(option("password-flags"), Some("1" | "2" | "3"));
    let sealed = option("key").is_some_and(|key| locked(Path::new(key)));
    Door {
        name: name.into(),
        user: typed.then(|| option("username").unwrap_or_default().into()),
        secrets: [(typed, PASSWORD), (sealed, KEY_PASSWORD)]
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, key)| key)
            .collect(),
        id: id.into(),
        unready: sealed && matches!(option("cert-pass-flags"), None | Some("0")),
    }
}

fn options(data: &str) -> Vec<(String, String)> {
    let mut all = vec![String::new()];
    let mut rest = data.chars().peekable();
    while let Some(sign) = rest.next() {
        let last = all.last_mut().expect("it starts with one");
        match sign {
            '\\' => last.push(rest.next_if(|next| r"\,".contains(*next)).unwrap_or(sign)),
            ',' => all.push(String::new()),
            _ => last.push(sign),
        }
    }
    let pairs = all.iter().filter_map(|option| option.split_once(" = "));
    pairs.map(|(key, value)| (key.trim().into(), value.into())).collect()
}

fn prepare(door: &Door, user: &str) -> Option<Words> {
    let mut news = Vec::new();
    if door.user.as_deref().is_some_and(|old| old != user) {
        news.push(format!("username={}", user.replace('\\', r"\\").replace(',', r"\,")));
    }
    if door.unready {
        news.push(format!("{KEY_PASSWORD}-flags=1"));
    }
    let change = words(&["nmcli", "connection", "modify", "id", &door.name]);
    let news: Words = news.into_iter().flat_map(|option| ["+vpn.data".into(), option]).collect();
    (!news.is_empty()).then(|| [change, news].concat())
}

pub fn enter(door: &Door, key: &Key) -> Result<bool, String> {
    if let Some(change) = prepare(door, &key.user) {
        tell(&change)?;
    }
    let mut joining = Command::new("nmcli");
    joining.args(["--ask", "--wait", "25", "connection", "up", "id", &door.name]);
    let secrets: Vec<(&str, &str)> = door.secrets.iter().copied().zip(key.secrets.iter().map(String::as_str)).collect();
    let entered = talk(joining, &secrets).inspect_err(|_| {
        let _ = tell(&network::leave(&door.name));
    })?;
    if secrets.is_empty() {
        return Ok(entered);
    }
    if !entered || !key.keep {
        forget_key(door);
    } else if !secrets.iter().all(|(name, secret)| remember(door, name, secret)) {
        return Err(say!("Connected, but the password could not be remembered").into());
    }
    Ok(entered)
}

fn talk(mut command: Command, secrets: &[(&str, &str)]) -> Result<bool, String> {
    let child = command
        .envs([("LC_ALL", "C.UTF-8"), ("TERM", "xterm"), ("COLUMNS", "1000")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = child.map_err(|error| error.to_string())?;
    let (mut mouth, mut ear) = (child.stdin.take(), child.stdout.take().expect("it is piped"));
    let (mut said, mut heard, mut unasked) = (Vec::new(), 0, secrets.to_vec());
    let mut stuck = None;
    let mut piece = [0; 512];
    while let Ok(size @ 1..) = ear.read(&mut piece) {
        said.extend(&piece[..size]);
        while let Some((asked, length)) = question(&said[heard..]) {
            heard += length;
            match (unasked.iter().position(|(name, _)| *name == asked), &mut mouth) {
                (Some(at), Some(mouth)) => {
                    let _ = writeln!(mouth, "{}", unasked.swap_remove(at).1);
                }
                _ => {
                    stuck.get_or_insert(asked);
                    mouth = None;
                }
            }
        }
    }
    let answer = child.wait_with_output().map_err(|error| error.to_string())?;
    match stuck {
        _ if answer.status.success() => Ok(true),
        Some(asked) if secrets.iter().any(|(name, _)| *name == asked) => Ok(false),
        Some(_) => Err(say(ONE_TIME).into()),
        None if answer.status.code() == Some(TIMED_OUT) => Err(say(SILENT).into()),
        None => Err(reason(&answer.stderr, &answer.stdout)),
    }
}

fn question(said: &[u8]) -> Option<(String, usize)> {
    const START: &[u8] = b"(vpn.secrets.";
    const END: &[u8] = b"): ";
    let find =
        |from: usize, what: &[u8]| said[from..].windows(what.len()).position(|part| part == what).map(|at| from + at);
    let start = find(0, START)? + START.len();
    let end = find(start, END)?;
    Some((String::from_utf8_lossy(&said[start..end]).into(), end + END.len()))
}

fn drawer(door: &Door) -> [&str; 4] {
    ["service", "niri-shell-vpn", "vpn", &door.id]
}

pub fn remembered(door: &Door) -> Option<Key> {
    let find = |name: &&str| ask(&[&["secret-tool", "lookup"][..], &drawer(door), &["secret", name]].concat());
    let secrets = door.secrets.iter().map(find).collect::<Option<_>>()?;
    Some(Key { user: door.user.clone().unwrap_or_default(), secrets, keep: true })
}

fn remember(door: &Door, name: &str, secret: &str) -> bool {
    let label = format!("VPN {}", door.name);
    let child = Command::new("secret-tool")
        .args(["store", "--label", &label])
        .args(drawer(door))
        .args(["secret", name])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    child.is_ok_and(|mut child| {
        let told = child.stdin.take().is_some_and(|mut stdin| stdin.write_all(secret.as_bytes()).is_ok());
        child.wait().is_ok_and(|ended| ended.success()) && told
    })
}

fn forget_key(door: &Door) {
    let _ = tell(&words(&[&["secret-tool", "clear"][..], &drawer(door)].concat()));
}

pub fn remove(name: &str) -> Result<(), String> {
    let door = door(name);
    tell(&network::forget(name))?;
    if !door.secrets.is_empty() {
        forget_key(&door);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tunnels_that_someone_saved_are_listed() {
        let saved = "802-11-wireless:Nhà:yes\nwireguard:wg0:yes\nvpn:Công ty\\: HN:no\ntun:tailscale0:yes\n";
        let tunnel = |name: &str, on| Tunnel { name: name.into(), on };
        assert_eq!(parse(saved), [tunnel("Công ty: HN", false), tunnel("wg0", true)]);
    }

    #[test]
    fn a_vpn_says_what_it_wants_to_know() {
        let door = |said: &str| describe("Cty", said, |key| key == Path::new("/k/khoa, 1.pem"));
        let plain = door("1f27\nca = /c.pem, connection-type = password, password-flags = 1, remote = vpn.vn:1194");
        assert_eq!((plain.user.as_deref(), &plain.secrets[..], &*plain.id), (Some(""), &["password"][..], "1f27"));
        let both = door(
            "1\nconnection-type = password-tls, key = /k/khoa\\, 1.pem, password-flags = 1, username = an\\,b\\c = d",
        );
        assert_eq!((both.user.as_deref(), &both.secrets[..]), (Some("an,b\\c = d"), &["password", "cert-pass"][..]));
        let keys = door("1\nconnection-type = tls, key = /k/khac.pem");
        assert_eq!((keys.user, keys.secrets), (None, vec![]));
        let saved = door("1\nconnection-type = password, password-flags = 0, username = an");
        assert_eq!((saved.user, saved.secrets), (None, vec![]));
        assert_eq!(door("7\n").secrets, [""; 0]);
    }

    #[test]
    fn a_user_name_may_hold_any_sign() {
        let door = Door { name: "Cty".into(), user: Some("an".into()), ..Door::default() };
        assert_eq!(prepare(&door, "an"), None);
        assert_eq!(prepare(&door, r"an,b\c").unwrap()[4..], ["Cty", "+vpn.data", r"username=an\,b\\c"]);
    }

    #[test]
    fn a_sealed_key_is_marked_so_its_password_is_taken() {
        let door = |flag: &str| describe("Cty", &format!("1\nconnection-type = tls, key = /k{flag}"), |_| true);
        assert_eq!(prepare(&door(""), "").unwrap()[5..], ["+vpn.data", "cert-pass-flags=1"]);
        assert_eq!(prepare(&door(", cert-pass-flags = 1"), ""), None);
    }

    fn asked(script: &str, secrets: &[(&str, &str)]) -> Result<bool, String> {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        talk(command, secrets)
    }

    const ASK: &str = "say() { printf 'Mật khẩu (vpn.secrets.%s): ' $1; IFS= read -r $2 || exit 1; printf '•••'; }; ";

    #[test]
    fn each_question_gets_its_own_answer() {
        let script = format!("{ASK} say cert-pass k; say password p; [ \"$k$p\" = 'mở a\\b ' ]");
        assert_eq!(asked(&script, &[("password", " a\\b "), ("cert-pass", "mở")]), Ok(true));
    }

    #[test]
    fn a_refused_password_is_never_sent_twice() {
        let script = format!("{ASK} say password p; say password p; echo sent twice >&2; exit 4");
        assert_eq!(asked(&script, &[("password", "sai")]), Ok(false));
    }

    #[test]
    fn other_troubles_are_told() {
        let code = format!("{ASK} say password p; say challenge-response c");
        assert_eq!(asked(&code, &[("password", "a")]), Err(ONE_TIME.into()));
        assert_eq!(asked("echo 'Error: Timeout expired (25 seconds)' >&2; exit 3", &[]), Err(SILENT.into()));
        let gone =
            "echo 'Error: Connection activation failed: No route' >&2; echo \"Hint: use 'journalctl'\" >&2; exit 4";
        assert_eq!(asked(gone, &[]), Err("Connection activation failed: No route".into()));
    }

    #[test]
    fn the_file_tells_which_kind_it_is() {
        assert_eq!(kind(Path::new("/a/Nhà.OVPN")), Some("openvpn"));
        assert_eq!(kind(Path::new("/a/wg0.conf")), Some("wireguard"));
        assert_eq!(kind(Path::new("/a/anh.png")), None);
    }
}

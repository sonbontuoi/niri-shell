use crate::lock::{Check, Secret, Verdict, wipe};
use niri_shell_tongue::say;
use serde::Deserialize;
use serde_json::json;
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::Duration,
};

const PATIENCE: Duration = Duration::from_secs(90);
const LONGEST: usize = 64 * 1024;
const MANY: usize = 16;

#[derive(Debug, Clone, Default)]
pub(super) struct Order {
    pub login: String,
    pub exec: String,
    pub env: Vec<String>,
}

pub(super) struct Greetd<F> {
    pub socket: PathBuf,
    pub order: F,
}

impl<F: Fn() -> Order + Send + Sync + 'static> Check for Greetd<F> {
    fn check(&self, secret: Secret) -> Verdict {
        enter(&self.socket, &(self.order)(), secret)
    }

    fn may_be_empty(&self) -> bool {
        true
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Reply {
    Success,
    Error { error_type: String, description: String },
    AuthMessage { auth_message_type: String, auth_message: String },
}

fn enter(socket: &Path, order: &Order, secret: Secret) -> Verdict {
    converse(socket, order, secret).unwrap_or_else(|error| {
        eprintln!("greetd: {error}");
        Verdict::Unavailable
    })
}

fn converse(socket: &Path, order: &Order, secret: Secret) -> io::Result<Verdict> {
    let mut line = UnixStream::connect(socket)?;
    line.set_read_timeout(Some(PATIENCE))?;
    line.set_write_timeout(Some(PATIENCE))?;
    let mut secret = Some(secret);
    let mut told = None;
    ask(&mut line, &json!({"type": "cancel_session"}))?;
    let mut reply = ask(&mut line, &json!({"type": "create_session", "username": order.login}))?;
    for _ in 0..MANY {
        reply = match reply {
            Reply::Success => {
                let start = json!({"type": "start_session", "cmd": [order.exec], "env": order.env});
                return Ok(match ask(&mut line, &start)? {
                    Reply::Success => Verdict::Accepted,
                    _ => Verdict::Unavailable,
                });
            }
            Reply::Error { error_type, description } => return Ok(refusal(&error_type, &description, told)),
            Reply::AuthMessage { auth_message_type, auth_message } => match auth_message_type.as_str() {
                "secret" => match secret.take() {
                    Some(secret) if secret.text().is_empty() => {
                        return Ok(Verdict::Said(say!("Type your password first").into()));
                    }
                    Some(secret) => answer(&mut line, secret)?,
                    None => return Ok(Verdict::Unavailable),
                },
                "info" | "error" => {
                    told = Some(auth_message).filter(|text| !text.trim().is_empty()).or(told);
                    ask(&mut line, &json!({"type": "post_auth_message_response"}))?
                }
                _ => return Ok(Verdict::Unavailable),
            },
        };
    }
    Ok(Verdict::Unavailable)
}

fn refusal(kind: &str, description: &str, told: Option<String>) -> Verdict {
    match (kind, told) {
        ("auth_error", _) if description.contains("NEW_AUTHTOK_REQD") => {
            Verdict::Said(say!("This password has expired, renew it on a text console").into())
        }
        ("auth_error", Some(told)) => Verdict::Said(told.trim().to_owned()),
        ("auth_error", None) => Verdict::Rejected,
        _ => {
            eprintln!("greetd: {description}");
            Verdict::Unavailable
        }
    }
}

fn ask(line: &mut UnixStream, order: &serde_json::Value) -> io::Result<Reply> {
    talk(line, order.to_string().as_bytes())
}

fn answer(line: &mut UnixStream, secret: Secret) -> io::Result<Reply> {
    let mut body = Vec::with_capacity(secret.text().len() * 2 + 64);
    body.extend_from_slice(br#"{"type":"post_auth_message_response","response":""#);
    for byte in secret.text().bytes() {
        if matches!(byte, b'"' | b'\\') {
            body.push(b'\\');
        }
        body.push(byte);
    }
    body.extend_from_slice(b"\"}");
    drop(secret);
    let reply = talk(line, &body);
    wipe(&mut body);
    reply
}

fn talk(line: &mut UnixStream, body: &[u8]) -> io::Result<Reply> {
    line.write_all(&(body.len() as u32).to_ne_bytes())?;
    line.write_all(body)?;
    let mut size = [0; 4];
    line.read_exact(&mut size)?;
    let size = u32::from_ne_bytes(size) as usize;
    if size > LONGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut said = vec![0; size];
    line.read_exact(&mut said)?;
    Ok(serde_json::from_slice(&said)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, os::unix::net::UnixListener, thread};

    const ASK: &str = r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#;
    const LOCKED: &str = r#"{"type":"auth_message","auth_message_type":"error","auth_message":"The account is locked due to 3 failed logins."}"#;
    const FINE: &str = r#"{"type":"success"}"#;
    const WRONG: &str = r#"{"type":"error","error_type":"auth_error","description":"AUTH_ERR"}"#;
    const EXPIRED: &str = r#"{"type":"error","error_type":"auth_error","description":"NEW_AUTHTOK_REQD"}"#;
    const BROKEN: &str = r#"{"type":"error","error_type":"error","description":"hỏng"}"#;

    fn try_with(typed: &str, replies: &'static [&'static str]) -> (Verdict, Vec<serde_json::Value>) {
        let dir =
            std::env::temp_dir().join(format!("niri-shell-greetd-{}-{:?}", std::process::id(), thread::current().id()));
        let _ = std::fs::remove_file(&dir);
        let door = UnixListener::bind(&dir).unwrap();
        let served = thread::spawn(move || {
            let (mut line, _) = door.accept().unwrap();
            let mut heard = Vec::new();
            for reply in [BROKEN].iter().chain(replies) {
                let mut size = [0; 4];
                if line.read_exact(&mut size).is_err() {
                    break;
                }
                let mut body = vec![0; u32::from_ne_bytes(size) as usize];
                line.read_exact(&mut body).unwrap();
                heard.push(serde_json::from_slice(&body).unwrap());
                line.write_all(&(reply.len() as u32).to_ne_bytes()).unwrap();
                line.write_all(reply.as_bytes()).unwrap();
            }
            heard
        });
        let mut secret = Secret::default();
        secret.push(typed);
        let order = Order { login: "lan".into(), exec: "niri-session".into(), env: vec!["A=b".into()] };
        let verdict = enter(&dir, &order, secret);
        let heard = served.join().unwrap();
        std::fs::remove_file(&dir).unwrap();
        (verdict, heard)
    }

    #[test]
    fn a_right_password_starts_the_chosen_session() {
        let (verdict, heard) = try_with(r#"mậ"t\ khẩu"#, &[ASK, FINE, FINE]);
        assert_eq!(verdict, Verdict::Accepted);
        assert_eq!(heard[0], serde_json::json!({"type": "cancel_session"}));
        assert_eq!(heard[1], serde_json::json!({"type": "create_session", "username": "lan"}));
        assert_eq!(heard[2], serde_json::json!({"type": "post_auth_message_response", "response": r#"mậ"t\ khẩu"#}));
        assert_eq!(heard[3], serde_json::json!({"type": "start_session", "cmd": ["niri-session"], "env": ["A=b"]}));
    }

    #[test]
    fn nothing_starts_without_a_success() {
        let (verdict, heard) = try_with("sai", &[ASK, WRONG]);
        assert_eq!((verdict, heard.len()), (Verdict::Rejected, 3));
        assert_eq!(try_with("đúng", &[ASK, FINE, BROKEN]).0, Verdict::Unavailable);
        assert_eq!(try_with("đúng", &[ASK, "rác"]).0, Verdict::Unavailable);
        assert_eq!(try_with("đúng", &[ASK]).0, Verdict::Unavailable);
        assert_eq!(enter(Path::new("/khong/co"), &Order::default(), Secret::default()), Verdict::Unavailable);
    }

    #[test]
    fn the_reason_of_a_refusal_reaches_the_person() {
        let (verdict, heard) = try_with("sai", &[LOCKED, ASK, WRONG]);
        assert_eq!(verdict, Verdict::Said("The account is locked due to 3 failed logins.".into()));
        assert_eq!(heard[2], serde_json::json!({"type": "post_auth_message_response"}));
        assert!(matches!(try_with("đúng", &[ASK, EXPIRED]).0, Verdict::Said(why) if why.contains("expired")));
    }

    #[test]
    fn an_empty_password_is_only_for_those_without_one() {
        assert_eq!(try_with("", &[FINE, FINE]).0, Verdict::Accepted);
        let (verdict, heard) = try_with("", &[ASK]);
        assert!(matches!(verdict, Verdict::Said(why) if why.contains("password")));
        assert_eq!(heard.len(), 2);
    }

    #[test]
    fn a_second_question_never_gets_the_password_again() {
        let (verdict, heard) = try_with("đúng", &[ASK, ASK, FINE, FINE]);
        assert!(verdict != Verdict::Accepted);
        assert_eq!(heard.len(), 3);
    }
}

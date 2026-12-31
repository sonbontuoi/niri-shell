use crate::lock::{Check, Secret, Verdict};
use std::{
    io::{self, BufRead, BufReader, Write},
    net::Shutdown,
    os::unix::{fs::MetadataExt, net::UnixStream},
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::Duration,
};

const SOCKET: &str = "/run/polkit/agent-helper.socket";
const HELPER: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";

enum Connection {
    Idle,
    Socket(UnixStream),
    Child(Child),
    Closed,
}

pub(super) struct Helper {
    user: String,
    cookie: String,
    connection: Mutex<Connection>,
}

impl Helper {
    pub fn new(user: String, cookie: String) -> Self {
        Self { user, cookie, connection: Mutex::new(Connection::Idle) }
    }

    fn begin(&self, connection: Connection) -> io::Result<()> {
        let mut current = self.connection.lock().unwrap();
        if matches!(*current, Connection::Closed) {
            connection.stop();
            return Err(io::ErrorKind::Interrupted.into());
        }
        *current = connection;
        Ok(())
    }

    fn run(&self, secret: Secret) -> io::Result<Verdict> {
        if self.user.contains(['\n', '\r']) || self.cookie.contains(['\n', '\r']) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if let Ok(mut stream) = UnixStream::connect(SOCKET) {
            let timeout = Some(Duration::from_secs(60));
            stream.set_read_timeout(timeout)?;
            stream.set_write_timeout(timeout)?;
            self.begin(Connection::Socket(stream.try_clone()?))?;
            writeln!(stream, "{}", self.user)?;
            writeln!(stream, "{}", self.cookie)?;
            return Ok(converse(BufReader::new(&stream), &stream, secret));
        }
        let info = std::fs::metadata(HELPER)?;
        if info.uid() != 0 || info.mode() & 0o4000 == 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut child = Command::new(HELPER)
            .arg(&self.user)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        self.begin(Connection::Child(child))?;
        writeln!(input, "{}", self.cookie)?;
        Ok(converse(BufReader::new(output), input, secret))
    }
}

impl Check for Helper {
    fn check(&self, secret: Secret) -> Verdict {
        let verdict = self.run(secret).unwrap_or(Verdict::Unavailable);
        let mut current = self.connection.lock().unwrap();
        if matches!(*current, Connection::Closed) {
            return Verdict::Unavailable;
        }
        if let Connection::Child(mut child) = std::mem::replace(&mut *current, Connection::Idle) {
            drop(current);
            let _ = child.wait();
        }
        verdict
    }

    fn cancel(&self) {
        let connection = std::mem::replace(&mut *self.connection.lock().unwrap(), Connection::Closed);
        connection.stop();
    }
}

impl Connection {
    fn stop(self) {
        match self {
            Connection::Socket(socket) => {
                let _ = socket.shutdown(Shutdown::Both);
            }
            Connection::Child(mut child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            _ => {}
        }
    }
}

pub(super) fn converse(input: impl BufRead, mut output: impl Write, mut secret: Secret) -> Verdict {
    let mut replied = false;
    let mut input = input.take(16 * 1024);
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line).is_err() {
            break;
        }
        let Some(text) = line.strip_suffix('\n') else { break };
        match text {
            "SUCCESS" if replied => return Verdict::Accepted,
            "FAILURE" if replied => return Verdict::Rejected,
            text if text.starts_with("PAM_PROMPT_ECHO_OFF ") && !replied => {
                let result = output.write_all(secret.text().as_bytes());
                secret.clear();
                if result.is_err() || output.write_all(b"\n").is_err() || output.flush().is_err() {
                    break;
                }
                replied = true;
            }
            text if text.starts_with("PAM_ERROR_MSG ") || text.starts_with("PAM_TEXT_INFO ") => {}
            _ => break,
        }
    }
    Verdict::Unavailable
}

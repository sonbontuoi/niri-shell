use niri_shell_tongue::say;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
    Gemini,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Self::Claude => [224, 133, 100],
            Self::Codex => [94, 200, 168],
            Self::Gemini => [122, 162, 247],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub provider: Provider,
    #[serde(default)]
    pub label: String,
}

impl Account {
    pub fn named(name: &str, provider: Provider) -> Self {
        Self { name: name.to_owned(), provider, label: String::new() }
    }

    pub fn from_command(name: &str) -> Option<Self> {
        let name = name.trim();
        let provider = match name {
            _ if name.starts_with("codex") => Provider::Codex,
            _ if name.starts_with("gemini") => Provider::Gemini,
            _ => Provider::Claude,
        };
        is_plain(name).then(|| Self::named(name, provider))
    }

    pub fn shown(&self) -> &str {
        if self.label.is_empty() { &self.name } else { &self.label }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub name: String,
    pub percent: u8,
    pub resets: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub account: Account,
    pub windows: Vec<Window>,
    pub trouble: Option<String>,
}

pub type Answer = Result<Vec<Window>, String>;

impl Report {
    pub fn new(account: Account) -> Self {
        Self { account, windows: Vec::new(), trouble: None }
    }

    pub fn take(&mut self, answer: Answer) {
        match answer {
            Ok(windows) => (self.windows, self.trouble) = (windows, None),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    pub fn percent(&self) -> Option<u8> {
        self.windows.iter().map(|window| window.percent).max()
    }

    pub fn is_old(&self) -> bool {
        self.trouble.is_some() && !self.windows.is_empty()
    }
}

pub fn blocks(reports: &[Report]) -> Vec<(Provider, Vec<&Report>)> {
    let mut list: Vec<(Provider, Vec<&Report>)> = Vec::new();
    for report in reports {
        match list.iter_mut().find(|(provider, _)| *provider == report.account.provider) {
            Some((_, block)) => block.push(report),
            None => list.push((report.account.provider, vec![report])),
        }
    }
    list
}

fn reason(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or(say!("No answer"));
    let hidden = |word: &str| {
        let end = word.trim_end_matches([',', '.', ';', ':']).len();
        if word.contains('@') { format!("…{}", &word[end..]) } else { word.to_owned() }
    };
    let line = line.split(' ').map(hidden).collect::<Vec<_>>().join(" ");
    if line.chars().count() > 80 { line.chars().take(79).chain(['…']).collect() } else { line }
}

pub fn parse_claude(text: &str) -> Answer {
    let window = |line: &str| {
        let (name, rest) = line.strip_prefix("Current ")?.split_once(": ")?;
        let percent = rest.split_once('%')?.0.parse().ok()?;
        let resets = rest.split_once("resets ").map_or("", |(_, when)| when);
        let resets = resets.split_once(" (").map_or(resets, |(when, _)| when).to_owned();
        let name = match name {
            "session" => say!("Session").to_owned(),
            "week (all models)" => say!("Week").to_owned(),
            other => format!("{}{}", other[..1].to_uppercase(), &other[1..]),
        };
        Some(Window { name, percent, resets })
    };
    let windows: Vec<Window> = text.lines().filter_map(window).collect();
    if windows.is_empty() { Err(reason(text)) } else { Ok(windows) }
}

pub fn parse_codex(text: &str, when: impl Fn(i64) -> String) -> Answer {
    let answers = text.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    let Some(answer) = answers.into_iter().find(|answer| answer["id"] == 1) else { return Err(reason(text)) };
    if let Some(error) = answer["error"]["message"].as_str() {
        return Err(reason(error));
    }
    let limits = &answer["result"]["rateLimits"];
    let window = |value: &Value| {
        let percent = value["usedPercent"].as_f64()? as u8;
        let name = if value["windowDurationMins"].as_u64()? < 24 * 60 { say!("Session") } else { say!("Week") };
        Some(Window { name: name.into(), percent, resets: value["resetsAt"].as_i64().map(&when).unwrap_or_default() })
    };
    let windows: Vec<Window> = [&limits["primary"], &limits["secondary"]].into_iter().filter_map(window).collect();
    if windows.is_empty() { Err(say!("No limits reported").into()) } else { Ok(windows) }
}

pub fn clock(seconds: i64) -> String {
    let time = chrono::DateTime::from_timestamp(seconds, 0).unwrap_or_default().with_timezone(&chrono::Local);
    crate::calendar::written(|form| time.format(form).to_string(), "%b %-d, %-I:%M%P", "%-d/%-m, %H:%M")
        .replace(":00", "")
}

const PATIENCE: &str = "25";
const RATES: &str = r#"{"id":0,"method":"initialize","params":{"clientInfo":{"name":"niri-shell","version":"1"}}}
{"method":"initialized"}
{"id":1,"method":"account/rateLimits/read"}
"#;

fn converse(mut order: Command, said: &str, is_last: impl Fn(&str) -> bool) -> Result<String, String> {
    order.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = order.spawn().map_err(|error| error.to_string())?;
    let mut mouth = child.stdin.take();
    if let Some(mouth) = &mut mouth {
        mouth.write_all(said.as_bytes()).ok();
    }
    if said.is_empty() {
        mouth = None;
    }
    let mut heard = String::new();
    for line in child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines()).map_while(Result::ok) {
        heard += &line;
        heard.push('\n');
        if is_last(&line) {
            break;
        }
    }
    drop(mouth);
    if heard.trim().is_empty()
        && let Some(mut complaint) = child.stderr.take()
    {
        complaint.read_to_string(&mut heard).ok();
    }
    child.wait().map_err(|error| error.to_string())?;
    Ok(heard)
}

fn is_plain(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

pub fn ask(account: &Account) -> Answer {
    let name = &account.name;
    if !is_plain(name) {
        return Err(say!("Strange account name").into());
    }
    let order = |line: String| {
        let mut order = Command::new("timeout");
        order
            .args(["-k", "3", PATIENCE, "nice", "-n", "10"])
            .arg(std::env::var_os("SHELL").unwrap_or_else(|| "sh".into()));
        order.args(["-c", &line]).current_dir(std::env::temp_dir()).env("GOI_AI", "1");
        for key in ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "CLAUDECODE"] {
            order.env_remove(key);
        }
        order
    };
    match account.provider {
        Provider::Claude => {
            parse_claude(&converse(order(format!("{name} -p /usage --no-session-persistence")), "", |_| false)?)
        }
        Provider::Codex => {
            let is_rates = |line: &str| line.contains("\"id\":1");
            parse_codex(&converse(order(format!("{name} app-server")), RATES, is_rates)?, clock)
        }
        Provider::Gemini => Err(say!("Not available").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = "Warning: this sign-in ends soon.
You are currently using your subscription to power your Claude Code usage

Current session: 18% used · 2h 37m of 5h · resets Dec 30, 3:40am (Asia/Ho_Chi_Minh)
Current week (all models): 53% used · day 6 of 7 · resets Dec 31, 6pm (Asia/Ho_Chi_Minh)
Current week (Fable): 22% used · resets Dec 31, 6pm (Asia/Ho_Chi_Minh)

What's contributing to your usage?
  71%  Start fresh when you switch tasks
";
    const CODEX: &str = r#"{"id":1,"result":{"rateLimits":{"primary":{"usedPercent":4.6,"windowDurationMins":300,"resetsAt":1798586222},"secondary":{"usedPercent":18,"windowDurationMins":10080,"resetsAt":1799123273},"planType":"plus"}}}"#;

    #[test]
    fn an_account_is_known_by_its_command() {
        let maker = |name: &str| Account::from_command(name).map(|account| account.provider);
        assert_eq!(maker(" claude2 "), Some(Provider::Claude));
        assert_eq!(maker("codex3"), Some(Provider::Codex));
        assert_eq!(maker("gemini"), Some(Provider::Gemini));
        assert_eq!((maker(""), maker("claude; rm x"), maker("$(id)")), (None, None, None));
    }

    #[test]
    fn claude_windows_are_read_with_their_reset_time() {
        let windows = parse_claude(CLAUDE).unwrap();
        let brief: Vec<_> = windows.iter().map(|w| (w.name.as_str(), w.percent, w.resets.as_str())).collect();
        assert_eq!(
            brief,
            [("Session", 18, "Dec 30, 3:40am"), ("Week", 53, "Dec 31, 6pm"), ("Week (Fable)", 22, "Dec 31, 6pm")]
        );
    }

    #[test]
    fn codex_windows_are_named_by_their_length() {
        let when = |seconds: i64| format!("lúc {seconds}");
        let windows = parse_codex(&format!("{{\"id\":0,\"result\":{{}}}}\n{CODEX}\n"), when).unwrap();
        let brief: Vec<_> = windows.iter().map(|w| (w.name.as_str(), w.percent, w.resets.as_str())).collect();
        assert_eq!(brief, [("Session", 4, "lúc 1798586222"), ("Week", 18, "lúc 1799123273")]);
    }

    #[test]
    fn a_single_codex_window_is_enough() {
        let text = r#"{"id":1,"result":{"rateLimits":{"primary":{"usedPercent":61,"windowDurationMins":10080,"resetsAt":1},"secondary":null}}}"#;
        let windows = parse_codex(text, |_| String::new()).unwrap();
        assert_eq!((windows.len(), windows[0].name.as_str(), windows[0].percent), (1, "Week", 61));
    }

    #[test]
    fn strange_answers_become_a_short_reason_without_addresses() {
        assert_eq!(
            parse_claude("\nInvalid API key · Please run /login\n"),
            Err("Invalid API key · Please run /login".into())
        );
        assert_eq!(parse_claude("Hello someone@example.com, sign in"), Err("Hello …, sign in".into()));
        assert_eq!(parse_claude("  \n"), Err("No answer".into()));
        assert_eq!(
            parse_codex("{\"id\":1,\"error\":{\"message\":\"not signed in\"}}", |_| String::new()),
            Err("not signed in".into())
        );
        assert!(parse_claude(&"x".repeat(500)).unwrap_err().chars().count() <= 80);
    }

    #[test]
    fn the_ring_shows_the_tightest_window() {
        let mut report = Report::new(Account::named("claude", Provider::Claude));
        assert_eq!((report.percent(), report.is_old()), (None, false));
        report.take(parse_claude(CLAUDE));
        assert_eq!(report.percent(), Some(53));
        report.take(Err("No answer".into()));
        assert_eq!((report.percent(), report.is_old(), report.trouble.as_deref()), (Some(53), true, Some("No answer")));
        report.take(parse_claude(CLAUDE));
        assert_eq!((report.is_old(), report.trouble.as_deref()), (false, None));
    }

    fn sh(line: &str) -> Command {
        let mut order = Command::new("sh");
        order.args(["-c", line]);
        order
    }

    #[test]
    fn a_talk_ends_at_the_awaited_line() {
        let echo = "while read -r line; do echo \"got $line\"; done";
        let heard = converse(sh(echo), "one\ntwo\nthree\n", |line| line == "got two");
        assert_eq!(heard, Ok("got one\ngot two\n".to_owned()));
    }

    #[test]
    fn a_talk_without_the_awaited_line_gives_what_was_said() {
        assert_eq!(converse(sh("echo sorry"), "one\n", |_| false), Ok("sorry\n".to_owned()));
        assert_eq!(converse(sh("echo broken >&2; exit 1"), "", |_| false), Ok("broken\n".to_owned()));
    }

    #[test]
    fn only_plain_account_names_reach_the_shell() {
        let bad = Account::named("claude; rm x", Provider::Claude);
        assert_eq!(ask(&bad), Err("Strange account name".to_owned()));
    }

    #[test]
    fn accounts_come_in_blocks_by_maker() {
        let accounts = [
            Account::named("claude", Provider::Claude),
            Account::named("codex", Provider::Codex),
            Account::named("claude2", Provider::Claude),
        ];
        let reports: Vec<Report> = accounts.into_iter().map(Report::new).collect();
        let blocks: Vec<(Provider, Vec<&str>)> = blocks(&reports)
            .into_iter()
            .map(|(who, list)| (who, list.iter().map(|r| r.account.name.as_str()).collect()))
            .collect();
        assert_eq!(blocks, [(Provider::Claude, vec!["claude", "claude2"]), (Provider::Codex, vec!["codex"])]);
    }
}

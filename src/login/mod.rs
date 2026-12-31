mod greetd;
mod sessions;
pub mod setup;

use crate::{
    config::write_whole,
    lock::{self, Door, User},
};
use greetd::{Greetd, Order};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, process::Command};

const PEOPLE: std::ops::RangeInclusive<u32> = 1000..=60_000;
const OURS: &str = "niri";

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    lock::protect()?;
    let socket = std::env::var_os("GREETD_SOCK").ok_or("the login screen only runs under greetd")?;
    let listed = Command::new("getent").arg("passwd").output()?;
    let people = people(&String::from_utf8_lossy(&listed.stdout));
    let sessions = sessions::all();
    if people.is_empty() || sessions.is_empty() {
        return Err("there is no user or no session to sign in to".into());
    }
    let logins: Vec<String> = people.iter().map(|user| user.login.clone()).collect();
    let ids: Vec<String> = sessions.iter().map(|session| session.id.clone()).collect();
    let mut memory = Memory::load();
    let (person, places) = memory.places(&logins, &ids);
    let door = Door::new(people, sessions.iter().map(|session| session.name.clone()).collect(), places, person);
    let chosen = door.chosen.clone();
    let (names, now) = (logins.clone(), chosen.clone());
    let order = move || {
        let (person, session) = *now.lock().unwrap();
        let session = &sessions[session];
        Order { login: names[person].clone(), exec: session.exec.clone(), env: session.env() }
    };
    if lock::show(door, None, std::sync::Arc::new(Greetd { socket: socket.into(), order }))? {
        let (person, session) = *chosen.lock().unwrap();
        memory.keep(&logins[person], &ids[session]);
        memory.save();
    }
    Ok(())
}

fn people(listed: &str) -> Vec<User> {
    let mut found: Vec<(u32, User)> = listed
        .lines()
        .filter(|line| !["/nologin", "/false"].iter().any(|shell| line.ends_with(shell)))
        .filter_map(User::parse)
        .filter(|(uid, _)| PEOPLE.contains(uid))
        .collect();
    found.sort_by_key(|(uid, _)| *uid);
    found.into_iter().map(|(_, user)| user).collect()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    last: String,
    sessions: BTreeMap<String, String>,
}

impl Memory {
    fn path() -> Option<PathBuf> {
        std::env::var_os("XDG_STATE_HOME").map(|dir| PathBuf::from(dir).join("niri-shell-login.json"))
    }

    fn load() -> Self {
        let text = Self::path().and_then(|path| std::fs::read_to_string(path).ok());
        text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Err(error) = write_whole(&path, &serde_json::to_string(self).unwrap_or_default()) {
            eprintln!("could not remember who signed in: {error}");
        }
    }

    fn keep(&mut self, login: &str, session: &str) {
        self.last = login.to_owned();
        self.sessions.insert(login.to_owned(), session.to_owned());
    }

    fn places<L: AsRef<str>>(&self, logins: &[L], sessions: &[String]) -> (usize, Vec<usize>) {
        let at = |id: &str| sessions.iter().position(|session| session == id);
        let usual = at(OURS).unwrap_or(0);
        let place = |login: &L| self.sessions.get(login.as_ref()).and_then(|id| at(id)).unwrap_or(usual);
        let last = logins.iter().position(|login| login.as_ref() == self.last).unwrap_or(0);
        (last, logins.iter().map(place).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "root:x:0:0::/root:/bin/bash\ngreeter:x:959:959::/:/bin/bash\nminh:x:1001:1001:Minh,,,:/home/minh:/usr/bin/fish\nlan:x:1000:1000:Lan Anh:/home/lan:/bin/zsh\nmay:x:1002:1002::/:/usr/bin/nologin\nnobody:x:65534:65534::/:/usr/bin/nologin\n";

    #[test]
    fn only_real_people_are_offered() {
        let names: Vec<String> = people(LIST).into_iter().map(|user| format!("{} {}", user.login, user.name)).collect();
        assert_eq!(names, ["lan Lan Anh", "minh Minh"]);
    }

    #[test]
    fn it_remembers_who_came_last_and_where_each_person_went() {
        let sessions = ["gnome", "niri"].map(str::to_owned);
        let mut memory = Memory::default();
        assert_eq!(memory.places(&["lan", "minh"], &sessions), (0, vec![1, 1]));
        memory.keep("minh", "gnome");
        assert_eq!(memory.places(&["lan", "minh"], &sessions), (1, vec![1, 0]));
        let back: Memory = serde_json::from_str(&serde_json::to_string(&memory).unwrap()).unwrap();
        assert_eq!(back.places(&["lan"], &sessions), (0, vec![1]));
        assert_eq!(back.places(&["minh"], &["plasma".to_owned()]), (0, vec![0]));
    }
}

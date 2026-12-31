use super::User;
use crate::anim::Fade;
use std::sync::{Arc, Mutex};

pub(crate) type Chosen = Arc<Mutex<(usize, usize)>>;

pub(crate) struct Door {
    pub(super) people: Vec<User>,
    pub(super) sessions: Vec<String>,
    pub(super) person: Fade<usize>,
    pub(super) session: Fade<usize>,
    places: Vec<usize>,
    pub(crate) chosen: Chosen,
}

impl Door {
    pub fn new(people: Vec<User>, sessions: Vec<String>, places: Vec<usize>, person: usize) -> Self {
        let place = places[person];
        Self {
            people,
            sessions,
            person: Fade::new(person),
            session: Fade::new(place),
            places,
            chosen: Arc::new(Mutex::new((person, place))),
        }
    }

    pub fn of(user: User) -> Self {
        Self::new(vec![user], Vec::new(), vec![0], 0)
    }

    pub(super) fn many_people(&self) -> bool {
        self.people.len() > 1
    }

    pub(super) fn many_sessions(&self) -> bool {
        self.sessions.len() > 1
    }

    pub(super) fn turn(&mut self, by: isize) {
        let next = (self.person.now as isize + by).rem_euclid(self.people.len() as isize) as usize;
        self.person.set(next);
        self.settle();
    }

    pub(super) fn next_session(&mut self) {
        if self.many_sessions() {
            let place = &mut self.places[self.person.now];
            *place = (*place + 1) % self.sessions.len();
            self.settle();
        }
    }

    fn settle(&mut self) {
        let place = self.places[self.person.now];
        self.session.set(place);
        *self.chosen.lock().unwrap() = (self.person.now, place);
    }

    pub(super) fn step(&mut self, dt: f32, motion: bool) -> bool {
        self.person.step(dt, motion) | self.session.step(dt, motion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn door(people: usize) -> Door {
        let user = |i: usize| User { login: format!("n{i}"), name: format!("Người {i}"), face: None };
        Door::new((0..people).map(user).collect(), vec!["Niri".into(), "GNOME".into()], vec![0, 1, 0], 1)
    }

    #[test]
    fn turning_goes_round_and_brings_each_persons_own_session() {
        let mut door = door(3);
        assert_eq!(*door.chosen.lock().unwrap(), (1, 1));
        door.turn(1);
        assert_eq!(*door.chosen.lock().unwrap(), (2, 0));
        door.turn(1);
        door.turn(-1);
        assert_eq!((door.person.now, door.person.before), (2, Some(0)));
        door.next_session();
        assert_eq!(*door.chosen.lock().unwrap(), (2, 1));
        door.next_session();
        assert_eq!(*door.chosen.lock().unwrap(), (2, 0));
        assert!(door.step(0.01, true));
        while door.step(0.05, true) {}
        assert!(door.person.before.is_none() && door.session.before.is_none());
    }

    #[test]
    fn one_person_has_nobody_to_turn_to() {
        let mut door = Door::new(door(1).people, vec!["Niri".into()], vec![0], 0);
        door.turn(1);
        door.next_session();
        assert!(!door.step(0.01, true));
        assert!(!door.many_people() && !door.many_sessions());
    }
}

use super::helper::Helper;
use crate::lock::{self, Door, Prompt, User};
use std::{
    collections::HashMap,
    future::poll_fn,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    task::{Poll, Waker},
};
use zbus::{Connection, DBusError, OwnedVariant, Proxy, Variant, interface, message::Header};

const AUTHORITY: &str = "org.freedesktop.PolicyKit1";
const PATH: &str = "/org/freedesktop/PolicyKit1/AuthenticationAgent";
type Identity = (String, HashMap<String, OwnedVariant>);

pub(super) fn spoken(name: &str) -> String {
    if name.starts_with('/') {
        return name.rsplit('/').next().filter(|last| !last.is_empty()).unwrap_or(name).to_owned();
    }
    let parts: Vec<&str> = name.split('.').collect();
    let service = parts.get(2).filter(|_| parts.len() > 3 && !name.contains(' '));
    let bare = service.map(|service| service.trim_end_matches(|letter: char| letter.is_ascii_digit()));
    bare.filter(|bare| !bare.is_empty()).unwrap_or(name).to_owned()
}

pub(super) fn identity(choices: &[Identity], current: u32) -> Option<u32> {
    choices
        .iter()
        .filter(|(kind, _)| kind == "unix-user")
        .filter_map(|(_, fields)| u32::try_from(fields.get("uid")?).ok())
        .min_by_key(|id| *id != current)
}

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
enum Error {
    Failed(String),
    Cancelled(String),
    NotAuthorized(String),
}

type Reply = Result<(), Error>;

struct Agent {
    owner: Arc<OnceLock<String>>,
    pending: Mutex<Option<(String, Arc<AtomicBool>)>>,
}

impl Agent {
    fn authorize(&self, header: &Header<'_>) -> Result<(), Error> {
        if let Some(owner) = self.owner.get()
            && header.sender().is_some_and(|name| name.as_str() == owner)
        {
            return Ok(());
        }
        Err(Error::NotAuthorized("Unauthorized caller".into()))
    }
}

#[interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    #[expect(clippy::too_many_arguments)]
    async fn begin_authentication(
        &self,
        #[zbus(header)] header: Header<'_>,
        action_id: String,
        message: String,
        icon_name: String,
        details: HashMap<String, String>,
        cookie: String,
        identities: Vec<Identity>,
    ) -> Result<(), Error> {
        self.authorize(&header)?;
        let uid = identity(&identities, rustix::process::getuid().as_raw())
            .ok_or_else(|| Error::Failed("No eligible account".into()))?;
        let cancelled = Arc::new(AtomicBool::new(false));
        {
            let mut pending = self.pending.lock().unwrap();
            if pending.is_some() {
                return Err(Error::Failed("Another request is in progress".into()));
            }
            *pending = Some((cookie.clone(), cancelled.clone()));
        }
        let application = ["program", "polkit.caller", "application", "polkit.message_domain"]
            .iter()
            .filter_map(|key| details.get(*key))
            .find(|value| !value.is_empty())
            .cloned()
            .unwrap_or_else(|| {
                if icon_name.is_empty() || icon_name.starts_with("dialog-") { action_id.clone() } else { icon_name }
            });
        let result = dialog(move || {
            let user = User::lookup(uid).ok_or_else(|| Error::Failed("Account unavailable".into()))?;
            let check = Arc::new(Helper::new(user.login.clone(), cookie));
            let prompt = Prompt {
                application: spoken(&application),
                message: if message.is_empty() { action_id } else { message },
                cancelled,
            };
            match lock::show(Door::of(user), Some(prompt), check) {
                Ok(true) => Ok(()),
                Ok(false) => Err(Error::Cancelled("Authentication cancelled".into())),
                Err(_) => Err(Error::Failed("Cannot display the authentication dialog".into())),
            }
        })
        .await;
        self.pending.lock().unwrap().take();
        result
    }

    fn cancel_authentication(&self, #[zbus(header)] header: Header<'_>, cookie: String) -> Result<(), Error> {
        self.authorize(&header)?;
        let pending = self.pending.lock().unwrap();
        if let Some((_, cancelled)) = pending.as_ref().filter(|(key, _)| *key == cookie) {
            cancelled.store(true, Ordering::Release);
            return Ok(());
        }
        Err(Error::Failed("Unknown request".into()))
    }
}

async fn dialog(run: impl FnOnce() -> Reply + Send + 'static) -> Result<(), Error> {
    let state = Arc::new(Mutex::new((None, None::<Waker>)));
    let worker = state.clone();
    std::thread::Builder::new()
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
                .unwrap_or_else(|_| Err(Error::Failed("Dialog closed unexpectedly".into())));
            let mut slot = worker.lock().unwrap();
            slot.0 = Some(result);
            if let Some(waker) = slot.1.take() {
                waker.wake();
            }
        })
        .map_err(|_| Error::Failed("Cannot start the dialog".into()))?;
    poll_fn(|cx| {
        let mut slot = state.lock().unwrap();
        if let Some(reply) = slot.0.take() {
            Poll::Ready(reply)
        } else {
            slot.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    })
    .await
}

pub(super) async fn serve() -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let session = lock::guard::session_id(&bus).await?;
    let owner = Arc::new(OnceLock::new());
    let agent = Agent { owner: owner.clone(), pending: Mutex::new(None) };
    bus.object_server().at(PATH, agent).await?;
    let authority =
        Proxy::new(&bus, AUTHORITY, "/org/freedesktop/PolicyKit1/Authority", "org.freedesktop.PolicyKit1.Authority")
            .await?;
    let reply = authority.call_method("RegisterAuthenticationAgent", &registration(&session)).await?;
    let sender = reply.header().sender().ok_or(zbus::Error::MissingField)?.to_string();
    let _ = owner.set(sender);
    bus.closed().await;
    Ok(())
}

fn registration(session: &str) -> impl serde::Serialize + zbus::Type + '_ {
    let subject = ("unix-session", HashMap::from([("session-id", Variant::from(session))]));
    (subject, "C.UTF-8", PATH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::{Message, object_server::Interface};

    #[test]
    fn matches_the_polkit_registration_and_agent_signatures() {
        let msg = Message::method_call("/", "RegisterAuthenticationAgent").build(&registration("seat-test")).unwrap();
        assert_eq!(msg.body().signature().to_string_no_parens(), "(sa{sv})ss");
        let agent = Agent { owner: Arc::default(), pending: Mutex::new(None) };
        let mut xml = String::new();
        agent.introspect_to_writer(&mut xml, 0);
        for expected in ["BeginAuthentication", "CancelAuthentication", "a{ss}", "a(sa{sv})"] {
            assert!(xml.contains(expected));
        }
    }

    #[test]
    fn cancellation_checks_both_the_sender_and_cookie() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let agent = Agent {
            owner: Arc::new(OnceLock::from(":1.15".to_string())),
            pending: Mutex::new(Some(("test".to_owned(), cancelled.clone()))),
        };
        let cancel = |sender: &str, cookie: &str| {
            let msg = Message::method_call(PATH, "CancelAuthentication").sender(sender).build(&(cookie,)).unwrap();
            agent.cancel_authentication(msg.header(), cookie.to_string())
        };
        assert!(cancel(":1.16", "test").is_err());
        assert!(cancel(":1.15", "other").is_err());
        assert!(!cancelled.load(Ordering::Acquire));
        assert!(cancel(":1.15", "test").is_ok());
        assert!(cancelled.load(Ordering::Acquire));
    }
}

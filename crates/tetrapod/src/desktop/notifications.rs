//! Notifications with buttons, through the desktop's own service. All of them
//! share one connection, which hears every answer.

use super::{About, Choice, Notice, Order, Said, icon};
use crate::NAME;
use futures_util::StreamExt;
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::timeout;

use zbus::{Connection, Message, Proxy, Variant};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// A service that hangs must not keep the next notification.
const PATIENCE: Duration = Duration::from_secs(5);

pub async fn run(mut orders: UnboundedReceiver<Order>, said: UnboundedSender<Said>) {
    let ready = async {
        let bus = Connection::session().await?;
        serve(&bus, &icon(), &mut orders, &said).await
    };
    if let Err(error) = ready.await {
        tracing::warn!("no notifications: {error}");
        let _ = said.send(Said::NoButtons);
        // The window goes on giving orders.
        while orders.recv().await.is_some() {}
    }
}

/// The icon, which the service reads from a file. Without one it shows its own.
fn icon() -> String {
    let file = icon::file().and_then(|file| file.into_os_string().into_string().ok());
    file.unwrap_or_default()
}

/// Shows `text` and forgets it.
pub fn once(text: &str) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let shown = async {
        let bus = Connection::session().await?;
        let service = Proxy::new(&bus, SERVICE, PATH, SERVICE).await?;
        let notice = Notice {
            about: About::Trouble,
            title: NAME.to_string(),
            body: text.to_string(),
            choices: Vec::new(),
            waits: false,
        };
        // Nobody would hear a click.
        show(&service, &icon(), &Shown::default(), &notice, false, false).await
    };
    let told = runtime.map(|runtime| runtime.block_on(async { timeout(PATIENCE, shown).await }));
    match told {
        Ok(Ok(Ok(_))) => {}
        Ok(Ok(Err(error))) => tracing::warn!("a notification was not shown: {error}"),
        Ok(Err(_)) => tracing::warn!("the notification service does not answer"),
        Err(error) => tracing::warn!("a notification was not shown: {error}"),
    }
}

/// What is on the screen.
#[derive(Default)]
struct Shown {
    numbers: HashMap<About, u32>,
    choices: HashMap<u32, (About, Vec<Choice>)>,
}

async fn serve(
    bus: &Connection,
    icon: &str,
    orders: &mut UnboundedReceiver<Order>,
    said: &UnboundedSender<Said>,
) -> zbus::Result<()> {
    let service = Proxy::new(bus, SERVICE, PATH, SERVICE).await?;
    let mut signals = service.receive_all_signals().await?;
    let abilities: Vec<String> = match timeout(PATIENCE, service.call("GetCapabilities", &())).await
    {
        Ok(answer) => answer?,
        Err(_) => return Err(zbus::Error::Failure("the service does not answer".into())),
    };
    let can = |what: &str| abilities.iter().any(|ability| ability == what);
    let (has_buttons, has_markup) = (can("actions"), can("body-markup"));
    if !has_buttons {
        let _ = said.send(Said::NoButtons);
    }

    let mut shown = Shown::default();
    loop {
        tokio::select! {
            order = orders.recv() => match order {
                Some(Order::Show(notice)) => {
                    let sent = show(&service, icon, &shown, &notice, has_buttons, has_markup);
                    match timeout(PATIENCE, sent).await {
                        Ok(Ok(number)) => shown.remember(number, &notice),
                        Ok(Err(error)) => tracing::warn!("a notification was not shown: {error}"),
                        Err(_) => tracing::warn!("the notification service does not answer"),
                    }
                }
                Some(Order::TakeBack(about)) => {
                    if let Some(number) = shown.numbers.remove(&about) {
                        shown.choices.remove(&number);
                        let _ = service.call_noreply("CloseNotification", &(number,)).await;
                    }
                }
                None => return Ok(()),
            },
            signal = signals.next() => match signal {
                Some(signal) => {
                    if let Some((about, choice)) = shown.hear(&signal) {
                        let _ = said.send(Said::Chosen(about, choice));
                    }
                }
                None => return Err(zbus::Error::Failure("the session bus is gone".into())),
            },
        }
    }
}

impl Shown {
    fn remember(&mut self, number: u32, notice: &Notice) {
        if let Some(before) = self.numbers.insert(notice.about, number) {
            self.choices.remove(&before);
        }
        let choices = notice.choices.iter().map(|(choice, _)| *choice).collect();
        self.choices.insert(number, (notice.about, choices));
    }

    /// The choice that a signal of the service tells.
    fn hear(&mut self, signal: &Message) -> Option<(About, Choice)> {
        let header = signal.header();
        match header.member()?.as_str() {
            "ActionInvoked" => {
                let (number, key): (u32, String) = signal.body().deserialize().ok()?;
                let (about, choices) = self.choices.get(&number)?;
                let choice = match key.parse::<usize>() {
                    Ok(index) => *choices.get(index)?,
                    Err(_) => Choice::Open,
                };
                Some((*about, choice))
            }
            "NotificationClosed" => {
                let (number, _reason): (u32, u32) = signal.body().deserialize().ok()?;
                let (about, _) = self.choices.remove(&number)?;
                self.numbers.remove(&about);
                None
            }
            _ => None,
        }
    }
}

async fn show(
    service: &Proxy<'_>,
    icon: &str,
    shown: &Shown,
    notice: &Notice,
    has_buttons: bool,
    has_markup: bool,
) -> zbus::Result<u32> {
    // "default" is a click on the notification itself.
    let mut actions = vec!["default".to_string(), NAME.to_string()];
    for (index, (_, label)) in notice.choices.iter().enumerate() {
        actions.extend([index.to_string(), label.clone()]);
    }
    if !has_buttons {
        actions.clear();
    }
    let body = if has_markup {
        escaped(&notice.body)
    } else {
        notice.body.clone()
    };
    let hints: HashMap<&str, Variant<'_>> = HashMap::from([
        ("desktop-entry", Variant::from(icon::DESKTOP_ENTRY)),
        ("category", Variant::from("transfer")),
        ("urgency", Variant::from(1u8)),
    ]);
    // In milliseconds. 0 never ends, -1 is up to the desktop.
    let lasts = if notice.waits { 0i32 } else { -1 };
    let replaces = shown.numbers.get(&notice.about).copied().unwrap_or(0);
    let call = (
        NAME,
        replaces,
        icon,
        plain_title(&notice.title),
        body,
        actions,
        hints,
        lasts,
    );
    service.call("Notify", &call).await
}

/// The body can be read as markup, and names come from other devices: one with
/// a link in it must stay a name.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The title has no markup, but some desktops read it as if it had, and others
/// show the codes of `escaped`.
fn plain_title(text: &str) -> String {
    text.replace('<', "‹").replace('>', "›")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};
    use tokio::sync::mpsc::unbounded_channel;
    use zbus::object_server::SignalEmitter;

    type Call = (u32, String, String, String, Vec<String>, i32);

    /// A notification service that writes down what it is asked.
    #[derive(Clone, Default)]
    struct Service {
        calls: Arc<Mutex<Vec<Call>>>,
        closed: Arc<Mutex<Vec<u32>>>,
    }

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Service {
        fn get_capabilities(&self) -> Vec<String> {
            ["actions", "body", "body-markup"].map(String::from).into()
        }

        #[expect(clippy::too_many_arguments, reason = "the interface has eight")]
        fn notify(
            &self,
            _name: String,
            replaces: u32,
            icon: String,
            title: String,
            body: String,
            actions: Vec<String>,
            _hints: HashMap<String, zbus::OwnedVariant>,
            lasts: i32,
        ) -> u32 {
            let mut calls = self.calls.lock().unwrap();
            calls.push((replaces, icon, title, body, actions, lasts));
            if replaces == 0 {
                calls.len() as u32
            } else {
                replaces
            }
        }

        fn close_notification(&self, number: u32) {
            self.closed.lock().unwrap().push(number);
        }

        #[zbus(signal)]
        async fn action_invoked(
            emitter: &SignalEmitter<'_>,
            number: u32,
            key: &str,
        ) -> zbus::Result<()>;
    }

    async fn until(mut done: impl FnMut() -> bool) {
        let wait = async {
            while !done() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        timeout(Duration::from_secs(5), wait)
            .await
            .expect("in time");
    }

    #[tokio::test]
    async fn a_button_of_a_notification_is_heard() {
        let service = Service::default();
        let (ours, theirs) = UnixStream::pair().unwrap();
        let guid = zbus::Guid::generate();
        let server = zbus::connection::Builder::unix_stream(theirs)
            .server(guid)
            .p2p()
            .serve_at(PATH, service.clone())
            .build();
        let client = zbus::connection::Builder::unix_stream(ours).p2p().build();
        let (server, client) = tokio::try_join!(server, client).unwrap();

        let (orders, mut received) = unbounded_channel();
        let (said, mut heard) = unbounded_channel();
        let serving =
            tokio::spawn(async move { serve(&client, "/icon.png", &mut received, &said).await });
        let notice = Notice {
            about: About::Transfer(7),
            title: "<b>Phone</b>".into(),
            body: "a & <a href='x'>b</a>".into(),
            choices: vec![
                (Choice::Accept(7), "Accept".into()),
                (Choice::Refuse(7), "Refuse".into()),
            ],
            waits: true,
        };
        orders.send(Order::Show(notice.clone())).unwrap();
        until(|| service.calls.lock().unwrap().len() == 1).await;
        let first = service.calls.lock().unwrap()[0].clone();
        let (replaces, icon, title, body, actions, lasts) = first;
        assert_eq!((replaces, icon.as_str(), lasts), (0, "/icon.png", 0));
        assert_eq!(title, "‹b›Phone‹/b›");
        assert_eq!(body, "a &amp; &lt;a href='x'&gt;b&lt;/a&gt;");
        assert_eq!(
            actions,
            ["default", "Tetrapod", "0", "Accept", "1", "Refuse"]
        );

        let emitter = SignalEmitter::new(&server, PATH).unwrap();
        for (key, choice) in [("1", Choice::Refuse(7)), ("default", Choice::Open)] {
            Service::action_invoked(&emitter, 1, key).await.unwrap();
            let chosen = timeout(Duration::from_secs(5), heard.recv()).await.unwrap();
            assert_eq!(chosen, Some(Said::Chosen(About::Transfer(7), choice)));
        }

        // The next one takes its place, then it is taken back.
        orders.send(Order::Show(notice)).unwrap();
        until(|| service.calls.lock().unwrap().len() == 2).await;
        assert_eq!(service.calls.lock().unwrap()[1].0, 1);
        orders.send(Order::TakeBack(About::Transfer(7))).unwrap();
        until(|| *service.closed.lock().unwrap() == [1]).await;
        drop(orders);
        assert!(serving.await.unwrap().is_ok());
    }
}

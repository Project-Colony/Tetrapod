//! The lines under the name: what to do, or the one thing that is wrong. And
//! the help for a radar that stays empty.

use crate::app::{App, Card, Edit, Message, Panel};
use crate::engine::Door;
use crate::engine::state::{Phase, Reception, Request, Search, Standing};
use crate::i18n::{t, t_with};
use crate::screens::cards::needs_room;
use crate::ui::controls::{link, words};
use crate::ui::{Look, Plan};
use crate::wording;
use iced::widget::{Column, column, container, pin};
use iced::{Element, Length, Padding};

/// The way to the devices of a window without room for them.
pub const TO_LIST: &str = "to-list";

/// The category of Preferences with the port and the firewall.
const NETWORK: usize = 5;
/// The one with who can send.
const RECEPTION: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Warning,
    Error,
}

struct Line {
    text: String,
    tone: Tone,
    link: Option<(&'static str, Message)>,
}

impl Line {
    fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone,
            link: None,
        }
    }

    fn link(mut self, key: &'static str, message: Message) -> Self {
        self.link = Some((key, message));
        self
    }
}

/// Why nothing can come in, or nothing at all can be done. One cause at a time,
/// the first one hiding the others.
fn trouble(app: &App) -> Option<Line> {
    let state = &app.state;
    match &state.reception {
        Reception::NoIdentity(_) => Some(
            Line::new(Tone::Error, t("no_identity"))
                .link("see_solution", Message::Open(Panel::Identity)),
        ),
        Reception::Broken { detail } => Some(
            Line::new(Tone::Error, t_with("cannot_receive", &[("detail", detail)]))
                .link("try_again", Message::TryPortAgain),
        ),
        Reception::PortTaken { port } => {
            let port = port.to_string();
            Some(
                Line::new(Tone::Warning, t_with("port_taken", &[("port", &port)]))
                    .link("try_again", Message::TryPortAgain),
            )
        }
        Reception::Open { .. } if state.me.addresses.is_empty() => {
            Some(Line::new(Tone::Warning, t("no_network")))
        }
        _ => None,
    }
}

/// A request that another card hides.
fn waiting(app: &App) -> Option<Line> {
    let request = app.state.request.as_ref();
    let request = request.filter(|_| app.is_request_behind())?;
    Some(asks(request).link("request_show", Message::ClosePanel))
}

fn asks(request: &Request) -> Line {
    let name = [("name", request.from.name.as_str())];
    Line::new(Tone::Warning, t_with("request_behind", &name))
}

/// What waits on a card while Preferences is open.
pub fn behind_page<'a>(app: &App, look: &Look) -> Option<Element<'a, Message>> {
    let cards = app.cards();
    let (text, key) = cards.iter().find_map(|card| match card {
        Card::Request(request) => Some((asks(request), "request_show")),
        Card::Pin { transfer, .. } => {
            let name = [("name", transfer.peer.name.as_str())];
            let text = Line::new(Tone::Warning, t_with("pin_asked", &name));
            Some((text, "pin_type"))
        }
        Card::Letter(letter) => {
            let name = [("name", letter.from.name.as_str())];
            Some((Line::new(Tone::Plain, t_with("text_from", &name)), "read"))
        }
        Card::Panel(_) | Card::Result(_) => None,
    })?;
    let shown = text.link(key, Message::TogglePreferences);
    Some(line(look, shown, Length::Fill).into())
}

fn anyone_is_here(app: &App) -> bool {
    app.state.devices.iter().any(|device| device.here)
}

/// What the user can do now.
fn hint(app: &App) -> Line {
    let state = &app.state;
    let plain = |key| Line::new(Tone::Plain, t(key));
    if app.dragging {
        return plain("hint_let_go");
    }
    if state.reception == Reception::Starting {
        return plain("starting");
    }
    if state.search == Search::Neighbours {
        return plain("searching_neighbours");
    }
    if !anyone_is_here(app) {
        return plain(if state.search == Search::Calling {
            "searching"
        } else {
            nobody(app)
        });
    }
    if app.is_writing() {
        return plain("hint_text");
    }
    if let Some(running) = state.transfers.iter().find(|one| !one.is_over()) {
        let name = [("name", running.peer.name.as_str())];
        return Line::new(Tone::Plain, t_with("hint_follow", &name));
    }
    if app.has_files() && !state.parcel.sent {
        return plain("hint_send");
    }
    plain(if app.can_drop {
        "hint_drop"
    } else {
        "hint_add"
    })
}

/// Devices that are known and away are drawn: they were not lost.
pub fn nobody(app: &App) -> &'static str {
    if app.state.devices.is_empty() {
        "nobody_found"
    } else {
        "nobody_here"
    }
}

/// Something worth a second line, when the first one leaves room for it above
/// the devices.
fn aside(app: &App) -> Option<Line> {
    if waiting(app).is_some() || trouble(app).is_some() {
        return None;
    }
    let state = &app.state;
    match app.prefs.transfers.door {
        Door::Nobody => {
            let open = Message::Edit(Edit::Category(RECEPTION));
            return Some(Line::new(Tone::Plain, t("door_nobody_line")).link("change", open));
        }
        Door::Everyone | Door::Known => {}
    }
    if !anyone_is_here(app) {
        return None;
    }
    if state.firewall.is_some() && !state.reached {
        let line = Line::new(Tone::Warning, t("firewall_probably"));
        return Some(line.link("see_solution", Message::Open(Panel::Firewall)));
    }
    // Said before the first try, which would do nothing.
    let is_idle = state.parcel.items.is_empty() && state.transfers.is_empty();
    (!app.can_drop && is_idle && !needs_room(app)).then(|| Line::new(Tone::Plain, t("no_drop")))
}

/// One sentence for the icon beside the clock.
pub fn summary(app: &App) -> String {
    let mut moving = app
        .state
        .transfers
        .iter()
        .filter(|one| one.phase == Phase::Moving);
    if let Some(first) = moving.next() {
        let vars = [
            ("name", first.peer.name.as_str()),
            ("percent", &wording::percent(first.part_done())),
        ];
        return t_with("tray_moving", &vars);
    }
    if app.state.request.is_some() {
        return t("tray_asked").to_string();
    }
    if let Some(trouble) = trouble(app) {
        return trouble.text;
    }
    t(match app.prefs.transfers.door {
        Door::Everyone => "tray_ready",
        Door::Known => "tray_ready_known",
        Door::Nobody => "door_nobody_line",
    })
    .to_string()
}

fn line<'a>(look: &Look, line: Line, width: impl Into<Length>) -> Column<'a, Message> {
    let color = match line.tone {
        Tone::Plain => look.muted,
        Tone::Warning => look.warning,
        Tone::Error => look.error,
    };
    column![words(look, line.text, 13.0, color)]
        .push(line.link.map(|(key, message)| link(look, t(key), message)))
        .width(width)
}

pub fn lines<'a>(app: &App, look: &Look, plan: &Plan) -> Element<'a, Message> {
    let width = plan.words.width;
    let first = waiting(app)
        .or_else(|| trouble(app))
        .unwrap_or_else(|| hint(app));
    // The help says what to do about an empty radar, beside it or in a card.
    let is_alone = is_alone(app);
    let help = plan
        .beside()
        .filter(|_| is_alone)
        .map(|room| container(guide(app, look, room)).padding(Padding::ZERO.top(look.px(16.0))));
    let to_help = (is_alone && help.is_none())
        .then(|| link(look, t("what_to_do"), Message::Open(Panel::Guide)));
    // Large letters in a small window leave no place around the centre.
    let count = app.state.devices.len();
    let to_list = (count > 0 && plan.seats().is_empty()).then(|| {
        let label = wording::devices(count as u64);
        link(look, label, Message::Open(Panel::Others)).id(TO_LIST)
    });
    column![line(look, first, width)]
        .push(to_list)
        .push(to_help)
        .push(aside(app).map(|aside| {
            container(line(look, aside, width)).padding(Padding::ZERO.top(look.px(8.0)))
        }))
        .push(help)
        .into()
}

/// Nobody was found, and nothing looks for anybody any more.
pub fn is_alone(app: &App) -> bool {
    let state = &app.state;
    matches!(
        state.reception,
        Reception::Open { .. } | Reception::PortTaken { .. }
    ) && !state.me.addresses.is_empty()
        && state.search == Search::Idle
        && !anyone_is_here(app)
}

/// What to do when nothing is found, the easiest first.
pub fn guide<'a>(app: &App, look: &Look, width: f32) -> Element<'a, Message> {
    let say = |text: String| words(look, text, 12.0, look.muted);
    let state = &app.state;
    let knows_anyone = state
        .devices
        .iter()
        .any(|device| matches!(device.standing, Standing::Known(_)));
    let name = (!knows_anyone && !state.me.name.is_empty())
        .then(|| say(t_with("guide_name", &[("name", &state.me.name)])));
    // First: when there is one, it is the usual reason.
    let firewall = (state.firewall.is_some() && !state.reached).then(|| {
        column![
            words(look, t("guide_firewall"), 12.0, look.warning),
            link(look, t("see_solution"), Message::Open(Panel::Firewall)),
        ]
    });
    column![
        firewall,
        say(t("guide_phone").to_string()),
        column![
            link(look, t("search_again"), Message::Search),
            link(look, t("address"), Message::Open(Panel::Address)),
            link(look, t("search_neighbours"), Message::SearchNeighbours),
            say(t("search_neighbours_desc").to_string()),
        ],
    ]
    .push(name)
    .spacing(look.px(10.0))
    .width(width)
    .into()
}

/// The quiet links at the bottom left, once there are devices.
pub fn footer<'a>(app: &App, look: &Look, plan: &Plan) -> Option<Element<'a, Message>> {
    let state = &app.state;
    if !anyone_is_here(app) || state.search != Search::Idle || app.size.height < 400.0 {
        return None;
    }
    let links = column![
        link(look, t("search_again"), Message::Search),
        link(look, t("address"), Message::Open(Panel::Address)),
    ];
    let (_, bottom) = plan.card_margins();
    let y = plan.window.height - bottom - look.px(48.0);
    Some(pin(links).x(plan.margin).y(y).into())
}

/// The place of the network in Preferences, for the cards.
pub fn network() -> Message {
    Message::Edit(Edit::Category(NETWORK))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{app, calm, with_globals};
    use crate::engine::firewall;

    #[test]
    fn what_is_wrong_stands_alone_above_the_devices() {
        with_globals(|| {
            let mut state = calm();
            assert!(aside(&app(state.clone())).is_some_and(|line| line.text == t("no_drop")));

            state.firewall = Some(firewall::help("public", "192.168.1.0/24", 53317));
            state.reached = false;
            assert!(aside(&app(state.clone())).is_some_and(|line| line.tone == Tone::Warning));

            state.reception = Reception::PortTaken { port: 53317 };
            assert!(aside(&app(state)).is_none());
        });
    }
}

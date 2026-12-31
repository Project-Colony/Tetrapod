//! The lines under the name: what to do, or the one thing that is wrong. And
//! the help for a radar that stays empty.

use crate::app::{App, Card, DropsOn, Edit, Message, Panel};
use crate::engine::Door;
use crate::engine::cause::{Cause, cause};
use crate::engine::state::{Fate, Phase, Reception, Request, Search, Standing, Tunnel, Wait};
use crate::i18n::{t, t_with};
use crate::ui::controls::{link, words};
use crate::ui::plan::PROGRESS;
use crate::ui::{Look, Plan};
use crate::wording;
use iced::widget::{Column, column, container, pin, row};
use iced::{Element, Length, Padding};

/// The way to the devices of a window without room for them.
pub const TO_LIST: &str = "to-list";

/// The category of Preferences with who can send.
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
    links: Vec<(String, Message)>,
}

impl Line {
    fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone,
            links: Vec::new(),
        }
    }

    fn link(self, key: &'static str, message: Message) -> Self {
        self.link_named(t(key).to_string(), message)
    }

    fn link_named(mut self, name: String, message: Message) -> Self {
        self.links.push((name, message));
        self
    }
}

/// What is in the way, in one sentence, with what to do about it.
fn told(app: &App, cause: Cause) -> Line {
    match cause {
        Cause::NoIdentity(_) => Line::new(Tone::Error, t("no_identity"))
            .link("see_solution", Message::Open(Panel::Identity)),
        Cause::CannotListen { detail } => {
            let detail = [("detail", detail.as_str())];
            Line::new(Tone::Error, t_with("cannot_receive", &detail))
                .link("try_again", Message::TryPortAgain)
        }
        Cause::NoNetwork => Line::new(Tone::Warning, t("no_network")),
        Cause::PortTaken { port, free } => {
            let taken = [("port", &*port.to_string())];
            let line = Line::new(Tone::Warning, t_with("port_taken", &taken));
            match free {
                Some(free) => {
                    let name = t_with("port_other", &[("port", &free.to_string())]);
                    line.link_named(name, Message::UsePort(free))
                }
                None => line.link("try_again", Message::TryPortAgain),
            }
        }
        Cause::Firewall => Line::new(Tone::Warning, t("firewall_probably"))
            .link("see_solution", Message::Open(Panel::Firewall)),
        Cause::Unencrypted { address, .. } => {
            let mut plain = app.state.unencrypted.iter();
            let device = plain.find(|device| device.address == address);
            let name = device.map_or(address.as_str(), |device| device.name.as_str());
            let text = t_with("not_encrypted_line", &[("name", name)]);
            let see = Message::Open(Panel::Unencrypted(address.clone()));
            Line::new(Tone::Warning, text).link("see_solution", see)
        }
        Cause::Tunnel(tunnel) => {
            let (tone, key) = match tunnel {
                Tunnel::Tailscale => (Tone::Plain, "tailscale_line"),
                Tunnel::Other => (Tone::Warning, "tunnel_line"),
            };
            Line::new(tone, t_with(key, &[("nobody", &nobody(app))]))
        }
        Cause::Nobody => Line::new(Tone::Plain, nobody(app)),
    }
}

/// Why nothing can come in, nothing can be done or nobody is found.
fn trouble(app: &App) -> Option<Line> {
    let cause = cause(&app.state).filter(|cause| !is_beside(app, cause))?;
    Some(told(app, cause))
}

/// Whether there is something to do meanwhile: files can go to the devices that
/// are there.
fn is_beside(app: &App, cause: &Cause) -> bool {
    anyone_is_here(app) && matches!(cause, Cause::Firewall | Cause::Unencrypted { .. })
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
        Card::Pin(transfer) => {
            let name = [("name", transfer.peer.name.as_str())];
            let text = Line::new(Tone::Warning, t_with("pin_asked", &name));
            Some((text, "pin_type"))
        }
        Card::Letter(letter) => {
            let name = [("name", letter.from.name.as_str())];
            Some((Line::new(Tone::Plain, t_with("text_from", &name)), "read"))
        }
        Card::Secrets(transfer) => {
            let name = [("name", transfer.peer.name.as_str())];
            let text = Line::new(Tone::Warning, t_with("secrets_asked", &name));
            Some((text, "read"))
        }
        Card::Panel(_) | Card::Result(_) | Card::Outdated(_) | Card::Missed(_) => None,
    })?;
    let shown = text.link(key, Message::TogglePreferences);
    Some(line(look, shown, Length::Fill).into())
}

fn anyone_is_here(app: &App) -> bool {
    app.state.devices.iter().any(|device| device.here)
}

/// The devices picked with Shift, and what is sent to all of them.
fn picked(app: &App) -> Option<Line> {
    let count = app.picked.len() as u64;
    if count == 0 {
        return None;
    }
    let line = Line::new(Tone::Plain, wording::picked(count));
    Some(if app.is_writing() {
        line.link("send_text_all", Message::SendToAll)
    } else if app.has_something() {
        let files = wording::files(app.state.parcel.files());
        line.link_named(
            t_with("send_files", &[("files", &files)]),
            Message::SendToAll,
        )
    } else {
        Line::new(line.tone, format!("{}. {}", line.text, t("picked_nothing")))
    })
}

/// A parcel that leaves only if the user does something on the other device.
fn stuck(app: &App) -> Option<Line> {
    let mut transfers = app.state.transfers.iter();
    let (parcel, key) = transfers.find_map(|one| match one.wait()? {
        Wait::Stuck => Some((one, "stuck_line")),
        Wait::Blocked => Some((one, "blocked_line")),
        _ => None,
    })?;
    let name = [("name", parcel.peer.name.as_str())];
    let see = Message::Open(Panel::Device(parcel.peer.fingerprint.clone()));
    Some(Line::new(Tone::Warning, t_with(key, &name)).link("see_why", see))
}

/// What the user can do now.
fn hint(app: &App) -> Line {
    let state = &app.state;
    let plain = |key| Line::new(Tone::Plain, t(key));
    if app.is_dragging() {
        return plain(match app.drops_on {
            DropsOn::Devices => "hint_let_go_on",
            _ => "hint_let_go",
        });
    }
    if state.reception == Reception::Starting {
        return plain("starting");
    }
    if let Search::Neighbours(count) = state.search {
        let count = [("count", &*count.to_string())];
        return Line::new(Tone::Plain, t_with("searching_neighbours", &count));
    }
    if state.search == Search::Calling && !anyone_is_here(app) {
        return plain("searching");
    }
    if let Some(line) = picked(app).or_else(|| stuck(app)) {
        return line;
    }
    if app.is_writing() {
        return plain("hint_text");
    }
    if let Some(running) = state.transfers.iter().find(|one| one.is_running()) {
        let name = [("name", running.peer.name.as_str())];
        return Line::new(Tone::Plain, t_with("hint_follow", &name));
    }
    if app.has_files() && state.parcel.fate == Fate::Ready {
        return plain("hint_send");
    }
    let waiting = state.transfers.iter().find_map(|one| match one.wait()? {
        Wait::Away => Some((one, "hint_parked")),
        Wait::Cut => Some((one, "hint_rest")),
        Wait::Busy => Some((one, "hint_busy")),
        _ => None,
    });
    if let Some((parcel, key)) = waiting {
        let name = [("name", parcel.peer.name.as_str())];
        return Line::new(Tone::Plain, t_with(key, &name));
    }
    // Promised only where the desktop tells of it.
    plain(match app.drops_on {
        DropsOn::Devices => "hint_drop_on",
        DropsOn::Window => "hint_drop",
        DropsOn::Nothing => "hint_add",
    })
}

/// The first line, for the tests of the window.
#[cfg(test)]
pub fn told_now(app: &App) -> String {
    hint(app).text
}

pub fn nobody(app: &App) -> String {
    // Devices that are known and away are drawn: they were not lost.
    let has_any = app.state.devices.iter().any(|device| device.kept);
    match (has_any, app.state.knocked) {
        (true, _) => t("nobody_here").to_string(),
        (false, 0) => t("nobody_found").to_string(),
        (false, count) => t_with("nobody_anywhere", &[("count", &count.to_string())]),
    }
}

/// Something worth a second line, when the first one leaves room for it above
/// the devices.
fn aside(app: &App) -> Option<Line> {
    if waiting(app).is_some() || trouble(app).is_some() {
        return None;
    }
    let state = &app.state;
    if let Some(left) = app.open_for() {
        let left = [("time", &*wording::lasting(left))];
        return Some(
            Line::new(Tone::Plain, t_with("door_open_line", &left))
                .link("door_close", Message::Moment(false)),
        );
    }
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
    if let Some(cause) = cause(state) {
        return Some(told(app, cause));
    }
    let known = state.devices.iter();
    let known = known.filter(|device| matches!(device.standing, Standing::Known(_)));
    let can_pick = app.has_something() && app.picked.is_empty() && known.count() > 1;
    let is_calm = app.panel.is_none() && state.transfers.is_empty() && !app.is_dragging();
    (can_pick && is_calm).then(|| Line::new(Tone::Plain, t("hint_several")))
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
    let waiting = app.state.transfers.iter();
    let waiting = waiting.filter(|one| one.wait().is_some()).count() as u64;
    if waiting > 0 {
        return wording::parcels_waiting(waiting);
    }
    if let Some(left) = app.open_for() {
        return t_with("door_open_line", &[("time", &wording::lasting(left))]);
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
    let links = line.links.into_iter();
    column![words(look, line.text, 13.0, color)]
        .extend(links.map(|(name, message)| link(look, name, message).into()))
        .width(width)
}

pub fn lines<'a>(app: &App, look: &Look, plan: &Plan) -> Element<'a, Message> {
    let width = plan.words.width;
    let first = waiting(app)
        .or_else(|| trouble(app))
        .unwrap_or_else(|| hint(app));
    // The help says what to do about an empty radar, beside it or in a card.
    let is_alone = is_alone(app);
    // Devices that are away can sit where it would be.
    let seats = plan.seats();
    let is_free = |room: f32| {
        let mut seated = app.seated(seats.len()).into_iter();
        !seated.any(|(seat, _)| seats[seat].x - plan.target(PROGRESS) < plan.margin + room)
    };
    let help = plan
        .beside()
        .filter(|room| is_alone && is_free(*room))
        .map(|room| {
            container(guide(app, look, plan, room)).padding(Padding::ZERO.top(look.px(16.0)))
        });
    let to_help = (is_alone && help.is_none())
        .then(|| link(look, t("what_to_do"), Message::Open(Panel::Guide)));
    // Large letters in a small window leave no place around the centre.
    let count = app.state.devices.len();
    let to_list = (count > 0 && seats.is_empty()).then(|| {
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
pub fn guide<'a>(app: &App, look: &Look, plan: &Plan, width: f32) -> Element<'a, Message> {
    let state = &app.state;
    let knows_anyone = state
        .devices
        .iter()
        .any(|device| matches!(device.standing, Standing::Known(_)));
    // One that is there and has to be changed first says so above.
    let is_found = !state.unencrypted.is_empty();
    let mut steps = Vec::new();
    if !is_found {
        steps.push(t("guide_phone").to_string());
        if !knows_anyone {
            steps.push(t_with("guide_favourite", &[("name", &state.me.name)]));
        }
    }
    let is_numbered = steps.len() > 1;
    let steps = steps.into_iter().enumerate().map(|(index, step)| {
        let number = is_numbered.then(|| words(look, format!("{}.", index + 1), 12.0, look.muted));
        let step = words(look, step, 12.0, look.text).width(Length::Fill);
        row![].push(number).push(step).spacing(look.px(6.0)).into()
    });
    let steps = Column::with_children(steps).spacing(look.px(8.0));

    // Not the reason why nobody is found: lower, and in a quieter colour.
    let is_closed = state.firewall.is_some() && !state.was_ever_reached();
    let firewall = is_closed.then(|| {
        column![
            words(look, t("guide_firewall"), 12.0, look.muted),
            link(look, t("see_solution"), Message::Open(Panel::Firewall)),
        ]
    });
    let report = link(look, t("report_open"), Message::Open(Panel::Report));
    let below = column![].push(firewall).push(report);
    column![
        steps,
        links(look, plan, "search_again"),
        below
            .spacing(look.px(6.0))
            .padding(Padding::ZERO.top(look.px(14.0))),
    ]
    .spacing(look.px(8.0))
    .width(width)
    .into()
}

/// The ways to search again. The circle with a plus is one of them, in a window
/// that has a place for it.
fn links<'a>(look: &Look, plan: &Plan, search: &'static str) -> Column<'a, Message> {
    let address = plan
        .plus()
        .is_none()
        .then(|| link(look, t("address"), Message::Open(Panel::Address)));
    column![link(look, t(search), Message::Search)].push(address)
}

/// The quiet links at the bottom left, once there are devices.
pub fn footer<'a>(app: &App, look: &Look, plan: &Plan) -> Option<Element<'a, Message>> {
    let state = &app.state;
    if !anyone_is_here(app) || state.search != Search::Idle || app.size.height < 400.0 {
        return None;
    }
    let (_, bottom) = plan.card_margins();
    let y = plan.window.height - bottom - look.px(if plan.plus().is_some() { 24.0 } else { 48.0 });
    // The user asks for every address of the network, which the search by itself
    // can have left out.
    Some(
        pin(links(look, plan, "search_others"))
            .x(plan.margin)
            .y(y)
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{app, calm, firewall, with_globals};

    #[test]
    fn what_is_wrong_stands_alone_above_the_devices() {
        with_globals(|| {
            let mut state = calm();
            state.firewall = Some(firewall());
            state.reached = false;
            assert!(aside(&app(state.clone())).is_some_and(|line| line.tone == Tone::Warning));

            // The one that hides the other says what to do in its place.
            state.reception = Reception::PortTaken {
                port: 53317,
                free: Some(53318),
            };
            let app = app(state);
            assert!(aside(&app).is_none());
            let line = trouble(&app).unwrap();
            assert!(matches!(line.links[..], [(_, Message::UsePort(53318))]));
        });
    }
}

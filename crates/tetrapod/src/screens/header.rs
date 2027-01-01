//! The head of the window (the name and the state line, or a headline), the
//! ring of light, the footer, and the help when nobody was ever found.

use crate::app::{App, Card, DropsOn, Edit, Message, Panel};
use crate::engine::Door;
use crate::engine::cause::{Cause, cause};
use crate::engine::state::{Fate, Phase, Reception, Request, Search, Standing, Tunnel, Wait};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::{self, action, button, lamp_link, link, words};
use crate::ui::deck::{ASCENT, BODY, Deck, HEAD, Head, MID, TITLE};
use crate::ui::icons::{self, Icon};
use crate::ui::press::Press;
use crate::wording;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Column, column, container, pin, row, space, text};
use iced::{Element, Length, Padding, Point, Size};
use tetrapod_scene::Scene;

/// The headline of the parcel, which opens it.
pub const HEADLINE: &str = "headline";
/// The ring on the ground, which picks files.
pub const RING: &str = "ring";
/// What waits for its device, in the footer.
pub const WAITING: &str = "waiting";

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
    // What to do with files is said in the ring on the ground.
    plain("ready_line")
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
    // On the scene, as in the design: in the colour of the names.
    let color = match line.tone {
        Tone::Plain => look.heading,
        Tone::Warning => look.warning,
        Tone::Error => look.error,
    };
    let links = line.links.into_iter();
    column![words(look, line.text, BODY, color)]
        .extend(links.map(|(name, message)| link(look, name, message).into()))
        .width(width)
}

/// The state line and what it links to, and a second line when there is room.
pub fn lines<'a>(app: &App, look: &Look, width: f32) -> Element<'a, Message> {
    let first = waiting(app)
        .or_else(|| trouble(app))
        .unwrap_or_else(|| hint(app));
    let to_help = is_alone(app).then(|| link(look, t("what_to_do"), Message::Open(Panel::Guide)));
    column![line(look, first, width)]
        .push(to_help)
        .push(aside(app).map(|aside| {
            container(line(look, aside, width)).padding(Padding::ZERO.top(look.px(6.0)))
        }))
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

/// What to do when nothing is found, the easiest first, for the card.
pub fn guide<'a>(app: &App, look: &Look, width: f32) -> Element<'a, Message> {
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
    let links = column![
        link(look, t("search_again"), Message::Search),
        link(look, t("address"), Message::Open(Panel::Address)),
    ];
    column![
        steps,
        links,
        below
            .spacing(look.px(6.0))
            .padding(Padding::ZERO.top(look.px(14.0))),
    ]
    .spacing(look.px(8.0))
    .width(width)
    .into()
}

/// Thin letters, placed on their baseline.
fn thin<'a>(look: &Look, content: impl Into<String>, size: f32, extra: bool) -> text::Text<'a> {
    text(content.into())
        .size(look.px(size).round())
        .font(look.light(extra))
        .color(look.heading)
        .wrapping(text::Wrapping::Word)
}

/// A title that carries news about the parcel, if there is one.
fn news(app: &App) -> Option<(String, String)> {
    let parcel = &app.state.parcel;
    if parcel.items.is_empty() {
        return None;
    }
    let count = parcel.files();
    let title = match parcel.fate {
        Fate::Ready => wording::files(count),
        Fate::Parked => wording::files_parked(count),
        Fate::Sent => wording::files_sent(count),
    };
    Some((title, wording::size(parcel.bytes())))
}

/// Which head the window has.
pub fn kind(app: &App) -> Head {
    if super::plates::is_empty(app) || news(app).is_some() {
        Head::News
    } else {
        Head::Name
    }
}

/// The name of the program or a headline, and the state line, at the top left.
pub fn head<'a>(app: &App, look: &Look, deck: &Deck) -> Vec<Element<'a, Message>> {
    let scene = look.on_scene();
    let side = look.px(controls::NAME_SIDE);
    // Room for the search of a small window, on the same line: its drawing,
    // its word and a gap.
    let right = deck.search.map_or(deck.right, |_| {
        let word = t(if app.state.search == Search::Idle {
            "search_word"
        } else {
            "search_busy"
        });
        let size = look.px(BODY).round();
        let word = crate::ui::fit::measure(word, look.typo.medium, size, f32::MAX).width;
        deck.right - look.px(24.0 + 10.0 + 8.0 + 16.0) - word
    });
    let width = (right - deck.line.x).max(look.px(120.0));
    let mut head = Vec::new();
    if super::plates::is_empty(app) {
        let name = controls::name(&scene, crate::NAME, MID, Message::TogglePreferences);
        head.push(
            pin(name)
                .x(deck.name.x)
                .y(Deck::top_of(deck.name.y, look.px(MID)) - look.px(2.0))
                .into(),
        );
        let title = thin(&scene, t("nobody_title"), HEAD, false);
        let title = container(title).width(deck.right - deck.headline.x);
        head.push(
            pin(title)
                .x(deck.headline.x)
                .y(Deck::top_of(deck.headline.y, look.px(HEAD)))
                .into(),
        );
        return head;
    }
    let line = lines(app, &scene, width);
    match news(app) {
        Some((title, size)) => {
            // A headline a little too long takes smaller letters before it
            // wraps, down to the size of the names on the plates.
            let room = deck.right - deck.headline.x;
            let fits = |part: f32| {
                let letters = look.px(HEAD * part).round();
                crate::ui::fit::measure(&title, look.light(false), letters, f32::MAX).width <= room
            };
            let parts = [1.0, 0.95, 0.9, 0.85, 0.8, 0.75, 0.7];
            let part = parts
                .into_iter()
                .find(|part| fits(*part))
                .unwrap_or(MID / HEAD);
            let content = column![
                thin(&scene, title, HEAD * part, false),
                words(&scene, size, BODY, scene.heading),
            ]
            .spacing(look.px(HEAD * (1.3 - ASCENT) - 1.0).max(0.0));
            let open = app.panel == Some(Panel::Parcel);
            let headline = controls::line(
                &scene,
                content,
                if open {
                    Message::ClosePanel
                } else {
                    Message::Open(Panel::Parcel)
                },
            )
            .id(HEADLINE)
            .width(Length::Shrink)
            .padding(Padding::from([look.px(2.0), side]))
            .flush(side);
            head.push(
                pin(headline)
                    .x(deck.headline.x)
                    .y(Deck::top_of(deck.headline.y, look.px(HEAD)) - look.px(2.0))
                    .into(),
            );
            // The state line goes under the headline when it says more than
            // the usual.
            let below = deck.under_headline.y + look.px(30.0);
            let is_told = waiting(app).is_some() || trouble(app).is_some();
            if is_told {
                head.push(
                    pin(container(line).width(width))
                        .x(deck.line.x)
                        .y(Deck::top_of(below, look.px(BODY)))
                        .into(),
                );
            }
        }
        None => {
            let name = controls::name(&scene, crate::NAME, TITLE, Message::TogglePreferences);
            head.push(
                pin(name)
                    .x(deck.name.x)
                    .y(Deck::top_of(deck.name.y, look.px(TITLE)) - look.px(2.0))
                    .into(),
            );
            head.push(
                pin(container(line).width(width))
                    .x(deck.line.x)
                    .y(Deck::top_of(deck.line.y, look.px(BODY)))
                    .into(),
            );
        }
    }
    if let Some(baseline) = deck.search {
        let search = search(app, &scene);
        let place = container(search).align_right(deck.right + look.px(4.0));
        head.push(
            pin(place)
                .y(Deck::top_of(baseline, look.px(BODY)) - look.px(4.0))
                .into(),
        );
    }
    head
}

/// A headline that carries news, and the line under it, where the name of the
/// program would be: "En route", "En attente".
pub fn title_and_line<'a>(
    look: &Look,
    deck: &Deck,
    (title, under): (String, String),
) -> Vec<Element<'a, Message>> {
    let scene = look.on_scene();
    let width = (deck.right - deck.headline.x).max(look.px(120.0));
    let title = container(thin(&scene, title, HEAD, false)).width(width);
    let under = container(words(&scene, under, BODY, scene.heading)).width(width);
    vec![
        pin(title)
            .x(deck.headline.x)
            .y(Deck::top_of(deck.headline.y, look.px(HEAD)))
            .into(),
        pin(under)
            .x(deck.under_headline.x)
            .y(Deck::top_of(deck.under_headline.y, look.px(BODY)))
            .into(),
    ]
}

/// F5: every address again. It cannot be pressed while it runs.
fn search<'a>(app: &App, look: &Look) -> Press<'a, Message> {
    let is_busy = app.state.search != Search::Idle;
    let word = if is_busy {
        "search_busy"
    } else {
        "search_word"
    };
    let message = (!is_busy).then_some(Message::Search);
    action(look, Icon::Again, t(word), None, message)
}

/// The words in the ring of light on the ground.
fn ring_words(app: &App) -> (Vec<String>, Icon) {
    if app.is_dragging() {
        return (vec![t("ring_later").to_string()], Icon::Drop);
    }
    if app.drops_on == DropsOn::Nothing {
        let key = crate::i18n::keys("Ctrl+V");
        let then = t_with("ring_paste_then", &[("key", key)]);
        return (vec![t("ring_paste").to_string(), then], Icon::Paste);
    }
    (vec![t("ring_drop").to_string()], Icon::Drop)
}

/// The ring of light on the ground: what to do with files, and a way to pick
/// them.
pub fn ring<'a>(app: &App, look: &Look, deck: &Deck, scene: Scene) -> Option<Element<'a, Message>> {
    let middle = deck.ring(scene)?;
    let look = look.on_scene();
    let (lines, icon) = ring_words(app);
    let ink = look.heading;
    let line = |content: String| {
        text(content)
            .size(look.px(BODY).round())
            .font(look.typo.medium)
            .color(ink)
            .wrapping(text::Wrapping::None)
    };
    let drawing = |size: f32| icons::element(icon, look.px(size), look.lamp_text(), look.px(1.6));
    let mut lines = lines.into_iter();
    let first = line(lines.next().unwrap_or_default());
    let content: Element<'a, Message> = match lines.next() {
        Some(second) => column![
            first,
            row![drawing(22.0), line(second)]
                .spacing(look.px(8.0))
                .align_y(Vertical::Center)
        ]
        .align_x(Horizontal::Center)
        .into(),
        None => column![first, drawing(20.0)]
            .align_x(Horizontal::Center)
            .spacing(look.px(2.0))
            .into(),
    };
    let size = Size::new(look.px(252.0), look.px(76.0));
    let focus = look;
    let press = Press::new(content, move |frame, status| {
        if status.hover > 0.0 || status.pressed {
            let glow = crate::ui::scene::Calm {
                middle: Point::new(frame.width() / 2.0, frame.height() / 2.0),
                half: Size::new(frame.width() / 2.0, frame.height() / 2.0),
                total: if status.pressed {
                    0.6
                } else {
                    0.25 * status.hover
                },
                fall: crate::ui::scene::Fall::Calm,
                color: focus.lamp,
            };
            crate::ui::scene::calm(frame, &glow);
        }
        if status.focused {
            let ring = iced::widget::canvas::Path::rounded_rectangle(
                Point::new(1.0, 1.0),
                Size::new(frame.width() - 2.0, frame.height() - 2.0),
                iced::border::radius(frame.height() / 2.0),
            );
            frame.stroke(
                &ring,
                iced::widget::canvas::Stroke::default()
                    .with_color(focus.ring())
                    .with_width(2.0),
            );
        }
    })
    .id(RING)
    .on_press(Message::PickFiles)
    .width(size.width)
    .height(size.height);
    Some(
        pin(press)
            .x(middle.x - 6.0 - size.width / 2.0)
            .y(middle.y + look.px(6.0) - size.height / 2.0)
            .into(),
    )
}

/// How many parcels wait for their device, and the view that shows them.
fn waiting_parcels(app: &App) -> Option<(u64, Message)> {
    let mut waiting = app
        .state
        .transfers
        .iter()
        .filter(|one| one.wait().is_some());
    waiting.next()?;
    let count = 1 + waiting.count() as u64;
    Some((count, Message::Open(Panel::Waiting)))
}

/// The ways to add files on the left, what waits and the search on the right,
/// each a drawing, a word and its key.
type Item = (Icon, String, Option<&'static str>, Option<Message>);

fn footer_items(app: &App) -> (Vec<Item>, Vec<(Item, &'static str)>) {
    let word = |key| t(key).to_string();
    let paste = Some(crate::i18n::keys("Ctrl+V"));
    let left = vec![
        (
            Icon::File,
            word("arm_files"),
            None,
            Some(Message::PickFiles),
        ),
        (
            Icon::Folder,
            word("arm_folder"),
            None,
            Some(Message::PickFolders),
        ),
        (
            Icon::Text,
            word("arm_text"),
            None,
            Some(Message::Open(Panel::Write(None))),
        ),
        (Icon::Paste, word("arm_paste"), paste, Some(Message::Paste)),
    ];
    let mut right = Vec::new();
    if let Some((count, open)) = waiting_parcels(app) {
        let words = t_with("waiting_count", &[("count", &count.to_string())]);
        right.push(((Icon::Crate, words, None, Some(open)), WAITING));
    }
    // It cannot be pressed while it runs.
    let is_busy = app.state.search != Search::Idle;
    let search = word(if is_busy {
        "search_busy"
    } else {
        "search_word"
    });
    let message = (!is_busy).then_some(Message::Search);
    right.push(((Icon::Again, search, Some("F5"), message), ""));
    (left, right)
}

/// How the footer fits its row: with its keys or not, with its drawings or
/// not, and how many lines it takes beyond the first. A wide window drops the
/// keys, then puts what waits and the search on a second line. A small window
/// has the search at its top: its four ways drop their drawings, then take
/// two lines, and what waits takes a line of its own.
pub fn footer_fits(app: &App, look: &Look, deck: &Deck) -> Fits {
    let (left, right) = footer_items(app);
    let size = look.px(BODY).round();
    let wide = |word: &str, font| crate::ui::fit::measure(word, font, size, f32::MAX).width;
    let one = |word: &str, key: Option<&str>, keys: bool| {
        look.px(24.0 + 10.0 + 8.0)
            + wide(word, look.typo.medium)
            + key
                .filter(|_| keys)
                .map_or(0.0, |key| look.px(10.0) + wide(key, look.typo.regular))
    };
    let row = deck.right - deck.left;
    if deck.small {
        // A drawing and its gap, the word; spread with at least 8 points.
        let words: f32 = left
            .iter()
            .map(|(_, word, _, _)| wide(word, look.typo.medium))
            .sum();
        let gaps = look.px(8.0) * (left.len() - 1) as f32;
        let drawings = look.px(24.0 + 10.0) * left.len() as f32;
        let waits = u8::from(waiting_parcels(app).is_some());
        return if words + gaps + drawings <= row {
            Fits {
                keys: false,
                drawings: true,
                more: waits,
            }
        } else {
            let more = u8::from(words + gaps > row) + waits;
            Fits {
                keys: false,
                drawings: false,
                more,
            }
        };
    }
    let width = |keys: bool| -> f32 {
        let items = left.iter().map(|(_, word, key, _)| one(word, *key, keys));
        let items = items.chain(
            right
                .iter()
                .map(|((_, word, key, _), _)| one(word, *key, keys)),
        );
        let count = left.len() + right.len();
        items.sum::<f32>() + deck.words_gap() * (count - 1) as f32
    };
    let keys = width(true) <= row;
    let more = u8::from(!keys && width(false) > row);
    Fits {
        keys,
        drawings: true,
        more,
    }
}

/// How the footer fits: see [`footer_fits`].
pub struct Fits {
    pub keys: bool,
    pub drawings: bool,
    pub more: u8,
}

/// The footer: the ways to add files, what waits and the search.
pub fn footer<'a>(app: &App, look: &Look, deck: &Deck) -> Element<'a, Message> {
    let scene = look.on_scene();
    let Fits {
        keys,
        drawings,
        more,
    } = footer_fits(app, look, deck);
    let (left, right) = footer_items(app);
    let gap = deck.words_gap();
    let spread = |row: iced::widget::Row<'a, Message>, index: usize| {
        if index == 0 {
            row
        } else if deck.small {
            row.push(space().width(Length::Fill))
        } else {
            row.push(space().width(gap))
        }
    };
    let waits = right.iter().any(|(_, id)| *id == WAITING);
    // A small window whose four ways do not fit puts two on each line.
    let split = deck.small && more > u8::from(waits);
    let mut first = row![].align_y(Vertical::Center);
    let mut then = row![].align_y(Vertical::Center);
    for (index, (icon, word, key, message)) in left.into_iter().enumerate() {
        let icon = drawings.then_some(icon);
        let press = action(&scene, icon, &word, key.filter(|_| keys), message);
        if split && index >= 2 {
            then = spread(then, index - 2).push(press);
        } else {
            first = spread(first, index).push(press);
        }
    }
    let mut second = row![].align_y(Vertical::Center);
    let right = right
        .into_iter()
        .filter(|(_, id)| !deck.small || *id == WAITING);
    for (index, ((icon, word, key, message), id)) in right.enumerate() {
        second = spread(second, index);
        let press = action(&scene, icon, &word, key.filter(|_| keys), message);
        second = second.push(if id.is_empty() { press } else { press.id(id) });
    }
    let side = look.px(4.0);
    let width = deck.right - deck.left + 2.0 * side;
    let bar: Element<'a, Message> = if more > 0 {
        // Its words are spread by spaces that fill: each line fills the row.
        let mut column = column![container(first).width(Length::Fill)]
            .spacing(deck.footer_line() - look.px(BODY) * 1.3 - look.px(8.0));
        if split {
            column = column.push(container(then).width(Length::Fill));
        }
        if !deck.small || waits {
            column = column.push(container(second).align_right(Length::Fill));
        }
        column.into()
    } else if deck.small {
        // Beside another space that fills, its words would get half the row.
        first.width(Length::Fill).into()
    } else {
        row![first, space().width(Length::Fill), second]
            .align_y(Vertical::Center)
            .into()
    };
    let top = Deck::top_of(deck.footer, look.px(BODY)) - look.px(4.0);
    let top = top - deck.footer_line() * f32::from(more);
    pin(container(bar).width(width))
        .x(deck.left - side)
        .y(top)
        .into()
}

/// The help when nobody was ever found, in the place of the plates.
pub fn empty<'a>(app: &App, look: &Look, deck: &Deck) -> Vec<Element<'a, Message>> {
    let scene = look.on_scene();
    let state = &app.state;
    let width = (deck.right - deck.left).min(look.px(432.0));
    let is_closed = state.firewall.is_some() && !state.was_ever_reached();
    let mut steps: Vec<(String, Option<Message>)> = vec![(t("step_open").to_string(), None)];
    if is_closed {
        steps.push((
            t("step_firewall").to_string(),
            Some(Message::Open(Panel::Firewall)),
        ));
    }
    let side_of_steps = look.px(4.0);
    let numbered = steps.into_iter().enumerate().map(|(index, (step, link))| {
        let number = text((index + 1).to_string())
            .size(look.px(MID).round())
            .font(look.typo.medium)
            .color(scene.lamp_text());
        let words = column![words(&scene, step, BODY, scene.heading).width(Length::Fill)]
            .push(link.map(|message| lamp_link(&scene, t("see_how"), message)));
        row![container(number).width(look.px(28.0)), words]
            .padding(Padding::ZERO.left(side_of_steps))
            .into()
    });
    let steps = Column::with_children(numbered)
        .spacing(look.px(14.0))
        .width(width);
    let margin = crate::ui::plate::MARGIN;
    let buttons = row![
        button(
            &scene,
            t("search_more"),
            true,
            Some(Message::Search),
            look.px(208.0) - 2.0 * margin
        ),
        button(
            &scene,
            t("add_address"),
            false,
            Some(Message::Open(Panel::Address)),
            look.px(208.0) - 2.0 * margin
        )
        .id(super::plates::ADD),
    ]
    .spacing(look.px(16.0) - 2.0 * margin)
    .wrap()
    .vertical_spacing(look.px(12.0) - 2.0 * margin);
    let side = look.px(4.0);
    let report = lamp_link(&scene, t("report_write"), Message::Open(Panel::Report));
    // From the bottom, so that longer words push the steps up and never cover
    // the buttons.
    let block = column![
        steps,
        container(buttons).padding(
            Padding::ZERO
                .left(side - margin)
                .top(look.px(36.0) - margin)
        ),
        container(report).padding(Padding::ZERO.top(look.px(27.0) - margin)),
    ]
    .width(width + 2.0 * side);
    let below = deck.window.height - (deck.footer + 0.29 * look.px(BODY) + look.px(4.0));
    // Under the headline, which can take two lines with large letters. Too
    // low a window scrolls the help.
    let size = look.px(HEAD).round();
    let title = crate::ui::fit::measure(
        t("nobody_title"),
        look.light(false),
        size,
        deck.right - deck.headline.x,
    );
    let top = Deck::top_of(deck.headline.y, look.px(HEAD)) + title.height + look.px(12.0);
    let room = (deck.window.height - below - top).max(look.px(60.0));
    let block = container(controls::scroll(&scene, block).height(Length::Shrink)).max_height(room);
    vec![
        container(block)
            .padding(Padding::ZERO.left(deck.left - side).bottom(below.max(0.0)))
            .align_bottom(Length::Fill)
            .into(),
    ]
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

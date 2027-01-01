//! Another device asks to send something.

use super::{Desk, Sheet, trust};
use crate::app::{Answer, CARD, Message, Missed, Trust};
use crate::engine::state::{Here, Offer, OfferedFile, OldFolder, Request, Standing};
use crate::i18n::{t, t_with};
use crate::ui::controls::{choice, link, one_line, pill, plain, tick, tick_part, tick_with, words};
use crate::ui::fit::{fit, measure};
use crate::ui::icons::{self, Icon};
use crate::ui::look::PANEL_TEXT;
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, column, container, row, space};
use iced::{Color, Element, Length, Padding};

/// The most lines shown: a window that draws ten thousand of them freezes.
pub const MOST_LINES: usize = 200;

/// Something has to be read on the card before an answer can be given.
pub fn is_warned(request: &Request) -> bool {
    matches!(request.standing, Standing::Impostor { .. })
}

/// What is suspicious about a device that has the name of another.
pub fn impostor_warning(known_as: Option<&str>) -> String {
    match known_as {
        Some(name) => t_with("impostor_renamed", &[("name", name)]),
        None => t("impostor_warning").to_string(),
    }
}

pub fn view<'a>(desk: &Desk<'a>, request: &'a Request) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let answer = &app.answer;

    // The name of the device, then what it wants to send, as in "Demande".
    let mut content = desk
        .column()
        .push(desk.title(&request.from.name, desk.width))
        .push(words(
            look,
            t_with("wants_to_send", &[("what", &offered(request))]),
            MID_IN_PANEL,
            look.heading,
        ));
    let mut count = 0;
    let mut is_all = true;
    match &request.offer {
        // What it says stays hidden: anybody can send one.
        Offer::Text(text) => {
            let length = wording::characters(text.chars().count() as u64);
            content = content.push(desk.below(length));
        }
        Offer::Files { files, old, .. } => {
            let taken = answer.taken(files);
            count = taken.files.len() as u64;
            is_all = taken.files.len() == files.len();
            let completes = answer.completes(request);
            content = content
                .push(space().height(look.px(12.0)))
                .push(list(desk, files))
                .push(here_already(desk, files))
                .push(old_folders(desk, old, completes))
                .push(wording::odd(files).map(|odd| words(look, odd, 12.0, look.warning)))
                .push(wording::refused_files(files).map(|text| desk.below(text)))
                .push(folder(desk, request));
        }
    }
    let code = [("code", request.from.fingerprint.code())];
    match &request.standing {
        Standing::Known(_) => {}
        Standing::Unknown => {
            content = content.push(desk.below(t_with("unknown_device", &code)));
            if request.is_guest {
                content = content.push(desk.below(t("guest_desc")));
            }
        }
        Standing::Impostor { known_as } => {
            content = content.push(desk.error(impostor_warning(known_as.as_deref())));
        }
    }
    if let Some(why) = request.because {
        content = content.push(desk.below(wording::because(why)));
    }
    if let Some(problem) = &request.problem {
        content = content.push(desk.error(wording::explain(problem)));
    }
    if answer.keeps(request) {
        content = content.push(next_times(desk, request));
    }
    let last = wording::ends_in(request.until, app.now).map(|text| desk.below(text));
    Sheet {
        foot: Some(actions(desk, request, count, is_all)),
        last,
        content,
        warns: is_warned(request) || request.problem.is_some(),
    }
}

/// What a request offers, in a few words: "18 fichiers", "Vacances", "un texte".
fn offered(request: &Request) -> String {
    match &request.offer {
        Offer::Text(_) => t("a_text").to_string(),
        Offer::Files { files, .. } => wording::offer(&Answer::default().taken(files)).0,
    }
}

/// The size of the line under the name, 20 points in the design.
const MID_IN_PANEL: f32 = crate::ui::deck::MID / crate::ui::look::PANEL_TEXT;

fn actions<'a>(
    desk: &Desk<'a>,
    request: &'a Request,
    count: u64,
    is_all: bool,
) -> (Element<'a, Message>, f32) {
    let look = &desk.look;
    let can_answer = desk.app.can_answer(request.id);
    let answer = |message| can_answer.then_some(message);
    let label = match &request.offer {
        Offer::Text(_) => t("show").to_string(),
        Offer::Files { files, .. } if files.len() == 1 => t("accept").to_string(),
        Offer::Files { .. } => t_with("accept_files", &[("files", &wording::files(count))]),
    };
    // Nothing is ticked: refusing is the way to say it.
    let has_any = is_all || count > 0;
    let yes = answer(Message::Yes(request.id)).filter(|_| has_any);
    let no = answer(Message::No(request.id));
    // The safe answer is the main one when there is a doubt.
    if is_warned(request) {
        desk.foot(
            [t("refuse"), t("accept_anyway")],
            [
                pill(look, t("refuse"), no).id(CARD),
                plain(look, t("accept_anyway"), yes),
            ],
        )
    } else if request.problem.is_some() {
        // The same folder would give the same answer, unless fewer files go.
        let other = Message::OtherFolder(request.id);
        desk.foot(
            [t("other_folder"), &label, t("refuse")],
            [
                pill(look, t("other_folder"), Some(other)).id(CARD),
                plain(look, &label, yes),
                plain(look, t("refuse"), no),
            ],
        )
    } else {
        desk.foot(
            [&label, t("refuse")],
            [
                pill(look, &label, yes).id(CARD),
                plain(look, t("refuse"), no),
            ],
        )
    }
}

/// Where the files go, the room left there, and the way to choose another
/// folder.
fn folder<'a>(desk: &Desk<'a>, request: &'a Request) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    let answer = &desk.app.answer;
    let Offer::Files {
        files,
        folder,
        free,
        old,
    } = &request.offer
    else {
        return None;
    };
    // The folder itself, when all goes into one.
    let into = match old.as_ref() {
        [one] if answer.completes(request) => folder.join(&one.name),
        [one] => folder.join(&one.new),
        _ => folder.clone(),
    };
    let taken = answer.taken(files);
    let room = free
        .filter(|_| request.problem.is_none())
        .and_then(|free| free.checked_sub(taken.bytes))
        .map(|left| desk.below(t_with("room_left", &[("size", &wording::size(left))])));
    // Already the main button when the usual folder does not do.
    let change = request
        .problem
        .is_none()
        .then(|| link(look, t("change"), Message::OtherFolder(request.id)));
    let change_width = change.as_ref().map_or(0.0, |_| {
        measure(
            t("change"),
            look.typo.medium,
            look.px(12.0).round(),
            f32::MAX,
        )
        .width
            + look.px(16.0)
    });
    let icon = look.px(24.0 / PANEL_TEXT);
    let room_for_path = desk.width - icon - look.px(10.0) - change_width;
    let path = shown_folder(&into);
    let path = one_line(
        look,
        &path,
        12.0,
        look.text,
        room_for_path.max(look.px(60.0)),
    );
    let drawing = icons::element(Icon::Folder, icon, look.muted, look.px(1.6 / PANEL_TEXT));
    let line = row![drawing, column![path].push(room).width(Length::Fill),]
        .push(change)
        .spacing(look.px(8.0))
        .align_y(Vertical::Top);
    // What is chosen for a device needs one that is known.
    let guest = request.is_guest.then(|| {
        let ticked = answer.keeps_device;
        tick(look, t("keep_known"), ticked, Message::KeepDevice)
    });
    let keeps = (answer.keeps(request) && answer.has_moved).then(|| {
        let ticked = answer.keeps_folder;
        tick(look, t("keep_folder"), ticked, Message::KeepFolder)
    });
    Some(
        column![line]
            .push(keeps)
            .push(guest)
            .spacing(look.px(5.0))
            .padding(Padding::ZERO.top(look.px(14.0)))
            .into(),
    )
}

/// A folder by its last two names, as "Téléchargements/Tetrapod".
fn shown_folder(folder: &std::path::Path) -> String {
    let mut names = folder.iter().rev().take(2).collect::<Vec<_>>();
    names.reverse();
    let names: Vec<_> = names.iter().map(|name| name.to_string_lossy()).collect();
    names.join("/")
}

/// "312 already here", with the way to take them again.
fn here_already<'a>(desk: &Desk<'a>, files: &'a [OfferedFile]) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    let already = wording::already(files)?;
    let is_all = desk.app.answer.are_ticked(files, 0);
    let label = if is_all { "take_new" } else { "take_all" };
    let first = files.iter().position(|file| file.here == Here::Already);
    let again = link(look, t(label), Message::TickAll(first.unwrap_or(0)));
    let line = row![words(look, already, 12.0, look.muted), again]
        .spacing(look.px(8.0))
        .align_y(Vertical::Center)
        .wrap()
        .vertical_spacing(0.0);
    Some(line.into())
}

/// Whether the files go into the folder that is there.
fn old_folders<'a>(
    desk: &Desk<'a>,
    old: &[OldFolder],
    completes: bool,
) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    if old.is_empty() {
        return None;
    }
    let names = |name: fn(&OldFolder) -> &String| {
        let names: Vec<String> = old.iter().map(|old| name(old).clone()).collect();
        wording::some_of(&names)
    };
    // Not wider than the card, whatever the name.
    let label = |key, name: String| {
        fit(
            &t_with(key, &[("folder", &name)]),
            look.typo.regular,
            look.px(12.0).round(),
            desk.width - look.px(20.0),
            1,
        )
    };
    let new = label("new_folder", names(|old| &old.new));
    let into = label("complete", names(|old| &old.name));
    let choices = row![
        choice(look, &new, !completes, Message::Completes(false)),
        choice(look, &into, completes, Message::Completes(true)),
    ]
    .spacing(look.px(4.0))
    .wrap()
    .vertical_spacing(look.px(4.0));
    let desc = completes.then(|| desk.below(t("complete_desc")));
    Some(
        column![container(choices).padding(Padding::ZERO.top(look.px(4.0)))]
            .push(desc)
            .spacing(look.px(3.0))
            .into(),
    )
}

/// What happens the next times that this device sends something.
fn next_times<'a>(desk: &Desk<'a>, request: &'a Request) -> Element<'a, Message> {
    let look = &desk.look;
    let answer = &desk.app.answer;
    let accept = match &request.standing {
        Standing::Known(accept) => *accept,
        _ => Default::default(),
    };
    let chosen = answer.trust.unwrap_or_else(|| trust::now(desk, accept));
    let habit = answer.habit(request, desk.app.is_completing(request));
    // Nobody would be asked where a folder goes.
    let is_told = chosen != Trust::Ask || habit || answer.habit.is_some();
    let now = t(match chosen {
        Trust::Ask => "next_ask",
        Trust::Day => "next_day",
        Trust::Month => "next_month",
        Trust::Always => "next_always",
    });
    // A choice that opens, as the list of the design.
    let is_open = answer.options;
    let opens = link(look, now, Message::Options(!is_open));
    let chevron = icons::element(
        Icon::Down,
        look.px(20.0 / PANEL_TEXT),
        look.lamp_text(),
        look.px(1.6 / PANEL_TEXT),
    );
    let line = row![
        container(words(look, t("next_time"), 12.0, look.text)).width(Length::Fill),
        opens,
        chevron,
    ]
    .align_y(Vertical::Center);
    let choices = is_open.then(|| trust::choices(look, chosen, Message::Trust));
    let habit = (is_open && is_told).then(|| trust::habit(look, habit, Message::NextCompletes));
    column![line]
        .push(choices)
        .push(habit)
        .spacing(look.px(4.0))
        .padding(Padding::ZERO.top(look.px(10.0)))
        .into()
}

/// The height of a line of the list, with its box.
fn line_height(desk: &Desk<'_>) -> f32 {
    let drawing = desk.look.px(22.0 / PANEL_TEXT);
    desk.line(12.0).max(drawing) + 2.0 * desk.look.px(5.0)
}

/// The files, each with a box, under the box that stands for all of them. One
/// box stands for those that are not shown. Seven lines are in sight, as in the
/// design, the others scroll.
fn list<'a>(desk: &Desk<'a>, files: &'a [OfferedFile]) -> Element<'a, Message> {
    let look = &desk.look;
    let answer = &desk.app.answer;
    let size = look.px(12.0).round();
    let taken = answer.taken(files);
    let all = {
        let count = t_with(
            "bytes_of",
            &[
                ("done", &wording::number(taken.files.len() as u64)),
                ("total", &wording::number(files.len() as u64)),
            ],
        );
        let label = row![
            container(words(look, count, 12.0, look.text)).width(Length::Fill),
            words(look, wording::size(taken.bytes), 12.0, look.heading).font(look.typo.medium),
        ];
        let state = if answer.are_ticked(files, 0) {
            Some(true)
        } else if taken.files.is_empty() {
            Some(false)
        } else {
            None
        };
        tick_part(look, label, state, Some(Message::TickAll(0)))
    };
    // Said once, above.
    let top = wording::top_of(files).map(|top| format!("{top}/"));
    let name = move |file: &'a OfferedFile| {
        let inside = top.as_ref().and_then(|top| file.name.strip_prefix(top));
        inside.unwrap_or(&file.name)
    };
    let drawing = look.px(22.0 / PANEL_TEXT);
    let rows = files.iter().take(MOST_LINES).enumerate().map(|(at, file)| {
        let detail = match (file.here, &file.elsewhere) {
            (Here::Already, _) => t("here_already").to_string(),
            (Here::Refused, _) => t("here_refused").to_string(),
            (Here::New, Some(folder)) => {
                let folder = wording::folder_name(folder);
                let size = wording::size(file.bytes);
                t_with("size_into", &[("size", &size), ("folder", &folder)])
            }
            (Here::New, None) => wording::size(file.bytes),
        };
        let detail_width = measure(&detail, look.typo.regular, size, f32::INFINITY).width;
        let room = desk.width - detail_width - drawing - look.px(16.0 + 9.0 + 8.0 + 8.0 + 16.0);
        let is_ticked = answer.is_ticked(at, file);
        let ink = match (file.here, file.odd) {
            (Here::Refused, _) => look.muted,
            (_, Some(_)) => look.warning,
            _ if !is_ticked => look.muted,
            _ => look.text,
        };
        let icon = icons::element(
            Icon::of_file(&file.name),
            drawing,
            look.muted,
            look.px(1.6 / PANEL_TEXT),
        );
        let label = row![
            icon,
            one_line(look, name(file), 12.0, ink, room.max(look.px(60.0))).width(Length::Fill),
            words(look, detail, 12.0, look.muted),
        ]
        .spacing(look.px(8.0))
        .align_y(Vertical::Center);
        let message = (file.here != Here::Refused).then_some(Message::Tick(at));
        tick_with(look, label, is_ticked, message).into()
    });
    let others = files.len().saturating_sub(MOST_LINES) as u64;
    let others = (others > 0).then(|| {
        let label = words(look, wording::others(others), 12.0, look.text).width(Length::Fill);
        let ticked = answer.are_ticked(files, MOST_LINES);
        tick_with(look, label, ticked, Some(Message::TickAll(MOST_LINES)))
    });
    let rows = Column::with_children(rows).push(others);
    let line = line_height(desk);
    let most = (desk.list / line).floor().clamp(1.0, 7.0) * line;
    if files.len() < 2 {
        return rows.into();
    }
    let rule = container(space().height(1.0).width(Length::Fill)).style({
        let color = Color {
            a: 0.12,
            ..look.heading
        };
        move |_theme| container::Style {
            background: Some(color.into()),
            ..container::Style::default()
        }
    });
    column![all, rule, desk.scrolled_to(rows, most)]
        .spacing(look.px(4.0))
        .into()
}

/// Nobody answered in time.
pub fn missed<'a>(desk: &Desk<'a>, missed: &'a Missed) -> Sheet<'a> {
    let look = &desk.look;
    let request = &missed.request;
    let name = [("name", request.from.name.as_str())];
    let when = missed.when.map(|when| wording::since(desk.app.now, when));
    let (what, size) = match &request.offer {
        Offer::Text(_) => (t("text_title").to_string(), None),
        Offer::Files { files, .. } => {
            let (what, size) = wording::offer(&Answer::default().taken(files));
            (what, Some(size))
        }
    };
    let detail: Vec<String> = size.into_iter().chain(when).collect();
    let content = desk
        .column()
        .push(desk.above(t_with("missed", &name)))
        .push(desk.head(&what, Message::CloseMissed))
        .push(desk.below(detail.join(", ")))
        .push(desk.below(t("missed_desc")))
        .push(desk.actions([pill(look, t("close"), Some(Message::CloseMissed)).id(CARD)]));
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

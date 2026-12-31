//! Another device asks to send something.

use super::{Desk, Sheet, trust};
use crate::app::{Answer, CARD, Message, Missed, Trust};
use crate::engine::state::{Here, Offer, OfferedFile, OldFolder, Request, Standing};
use crate::i18n::{t, t_with};
use crate::ui::controls::{choice, link, one_line, pill, plain, tick, tick_with, words};
use crate::ui::fit::{fit, measure};
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Row, column, container, row};
use iced::{Element, Length, Padding};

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

/// The question has more to say than the small card of the design.
pub fn is_long(request: &Request) -> bool {
    let has_more = match &request.offer {
        Offer::Text(_) => false,
        Offer::Files { files, old, .. } => {
            let is_plain = |file: &OfferedFile| file.here == Here::New && file.odd.is_none();
            !old.is_empty() || !files.iter().all(is_plain)
        }
    };
    has_more || is_warned(request) || request.problem.is_some() || request.because.is_some()
}

pub fn view<'a>(desk: &Desk<'a>, request: &'a Request) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let answer = &app.answer;
    let name = request.from.name.as_str();

    let above = desk.above(t_with("sends", &[("name", name)]));
    let mut content = desk.column();
    let mut count = 0;
    let mut is_all = true;
    match &request.offer {
        // What it says stays hidden: anybody can send one.
        Offer::Text(text) => {
            let length = wording::characters(text.chars().count() as u64);
            content = content
                .push(above)
                .push(desk.title(t("text_title"), desk.width))
                .push(desk.below(length));
        }
        Offer::Files {
            files, folder, old, ..
        } => {
            let taken = answer.taken(files);
            count = taken.files.len() as u64;
            is_all = taken.files.len() == files.len();
            let completes = answer.completes(request);
            let into = wording::destination(&taken, folder, old, completes);
            let (what, size) = wording::offer(&taken);
            let label = if answer.details {
                "details_less"
            } else {
                "details"
            };
            let more = link(look, t(label), Message::Details);
            content = content
                .push(
                    row![container(above).width(Length::Fill), more]
                        .spacing(look.px(8.0))
                        .align_y(Vertical::Center),
                )
                .push(desk.title(&what, desk.width))
                .push(desk.below(t_with("size_into", &[("size", &size), ("folder", &into)])))
                .push(here_already(desk, files))
                .push(old_folders(desk, old, completes))
                .push(wording::odd(files).map(|odd| words(look, odd, 12.0, look.warning)))
                .push(wording::refused_files(files).map(|text| desk.below(text)));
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
    if answer.details {
        content = content.push(details(desk, request));
    }
    content = content.push(wording::ends_in(request.until, app.now).map(|text| desk.below(text)));
    Sheet {
        foot: Some(actions(desk, request, count, is_all)),
        content,
        warns: is_warned(request) || request.problem.is_some(),
    }
}

fn actions<'a>(
    desk: &Desk<'a>,
    request: &'a Request,
    count: u64,
    is_all: bool,
) -> (Element<'a, Message>, f32) {
    let look = &desk.look;
    let can_answer = desk.app.can_answer(request.id);
    let answer = |message| can_answer.then_some(message);
    let label = match request.offer {
        Offer::Text(_) => t("show").to_string(),
        Offer::Files { .. } if is_all => t("accept").to_string(),
        Offer::Files { .. } => wording::take(count),
    };
    // Nothing is ticked: refusing is the way to say it.
    let has_any = is_all || count > 0;
    let yes = answer(Message::Yes(request.id)).filter(|_| has_any);
    let no = answer(Message::No(request.id));
    // The safe answer comes first when there is a doubt.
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

/// The files, then what is about the folder and the device: the list needs the
/// room of the card.
fn details<'a>(desk: &Desk<'a>, request: &'a Request) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    let Offer::Files { files, .. } = &request.offer else {
        return None;
    };
    let is_open = desk.app.answer.options;
    let content = column![].spacing(look.px(5.0));
    let content = if files.len() < 2 {
        content.push(options(desk, request))
    } else {
        let pages = [("details_files", false), ("details_options", true)];
        let pages = pages.map(|(key, page)| {
            choice(look, t(key), is_open == page, Message::Options(page)).into()
        });
        content
            .push(Row::with_children(pages).spacing(look.px(4.0)))
            .push(if is_open {
                options(desk, request)
            } else {
                list(desk, files)
            })
    };
    let content = content.padding(Padding::ZERO.top(look.px(6.0)));
    Some(content.into())
}

/// The folder, and what the device may do from now on.
fn options<'a>(desk: &Desk<'a>, request: &'a Request) -> Element<'a, Message> {
    let look = &desk.look;
    let answer = &desk.app.answer;
    let Offer::Files {
        files,
        folder,
        free,
        old,
    } = &request.offer
    else {
        return column![].into();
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
        .map(|left| desk.below(t_with("free_after", &[("size", &wording::size(left))])));
    let path = into.display().to_string();
    let path = one_line(look, &path, 12.0, look.text, desk.width);
    // Already the main button when the usual folder does not do.
    let other_folder = request.problem.is_none().then(|| {
        let message = Message::OtherFolder(request.id);
        link(look, t("other_folder"), message)
    });
    let guest = request.is_guest.then(|| {
        let ticked = answer.keeps_device;
        tick(look, t("keep_known"), ticked, Message::KeepDevice)
    });
    // What is chosen for a device needs one that is known.
    let stays = answer.keeps(request);
    let keeps = (stays && answer.has_moved).then(|| {
        let ticked = answer.keeps_folder;
        tick(look, t("keep_folder"), ticked, Message::KeepFolder)
    });
    column![]
        .push(path)
        .push(room)
        .push(other_folder)
        .push(keeps)
        .push(guest)
        .push(stays.then(|| next_times(desk, request)))
        .spacing(look.px(5.0))
        .into()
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
    let habit = is_told.then(|| trust::habit(look, habit, Message::NextCompletes));
    column![
        desk.below(t("trust_next")),
        trust::choices(look, chosen, Message::Trust)
    ]
    .push(habit)
    .spacing(look.px(3.0))
    .into()
}

/// The files, each with a box. One box stands for those that are not shown.
fn list<'a>(desk: &Desk<'a>, files: &'a [OfferedFile]) -> Element<'a, Message> {
    let look = &desk.look;
    let answer = &desk.app.answer;
    let all = {
        let label = words(look, t("all_files"), 12.0, look.text).width(Length::Fill);
        let ticked = answer.are_ticked(files, 0);
        tick_with(look, label, ticked, Some(Message::TickAll(0)))
    };
    // Said once, above.
    let top = wording::top_of(files).map(|top| format!("{top}/"));
    let name = move |file: &'a OfferedFile| {
        let inside = top.as_ref().and_then(|top| file.name.strip_prefix(top));
        inside.unwrap_or(&file.name)
    };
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
        let size = look.px(12.0).round();
        let detail_width = measure(&detail, look.typo.regular, size, f32::INFINITY).width;
        let room = desk.width - detail_width - look.px(16.0 + 9.0 + 8.0 + 16.0);
        let ink = match (file.here, file.odd) {
            (Here::Refused, _) => look.muted,
            (_, Some(_)) => look.warning,
            _ => look.text,
        };
        let label = row![
            one_line(look, name(file), 12.0, ink, room.max(look.px(60.0))).width(Length::Fill),
            words(look, detail, 12.0, look.muted),
        ]
        .spacing(look.px(8.0));
        let message = (file.here != Here::Refused).then_some(Message::Tick(at));
        tick_with(look, label, answer.is_ticked(at, file), message).into()
    });
    let others = files.len().saturating_sub(MOST_LINES) as u64;
    let others = (others > 0).then(|| {
        let label = words(look, wording::others(others), 12.0, look.text).width(Length::Fill);
        let ticked = answer.are_ticked(files, MOST_LINES);
        tick_with(look, label, ticked, Some(Message::TickAll(MOST_LINES)))
    });
    // It scrolls with the whole card, which leaves it more room than a list of
    // its own would have.
    column![all].extend(rows).push(others).into()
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
        content,
        warns: false,
    }
}

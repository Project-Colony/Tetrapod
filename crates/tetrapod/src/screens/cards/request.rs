//! Another device asks to send something.

use super::{Desk, Sheet};
use crate::app::{CARD, Message};
use crate::engine::state::{Offer, OfferedFile, Request, Standing};
use crate::i18n::{t, t_with};
use crate::ui::controls::{link, one_line, pill, plain, tick, words};
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, column, container, row};
use iced::{Element, Length, Padding};

/// The most lines shown: a window that draws ten thousand of them freezes.
const MOST_LINES: usize = 200;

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
    let name = request.from.name.as_str();
    let details = app.answer.details;
    let is_files = matches!(request.offer, Offer::Files { .. });

    let above = desk.above(t_with("sends", &[("name", name)]));
    let mut content = desk.column();
    match &request.offer {
        Offer::Text(text) => {
            let length = text.chars().count() as u64;
            content = content
                .push(above)
                .push(desk.title(t("text_title"), desk.width))
                .push(desk.below(t_with("characters", &[("count", &wording::number(length))])));
        }
        Offer::Files { files, bytes, .. } => {
            let folder = app.destination().unwrap_or_default();
            let folder = wording::folder_name(&folder);
            let (what, size) = wording::offer(files, *bytes);
            let label = if details { "details_less" } else { "details" };
            let more = link(look, t(label), Message::Details);
            content = content
                .push(
                    row![container(above).width(Length::Fill), more]
                        .spacing(look.px(8.0))
                        .align_y(Vertical::Center),
                )
                .push(desk.title(&what, desk.width))
                .push(desk.below(t_with("size_into", &[("size", &size), ("folder", &folder)])));
        }
    }
    let code = [("code", request.from.fingerprint.code())];
    match &request.standing {
        Standing::Known(_) => {}
        Standing::Unknown => {
            content = content.push(desk.below(t_with("unknown_device", &code)));
        }
        Standing::Impostor { known_as } => {
            content = content.push(desk.error(impostor_warning(known_as.as_deref())));
        }
    }
    if let Some(problem) = &request.problem {
        content = content.push(desk.error(wording::explain(problem)));
    }
    if details
        && let Offer::Files {
            files, bytes, free, ..
        } = &request.offer
    {
        content = content.push(more_about(desk, request, files, *bytes, *free));
    }

    let can_answer = app.can_answer(request.id);
    let answer = |message| can_answer.then_some(message);
    let label = if is_files { "accept" } else { "read" };
    let yes = answer(Message::Yes(request.id));
    let no = answer(Message::No(request.id));
    // The safe answer comes first when there is a doubt.
    let actions = if is_warned(request) {
        vec![
            pill(look, t("refuse"), no).id(CARD),
            plain(look, t("accept_anyway"), yes),
        ]
    } else if request.problem.is_some() {
        // The same folder would give the same answer.
        let other = Message::OtherFolder(request.id);
        vec![
            pill(look, t("other_folder"), Some(other)).id(CARD),
            plain(look, t(label), yes),
            plain(look, t("refuse"), no),
        ]
    } else {
        vec![
            pill(look, t(label), yes).id(CARD),
            plain(look, t("refuse"), no),
        ]
    };
    Sheet {
        content: content.push(desk.actions(actions)),
        warns: is_warned(request) || request.problem.is_some(),
    }
}

/// The list, the folder and the trust.
fn more_about<'a>(
    desk: &Desk<'a>,
    request: &'a Request,
    files: &'a [OfferedFile],
    bytes: u64,
    free: Option<u64>,
) -> Element<'a, Message> {
    let look = &desk.look;
    let app = desk.app;
    let list = (files.len() > 1).then(|| {
        let lines = files.iter().take(MOST_LINES).map(|file| {
            let size = wording::size(file.bytes);
            let room = desk.width - look.px(80.0);
            row![
                one_line(look, &file.name, 12.0, look.text, room).width(Length::Fill),
                words(look, size, 12.0, look.muted),
            ]
            .spacing(look.px(8.0))
            .into()
        });
        let others = files.len().saturating_sub(MOST_LINES) as u64;
        let others = (others > 0)
            .then(|| desk.below(t_with("and_others", &[("count", &wording::number(others))])));
        let lines = Column::with_children(lines).push(others);
        let gap = look.px(3.0);
        desk.lines(lines.spacing(gap), desk.line(12.0) + gap)
    });
    // Another folder can be on another disk: its room is known once it is
    // asked for.
    let room = free
        .filter(|_| app.answer.folder.is_none() && request.problem.is_none())
        .and_then(|free| free.checked_sub(bytes))
        .map(|left| desk.below(t_with("free_after", &[("size", &wording::size(left))])));
    let can_be_trusted = matches!(request.standing, Standing::Known(_) | Standing::Unknown);
    let always = can_be_trusted.then(|| {
        let ticked = app.answer.always;
        tick(look, t("always_accept"), ticked, Message::Always(!ticked))
    });
    // Already the main button when the usual folder does not do.
    let other_folder = request.problem.is_none().then(|| {
        let message = Message::OtherFolder(request.id);
        link(look, t("other_folder"), message)
    });
    container(
        column![]
            .push(list)
            .push(room)
            .push(other_folder)
            .push(always)
            .spacing(look.px(5.0)),
    )
    .padding(Padding::ZERO.top(look.px(6.0)))
    .into()
}

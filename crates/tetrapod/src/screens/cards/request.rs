//! Another device asks to send something.

use super::{Desk, Sheet, size_into};
use crate::app::{CARD, Message};
use crate::engine::state::{Offer, OfferedFile, Request, Standing};
use crate::i18n::{t, t_with};
use crate::ui::controls::{Sign, link, one_line, pill, plain, sign, tick, words};
use crate::wording;
use iced::widget::{Column, column, container, row};
use iced::{Element, Length, Padding};

/// The most lines shown: a window that draws ten thousand of them freezes.
const MOST_LINES: usize = 200;

/// Something has to be read on the card before an answer can be given.
pub fn is_warned(request: &Request) -> bool {
    request.standing == Standing::Impostor
}

pub fn view<'a>(desk: &Desk<'a>, request: &'a Request) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let name = request.from.name.as_str();
    let details = app.answer.details;
    let is_files = matches!(request.offer, Offer::Files { .. });

    let mut content = desk
        .column()
        .push(desk.above(t_with("sends", &[("name", name)])));
    match &request.offer {
        Offer::Text(text) => {
            let length = text.chars().count() as u64;
            content = content
                .push(desk.title(t("text_title"), desk.width))
                .push(desk.below(t_with("characters", &[("count", &wording::number(length))])));
        }
        Offer::Files { files, bytes, .. } => {
            let folder = app.destination().unwrap_or_default();
            let which = if details { Sign::Less } else { Sign::More };
            let which = sign(look, which, Message::Details);
            content = content
                .push(desk.title_with(&wording::cargo(files), which))
                .push(desk.below(size_into(*bytes, &folder)));
        }
    }
    let code = [("code", request.from.fingerprint.code())];
    match request.standing {
        Standing::Known(_) => {}
        Standing::Unknown => {
            content = content.push(desk.below(t_with("unknown_device", &code)));
        }
        Standing::Impostor => {
            content = content.push(desk.error(t("impostor_warning")));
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
        [
            pill(look, t("refuse"), no).id(CARD),
            plain(look, t("accept_anyway"), yes),
        ]
    } else {
        [
            pill(look, t(label), yes).id(CARD),
            plain(look, t("refuse"), no),
        ]
    };
    Sheet {
        content: content.push(desk.actions(actions)),
        warns: is_warned(request),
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
        desk.scrolled(lines.spacing(look.px(3.0)))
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
    container(
        column![]
            .push(list)
            .push(room)
            .push(link(
                look,
                t("other_folder"),
                Message::OtherFolder(request.id),
            ))
            .push(always)
            .spacing(look.px(5.0)),
    )
    .padding(Padding::ZERO.top(look.px(6.0)))
    .into()
}

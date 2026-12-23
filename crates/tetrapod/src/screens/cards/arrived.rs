//! What came of a transfer, and the texts that arrived.

use super::{Desk, Sheet};
use crate::app::{CARD, Letter, Message};
use crate::engine::clean::is_deceptive;
use crate::engine::state::{Direction, Phase, Transfer};
use crate::engine::weblink;
use crate::i18n::{t, t_with};
use crate::ui::controls::{link, one_line, outline, pill, plain, words};
use crate::ui::fit::fit;
use crate::ui::press::Press;
use crate::wording;
use iced::widget::{Column, container, row};
use iced::{Element, Length, Padding};

/// The failures shown. The others are counted.
const MOST_FAILURES: usize = 50;

pub fn result<'a>(desk: &Desk<'a>, transfer: &'a Transfer) -> Sheet<'a> {
    let look = &desk.look;
    let name = [("name", transfer.peer.name.as_str())];
    let is_sending = transfer.direction == Direction::Sending;
    let close = || Message::Dismiss(transfer.id);
    let what = if transfer.text.is_some() {
        t("text_title").to_string()
    } else {
        wording::what(transfer)
    };

    if let Phase::Stopped(why) = &transfer.phase {
        let above = if is_sending {
            "result_not_sent"
        } else {
            "result_not_received"
        };
        let done = transfer.files.done;
        let arrived = (is_sending && done > 0).then(|| {
            let arrived = wording::arrived(done, transfer.files.total);
            desk.below(t_with("arrived_there", &[("done", &arrived)]))
        });
        // What arrived before the cut is whole and stays.
        let kept =
            (!is_sending && !transfer.received.is_empty()).then(|| desk.below(t("result_kept")));
        let again = is_sending.then_some(Message::SendAgain(transfer.id));
        let main = match (again, &transfer.folder) {
            (Some(again), _) => {
                let key = if done > 0 { "send_rest" } else { "send_again" };
                Some(pill(look, t(key), Some(again)).id(CARD))
            }
            (None, Some(_)) if !transfer.received.is_empty() => {
                let show = Message::ShowReceived(transfer.id);
                Some(pill(look, t("show_folder"), Some(show)).id(CARD))
            }
            _ => None,
        };
        let content = desk
            .column()
            .push(desk.above(t_with(above, &name)))
            .push(desk.head(&what, close()))
            .push((transfer.failures.len() < 2).then(|| desk.error(wording::explain(why))))
            .push((transfer.failures.len() > 1).then(|| failures(desk, transfer)))
            .push(arrived)
            .push(kept)
            .push(desk.actions(main.into_iter().chain(copy_list(desk, transfer))));
        return Sheet {
            foot: None,
            content,
            warns: true,
        };
    }

    if is_sending && transfer.files.done == 0 {
        return nothing(desk, transfer);
    }
    let above = match (is_sending, transfer.is_whole()) {
        (true, true) => "result_sent",
        (true, false) => "result_partly_sent",
        (false, _) => "result_received",
    };
    let size = wording::size(transfer.bytes.done);
    let detail = match &transfer.folder {
        Some(folder) if !is_sending => {
            let folder = wording::landed(transfer, folder);
            t_with("size_in", &[("size", &size), ("folder", &folder)])
        }
        _ => size,
    };
    let failures = (!transfer.failures.is_empty()).then(|| failures(desk, transfer));
    // The choice of the other user, not something that went wrong.
    let left = transfer.left_there();
    let left = (is_sending && left > 0).then(|| desk.below(wording::left_there(left)));
    // Nobody may have been asked about these.
    let known = (transfer.known > 0).then(|| {
        row![
            words(look, wording::known_left(transfer.known), 12.0, look.muted),
            link(look, t("take_all"), Message::TakeAgain(transfer.id)),
        ]
        .spacing(look.px(8.0))
        .align_y(iced::alignment::Vertical::Center)
        .wrap()
        .vertical_spacing(0.0)
    });
    let refused = wording::refused_count(transfer.refused).map(|text| desk.below(text));
    let has_files = !is_sending && !transfer.received.is_empty();
    let show = has_files.then(|| {
        let show = Some(Message::ShowReceived(transfer.id));
        pill(look, t("show_folder"), show).id(CARD)
    });
    let copy = has_files.then(|| {
        let paths = wording::copy_paths(transfer.received.len());
        row![
            link(look, t("copy"), Message::CopyReceived(transfer.id)),
            link(look, paths, Message::CopyPaths(transfer.id)),
        ]
        .spacing(look.px(10.0))
        .wrap()
        .vertical_spacing(0.0)
    });
    // One button for all that did not go through.
    let failed = transfer.failures.len() as u64;
    let retry = is_sending && (failed > 0 || !transfer.is_whole());
    let retry = retry.then(|| {
        let label = match failed {
            0 => t("offer_again").to_string(),
            count => wording::retry(count),
        };
        pill(look, &label, Some(Message::SendAgain(transfer.id))).id(CARD)
    });
    let renewed = (!transfer.renewed.is_empty()).then(|| {
        let names = wording::some_of(&transfer.renewed);
        desk.below(t_with("result_renewed", &[("files", &names)]))
    });
    let content = desk
        .column()
        .push(desk.above(t_with(above, &name)))
        .push(desk.head(&what, close()))
        .push(desk.below(detail))
        .push(left)
        .push(known)
        .push(refused)
        .push(renewed)
        .push(failures)
        .push(
            desk.actions(
                show.into_iter()
                    .chain(retry)
                    .chain(copy_list(desk, transfer)),
            ),
        )
        .push(copy);
    Sheet {
        foot: None,
        warns: !transfer.failures.is_empty(),
        content,
    }
}

/// The device took no file, which is not a failure.
fn nothing<'a>(desk: &Desk<'a>, transfer: &'a Transfer) -> Sheet<'a> {
    let look = &desk.look;
    let name = [("name", transfer.peer.name.as_str())];
    let again = Some(Message::SendAgain(transfer.id));
    let content = desk
        .column()
        .push(desk.above(t_with("result_nothing", &name)))
        .push(desk.head(
            &wording::files(transfer.files.total),
            Message::Dismiss(transfer.id),
        ))
        .push(desk.below(t("result_nothing_desc")))
        .push(desk.actions([pill(look, t("offer_again"), again).id(CARD)]));
    Sheet {
        foot: None,
        content,
        warns: false,
    }
}

/// To look for them, or to ask someone.
fn copy_list<'a>(desk: &Desk<'a>, transfer: &Transfer) -> Option<Press<'a, Message>> {
    let lines = transfer.failures.iter();
    let lines = lines.map(|file| wording::about(&file.name, &wording::explain(&file.why)));
    let text = lines.collect::<Vec<_>>().join("\n");
    (!text.is_empty()).then(|| outline(&desk.look, t("copy_list"), Some(Message::Copy(text))))
}

fn failures<'a>(desk: &Desk<'a>, transfer: &'a Transfer) -> Column<'a, Message> {
    let look = &desk.look;
    let count = transfer.failures.len();
    let lines = transfer.failures.iter().take(MOST_FAILURES).map(|file| {
        Column::new()
            .push(one_line(look, &file.name, 12.0, look.text, desk.width))
            .push(words(look, wording::explain(&file.why), 11.0, look.muted))
            .into()
    });
    let others = count.saturating_sub(MOST_FAILURES) as u64;
    let others = (others > 0).then(|| desk.below(wording::others(others)));
    let lines = Column::with_children(lines)
        .push(others)
        .spacing(look.px(5.0));
    Column::new()
        .push(desk.error(wording::missing(count as u64)))
        .push(desk.scrolled(lines))
        .spacing(look.px(5.0))
}

/// The links of a text. Each with its whole address, since the text around it can
/// say anything, and with the way to copy it before the way to open it.
fn links<'a>(desk: &Desk<'a>, text: &str) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    let found = weblink::links(text);
    let has_any = !found.is_empty();
    let lines = found.into_iter().map(|found| {
        let host = [("host", found.host.as_str())];
        // Not wider than the card, whatever the name: its end says who it is.
        let open = fit(
            &t_with("open_link", &host),
            look.typo.regular,
            look.px(12.0).round(),
            desk.width - look.px(16.0),
            1,
        );
        let address = found.address.clone();
        Column::new()
            .push(words(look, address.clone(), 11.0, look.muted).width(Length::Fill))
            .push(
                row![
                    link(look, t("copy_link"), Message::Copy(address)),
                    link(look, open, Message::OpenLink(found)),
                ]
                .spacing(look.px(12.0))
                .wrap()
                .vertical_spacing(0.0),
            )
            .into()
    });
    let lines = Column::with_children(lines).spacing(look.px(8.0));
    has_any.then(|| {
        container(lines)
            .padding(Padding::ZERO.top(look.px(12.0)))
            .into()
    })
}

pub fn letter<'a>(desk: &Desk<'a>, letter: &'a Letter) -> Sheet<'a> {
    let look = &desk.look;
    // It can hold anything, and what is copied is what was sent.
    let is_hidden = |c: &char| is_deceptive(*c) && *c != '\n' && *c != '\t';
    let shown: String = letter.text.chars().filter(|c| !is_hidden(c)).collect();
    let has_hidden = shown.len() != letter.text.len();
    let text = words(look, shown, 13.0, look.heading).width(Length::Fill);
    let copy = if letter.copied { "copied" } else { "copy" };
    let content = desk
        .column()
        .push(desk.above(t_with("letter_from", &[("name", &letter.from.name)])))
        .push(desk.scrolled(Column::new().push(text).push(links(desk, &letter.text))))
        .push(has_hidden.then(|| desk.error(t("letter_hidden"))))
        .push(desk.actions([
            pill(look, t(copy), Some(Message::CopyLetter)).id(CARD),
            plain(look, t("close"), Some(Message::CloseLetter)),
        ]));
    Sheet {
        foot: None,
        content,
        warns: false,
    }
}

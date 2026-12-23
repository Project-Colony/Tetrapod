//! What came of a transfer, and the texts that arrived.

use super::{Desk, Sheet};
use crate::app::{CARD, Letter, Message};
use crate::engine::clean::is_deceptive;
use crate::engine::state::{Direction, Phase, Transfer};
use crate::i18n::{t, t_with};
use crate::ui::controls::{one_line, outline, pill, plain, words};
use crate::ui::press::Press;
use crate::wording;
use iced::Length;
use iced::widget::Column;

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
            (None, Some(folder)) if !transfer.received.is_empty() => {
                let show = Message::ShowFolder(folder.clone());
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
            let folder = wording::folder_name(folder);
            t_with("size_in", &[("size", &size), ("folder", &folder)])
        }
        _ => size,
    };
    let failures = (!transfer.failures.is_empty()).then(|| failures(desk, transfer));
    // The choice of the other user, not something that went wrong.
    let left = transfer.left_there();
    let left = (is_sending && left > 0).then(|| desk.below(wording::left_there(left)));
    let show = transfer.folder.clone().filter(|_| !is_sending);
    let show = show.map(|folder| {
        let show = Some(Message::ShowFolder(folder));
        pill(look, t("show_folder"), show).id(CARD)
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
        .push(renewed)
        .push(failures)
        .push(
            desk.actions(
                show.into_iter()
                    .chain(retry)
                    .chain(copy_list(desk, transfer)),
            ),
        );
    Sheet {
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
        .push(desk.actions([
            pill(look, t("close"), Some(Message::Dismiss(transfer.id))).id(CARD),
            outline(look, t("offer_again"), again),
        ]));
    Sheet {
        content,
        warns: false,
    }
}

/// To look for them, or to ask someone.
fn copy_list<'a>(desk: &Desk<'a>, transfer: &Transfer) -> Option<Press<'a, Message>> {
    let lines = transfer.failures.iter();
    let lines = lines.map(|file| format!("{}: {}", file.name, wording::explain(&file.why)));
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
        .push(desk.scrolled(text))
        .push(has_hidden.then(|| desk.error(t("letter_hidden"))))
        .push(desk.actions([
            pill(look, t(copy), Some(Message::CopyLetter)).id(CARD),
            plain(look, t("close"), Some(Message::CloseLetter)),
        ]));
    Sheet {
        content,
        warns: false,
    }
}

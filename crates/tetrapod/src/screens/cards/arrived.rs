//! The texts that arrived. What came of a transfer is told by the journey.

use super::{Desk, Sheet};
use crate::app::{CARD, Letter, Message};
use crate::engine::clean::is_deceptive;
use crate::engine::state::Transfer;
use crate::engine::weblink;
use crate::i18n::{t, t_with};
use crate::ui::controls::{link, pill, plain, words};
use crate::ui::deck::{MID, TITLE};
use crate::ui::fit::fit;
use crate::ui::look::PANEL_TEXT;
use crate::wording;
use iced::widget::{Column, container, row};
use iced::{Element, Length, Padding};

/// What did not go through, one file a line, to look for them or to ask
/// someone.
pub fn failures_text(transfer: &Transfer) -> String {
    let lines = transfer.failures.iter();
    let lines = lines.map(|file| wording::about(&file.name, &wording::explain(&file.why)));
    lines.collect::<Vec<_>>().join("\n")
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
    // A short one in the thin letters of the design, a long one to be read.
    let is_short = shown.chars().count() <= 90 && shown.lines().count() <= 4;
    let text = if is_short {
        iced::widget::text(shown)
            .size(look.px(TITLE / PANEL_TEXT).round())
            .font(look.light(false))
            .color(look.heading)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(Length::Fill)
    } else {
        words(look, shown, 13.0, look.heading).width(Length::Fill)
    };
    let copy = if letter.copied { "copied" } else { "copy" };
    let content = desk
        .column()
        .push(desk.title(&letter.from.name, desk.width))
        .push(words(look, t("letter_sub"), MID / PANEL_TEXT, look.heading))
        .push(iced::widget::space().height(look.px(12.0)))
        .push(
            desk.scrolled(
                // On a plate of metal, as in the approved picture.
                Column::new()
                    .push(desk.metal_block(text, look.lamp))
                    .push(links(desk, &letter.text))
                    .spacing(look.px(10.0)),
            ),
        )
        .push(has_hidden.then(|| desk.error(t("letter_hidden"))));
    let mut sheet = Sheet::new(content, false);
    sheet.foot = Some(desk.foot(
        [t(copy), t("close")],
        [
            pill(look, t(copy), Some(Message::CopyLetter)).id(CARD),
            plain(look, t("close"), Some(Message::CloseLetter)),
        ],
    ));
    sheet
}

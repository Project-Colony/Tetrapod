//! What the window shows, from the state of `crate::app`. Nothing here changes
//! anything.

pub mod cards;
pub mod devices;
pub mod header;
pub mod preferences;

use crate::NAME;
use crate::app::{App, Message, Notice, Undo};
use crate::ui::controls::{self, words};
use crate::ui::{Look, Plan};
use iced::alignment::Vertical;
use iced::widget::{canvas, container, pin, row, stack};
use iced::{Element, Length, Padding, border};

pub fn view(app: &App) -> Element<'_, Message> {
    let look = Look::current(app.size);
    let page = if app.page.open {
        preferences::view(app, &look)
    } else {
        radar(app, &look)
    };
    let notice = app.notice.as_ref().map(|notice| {
        let plan = Plan::new(app.size, &look);
        // On the radar, between the first lines and the devices. Where these
        // lines take the whole width, and in Preferences, at the bottom.
        let is_above = !app.page.open && !plan.narrow;
        let aside = plan.margin + plan.words.width + 8.0;
        let width = if is_above {
            app.size.width - 2.0 * aside
        } else {
            app.size.width - 28.0
        };
        let message = container(message(&look, notice, width))
            // Two lines leave the circle that adds a device alone.
            .padding(Padding::new(14.0).top(8.0))
            .center_x(Length::Fill);
        if is_above {
            message.align_top(Length::Fill)
        } else {
            message.align_bottom(Length::Fill)
        }
    });
    // The same boxes with and without a message, so that the page keeps what
    // it scrolled.
    stack![page].push(notice).into()
}

fn name<'a>(app: &App, look: &Look) -> Element<'a, Message> {
    controls::name(look, NAME, app.page.open, Message::TogglePreferences).into()
}

/// Where everything on the radar is now.
pub fn plan(app: &App, look: &Look) -> Plan {
    // Quick at the end, as things that stop by themselves are.
    let eased = |part: f32| 1.0 - (1.0 - part).powi(3);
    Plan::new(app.size, look)
        .making_room(eased(app.aside))
        .blooming(eased(app.bloom))
}

fn radar<'a>(app: &'a App, look: &Look) -> Element<'a, Message> {
    let plan = plan(app, look);
    let sky = canvas(devices::sky(app, look, &plan))
        .width(Length::Fill)
        .height(Length::Fill);
    // In the order of the keyboard. The names of the devices are read before
    // the card, which covers them in a small window.
    let mut layers = stack![sky];
    let zoom = if plan.narrow {
        0.7
    } else {
        plan.scale.min(1.5)
    };
    let top = (26.0 * zoom).min(26.0 * look.typo.scale);
    layers = layers.push(pin(name(app, look)).x(plan.margin).y(top - look.px(4.0)));
    layers = layers.push(
        pin(header::lines(app, look, &plan))
            .x(plan.margin)
            .y(top + look.px(34.0)),
    );
    for control in devices::controls(app, look, &plan) {
        layers = layers.push(control);
    }
    layers
        .push(header::footer(app, look, &plan))
        .push(cards::view(app, look, &plan))
        .into()
}

/// A message over the window.
fn message<'a>(look: &Look, notice: &Notice, width: f32) -> Element<'a, Message> {
    let over = look.over(look.body);
    let look = *look;
    let edge = if notice.is_error {
        look.error
    } else {
        look.accent
    };
    let most = width.min(look.px(560.0));
    let undo = if notice.undo.is_some() { 150.0 } else { 0.0 };
    let room = most - look.px(18.0 + 12.0 + 12.0 + 24.0 + undo);
    let text = words(&over, notice.text.clone(), 13.0, over.heading);
    let undo = notice.undo.clone().map(|undo| {
        let label = match undo {
            Undo::Path { .. } => "send_as_text",
            Undo::Parcel | Undo::Exchanges => "undo",
        };
        controls::link(&over, crate::i18n::t(label), Message::TakeBack(undo))
    });
    let line = row![container(text).max_width(room),]
        .push(undo)
        .push(controls::cross(&over, Message::DismissNotice))
        .spacing(look.px(12.0))
        .align_y(Vertical::Center);
    container(line)
        .padding(Padding::from([look.px(9.0), look.px(12.0)]).left(look.px(18.0)))
        .style(move |_theme| container::Style {
            background: Some(look.body.into()),
            border: border::rounded(look.px(14.0).min(20.0))
                .color(edge)
                .width(1.5),
            ..container::Style::default()
        })
        .into()
}

//! A window over the invented network of the tests.

pub use crate::engine::invented::*;

use super::{App, DropsOn, Message};
use crate::engine::{State, Update};
use crate::i18n::{Locale, set_locale};
use crate::preferences::Prefs;
use crate::ui::look::DRAWN_FOR;
use iced::advanced::graphics::text::font_system;
use std::borrow::Cow;
use std::sync::{Mutex, Once, PoisonError};

/// Runs `test` alone: the theme, the sizes and the language belong to the whole
/// process. It starts and ends as the design is: Kaya, in French.
pub fn with_globals<T>(test: impl FnOnce() -> T) -> T {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    static FONTS: Once = Once::new();
    let _lock = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    FONTS.call_once(|| {
        let mut fonts = font_system().write().unwrap();
        for font in colony_ui::fonts::BYTES
            .into_iter()
            .chain(crate::ui::look::LIGHT_FONTS)
        {
            fonts.load_font(Cow::Borrowed(font));
        }
    });
    let reset = || {
        Prefs::default().standard.apply();
        set_locale(Locale::Fr);
    };
    reset();
    let result = test();
    super::driver::let_go();
    reset();
    result
}

/// A window with this state, whose request can be answered.
pub fn app(state: State) -> App {
    let mut app = App {
        size: DRAWN_FOR,
        focused: true,
        has_icon: true,
        drops_on: DropsOn::Devices,
        now: Some(now()),
        ..App::default()
    };
    show(&mut app, state);
    app
}

/// Gives another state to the window, as the engine does.
pub fn show(app: &mut App, state: State) {
    let request = state.request.as_ref().map(|request| request.id);
    let _ = app.update(Message::Engine(Update::State(Box::new(state))));
    if let Some(id) = request {
        let _ = app.update(Message::Ready(id));
    }
}

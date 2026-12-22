//! What each control of the window asks of the engine and of the desktop. The
//! engine and the desktop of these tests write down what they are asked.

use super::demo::{self, LAPTOP, PHONE, TABLET, app, fingerprint, show, with_globals};
use super::driver::Driver;
use super::{App, Card, Edit, Knock, Message, Panel, Spot, control};
use crate::desktop::clipboard::Copied;
use crate::desktop::files::Picked;
use crate::desktop::{About, Choice, Desk, Order, Said};
use crate::engine::state::{Offer, Phase, Request, Standing, State, Transfer};
use crate::engine::{Accept, Command, Door, Engine, Event, Failure, Update};
use crate::i18n::t;
use crate::preferences::{self, OnClose};
use colony_ui::preferences::Change;
use iced::keyboard::key::{Code, Named};
use iced::keyboard::{Key, Modifiers};
use iced::widget::text_editor;
use std::path::PathBuf;
use tokio::sync::mpsc::UnboundedReceiver;

/// A window whose orders are read.
struct Bench {
    driver: Driver,
    engine: UnboundedReceiver<Command>,
    desk: UnboundedReceiver<Order>,
}

fn all<T>(orders: &mut UnboundedReceiver<T>) -> Vec<T> {
    std::iter::from_fn(|| orders.try_recv().ok()).collect()
}

impl Bench {
    fn new(state: State) -> Self {
        let (engine, commands) = Engine::recorded();
        let (desk, orders) = Desk::recorded();
        let mut app = app(state);
        app.engine = Some(engine);
        app.desk = desk;
        Self {
            driver: Driver::new(app),
            engine: commands,
            desk: orders,
        }
    }

    fn asked(&mut self) -> Vec<Command> {
        all(&mut self.engine)
    }

    fn told(&mut self) -> Vec<Order> {
        all(&mut self.desk)
    }

    fn update(&mut self, message: Message) {
        let _ = self.driver.app.update(message);
    }

    fn event(&mut self, event: Event) {
        self.update(Message::Engine(Update::Event(Box::new(event))));
    }

    fn state(&mut self, state: State) {
        show(&mut self.driver.app, state);
    }

    fn click_device(&mut self, number: u8) {
        let spot = Spot::Device(fingerprint(number));
        self.driver.click_on(&control(&spot));
    }

    fn key(&mut self, key: &str, code: Code, modifiers: Modifiers) {
        self.driver
            .press(Key::Character(key.into()), code, modifiers);
    }

    fn named(&mut self, key: Named, modifiers: Modifiers) {
        self.driver.press(Key::Named(key), Code::F24, modifiers);
    }

    fn app(&self) -> &App {
        &self.driver.app
    }
}

fn loaded() -> State {
    State {
        parcel: demo::parcel(),
        ..demo::calm()
    }
}

#[test]
fn a_click_sends_to_a_known_device_and_asks_about_the_others() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        bench.click_device(LAPTOP);
        assert_eq!(bench.asked(), [Command::Send(fingerprint(LAPTOP))]);
        assert_eq!(bench.app().panel, None);

        // An unknown one first shows its code. Its card has the button.
        bench.click_device(TABLET);
        assert_eq!(bench.asked(), []);
        assert_eq!(bench.app().panel, Some(Panel::Device(fingerprint(TABLET))));
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Send(fingerprint(TABLET))]);

        // Nothing to send: the card of the device.
        let mut bench = Bench::new(demo::calm());
        bench.click_device(PHONE);
        assert_eq!(bench.asked(), []);
        assert_eq!(bench.app().panel, Some(Panel::Device(fingerprint(PHONE))));

        // One that is not there, or that takes the name of another, gets
        // nothing from a single click.
        for change in [
            |state: &mut State| state.devices[0].here = false,
            |state: &mut State| state.devices[0].standing = Standing::Impostor,
        ] {
            let mut state = loaded();
            change(&mut state);
            let mut bench = Bench::new(state);
            bench.click_device(PHONE);
            assert_eq!(bench.asked(), []);
        }

        // During a transfer, the click leads to the button that stops it.
        let mut running = loaded();
        running.transfers.push(demo::sending());
        let mut bench = Bench::new(running);
        bench.click_device(PHONE);
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Cancel(demo::sending().id)]);
    });
}

#[test]
fn a_request_is_not_answered_in_its_first_moments() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let request = demo::request();
        let asked = State {
            request: Some(request.clone()),
            ..demo::calm()
        };
        bench.update(Message::Engine(Update::State(Box::new(asked))));
        bench.key("a", Code::KeyA, Modifiers::ALT);
        bench.update(Message::Yes(request.id));
        assert_eq!(bench.asked(), []);

        bench.update(Message::Ready(request.id));
        bench.update(Message::Always(true));
        bench.driver.click_on(super::CARD);
        let yes = Command::Accept {
            request: request.id,
            always: true,
            folder: None,
        };
        assert_eq!(bench.asked(), [yes]);
        bench.key("r", Code::KeyR, Modifiers::ALT);
        assert_eq!(bench.asked(), [Command::Refuse(request.id)]);

        // The next request starts from nothing, and an old answer is not its.
        let next = Request {
            id: 21,
            ..demo::request()
        };
        let asked = State {
            request: Some(next),
            ..demo::calm()
        };
        bench.update(Message::Engine(Update::State(Box::new(asked))));
        bench.update(Message::Yes(request.id));
        bench.update(Message::Yes(21));
        assert_eq!(bench.asked(), []);
        assert!(!bench.app().answer.always);
    });
}

#[test]
fn a_card_opened_over_a_request_never_answers_it() {
    with_globals(|| {
        let mut state = loaded();
        state.request = Some(demo::request());
        let mut bench = Bench::new(state.clone());
        bench.driver.click_on("here");
        bench.driver.focus(super::CARD);
        assert!(matches!(
            bench.app().cards()[..],
            [Card::Panel(_), Card::Request(_)]
        ));
        bench.key("a", Code::KeyA, Modifiers::ALT);
        assert_eq!(bench.asked(), []);

        // Escape shows it again, and so does another request.
        bench.named(Named::Escape, Modifiers::empty());
        assert!(matches!(bench.app().cards()[..], [Card::Request(_)]));
        bench.driver.click_on("here");
        state.request = Some(Request {
            id: 21,
            ..demo::request()
        });
        bench.state(state);
        assert!(matches!(bench.app().cards()[0], Card::Request(_)));
    });
}

#[test]
fn another_folder_goes_with_the_answer() {
    with_globals(|| {
        let mut bench = Bench::new(State {
            request: Some(demo::request()),
            ..demo::calm()
        });
        let id = demo::request().id;
        let picked = Picked::Paths(vec!["/mnt/disk".into()]);
        bench.update(Message::FolderPicked(99, picked.clone()));
        assert_ne!(bench.app().destination(), Some("/mnt/disk".into()));
        bench.update(Message::FolderPicked(id, picked));
        bench.update(Message::Yes(id));
        let yes = Command::Accept {
            request: id,
            always: false,
            folder: Some("/mnt/disk".into()),
        };
        assert_eq!(bench.asked(), [yes]);
    });
}

#[test]
fn a_device_with_the_name_of_another_is_never_accepted_by_habit() {
    with_globals(|| {
        let request = Request {
            standing: Standing::Impostor,
            ..demo::request()
        };
        let mut bench = Bench::new(State {
            request: Some(request.clone()),
            ..demo::calm()
        });
        bench.key("a", Code::KeyA, Modifiers::ALT);
        assert_eq!(bench.asked(), []);
        // The first button refuses.
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Refuse(request.id)]);

        bench.driver.app.focused = false;
        bench.event(Event::Asked(request));
        let told = bench.told();
        let [Order::Show(notice)] = told.as_slice() else {
            panic!("one notification, not {told:?}");
        };
        assert_eq!(notice.choices, [], "it cannot be accepted unread");
        assert_eq!(notice.body, t("impostor_warning"));
    });
}

#[test]
fn escape_closes_one_thing_at_a_time_and_never_answers() {
    with_globals(|| {
        let mut state = loaded();
        state.request = Some(demo::request());
        state.transfers.push(demo::received());
        let mut bench = Bench::new(state.clone());
        bench.update(Message::Open(Panel::Parcel));
        bench.driver.app.fail("Something".to_string());
        let escape = |bench: &mut Bench| bench.named(Named::Escape, Modifiers::empty());

        escape(&mut bench);
        assert!(bench.app().notice.is_none() && bench.app().panel.is_some());
        escape(&mut bench);
        assert!(bench.app().panel.is_none());
        escape(&mut bench);
        assert_eq!(bench.asked(), [], "the request still waits");

        state.request = None;
        bench.state(state);
        escape(&mut bench);
        assert_eq!(bench.asked(), [Command::Dismiss(demo::received().id)]);
    });
}

#[test]
fn what_was_sent_does_not_go_twice() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        let done = Transfer {
            phase: Phase::Done,
            ..demo::sending()
        };
        bench.update(Message::Pasted(Copied::Files(vec!["/a".into()])));
        assert_eq!(bench.asked(), [Command::Add(vec!["/a".into()])]);
        bench.event(Event::Finished(done));

        // The next file begins another parcel, the one after goes with it.
        for name in ["/b", "/c"] {
            bench.update(Message::Picked(Picked::Paths(vec![name.into()])));
        }
        assert_eq!(
            bench.asked(),
            [
                Command::Clear,
                Command::Add(vec!["/b".into()]),
                Command::Add(vec!["/c".into()])
            ]
        );

        // A transfer that failed leaves the parcel as it is.
        let cut = Transfer {
            phase: Phase::Stopped(Failure::Cut),
            ..demo::sending()
        };
        bench.event(Event::Finished(cut));
        bench.update(Message::Picked(Picked::Paths(vec!["/d".into()])));
        assert_eq!(bench.asked(), [Command::Add(vec!["/d".into()])]);
    });
}

#[test]
fn a_text_goes_to_the_device_that_is_pressed_and_is_kept_until_it_is_sent() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        bench.update(Message::Pasted(Copied::Text("Hello".to_string())));
        assert_eq!(bench.app().panel, Some(Panel::Write(None)));
        assert!(bench.app().has_draft());

        // A request in the middle takes nothing away.
        let mut asked = loaded();
        asked.request = Some(demo::request());
        bench.state(asked);
        bench.state(loaded());
        assert!(bench.app().has_draft());

        bench.click_device(LAPTOP);
        let text = bench.app().draft.text();
        assert!(text.starts_with("Hello"));
        assert_eq!(
            bench.asked(),
            [Command::SendText(fingerprint(LAPTOP), text)],
            "the text, not the files"
        );
        assert!(bench.app().has_draft(), "it has not arrived yet");
        bench.event(Event::Finished(Transfer {
            is_text: true,
            phase: Phase::Done,
            ..demo::sending()
        }));
        assert!(!bench.app().has_draft());
        assert!(!bench.app().parcel_sent, "the files are still to be sent");
    });
}

#[test]
fn control_enter_sends_the_text_when_there_is_one_choice() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        bench.update(Message::Open(Panel::Write(None)));
        bench.driver.app.draft = text_editor::Content::with_text("Hi");
        bench.driver.focus(super::DRAFT);
        bench.named(Named::Enter, Modifiers::CTRL);
        assert_eq!(bench.asked(), [], "two known devices are there");

        bench.update(Message::Open(Panel::Write(Some(fingerprint(PHONE)))));
        bench.driver.focus(super::DRAFT);
        bench.named(Named::Enter, Modifiers::CTRL);
        let asked = bench.asked();
        assert!(
            matches!(&asked[..], [Command::SendText(to, _)] if *to == fingerprint(PHONE)),
            "{asked:?}"
        );
    });
}

#[test]
fn a_pin_is_asked_and_sent_once() {
    with_globals(|| {
        let waits = Transfer {
            phase: Phase::Pin { wrong: false },
            ..demo::sending()
        };
        let id = waits.id;
        let mut state = loaded();
        state.transfers.push(waits);
        let mut bench = Bench::new(state);
        bench.update(Message::SendPin(id));
        assert_eq!(bench.asked(), [], "nothing was typed");
        bench.update(Message::Pin(" 1234 ".to_string()));
        bench.update(Message::SendPin(id));
        assert_eq!(bench.asked(), [Command::Pin(id, "1234".to_string())]);
        assert!(bench.app().pin.is_empty(), "it does not stay in memory");
    });
}

#[test]
fn a_device_is_forgotten_after_two_clicks_in_a_row() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let forget = || Message::Forget(fingerprint(PHONE));
        bench.update(Message::Open(Panel::Device(fingerprint(PHONE))));
        bench.update(forget());
        // The engine talks all the time: it does not take the question back.
        bench.state(demo::calm());
        assert_eq!(bench.asked(), []);
        // Another action does.
        bench.update(Message::Search);
        bench.update(forget());
        assert_eq!(bench.asked(), [Command::Search]);
        bench.update(forget());
        assert_eq!(bench.asked(), [Command::Forget(fingerprint(PHONE))]);
        assert_eq!(bench.app().panel, None);
    });
}

#[test]
fn an_address_is_tried_and_its_failure_is_told_where_it_was_typed() {
    with_globals(|| {
        let mut bench = Bench::new(demo::alone());
        bench.update(Message::Open(Panel::Address));
        bench.update(Message::AddAddress);
        assert_eq!(bench.asked(), []);
        bench.update(Message::Address(" #24 ".to_string()));
        bench.update(Message::AddAddress);
        bench.update(Message::AddAddress);
        assert_eq!(bench.asked(), [Command::AddAddress("#24".to_string())]);

        let why = Failure::Unreachable;
        bench.event(Event::NotFound {
            address: "#24".to_string(),
            why: why.clone(),
        });
        assert_eq!(bench.app().address_state, Knock::Failed(why));
        assert!(bench.app().notice.is_none());
        bench.event(Event::Added(demo::peer(PHONE)));
        assert_eq!(bench.app().panel, None);
        assert!(bench.app().address.is_empty());
    });
}

#[test]
fn every_control_can_be_reached_and_is_pressed_with_enter() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        let stops = bench.driver.stops();
        // The name, the centre and its four arms, three devices and their
        // names, two links.
        assert_eq!(stops.len(), 1 + 5 + 3 * 2 + 2);
        let device = control(&Spot::Device(fingerprint(LAPTOP)));
        bench.driver.focus(&device);
        bench.named(Named::Enter, Modifiers::empty());
        assert_eq!(bench.asked(), [Command::Send(fingerprint(LAPTOP))]);

        bench.driver.tab();
        bench.named(Named::Space, Modifiers::empty());
        assert_eq!(bench.app().panel, Some(Panel::Device(fingerprint(LAPTOP))));
    });
}

#[test]
fn a_window_without_room_for_the_devices_still_leads_to_them() {
    with_globals(|| {
        colony_ui::set_font_size(colony_ui::FontSize::Large);
        colony_ui::set_text_size(colony_ui::TextSize::XLarge);
        let mut bench = Bench::new(loaded());
        bench.driver.app.size = iced::Size::new(400.0, 700.0);
        assert_eq!(bench.app().seated(0), []);
        bench.driver.click_on(crate::screens::header::TO_LIST);
        assert_eq!(bench.app().panel, Some(Panel::Others));
    });
}

#[test]
fn the_keyboard_has_a_way_to_everything() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let control = Modifiers::CTRL;
        for (key, code, panel) in [
            ("t", Code::KeyT, Panel::Write(None)),
            ("l", Code::KeyL, Panel::Others),
            ("n", Code::KeyN, Panel::Address),
        ] {
            bench.key(key, code, control);
            assert_eq!(bench.app().panel, Some(panel));
        }
        bench.key(",", Code::Comma, control);
        assert!(bench.app().page.open);
        bench.named(Named::Escape, Modifiers::empty());
        assert!(!bench.app().page.open);
        bench.named(Named::F5, Modifiers::empty());
        assert_eq!(bench.asked(), [Command::Search]);
    });
}

#[test]
fn a_notification_answers_while_the_window_is_closed() {
    with_globals(|| {
        let request = demo::request();
        let mut bench = Bench::new(State {
            request: Some(request.clone()),
            ..demo::calm()
        });
        // In front of the window, the card is enough.
        bench.event(Event::Asked(request.clone()));
        assert_eq!(bench.told(), []);

        bench.driver.app.focused = false;
        bench.event(Event::Asked(request.clone()));
        let told = bench.told();
        let [Order::Show(notice)] = told.as_slice() else {
            panic!("one notification, not {told:?}");
        };
        assert_eq!(notice.title, "PC portable envoie photos.zip");
        assert_eq!(notice.body, "84\u{a0}Mo, vers Téléchargements");
        let choices: Vec<_> = notice.choices.iter().map(|(choice, _)| *choice).collect();
        assert_eq!(
            choices,
            [Choice::Accept(request.id), Choice::Refuse(request.id)]
        );

        let choose = |id| Message::Desk(Said::Chosen(About::Request, Choice::Accept(id)));
        bench.update(choose(99));
        assert_eq!(bench.asked(), [], "an old notification");
        bench.update(choose(request.id));
        let yes = Command::Accept {
            request: request.id,
            always: false,
            folder: None,
        };
        assert_eq!(bench.asked(), [yes]);
        bench.state(demo::calm());
        assert_eq!(bench.told(), [Order::TakeBack(About::Request)]);
    });
}

#[test]
fn a_device_accepted_without_a_question_is_always_told() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let transfer = Transfer {
            phase: Phase::Moving,
            ..demo::received()
        };
        bench.event(Event::AcceptedAlone(transfer));
        assert_eq!(bench.told().len(), 1);
    });
}

#[test]
fn a_text_is_not_written_in_a_notification() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        bench.driver.app.focused = false;
        bench.event(Event::Text {
            from: demo::peer(PHONE),
            text: "secret-1234".into(),
        });
        let request = Request {
            offer: Offer::Text("secret-1234".into()),
            ..demo::request()
        };
        bench.event(Event::Asked(request));
        let told = bench.told();
        assert_eq!(told.len(), 2);
        assert!(!format!("{told:?}").contains("1234"));
        assert_eq!(bench.app().letters.len(), 1);
    });
}

#[test]
fn closing_the_window_goes_on_only_where_it_can_come_back() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        assert!(bench.app().stays());
        bench.update(Message::Leave);
        bench.update(Message::Leave);
        let told = bench.told();
        assert_eq!(told.len(), 1, "it is said once: {told:?}");
        assert!(bench.app().engine.is_some());

        bench.update(Message::Edit(Edit::OnClose(OnClose::Quit)));
        assert!(!bench.app().stays());
        bench.update(Message::Edit(Edit::OnClose(OnClose::Stay)));
        bench.update(Message::Desk(Said::Icon(false)));
        assert!(!bench.app().stays());

        // A transfer is not stopped without a word.
        let mut state = demo::calm();
        state.transfers.push(demo::sending());
        bench.state(state);
        bench.update(Message::Leave);
        assert_eq!(bench.app().panel, Some(Panel::Quit));
        assert!(bench.app().engine.is_some());
        bench.update(Message::QuitNow);
        assert!(bench.app().engine.is_none());
    });
}

#[test]
fn a_change_of_preferences_applies_and_is_saved_at_once() {
    with_globals(|| {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("preferences").join("preferences.json");
        let mut bench = Bench::new(demo::calm());
        bench.driver.app.prefs_path = Some(path.clone());
        let edit = |edit| Message::Edit(edit);

        bench.update(edit(Edit::Standard(Change::HighContrast(true))));
        assert_eq!(bench.asked(), [], "the engine does not look at colours");
        bench.update(edit(Edit::Door(Door::Known)));
        bench.update(edit(Edit::Limit(1_000)));
        bench.update(Message::Desk(Said::Door(Door::Nobody)));
        let settings = &bench.app().prefs.transfers;
        assert_eq!((settings.door, settings.limit), (Door::Nobody, 1_000));
        assert_eq!(bench.asked().len(), 3);

        // The fields wait for the end of the word, and a port that cannot be
        // one is left out.
        bench.update(Message::TogglePreferences);
        bench.update(edit(Edit::Name("Desk".to_string())));
        bench.update(edit(Edit::Port("80".to_string())));
        assert_eq!(bench.asked(), []);
        bench.update(Message::TogglePreferences);
        let settings = bench.app().prefs.transfers.clone();
        assert_eq!(settings.name.as_deref(), Some("Desk"));
        assert_eq!(settings.port, crate::engine::USUAL_PORT);
        assert_eq!(bench.asked(), [Command::Configure(settings)]);

        assert_eq!(preferences::load(&path).unwrap(), bench.app().prefs);
    });
}

#[test]
fn trust_is_changed_on_the_card_and_in_preferences() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let always = Message::Accept(fingerprint(PHONE), Accept::Always);
        bench.update(always);
        assert_eq!(
            bench.asked(),
            [Command::SetAccept(fingerprint(PHONE), Accept::Always)]
        );
        bench.update(Message::TogglePreferences);
        bench.update(Message::Edit(Edit::Category(4)));
        // Every control of the page is reached: the name, Close, seven
        // categories, and two for each known device.
        assert_eq!(bench.driver.stops().len(), 1 + 1 + 7 + 2 * 2);

        // In the order they are read: the drop-down lists are the kit's, the
        // fields are not.
        bench.update(Message::Edit(Edit::Category(3)));
        let stops = bench.driver.stops();
        let heights: Vec<f32> = stops[9..].iter().map(|(_, bounds)| bounds.y).collect();
        assert_eq!(heights.len(), 4, "a name, two lists and a button");
        assert!(heights.is_sorted(), "{heights:?}");
    });
}

#[test]
fn files_dropped_on_the_window_are_added() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let id = iced::window::Id::unique();
        bench.driver.app.window = Some(id);
        let file = PathBuf::from("/a/b.txt");
        bench.update(Message::Window(
            id,
            iced::window::Event::FileHovered(file.clone()),
        ));
        assert!(bench.app().dragging);
        bench.update(Message::Window(
            id,
            iced::window::Event::FileDropped(file.clone()),
        ));
        assert!(!bench.app().dragging);
        assert_eq!(bench.asked(), [Command::Add(vec![file])]);
    });
}

//! What each control of the window asks of the engine and of the desktop. The
//! engine and the desktop of these tests write down what they are asked.

use super::demo::{self, LAPTOP, PHONE, TABLET, app, fingerprint, show, with_globals};
use super::driver::Driver;
use super::{
    Act, App, Card, Dragged, DropsOn, Edit, Knock, LOOK_AROUND, Message, Page, Panel, Spot,
    TRY_AGAIN, Trust, Undo, control,
};
use crate::desktop::clipboard::Copied;
use crate::desktop::files::Picked;
use crate::desktop::given::{Given, Why};
use crate::desktop::{About, Choice, Desk, Order, Said};
use crate::engine::bulk::{Bulk, Weight};
use crate::engine::state::{
    Count, Fate, Offer, Phase, Reception, Request, Standing, State, Transfer, Wait,
};
use crate::engine::{Accept, Command, Door, Engine, Event, Failure, Post, Update, Yes};
use crate::i18n::{Locale, set_locale, t};
use crate::preferences::{self, OnClose};
use crate::screens::plates::{self, Under};
use colony_ui::preferences::Change;
use iced::keyboard::key::{Code, Named};
use iced::keyboard::{Key, Modifiers};
use iced::widget::text_editor;
use iced::{Point, Size};
use std::path::PathBuf;
use std::time::Duration;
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

        // One that takes the name of another gets nothing from a single click.
        let mut state = loaded();
        state.devices[0].standing = Standing::Impostor { known_as: None };
        let mut bench = Bench::new(state);
        bench.click_device(PHONE);
        assert_eq!(bench.asked(), []);

        // One that is away gets it when it is back.
        let mut state = loaded();
        state.devices[0].here = false;
        let mut bench = Bench::new(state);
        bench.click_device(PHONE);
        assert_eq!(bench.asked(), [Command::Send(fingerprint(PHONE))]);

        // During a transfer, the journey has the button that stops it.
        let mut running = loaded();
        running.transfers.push(demo::sending());
        let mut bench = Bench::new(running);
        let id = demo::sending().id;
        bench
            .driver
            .click_on(&crate::screens::journey::cancel_id(id));
        assert_eq!(bench.asked(), [Command::Cancel(id)]);
        // Left for the plates, a click on the phone brings it back.
        bench.driver.click_on(crate::screens::journey::LEAVE);
        bench.click_device(PHONE);
        assert_eq!(bench.asked(), []);
        bench
            .driver
            .click_on(&crate::screens::journey::cancel_id(id));
        assert_eq!(bench.asked(), [Command::Cancel(id)]);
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
        bench.update(Message::Trust(Trust::Always));
        bench.driver.click_on(super::CARD);
        let yes = Yes {
            trust: Some(Accept::Always),
            habit: Some(true),
            ..Yes::default()
        };
        let yes = Command::Accept(request.id, yes);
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
        assert_eq!(bench.app().answer.trust, None);
    });
}

#[test]
fn a_card_opened_over_a_request_never_answers_it() {
    with_globals(|| {
        let mut state = loaded();
        state.request = Some(demo::request());
        let mut bench = Bench::new(state.clone());
        // The headline is under the panel of the request: the keyboard opens it.
        bench.update(Message::Open(Panel::Parcel));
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
        bench.update(Message::Open(Panel::Parcel));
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
        assert_eq!(bench.asked(), [], "for another request");
        bench.update(Message::FolderPicked(id, picked));
        assert_eq!(
            bench.asked(),
            [Command::PutRequestIn(id, "/mnt/disk".into())]
        );

        // The offer comes back with that folder, and the device keeps it.
        let mut request = demo::request();
        if let Offer::Files { folder, .. } = &mut request.offer {
            *folder = "/mnt/disk".into();
        }
        bench.state(State {
            request: Some(request),
            ..demo::calm()
        });
        bench.update(Message::KeepFolder);
        bench.update(Message::Yes(id));
        let kept = Command::PutIn(fingerprint(LAPTOP), Some("/mnt/disk".into()));
        assert_eq!(bench.asked(), [Command::Accept(id, Yes::default()), kept]);
    });
}

#[test]
fn a_device_with_the_name_of_another_is_never_accepted_by_habit() {
    with_globals(|| {
        let request = Request {
            standing: Standing::Impostor { known_as: None },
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
fn what_was_sent_does_not_go_twice_by_one_click() {
    with_globals(|| {
        let mut state = loaded();
        state.parcel.fate = Fate::Sent;
        let mut bench = Bench::new(state);
        bench.click_device(LAPTOP);
        assert_eq!(bench.asked(), [], "someone who only looks");
        assert_eq!(bench.app().panel, Some(Panel::Device(fingerprint(LAPTOP))));
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Send(fingerprint(LAPTOP))]);
    });
}

#[test]
fn sending_again_is_about_the_transfer_of_the_card() {
    with_globals(|| {
        // The list holds something for someone else by now.
        let mut state = loaded();
        state.parcel.items = vec![demo::item(9, "salaires.pdf", 1, 1_000)];
        state.transfers.push(Transfer {
            phase: Phase::Stopped(Failure::Cut),
            ..demo::sending()
        });
        let mut bench = Bench::new(state);
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::SendAgain(demo::sending().id)]);
    });
}

#[test]
fn only_what_went_through_is_told_as_sent() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        bench.driver.app.focused = false;
        let mut tell = |done, phase| {
            let transfer = Transfer {
                files: Count { done, total: 12 },
                phase,
                ..demo::sending()
            };
            bench.event(Event::Finished(transfer.clone()));
            let [Order::Show(notice)] = &bench.told()[..] else {
                panic!("one notification")
            };
            let caption = crate::screens::plates::progress(&transfer);
            (notice.title.clone(), caption.unwrap().text)
        };
        assert_eq!(
            tell(12, Phase::Done),
            (
                "12 fichiers\u{a0}: envoyé à Téléphone".to_string(),
                "envoyé".to_string()
            )
        );
        assert_eq!(
            tell(3, Phase::Done),
            (
                "3 sur 12 fichiers\u{a0}: envoyé à Téléphone".to_string(),
                "envoyé, 3 sur 12".to_string()
            )
        );
        let (title, caption) = tell(0, Phase::Done);
        assert_eq!(title, "Téléphone n’a rien pris");
        assert_eq!(caption, "n’a rien pris");
    });
}

#[test]
fn a_text_goes_to_the_device_that_is_pressed_and_is_kept_until_it_is_sent() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        bench.update(Message::Pasted(Copied::Given(Given::Text(
            "Hello".to_string(),
        ))));
        assert_eq!(bench.app().panel, Some(Panel::Write(None)));
        assert!(bench.app().has_draft());

        // A request in the middle takes nothing away.
        let mut asked = loaded();
        asked.request = Some(demo::request());
        bench.state(asked);
        bench.state(loaded());
        assert!(bench.app().has_draft());

        // An unknown device does not take the text off the screen.
        bench.click_device(TABLET);
        let on_tablet = Panel::Write(Some(fingerprint(TABLET)));
        assert_eq!(bench.app().panel, Some(on_tablet));
        assert_eq!(bench.asked(), []);

        bench.click_device(LAPTOP);
        let text = bench.app().draft.text();
        assert!(text.starts_with("Hello"));
        assert_eq!(
            bench.asked(),
            [Command::SendText(fingerprint(LAPTOP), text.clone())],
            "the text, not the files"
        );
        assert!(bench.app().has_draft(), "it has not arrived yet");
        let arrived = Event::Finished(Transfer {
            files: Count { done: 1, total: 1 },
            text: Some(text.as_str().into()),
            phase: Phase::Done,
            ..demo::sending()
        });

        // Another one was written while the first one waited.
        bench.driver.app.draft = text_editor::Content::with_text("Longer");
        bench.event(arrived.clone());
        assert!(bench.app().draft.text().starts_with("Longer"));

        bench.driver.app.draft = text_editor::Content::with_text(text.trim_end());
        bench.event(arrived);
        assert!(!bench.app().has_draft());
    });
}

#[test]
fn preferences_hide_nothing_that_waits_and_answer_nothing() {
    with_globals(|| {
        let request = demo::request();
        let asked = State {
            request: Some(request.clone()),
            ..demo::calm()
        };
        let mut bench = Bench::new(demo::calm());
        bench.update(Message::TogglePreferences);
        let stops = bench.driver.stops().len();
        bench.event(Event::Asked(request.clone()));
        assert_eq!(bench.told().len(), 1, "a notification, as in the tray");
        bench.state(asked);
        for key in [("a", Code::KeyA), ("r", Code::KeyR)] {
            bench.key(key.0, key.1, Modifiers::ALT);
        }
        assert_eq!(bench.asked(), [], "answered unseen");
        assert_eq!(bench.driver.stops().len(), stops + 1, "a way to the card");

        // Its first moments begin when it is seen.
        bench.update(Message::TogglePreferences);
        bench.key("a", Code::KeyA, Modifiers::ALT);
        assert_eq!(bench.asked(), []);
        bench.update(Message::Ready(request.id));
        bench.key("a", Code::KeyA, Modifiers::ALT);
        assert_eq!(bench.asked().len(), 1);

        // The same for a text and for a PIN, whose notifications lead there.
        bench.state(demo::calm());
        let _ = bench.told();
        bench.update(Message::TogglePreferences);
        bench.event(Event::Text {
            from: demo::peer(PHONE),
            text: "secret".into(),
        });
        bench.state(State {
            transfers: vec![Transfer {
                phase: Phase::Pin {
                    wrong: false,
                    left: 3,
                },
                ..demo::sending()
            }],
            ..demo::calm()
        });
        assert_eq!(bench.told().len(), 2);
        bench.update(Message::Desk(Said::Chosen(About::Text, Choice::Open)));
        assert!(!bench.app().page.open);
    });
}

#[test]
fn the_notification_of_a_second_request_stays() {
    with_globals(|| {
        let first = demo::request();
        let second = Request {
            id: 21,
            ..first.clone()
        };
        let mut bench = Bench::new(State {
            request: Some(first.clone()),
            ..demo::calm()
        });
        bench.driver.app.focused = false;
        // Withdrawn and asked again before the window read a state in between.
        bench.event(Event::Withdrawn(first.from));
        bench.event(Event::Asked(second.clone()));
        bench.state(State {
            request: Some(second),
            ..demo::calm()
        });
        let told = bench.told();
        let [Order::Show(notice), Order::TakeBack(gone)] = &told[..] else {
            panic!("{told:?}");
        };
        assert_eq!(
            (notice.about, *gone),
            (About::Transfer(21), About::Transfer(20))
        );
    });
}

#[test]
fn the_engine_knows_whether_someone_looks() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        bench.update(Message::Desk(Said::Open));
        assert_eq!(bench.asked(), [Command::Watched(true)]);
        bench.update(Message::LookAround);
        assert_eq!(bench.asked(), [Command::Refresh]);
        bench.update(Message::Leave);
        assert_eq!(bench.asked(), [Command::Watched(false)]);
    });
}

#[test]
fn a_device_that_is_kept_has_its_seat_written_once() {
    with_globals(|| {
        let mut state = demo::calm();
        // It was typed by hand, and never had a place.
        state.devices[2].kept = true;
        let mut bench = Bench::new(State::default());
        bench.state(state.clone());
        assert_eq!(bench.asked(), [Command::Sit(fingerprint(TABLET), 2)]);
        state.devices[2].seat = Some(2);
        bench.state(state);
        assert_eq!(bench.asked(), []);
    });
}

#[test]
fn a_taken_port_is_left_for_another_in_one_click() {
    with_globals(|| {
        let mut bench = Bench::new(State {
            reception: Reception::PortTaken {
                port: 53317,
                free: Some(53318),
            },
            ..demo::calm()
        });
        bench.update(Message::UsePort(53318));
        let settings = bench.app().prefs.transfers.clone();
        assert_eq!(settings.port, 53318);
        assert_eq!(bench.asked(), [Command::Configure(settings)]);
    });
}

#[test]
fn the_card_of_the_firewall_makes_the_devices_try() {
    with_globals(|| {
        let closed = || State {
            firewall: Some(demo::firewall()),
            reached: false,
            ..demo::calm()
        };
        let mut bench = Bench::new(closed());
        assert_eq!(bench.app().looks_every(), LOOK_AROUND);
        bench.update(Message::Open(Panel::Firewall));
        assert_eq!(bench.app().looks_every(), TRY_AGAIN);
        // The rules are remembered by the copy, not by a look at them.
        assert_eq!(bench.asked(), []);
        bench.update(Message::CopyRules);
        assert_eq!(bench.asked(), [Command::RulesCopied]);

        bench.state(State {
            reached: true,
            ..closed()
        });
        assert_eq!(bench.app().looks_every(), LOOK_AROUND);
        // The commands are in Preferences too.
        bench.state(closed());
        bench.update(Message::ClosePanel);
        bench.update(Message::Edit(Edit::Category(Page::NETWORK)));
        assert_eq!(bench.app().looks_every(), TRY_AGAIN);
        bench.update(Message::TogglePreferences);
        assert_eq!(bench.app().looks_every(), LOOK_AROUND);
    });
}

#[test]
fn a_report_is_read_before_it_is_copied() {
    with_globals(|| {
        let mut bench = Bench::new(demo::alone());
        bench.update(Message::Open(Panel::Report));
        assert_eq!(bench.asked(), [Command::Report]);
        assert_eq!(
            bench.driver.bounds(super::CARD),
            None,
            "nothing to copy yet"
        );
        bench.event(Event::Report("Tetrapod 0.1.0".into()));
        assert!(bench.driver.bounds(super::CARD).is_some());
        // An old one is not shown again.
        bench.update(Message::Open(Panel::Report));
        assert_eq!(bench.app().report, None);
    });
}

#[test]
fn a_device_under_the_pointer_says_what_a_press_does() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        let laptop = Spot::Device(fingerprint(LAPTOP));
        let at = bench.driver.bounds(&control(&laptop)).unwrap().center();
        bench.driver.point_at(at.x, at.y);
        bench.driver.wait(0.1);
        assert_eq!(bench.app().pointed, Some(laptop));
        bench.driver.point_at(5.0, 5.0);
        bench.driver.wait(0.1);
        assert_eq!(bench.app().pointed, None);
        // The keyboard as well.
        bench
            .driver
            .focus(&control(&Spot::Device(fingerprint(PHONE))));
        bench.driver.wait(0.1);
        assert_eq!(bench.app().pointed, Some(Spot::Device(fingerprint(PHONE))));
    });
}

#[test]
fn a_card_takes_the_place_of_the_plates_and_gives_it_back() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        let plates =
            [PHONE, LAPTOP, TABLET].map(|number| control(&Spot::Device(fingerprint(number))));
        let before: Vec<_> = plates
            .iter()
            .map(|plate| bench.driver.bounds(plate))
            .collect();
        assert!(before.iter().all(Option::is_some));
        bench.update(Message::Open(Panel::Others));
        bench.driver.wait(0.5);
        // The panel of "Demande": no plate, no footer, nothing to drop on.
        for plate in &plates {
            assert_eq!(bench.driver.bounds(plate), None, "{plate} under the panel");
        }
        assert_eq!(bench.driver.bounds(plates::ADD), None);
        assert_eq!(bench.driver.bounds(crate::screens::header::RING), None);
        let centre = before[1].unwrap().center();
        assert_eq!(plates::under(bench.app(), centre), Under::Nothing);
        let digit = iced::keyboard::key::Physical::Code(Code::Digit1);
        assert_eq!(bench.app().reached_by(digit), None);
        // It closes, and every plate is where the hand left it.
        bench.update(Message::ClosePanel);
        bench.driver.wait(0.5);
        let after: Vec<_> = plates
            .iter()
            .map(|plate| bench.driver.bounds(plate))
            .collect();
        assert_eq!(after, before);
        assert!(bench.driver.bounds(plates::ADD).is_some());
    });
}

#[test]
fn no_caption_of_the_design_is_cut() {
    use crate::ui::Look;
    use crate::ui::deck::{BODY, Deck, MID};
    use crate::ui::fit::measure;
    with_globals(|| {
        let of = |phase, done| Transfer {
            phase,
            bytes: Count {
                done,
                total: 64_000_000,
            },
            ..demo::sending()
        };
        let transfers = [
            of(Phase::Preparing, 0),
            of(Phase::Asking, 0),
            of(
                Phase::Pin {
                    wrong: false,
                    left: 3,
                },
                0,
            ),
            of(Phase::Moving, 39_700_000),
            of(Phase::Waiting(Wait::Turn), 0),
            of(Phase::Waiting(Wait::Away), 0),
            of(Phase::Waiting(Wait::Cut), 39_700_000),
            of(Phase::Waiting(Wait::Busy), 0),
            of(Phase::Waiting(Wait::Stuck), 39_700_000),
            of(Phase::Waiting(Wait::Blocked), 0),
            of(Phase::Waiting(Wait::Outdated), 0),
            of(Phase::Done, 64_000_000),
            of(Phase::Stopped(Failure::Refused), 0),
            of(Phase::Stopped(Failure::Cut), 0),
            of(Phase::Stopped(Failure::Cut), 39_700_000),
        ];
        let mut impostor = demo::device(TABLET);
        impostor.standing = Standing::Impostor { known_as: None };
        let mut away = demo::device(PHONE);
        away.here = false;
        let devices = [PHONE, TABLET, 5].map(demo::device);
        let app = app(demo::calm());
        for locale in [Locale::Fr, Locale::En] {
            set_locale(locale);
            let captions: Vec<_> = devices
                .iter()
                .chain([&impostor, &away])
                .map(|device| plates::caption(&app, device))
                .chain(transfers.iter().map(|one| plates::progress(one).unwrap()))
                .collect();
            for (width, height) in [
                (1100.0, 720.0),
                (1280.0, 720.0),
                (1920.0, 1080.0),
                (3440.0, 1440.0),
            ] {
                let window = iced::Size::new(width, height);
                let look = Look::current(window);
                let deck = Deck::new(window, &look);
                let wide = |text: &str, size: f32| {
                    measure(text, look.typo.regular, look.px(size).round(), f32::MAX).width
                };
                for caption in &captions {
                    // On the second plate, beside "Téléphone" on the first.
                    let phone = look.px(20.8);
                    let laptop = look.px(19.5);
                    let first =
                        deck.need(true, wide("Téléphone", 40.0), wide("connu", BODY), phone);
                    let need = deck.need(
                        false,
                        wide("PC portable", MID),
                        wide(&caption.text, BODY),
                        laptop,
                    );
                    let deck = deck.clone().seat(&[first, need, 0.0], true);
                    let room = deck.words_in(&deck.plates[1], false, laptop);
                    let shown = caption.fit(&look, BODY, room);
                    assert_eq!(shown, caption.text, "{width} by {height}");
                    let size = look.px(BODY).round();
                    let line = crate::ui::fit::fit(shown, look.typo.regular, size, room, 1);
                    assert_eq!(line, caption.text, "{width} by {height}");
                }
            }
        }
    });
}

#[test]
fn control_enter_sends_the_text_when_there_is_one_choice() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        bench.update(Message::Open(Panel::Write(None)));
        bench.driver.app.draft = text_editor::Content::with_text("Hi");
        bench.driver.focus(super::DRAFT);
        bench.named(Named::Enter, Modifiers::COMMAND);
        assert_eq!(bench.asked(), [], "two known devices are there");

        bench.update(Message::Open(Panel::Write(Some(fingerprint(PHONE)))));
        bench.driver.focus(super::DRAFT);
        bench.named(Named::Enter, Modifiers::COMMAND);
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
            phase: Phase::Pin {
                wrong: false,
                left: 3,
            },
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
        let added = |standing| Event::Added {
            peer: demo::peer(PHONE),
            standing,
        };
        bench.event(added(Standing::Unknown));
        assert_eq!(bench.app().panel, None);
        assert!(bench.app().address.is_empty());
        let notice = bench.app().notice.clone().unwrap();
        assert!(!notice.is_error);

        // One with the name of another does not stay, and is not good news.
        bench.event(added(Standing::Impostor { known_as: None }));
        let warning = bench.app().notice.clone().unwrap();
        assert!(warning.is_error);
        assert_ne!(warning.text, notice.text);
    });
}

#[test]
fn every_control_can_be_reached_and_is_pressed_with_enter() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        let stops = bench.driver.stops();
        // The headline of the files in the place of the name (as the design
        // has it), three plates and their drawings, Ajouter, the ring, the four
        // ways to add and the search.
        assert_eq!(stops.len(), 1 + 3 * 2 + 1 + 1 + 4 + 1, "{stops:?}");
        bench.driver.focus(plates::ADD);
        bench.named(Named::Enter, Modifiers::empty());
        assert_eq!(bench.app().panel, Some(Panel::Address));
        bench.update(Message::ClosePanel);
        let device = control(&Spot::Device(fingerprint(LAPTOP)));
        bench.driver.focus(&device);
        bench.named(Named::Enter, Modifiers::empty());
        assert_eq!(bench.asked(), [Command::Send(fingerprint(LAPTOP))]);

        // After the plate, its drawing, which opens its card.
        bench.driver.tab();
        bench.named(Named::Space, Modifiers::empty());
        assert_eq!(bench.app().panel, Some(Panel::Device(fingerprint(LAPTOP))));
        bench.update(Message::ClosePanel);

        // The headline opens the list of the files, the ring picks more.
        bench.driver.focus(crate::screens::header::HEADLINE);
        bench.named(Named::Enter, Modifiers::empty());
        assert_eq!(bench.app().panel, Some(Panel::Parcel));
        bench.update(Message::ClosePanel);
        bench.driver.focus(crate::screens::header::RING);
        bench.named(Named::Enter, Modifiers::empty());
        assert!(
            bench.asked().is_empty(),
            "a picker, which the window asks of the desktop"
        );
    });
}

#[test]
fn a_window_without_room_for_the_devices_still_leads_to_them() {
    with_globals(|| {
        colony_ui::set_font_size(colony_ui::FontSize::Large);
        colony_ui::set_text_size(colony_ui::TextSize::XLarge);
        let mut state = loaded();
        state.devices.extend([4, 5, 6].map(demo::device));
        let mut bench = Bench::new(state);
        bench.driver.app.size = iced::Size::new(1100.0, 720.0);
        bench.driver.wait(0.1);
        let look = crate::ui::Look::current(bench.app().size);
        let row = plates::layout(bench.app(), &look);
        assert!(row.others > 0, "more devices than plates");
        assert_eq!(row.spots.len() + row.others, 6, "none is lost");
        bench.driver.click_on(&control(&Spot::Others(row.others)));
        assert_eq!(bench.app().panel, Some(Panel::Others));
        // The digits reach the plates that are there, in their order.
        bench.update(Message::ClosePanel);
        let digit = |code| {
            bench
                .app()
                .reached_by(iced::keyboard::key::Physical::Code(code))
        };
        assert_eq!(digit(Code::Digit1).as_ref(), row.spots.first());
        assert_eq!(digit(Code::Digit2).as_ref(), row.spots.get(1));
        assert_eq!(digit(Code::Digit9), None);
    });
}

#[test]
fn the_keyboard_has_a_way_to_everything() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let control = Modifiers::COMMAND;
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

        let choose = |id| {
            Message::Desk(Said::Chosen(
                About::Transfer(request.id),
                Choice::Accept(id),
            ))
        };
        bench.update(choose(99));
        assert_eq!(bench.asked(), [], "an old notification");
        bench.update(choose(request.id));
        let yes = Command::Accept(request.id, Yes::default());
        assert_eq!(bench.asked(), [yes]);
        bench.state(demo::calm());
        assert_eq!(bench.told(), [Order::TakeBack(About::Transfer(request.id))]);
    });
}

#[test]
fn a_notification_takes_what_was_chosen_on_the_card() {
    with_globals(|| {
        let mut bench = Bench::new(again());
        let id = demo::request().id;
        let accept = Said::Chosen(About::Transfer(id), Choice::Accept(id));
        for message in [Message::Tick(0), Message::Completes(true)] {
            bench.update(message);
        }
        bench.update(Message::Desk(accept.clone()));
        let yes = Yes {
            files: Some((1..14).collect()),
            completes: Some(true),
            ..Yes::default()
        };
        assert_eq!(bench.asked(), [Command::Accept(id, yes)]);

        // Without a tick there is nothing to accept: the card says it.
        bench.update(Message::TickAll(0));
        bench.update(Message::TickAll(0));
        bench.update(Message::Desk(accept));
        let asked = bench.asked();
        let is_yes = |command: &Command| matches!(command, Command::Accept(..));
        assert!(!asked.iter().any(is_yes), "{asked:?}");
    });
}

#[test]
fn a_guest_stays_unknown_unless_the_user_keeps_it() {
    with_globals(|| {
        let guest = || Request {
            from: demo::peer(TABLET),
            standing: Standing::Unknown,
            is_guest: true,
            ..demo::request()
        };
        let mut bench = Bench::new(State {
            request: Some(guest()),
            ..demo::calm()
        });
        let id = demo::request().id;
        bench.update(Message::Yes(id));
        assert_eq!(bench.asked(), [Command::Accept(id, Yes::default())]);
        bench.update(Message::KeepDevice);
        bench.update(Message::Yes(id));
        let yes = Yes {
            trust: Some(Accept::Ask),
            ..Yes::default()
        };
        assert_eq!(bench.asked(), [Command::Accept(id, yes)]);
    });
}

#[test]
fn what_was_left_out_is_told_and_can_be_taken_again() {
    with_globals(|| {
        let transfer = Transfer {
            known: 312,
            ..demo::received()
        };
        let mut bench = Bench::new(State {
            transfers: vec![transfer.clone()],
            ..demo::calm()
        });
        bench.driver.app.focused = false;
        let id = transfer.id;
        bench.event(Event::AcceptedAlone {
            transfer: transfer.clone(),
            goes_on: false,
        });
        bench.event(Event::Finished(transfer));
        let told = bench.told();
        assert_eq!(told.len(), 2);
        for order in &told {
            let Order::Show(notice) = order else {
                panic!("{order:?}");
            };
            assert!(notice.body.contains("312 fichiers"), "{}", notice.body);
        }
        bench.update(Message::TakeAgain(id));
        let laptop = fingerprint(LAPTOP);
        assert_eq!(bench.asked(), [Command::TakeAgain(laptop)]);
        assert!(bench.app().notice.is_some());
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
        bench.event(Event::AcceptedAlone {
            transfer,
            goes_on: false,
        });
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
        let phone = || fingerprint(PHONE);
        // Nobody will be asked any more: its folders are not to be split.
        let both = [
            Command::SetAccept(phone(), Accept::Always),
            Command::Complete(phone(), true),
        ];
        assert_eq!(bench.asked(), both);
        let mut trusting = demo::calm();
        trusting.devices[0].standing = Standing::Known(Accept::Always);
        bench.state(trusting);
        bench.update(Message::Habit(phone(), false));
        let month = Trust::Month.accept(demo::now());
        bench.update(Message::Accept(phone(), month));
        let kept = [
            Command::Complete(phone(), false),
            Command::SetAccept(phone(), month),
        ];
        assert_eq!(bench.asked(), kept, "what was chosen stays");
        bench.update(Message::TogglePreferences);
        bench.update(Message::Edit(Edit::Category(4)));
        // Every control of the page is reached: the name, Close, seven
        // categories, the memory of exchanges, and for each known device the four ways to accept it, the
        // two for its folders, their place and the way to forget it.
        let stops = bench.driver.stops();
        assert_eq!(stops.len(), 1 + 1 + 7 + 1 + 2 * 8);

        // In the order they are read: the drop-down lists are the kit's, the
        // fields are not.
        bench.update(Message::Edit(Edit::Category(3)));
        let stops = bench.driver.stops();
        let heights: Vec<f32> = stops[9..].iter().map(|(_, bounds)| bounds.y).collect();
        assert_eq!(heights.len(), 6, "a name, three lists and two buttons");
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
        assert!(bench.app().is_dragging());
        bench.update(Message::Window(
            id,
            iced::window::Event::FileDropped(file.clone()),
        ));
        assert!(!bench.app().is_dragging());
        assert_eq!(bench.asked(), [Command::Add(vec![file])]);
    });
}

fn files(paths: &[&str]) -> Given {
    let paths = paths.iter().map(PathBuf::from).collect();
    Given::Files { paths, left: 0 }
}

fn post(paths: &[&str]) -> Post {
    Post {
        paths: paths.iter().map(PathBuf::from).collect(),
        ..Post::default()
    }
}

impl Bench {
    /// Holds something over the window, and lets go of it at `at`.
    fn drop(&mut self, given: Given, at: Point) {
        self.hold(given, at);
        self.update(Message::Dragged(Dragged::Dropped(1)));
        self.update(Message::Dragged(Dragged::Away(1)));
    }

    fn hold(&mut self, given: Given, at: Point) {
        for dragged in [
            Dragged::Able(true),
            Dragged::Over(1),
            Dragged::Holds(1, given),
            Dragged::At(1, at),
        ] {
            self.update(Message::Dragged(dragged));
        }
    }

    fn middle(&mut self, control: &str) -> Point {
        let bounds = self.driver.bounds(control).expect("it is there");
        bounds.center()
    }

    fn device_at(&mut self, number: u8) -> Point {
        self.middle(&control(&Spot::Device(fingerprint(number))))
    }
}

/// A log copied by mistake would take gigabytes of memory once laid out.
#[test]
fn a_text_too_long_for_the_field_stays_out_of_it() {
    with_globals(|| {
        let half = "x".repeat(600 * 1024);
        let given = || Given::Text(half.clone());
        let edit = text_editor::Edit::Paste(half.clone().into());
        let mut bench = Bench::new(demo::calm());
        bench.update(Message::Pasted(Copied::Given(given())));
        let written = bench.app().draft.text();
        assert!(written.starts_with(&half) && bench.app().notice.is_none());
        let centre = Point::new(300.0, 300.0);
        for again in 0..3 {
            match again {
                0 => bench.update(Message::Pasted(Copied::Given(given()))),
                1 => bench.drop(given(), centre),
                // Ctrl+V in the field itself.
                _ => bench.update(Message::Write(text_editor::Action::Edit(edit.clone()))),
            }
            let notice = bench.driver.app.notice.take().expect("a message");
            assert!(notice.is_error && notice.text == t("given_too_long"));
            assert!(bench.app().draft.text() == written, "way {again}");
        }
    });
}

#[test]
fn a_drop_goes_where_the_user_let_go() {
    with_globals(|| {
        // The parcel stays out of it.
        let mut bench = Bench::new(loaded());
        let phone = bench.device_at(PHONE);
        bench.drop(files(&["/a", "/b"]), phone);
        let sent = Command::Post(fingerprint(PHONE), post(&["/a", "/b"]));
        assert_eq!(bench.asked(), [sent]);
        assert_eq!(bench.app().panel, None);

        // One that is away gets them when it is back: the engine sees to it.
        let mut state = demo::calm();
        state.devices[1].here = false;
        let mut bench = Bench::new(state);
        let laptop = bench.device_at(LAPTOP);
        bench.drop(files(&["/a"]), laptop);
        assert_eq!(
            bench.asked(),
            [Command::Post(fingerprint(LAPTOP), post(&["/a"]))]
        );

        // The ring on the ground, the sky, and a drop that never moved.
        let centre = bench.middle(crate::screens::header::RING);
        for at in [centre, Point::new(560.0, 240.0)] {
            bench.drop(files(&["/a"]), at);
            assert_eq!(bench.asked(), [Command::Add(vec!["/a".into()])]);
        }
        for dragged in [
            Dragged::Over(2),
            Dragged::Holds(2, files(&["/c"])),
            Dragged::Dropped(2),
        ] {
            bench.update(Message::Dragged(dragged));
        }
        assert_eq!(bench.asked(), [Command::Add(vec!["/c".into()])]);
        assert_eq!(bench.app().panel, None);

        // A text goes as a message, or to the card where it can be changed.
        let link = || Given::Text("https://example.org".to_string());
        bench.drop(link(), laptop);
        let sent = Command::SendText(fingerprint(LAPTOP), "https://example.org".to_string());
        assert_eq!(bench.asked(), [sent]);
        bench.drop(link(), centre);
        assert_eq!(bench.asked(), []);
        assert_eq!(bench.app().panel, Some(Panel::Write(None)));
        assert_eq!(bench.app().draft.text().trim_end(), "https://example.org");
    });
}

#[test]
fn a_device_that_is_not_known_gets_nothing_from_a_drop_alone() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        let tablet = bench.device_at(TABLET);
        bench.drop(files(&["/a", "/b"]), tablet);
        assert_eq!(bench.asked(), []);
        let asks = Some(Panel::Confirm(fingerprint(TABLET)));
        assert_eq!(bench.app().panel, asks);
        bench.driver.click_on(super::CARD);
        let sent = Command::Post(fingerprint(TABLET), post(&["/a", "/b"]));
        assert_eq!(bench.asked(), [sent], "only what was dropped");
        assert_eq!(bench.app().panel, None);

        // One with the name of another: the first button sends nothing.
        let mut state = loaded();
        state.devices[0].standing = Standing::Impostor { known_as: None };
        let mut bench = Bench::new(state);
        let phone = bench.device_at(PHONE);
        bench.drop(files(&["/a"]), phone);
        bench.driver.click_on(super::CARD);
        assert_eq!((bench.asked(), &bench.app().panel), (vec![], &None));
        bench.drop(Given::Text("secret".to_string()), phone);
        assert_eq!(bench.asked(), []);
        assert_eq!(
            bench.app().panel,
            Some(Panel::Write(Some(fingerprint(PHONE))))
        );
    });
}

#[test]
fn the_device_under_the_files_is_the_one_that_gets_them() {
    with_globals(|| {
        for scale in [0.8, 1.0, 1.4, 2.0] {
            let mut state = demo::calm();
            state.devices.extend([4, 5, 6].map(demo::device));
            let mut app = app(state);
            app.size = Size::new(1100.0 * scale, 720.0 * scale);
            let mut driver = Driver::new(app);
            let look = crate::ui::Look::current(driver.app.size);
            let row = plates::layout(&driver.app, &look);
            assert!(row.spots.len() >= 2, "{scale}");
            for spot in &row.spots {
                let plate = driver.bounds(&control(spot)).unwrap();
                // All of it, and a little around, since files are heavier than a
                // pointer.
                for (x, y) in [
                    (0.5, 0.5),
                    (0.02, 0.02),
                    (0.98, 0.98),
                    (0.5, -0.02),
                    (1.005, 0.5),
                ] {
                    let at = Point::new(plate.x + x * plate.width, plate.y + y * plate.height);
                    let under = plates::under(&driver.app, at);
                    assert_eq!(under, Under::Spot(spot.clone()), "{scale}: {x}, {y}");
                }
            }
            // The gap between two plates is nobody's.
            let (one, two) = (
                driver.bounds(&control(&row.spots[0])).unwrap(),
                driver.bounds(&control(&row.spots[1])).unwrap(),
            );
            let between = Point::new(f32::midpoint(one.x + one.width, two.x), one.center_y());
            if two.x - (one.x + one.width) > 20.0 {
                assert_eq!(plates::under(&driver.app, between), Under::Nothing);
            }
            if let Some(ring) = driver.bounds(crate::screens::header::RING) {
                assert_eq!(plates::under(&driver.app, ring.center()), Under::Nothing);
            }
        }
    });
}

#[test]
fn files_held_over_a_card_are_not_over_what_it_hides() {
    with_globals(|| {
        // A small window: the card takes its width, over the plates.
        let mut app = app(demo::calm());
        app.size = Size::new(480.0, 700.0);
        let mut driver = Driver::new(app);
        let tablet = Spot::Device(fingerprint(TABLET));
        let at = driver.bounds(&control(&tablet)).unwrap().center();
        assert_eq!(plates::under(&driver.app, at), Under::Spot(tablet.clone()));
        let _ = driver
            .app
            .update(Message::Open(Panel::Device(fingerprint(PHONE))));
        driver.wait(0.1);
        assert_eq!(plates::under(&driver.app, at), Under::Nothing);
        assert_eq!(
            driver.bounds(&control(&tablet)),
            None,
            "nor reached by the keyboard"
        );

        // A wide one: the panel on the right hides the plates too, and what is
        // dropped anywhere joins the parcel.
        let mut wide = demo::app(demo::calm());
        let _ = wide.update(Message::Open(Panel::Device(fingerprint(PHONE))));
        let mut driver = Driver::new(wide);
        driver.wait(0.1);
        let deck = plates::layout(&driver.app, &crate::ui::Look::current(driver.app.size)).deck;
        assert_eq!(
            plates::under(&driver.app, deck.panel.center()),
            Under::Nothing
        );
        assert_eq!(driver.bounds(&control(&tablet)), None);
        let _ = driver.app.update(Message::ClosePanel);
        driver.wait(0.1);
        let at = driver.bounds(&control(&tablet)).unwrap().center();
        assert_eq!(plates::under(&driver.app, at), Under::Spot(tablet));
    });
}

#[test]
fn what_cannot_be_taken_is_said() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let centre = bench.middle(crate::screens::header::RING);
        for (why, key) in [
            (Why::Elsewhere, "given_elsewhere"),
            (Why::TooLong, "given_too_long"),
            (Why::TooSlow, "given_too_slow"),
        ] {
            bench.drop(Given::Nothing(why), centre);
            let notice = bench.app().notice.clone().expect("a message");
            assert!(notice.is_error && notice.text == t(key), "{notice:?}");
        }
        let phone = bench.device_at(PHONE);
        let some = Given::Files {
            paths: vec!["/a".into()],
            left: 2,
        };
        bench.drop(some, phone);
        assert_eq!(bench.asked().len(), 1);
        let notice = bench.app().notice.clone().unwrap();
        assert!(notice.text.starts_with("2 éléments"), "{notice:?}");
    });
}

#[test]
fn dropping_is_promised_only_where_it_works() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let ring = |bench: &mut Bench| {
            bench.driver.wait(0.1);
            bench.driver.texts_in(crate::screens::header::RING)
        };
        bench.driver.app.drops_on = DropsOn::Nothing;
        assert_eq!(
            ring(&mut bench),
            ["Copiez vos fichiers,", crate::i18n::keys("puis Ctrl+V")]
        );
        bench.update(Message::Dragged(Dragged::Able(true)));
        assert_eq!(ring(&mut bench), ["Déposez ici vos fichiers"]);
        bench.update(Message::Dragged(Dragged::Able(false)));
        assert_eq!(
            ring(&mut bench),
            ["Copiez vos fichiers,", crate::i18n::keys("puis Ctrl+V")]
        );
        // X11, where only the window hears of files.
        bench.driver.app.drops_on = DropsOn::Window;
        bench.update(Message::Dragged(Dragged::Able(false)));
        assert_eq!(ring(&mut bench), ["Déposez ici vos fichiers"]);
        // Files over the window: the ring keeps them for later.
        bench.driver.app.drops_on = DropsOn::Devices;
        bench.hold(files(&["/home/ada/a.png"]), Point::new(5.0, 5.0));
        assert_eq!(ring(&mut bench), ["Ici, pour choisir ensuite"]);
    });
}

#[test]
fn the_open_parcel_gives_back_what_was_taken_out() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        bench.driver.click_on(crate::screens::header::HEADLINE);
        assert_eq!(bench.app().panel, Some(Panel::Parcel));

        let item = crate::screens::cards::item_control;
        bench.driver.click_on(&item(3));
        assert_eq!(bench.asked(), [Command::Remove(3)]);
        let notice = bench.app().notice.clone().unwrap();
        assert_eq!(notice.undo, Some(Undo::Parcel));
        assert!(notice.text.starts_with("plan-du-quartier.png"));
        bench.key("z", Code::KeyW, Modifiers::COMMAND);
        assert_eq!(bench.asked(), [Command::PutBack]);
        bench.key("z", Code::KeyW, Modifiers::COMMAND);
        assert_eq!(bench.asked(), [], "once");

        // With the keyboard. Then its cross closes it.
        bench.driver.focus(&item(1));
        bench.named(Named::Enter, Modifiers::empty());
        assert_eq!(bench.asked(), [Command::Remove(1)]);
        bench.driver.click_on(crate::screens::cards::CLOSE);
        assert_eq!(bench.app().panel, None);
        assert_eq!(bench.driver.bounds(&item(1)), None);
    });
}

#[test]
fn the_smallest_window_has_the_list_of_the_parcel_too() {
    with_globals(|| {
        let mut app = app(loaded());
        app.size = Size::new(360.0, 320.0);
        let _ = app.update(Message::Open(Panel::Parcel));
        let mut driver = Driver::new(app);
        driver.wait(0.5);
        assert!(
            driver
                .bounds(&crate::screens::cards::item_control(1))
                .is_some()
        );
        assert!(driver.bounds(super::CARD).is_some(), "the ways to add");
    });
}

#[test]
fn what_is_heavy_stays_here_only_when_asked() {
    with_globals(|| {
        let mut state = loaded();
        state.parcel.items[0].bulk = [Weight {
            bulk: Bulk::Target,
            files: 9_000,
            bytes: 11_800_000_000,
        }]
        .into();
        let mut bench = Bench::new(state);
        bench.driver.click_on(crate::screens::header::HEADLINE);
        assert_eq!(bench.asked(), []);
        bench.update(Message::LeaveOut(Bulk::Target, true));
        assert_eq!(bench.asked(), [Command::LeaveOut(Bulk::Target, true)]);
    });
}

#[test]
fn keys_leave_after_a_question_that_a_quick_enter_answers_with_no() {
    with_globals(|| {
        let mut transfer = waits(Wait::Secrets);
        transfer.secrets.add("site/.env");
        let id = transfer.id;
        let mut state = loaded();
        state.transfers.push(transfer);
        let mut bench = Bench::new(loaded());
        bench.driver.app.focused = false;
        bench.state(state.clone());
        let told = bench.told();
        assert!(
            told.iter().any(|order| matches!(order, Order::Show(notice)
                if notice.title.contains("Téléphone") && notice.body == ".env")),
            "{told:?}"
        );
        assert!(matches!(bench.app().cards()[..], [Card::Secrets(_)]));
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Cancel(id)]);
        bench.update(Message::LetSecretsGo(id));
        assert_eq!(bench.asked(), [Command::LetSecretsGo(id)]);
    });
}

#[test]
fn a_path_that_was_copied_is_a_file_unless_the_user_says_no() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let (path, text) = (PathBuf::from("/home/ada/a.txt"), "~/a.txt".to_string());
        let given = Given::Path {
            path: path.clone(),
            text: text.clone(),
        };
        bench.update(Message::Pasted(Copied::Given(given)));
        assert_eq!(bench.asked(), [Command::Add(vec![path.clone()])]);
        let mut state = demo::calm();
        let mut item = demo::item(7, "a.txt", 1, 10);
        item.path = path.clone();
        state.parcel.items.push(item);
        bench.state(state);
        bench.update(Message::TakeBack(Undo::Path { path, text }));
        assert_eq!(bench.asked(), [Command::Remove(7)]);
        assert_eq!(bench.app().draft.text().trim_end(), "~/a.txt");
        assert_eq!(bench.app().panel, Some(Panel::Write(None)));

        let picture = PathBuf::from("/data/pasted/Image 2026-12-22 18.42.png");
        bench.update(Message::Pasted(Copied::Picture(picture.clone())));
        assert_eq!(bench.asked(), [Command::Add(vec![picture])]);
    });
}

#[test]
fn an_exchange_can_be_sent_again_as_it_was() {
    with_globals(|| {
        let mut state = demo::calm();
        state.devices[0].exchanges = demo::exchanges();
        let mut bench = Bench::new(state);
        let phone = fingerprint(PHONE);
        bench.update(Message::OpenExchanges(phone.clone()));
        assert!(bench.app().past.is_open);
        let first = demo::exchanges()[0].clone();
        bench.update(Message::ChooseExchange(phone.clone(), first.id));
        // The answer about another one comes late.
        bench.update(Message::ExchangeSeen(99, false));
        assert_eq!(bench.app().past.is_there, None);
        bench.update(Message::ExchangeSeen(first.id, true));
        bench.update(Message::Exchange(Act::Send));
        let again = Post {
            without: first.without.clone(),
            ..post(&["/home/ada/Vacances"])
        };
        assert_eq!(bench.asked(), [Command::Post(phone.clone(), again)]);

        bench.update(Message::OpenExchanges(phone.clone()));
        bench.update(Message::ClearExchanges(phone.clone()));
        assert_eq!(bench.asked(), [Command::ClearExchanges(phone)]);
        bench.key("z", Code::KeyW, Modifiers::COMMAND);
        assert_eq!(bench.asked(), [Command::PutExchangesBack]);
    });
}

#[test]
fn a_device_is_kept_once_its_signs_were_compared() {
    with_globals(|| {
        let tablet = fingerprint(TABLET);
        let mut bench = Bench::new(demo::calm());
        bench.update(Message::Open(Panel::Compare(tablet.clone())));
        bench.driver.click_on(super::CARD);
        let kept = Command::SetAccept(tablet.clone(), Accept::Ask);
        assert_eq!(bench.asked(), [kept]);

        // What a known one may do does not change.
        bench.update(Message::Compared(fingerprint(PHONE), true));
        assert_eq!(bench.asked(), []);
        bench.update(Message::Compared(tablet, false));
        assert_eq!(bench.asked(), []);
        assert!(bench.app().notice.as_ref().is_some_and(|one| one.is_error));
    });
}

#[test]
fn files_that_were_dropped_wait_for_the_end_of_the_comparison() {
    with_globals(|| {
        let tablet = fingerprint(TABLET);
        let mut bench = Bench::new(demo::calm());
        let at = bench.device_at(TABLET);
        let compare = Message::Open(Panel::Compare(tablet.clone()));

        bench.drop(files(&["/a"]), at);
        bench.update(compare.clone());
        bench.driver.click_on(super::CARD);
        let kept = || Command::SetAccept(tablet.clone(), Accept::Ask);
        let sent = Command::Post(tablet.clone(), post(&["/a"]));
        assert_eq!(bench.asked(), [kept(), sent]);

        // It is another device.
        bench.drop(files(&["/b"]), at);
        bench.update(compare.clone());
        bench.update(Message::Compared(tablet.clone(), false));
        assert_eq!(bench.asked(), []);
        // The first question was closed long ago.
        bench.update(Message::ClosePanel);
        bench.drop(files(&["/c"]), at);
        bench.update(Message::ClosePanel);
        bench.update(compare);
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [kept()]);
    });
}

/// Something that waits for the phone.
fn waits(wait: Wait) -> Transfer {
    Transfer {
        phase: Phase::Waiting(wait),
        files: Count { done: 0, total: 12 },
        bytes: Count {
            done: 0,
            total: 64_000_000,
        },
        speed: None,
        ..demo::sending()
    }
}

#[test]
fn shift_picks_several_devices_and_one_press_sends_to_all() {
    with_globals(|| {
        let mut bench = Bench::new(loaded());
        let shift = |on: bool| {
            let modifiers = if on {
                Modifiers::SHIFT
            } else {
                Modifiers::empty()
            };
            Message::Key(iced::keyboard::Event::ModifiersChanged(modifiers))
        };
        bench.update(shift(true));
        bench.click_device(PHONE);
        bench.click_device(LAPTOP);
        bench.click_device(LAPTOP);
        assert_eq!(bench.asked(), []);
        assert_eq!(
            bench.app().picked,
            [fingerprint(PHONE)],
            "a second one lets go"
        );
        // The keyboard as well.
        let laptop = control(&Spot::Device(fingerprint(LAPTOP)));
        bench.driver.focus(&laptop);
        bench.named(Named::Enter, Modifiers::SHIFT);
        // Who an unknown one is has to be looked at first.
        bench.click_device(TABLET);
        assert_eq!(bench.app().panel, Some(Panel::Device(fingerprint(TABLET))));
        bench.update(Message::ClosePanel);
        bench.update(shift(false));
        assert_eq!(bench.asked(), []);

        // A click on another one is for that one alone, and Escape lets go.
        let picked = bench.app().picked.clone();
        assert_eq!(picked, [fingerprint(PHONE), fingerprint(LAPTOP)]);
        bench.named(Named::Escape, Modifiers::empty());
        assert_eq!(bench.app().picked, []);
        bench.driver.app.picked = picked.clone();
        bench.click_device(PHONE);
        let to_both = [
            Command::Send(fingerprint(PHONE)),
            Command::Send(fingerprint(LAPTOP)),
        ];
        assert_eq!(bench.asked(), to_both);
        assert_eq!(bench.app().picked, []);

        // One that is no longer trusted is let go.
        bench.driver.app.picked = picked;
        let mut state = loaded();
        state.devices[1].standing = Standing::Impostor { known_as: None };
        bench.state(state);
        assert_eq!(bench.app().picked, [fingerprint(PHONE)]);
    });
}

/// The names of the devices beside their lights in the sky stay in the
/// window, also with the largest texts: near the right edge a name goes on
/// the left of its light.
#[test]
fn the_names_in_the_sky_stay_in_the_window() {
    with_globals(|| {
        let moving = |id, peer, done| Transfer {
            id,
            peer: demo::peer(peer),
            bytes: Count {
                done,
                total: 100_000_000,
            },
            ..demo::sending()
        };
        let mut state = loaded();
        state.parcel = Default::default();
        state.transfers = vec![
            moving(31, LAPTOP, 24_000_000),
            moving(30, PHONE, 62_000_000),
        ];
        let mut bench = Bench::new(state);
        for change in [
            Change::FontSize(colony_ui::FontSize::Large),
            Change::TextSize(colony_ui::TextSize::Large),
        ] {
            bench.update(Message::Edit(Edit::Standard(change)));
        }
        bench.driver.wait(0.0);
        let width = bench.app().size.width;
        let names: Vec<_> = bench
            .driver
            .texts()
            .into_iter()
            .filter(|(_, text)| text == "PC portable" || text == "Téléphone")
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
        // A text cut by the edge of the window is as wide as the room left.
        let look = crate::ui::Look::current(bench.app().size);
        let size = look.px(crate::ui::deck::MID).round();
        for (bounds, name) in names {
            let whole = crate::ui::fit::measure(&name, look.typo.medium, size, f32::MAX).width;
            assert!(
                bounds.x >= 0.0 && bounds.x + bounds.width <= width,
                "{name}: {bounds:?}"
            );
            assert!(bounds.width + 0.5 >= whole, "{name}: {bounds:?}, {whole}");
        }
    });
}

/// The small window of the design: the four ways to add files in the footer,
/// all of them in the window, and what waits on a line of its own.
#[test]
fn a_small_window_keeps_every_way_to_add_files_and_what_waits() {
    with_globals(|| {
        let sizes = [(480.0, 640.0), (720.0, 960.0)];
        for ((width, height), parked) in sizes
            .into_iter()
            .flat_map(|size| [(size, false), (size, true)])
        {
            let mut state = loaded();
            if parked {
                state.parcel = demo::parked();
                state.transfers = vec![waits(Wait::Away)];
            }
            let mut bench = Bench::new(state);
            bench.driver.app.size = Size::new(width, height);
            bench.driver.wait(0.0);
            let stops = bench.driver.stops();
            let outside: Vec<_> = stops
                .iter()
                .filter(|(_, bounds)| bounds.x + bounds.width > width + 0.5)
                .collect();
            assert!(outside.is_empty(), "{width}: {outside:?}");
            let window = Size::new(width, height);
            let deck = crate::ui::deck::Deck::new(window, &crate::ui::Look::current(window));
            let low: Vec<_> = stops
                .iter()
                .filter(|(_, bounds)| bounds.y > deck.footer - 60.0)
                .collect();
            let ways = 4 + usize::from(parked);
            assert_eq!(
                low.len(),
                ways,
                "{width}: the four ways and what waits, {stops:?}"
            );
            // The four words are spread over the whole row, none hidden.
            let waits =
                iced::advanced::widget::Id::from(crate::screens::header::WAITING.to_string());
            let last_word = low
                .iter()
                .filter(|(id, _)| id.as_ref() != Some(&waits))
                .map(|(_, bounds)| bounds.x + bounds.width)
                .fold(0.0, f32::max);
            assert!(last_word > deck.right - 24.0, "{width}: {low:?}");
            if parked {
                bench.driver.click_on(crate::screens::header::WAITING);
                assert_eq!(bench.app().panel, Some(Panel::Waiting), "{width}");
                bench.update(Message::ClosePanel);
            }
            // With the largest texts the words take more lines, whole.
            for change in [
                Change::FontSize(colony_ui::FontSize::Large),
                Change::TextSize(colony_ui::TextSize::Large),
            ] {
                bench.update(Message::Edit(Edit::Standard(change)));
            }
            bench.driver.wait(0.0);
            let look = crate::ui::Look::current(window);
            let size = look.px(crate::ui::deck::BODY).round();
            let mut words = vec!["Fichiers", "Dossier", "Texte", "Coller"];
            if parked {
                words.push("1 en attente");
            }
            let texts = bench.driver.texts();
            for word in words {
                let Some((bounds, _)) = texts.iter().find(|(_, text)| text == word) else {
                    panic!("{width}: {word} is not in {texts:?}");
                };
                let whole = crate::ui::fit::measure(word, look.typo.medium, size, f32::MAX).width;
                assert!(
                    bounds.x + bounds.width <= width && bounds.width + 0.5 >= whole,
                    "{width}: {word} at {bounds:?}, {whole} wide"
                );
            }
            // The plates stay under the head: the headline, its size and the
            // search.
            let head = ["12 fichiers", "12 en attente", "64\u{a0}Mo", "Chercher"];
            let head: Vec<_> = texts
                .iter()
                .filter(|(_, text)| head.contains(&text.as_str()))
                .collect();
            assert_eq!(head.len(), 3, "{width}: {texts:?}");
            let line = head
                .iter()
                .map(|(bounds, _)| bounds.y + bounds.height)
                .fold(0.0, f32::max);
            let plates = bench.driver.stops();
            let plates = plates.iter().filter(|(id, _)| {
                id.as_ref()
                    .is_some_and(|id| format!("{id:?}").contains("\"device-"))
            });
            for (_, plate) in plates {
                assert!(
                    plate.y >= line,
                    "{width}: {plate:?} over the head ending at {line}"
                );
            }
            preferences::Prefs::default().standard.apply();
        }
    });
}

#[test]
fn a_parcel_that_waits_is_explained_where_it_is() {
    with_globals(|| {
        let mut state = loaded();
        state.parcel = demo::parked();
        state.devices[0].here = false;
        state.transfers = vec![waits(Wait::Away)];
        let mut bench = Bench::new(state.clone());
        let phone = fingerprint(PHONE);
        bench.driver.click_on(crate::screens::header::WAITING);
        assert_eq!(bench.app().panel, Some(Panel::Waiting));
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Hurry(demo::sending().id)]);
        // What waits already does not leave twice by one click.
        bench.update(Message::ClosePanel);
        bench.click_device(PHONE);
        assert_eq!(bench.asked(), []);

        // While it waits for its turn, the same files can go elsewhere.
        state.parcel.fate = Fate::Ready;
        state.transfers = vec![waits(Wait::Turn)];
        bench.state(state.clone());
        bench.update(Message::ClosePanel);
        bench.click_device(PHONE);
        assert_eq!(bench.app().panel, Some(Panel::Device(phone.clone())));
        assert_eq!(bench.asked(), []);
        // Its card covers the plates.
        bench.update(Message::ClosePanel);
        bench.click_device(LAPTOP);
        assert_eq!(bench.asked(), [Command::Send(fingerprint(LAPTOP))]);

        // Other files can wait beside it.
        state.parcel = demo::parcel();
        bench.state(state);
        bench.update(Message::ClosePanel);
        bench.click_device(PHONE);
        assert_eq!(bench.asked(), [Command::Send(phone)]);
    });
}

#[test]
fn a_text_that_waits_is_neither_lost_nor_sent_twice() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        bench.driver.app.draft = text_editor::Content::with_text("See you at 8");
        let text = bench.app().draft.text();
        let mut state = demo::calm();
        state.transfers = vec![Transfer {
            text: Some(text.as_str().into()),
            ..waits(Wait::Away)
        }];
        bench.state(state.clone());
        assert!(!bench.app().has_draft(), "it is on the ring");

        // It exists nowhere else, so the program asks before it ends.
        bench.update(Message::Quit);
        assert_eq!(bench.app().panel, Some(Panel::Quit));
        assert!(bench.app().engine.is_some());
        let _ = bench.asked();
        let id = demo::sending().id;
        bench.update(Message::CancelTransfer(id));
        assert_eq!(bench.asked(), [Command::Cancel(id)]);
        assert_eq!(bench.app().draft.text(), text, "back where it was written");
        assert!(bench.app().notice.is_some(), "and that is said");
        // Sent to several devices, it comes back once.
        bench.update(Message::CancelTransfer(id));
        assert_eq!(bench.app().draft.text(), text);
        // Something else was written meanwhile, and the text has already left
        // the list of those that wait.
        bench.driver.app.draft = text_editor::Content::with_text("Buy bread");
        state.transfers[0].phase = Phase::Asking;
        bench.state(state.clone());
        bench.update(Message::CancelTransfer(id));
        let both = bench.app().draft.text();
        assert!(both.starts_with("Buy bread\n\nSee you at 8"), "{both:?}");
        let _ = bench.asked();

        // Files are on the disk: no question for them, unless it was full.
        state.transfers = vec![Transfer {
            unkept: Some(Failure::Unreadable),
            ..waits(Wait::Away)
        }];
        bench.state(state.clone());
        bench.update(Message::ClosePanel);
        bench.update(Message::Quit);
        assert!(bench.app().engine.is_some());
        state.transfers = vec![waits(Wait::Away)];
        bench.state(state);
        bench.update(Message::ClosePanel);
        bench.update(Message::Quit);
        assert!(bench.app().engine.is_none());
    });
}

#[test]
fn a_parcel_that_waited_for_a_week_asks_once() {
    with_globals(|| {
        let old = waits(Wait::Outdated);
        let mut bench = Bench::new(demo::calm());
        bench.driver.app.focused = false;
        bench.event(Event::Outdated(old.clone()));
        bench.state(State {
            transfers: vec![old.clone()],
            ..demo::calm()
        });
        let told = bench.told();
        let [Order::Show(notice)] = told.as_slice() else {
            panic!("one notification, not {told:?}");
        };
        let choices: Vec<_> = notice.choices.iter().map(|(choice, _)| *choice).collect();
        assert_eq!(choices, [Choice::Keep(old.id), Choice::Drop(old.id)]);
        assert!(matches!(bench.app().cards()[..], [Card::Outdated(_)]));
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Keep(old.id)]);
        bench.state(State {
            transfers: vec![waits(Wait::Away)],
            ..demo::calm()
        });
        let about = About::Transfer(old.id);
        assert_eq!(bench.told(), [Order::TakeBack(about)]);
    });
}

#[test]
fn one_button_tries_again_all_that_failed() {
    with_globals(|| {
        let failed = |number: u8| crate::engine::state::FailedFile {
            name: format!("{number}.jpg"),
            why: Failure::Changed,
        };
        let partly = Transfer {
            phase: Phase::Done,
            files: Count { done: 5, total: 12 },
            failures: (0..7).map(failed).collect(),
            ..demo::sending()
        };
        let mut state = demo::calm();
        state.transfers = vec![partly];
        let mut bench = Bench::new(state);
        assert_eq!(crate::wording::retry(7), "Réessayer ces 7 fichiers");
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::SendAgain(demo::sending().id)]);
    });
}

/// The phone offers its folder again: 14 new photos, 312 that are here.
fn again() -> State {
    State {
        request: Some(Request {
            from: demo::peer(PHONE),
            offer: demo::camera(),
            ..demo::request()
        }),
        ..demo::calm()
    }
}

#[test]
fn what_is_ticked_on_the_card_goes_with_the_answer() {
    with_globals(|| {
        let mut bench = Bench::new(again());
        let id = demo::request().id;
        // As it comes: the new ones, in a folder of their own.
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Accept(id, Yes::default())]);

        bench.update(Message::Details);
        let cards = bench.app().cards();
        assert!(matches!(cards[..], [Card::Request(_)]));
        // One new photo stays there, and one of the old ones comes again.
        for message in [
            Message::Tick(0),
            Message::Tick(14),
            Message::NextCompletes(true),
            Message::Trust(Trust::Month),
        ] {
            bench.update(message);
        }
        bench.driver.click_on(super::CARD);
        let month = demo::now() + Duration::from_secs(30 * 86_400);
        let yes = Yes {
            files: Some((1..15).collect()),
            completes: Some(true),
            trust: Some(Accept::Until(month)),
            habit: Some(true),
        };
        assert_eq!(bench.asked(), [Command::Accept(id, yes)]);

        // Without a single tick, there is nothing to accept.
        bench.update(Message::TickAll(0));
        bench.update(Message::TickAll(0));
        bench.key("a", Code::KeyA, Modifiers::ALT);
        assert_eq!(bench.asked(), []);
    });
}

#[test]
fn a_request_its_start_and_its_end_are_one_notification() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        bench.driver.app.focused = false;
        let state = again();
        let request = state.request.clone().unwrap();
        bench.event(Event::Asked(request.clone()));
        bench.state(state);
        let transfer = Transfer {
            id: request.id,
            phase: Phase::Moving,
            ..demo::received()
        };
        let during = |transfer: &Transfer| State {
            transfers: vec![transfer.clone()],
            ..demo::calm()
        };
        bench.state(during(&transfer));
        // The bytes that come say nothing.
        for done in 1..5 {
            let mut moving = transfer.clone();
            moving.bytes.done = done;
            bench.state(during(&moving));
        }
        let done = Transfer {
            phase: Phase::Done,
            ..transfer
        };
        bench.event(Event::Finished(done.clone()));
        bench.state(during(&done));

        let told = bench.told();
        let notices: Vec<_> = told
            .iter()
            .map(|order| match order {
                Order::Show(notice) => notice,
                Order::TakeBack(about) => panic!("{about:?} taken back"),
            })
            .collect();
        assert_eq!(notices.len(), 3, "asked, begun, over");
        let same = About::Transfer(request.id);
        assert!(notices.iter().all(|notice| notice.about == same));
        assert!(notices[0].body.contains("312"), "{}", notices[0].body);
        let choices: Vec<_> = notices[2]
            .choices
            .iter()
            .map(|(choice, _)| *choice)
            .collect();
        assert_eq!(choices, [Choice::ShowFiles, Choice::Copy]);
    });
}

#[test]
fn a_request_nobody_answered_stays_as_a_missed_one() {
    with_globals(|| {
        let state = again();
        let request = state.request.clone().unwrap();
        let mut bench = Bench::new(state);
        bench.driver.app.focused = false;
        bench.event(Event::Missed(request.clone()));
        bench.state(demo::calm());
        let told = bench.told();
        let [Order::Show(notice)] = &told[..] else {
            panic!("{told:?}")
        };
        assert_eq!(notice.about, About::Transfer(request.id));
        assert!(matches!(bench.app().cards()[..], [Card::Missed(_)]));
        assert_eq!(bench.app().notice, None);

        // A device that insists does not fill the window.
        for id in 100..120 {
            let request = Request {
                id,
                ..request.clone()
            };
            bench.event(Event::Missed(request));
        }
        assert_eq!(bench.app().missed.len(), super::MOST_MISSED);
        assert_eq!(bench.app().missed[0].request.id, 119, "the last one first");
        for _ in 0..super::MOST_MISSED {
            bench.named(Named::Escape, Modifiers::empty());
        }
        assert!(bench.app().cards().is_empty());
    });
}

#[test]
fn the_door_opens_from_the_tray_and_closes_by_itself() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        bench.driver.app.prefs.transfers.door = Door::Known;
        bench.update(Message::Desk(Said::Moment(true)));
        let [Command::Configure(settings)] = &bench.asked()[..] else {
            panic!("one order")
        };
        assert_eq!(settings.door, Door::Known);
        assert_eq!(settings.door_at(demo::now()), Door::Everyone);
        assert!(bench.app().open_for().is_some());

        bench.update(Message::Passed);
        assert_eq!(bench.asked(), [], "not yet");
        bench.driver.app.now = Some(demo::now() + Duration::from_secs(601));
        assert_eq!(bench.app().open_for(), None);
        bench.update(Message::Passed);
        assert_eq!(bench.app().prefs.transfers.open_until, None);
        assert_eq!(bench.asked().len(), 1);

        // Any other choice closes it at once.
        bench.update(Message::Moment(true));
        bench.update(Message::Desk(Said::Door(Door::Nobody)));
        let settings = &bench.app().prefs.transfers;
        assert_eq!((settings.door, settings.open_until), (Door::Nobody, None));
    });
}

#[test]
fn many_texts_leave_the_last_ones() {
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        for number in 0..super::MOST_LETTERS + 5 {
            bench.event(Event::Text {
                from: demo::peer(PHONE),
                text: number.to_string().into(),
            });
        }
        let letters = &bench.app().letters;
        assert_eq!(letters.len(), super::MOST_LETTERS);
        assert_eq!(&*letters[0].text, "5");
    });
}

/// A fast mouse moves a thousand times a second, and all of it comes at once after a
/// moment without an answer. iced drops what does not fit in its queue of 100 events.
#[test]
fn what_comes_behind_thousands_of_moves_is_heard() {
    use iced::{Event, mouse, window};
    with_globals(|| {
        let mut bench = Bench::new(demo::calm());
        let moved = |step: u16| {
            let position = Point::new(f32::from(step % 600), 200.0);
            Event::Mouse(mouse::Event::CursorMoved { position })
        };
        let mut events: Vec<Event> = (0..3000).map(moved).collect();
        events.push(iced_test::simulator::press_key(Named::Escape, None));
        bench.driver.app.panel = Some(Panel::Address);
        bench.driver.act(&events);
        assert_eq!(bench.driver.app.panel, None, "the key was lost");

        let id = window::Id::unique();
        let close = Event::Window(window::Event::CloseRequested);
        let status = iced::event::Status::Ignored;
        let told = bench.driver.app.heard(id, &close, status);
        assert!(matches!(told, Some(Message::Window(window, _)) if window == id));
    });
}

/// The picture under the window, one row for each state of the approved
/// pictures (section 3 of the plan), and for each card that has a place.
#[test]
fn the_scene_follows_the_state_of_the_window() {
    use crate::app::Letter;
    use crate::engine::state::FailedFile;
    use crate::screens::scene_of;
    use tetrapod_scene::Scene;
    with_globals(|| {
        let with_transfers = |transfers: Vec<Transfer>| State {
            transfers,
            ..demo::calm()
        };
        let done = Transfer {
            phase: Phase::Done,
            files: Count {
                done: 24,
                total: 25,
            },
            failures: vec![FailedFile {
                name: "IMG_2044.jpg".into(),
                why: Failure::Changed,
            }],
            ..demo::sending()
        };
        let cut = Transfer {
            phase: Phase::Stopped(Failure::Cut),
            ..demo::sending()
        };
        let pin = Transfer {
            phase: Phase::Pin {
                wrong: false,
                left: 3,
            },
            ..demo::sending()
        };
        let coming = Transfer {
            phase: Phase::Moving,
            files: Count { done: 8, total: 18 },
            ..demo::received()
        };
        let outdated = Transfer {
            phase: Phase::Waiting(Wait::Outdated),
            ..demo::sending()
        };
        let secrets = Transfer {
            phase: Phase::Waiting(Wait::Secrets),
            ..demo::sending()
        };
        let mut impostor = demo::calm();
        impostor.devices[2].standing = Standing::Impostor { known_as: None };
        let mut small = demo::app(demo::calm());
        small.size = Size::new(480.0, 640.0);
        let mut letter = demo::app(demo::calm());
        letter
            .letters
            .push_back(Letter::new(demo::peer(LAPTOP), "On se retrouve ici".into()));
        let open = |state: State, panel: Panel| {
            let mut app = demo::app(state);
            let _ = app.update(Message::Open(panel));
            app
        };
        use crate::ui::scene::Shade::{Alarm, Bare, Plain};
        let rows: Vec<(&str, App, (Scene, crate::ui::scene::Shade))> = vec![
            ("accueil", demo::app(demo::calm()), (Scene::Home, Plain)),
            ("petite fenêtre", small, (Scene::Home, Plain)),
            (
                "personne ne répond",
                demo::app(demo::alone()),
                (Scene::Home, Plain),
            ),
            ("un parcel prêt", demo::app(loaded()), (Scene::Ramp, Plain)),
            (
                "en route",
                demo::app(with_transfers(vec![demo::sending()])),
                (Scene::Flight, Plain),
            ),
            (
                "décollage: les fichiers sont dans la soute",
                demo::app(with_transfers(vec![Transfer {
                    phase: Phase::Preparing,
                    ..demo::sending()
                }])),
                (Scene::Ramp, Plain),
            ),
            (
                "tout est parti, la réponse se fait attendre",
                demo::app(with_transfers(vec![Transfer {
                    bytes: Count {
                        done: 64_000_000,
                        total: 64_000_000,
                    },
                    ..demo::sending()
                }])),
                (Scene::Arrival, Plain),
            ),
            ("demande", demo::app(demo::busy()), (Scene::Landing, Plain)),
            (
                "en attente",
                open(with_transfers(vec![waits(Wait::Away)]), Panel::Waiting),
                (Scene::Waiting, Plain),
            ),
            (
                "c'est arrivé",
                demo::app(with_transfers(vec![done])),
                (Scene::Arrival, Plain),
            ),
            (
                "coupé",
                demo::app(with_transfers(vec![cut])),
                (Scene::Flight, Plain),
            ),
            (
                "réception",
                demo::app(with_transfers(vec![coming])),
                (Scene::Landing, Plain),
            ),
            (
                "reçu",
                demo::app(with_transfers(vec![demo::received()])),
                (Scene::Landing, Plain),
            ),
            (
                "code demandé",
                demo::app(with_transfers(vec![pin])),
                (Scene::Arrival, Plain),
            ),
            (
                "carte d'un appareil",
                open(demo::calm(), Panel::Device(fingerprint(PHONE))),
                (Scene::Arrival, Bare),
            ),
            (
                "nom connu, autre certificat",
                open(impostor.clone(), Panel::Device(fingerprint(TABLET))),
                (Scene::Arrival, Alarm),
            ),
            (
                "comparaison d'un imposteur",
                open(impostor, Panel::Compare(fingerprint(TABLET))),
                (Scene::Arrival, Alarm),
            ),
            ("texte reçu", letter, (Scene::Landing, Plain)),
            (
                "colis d'une semaine",
                demo::app(with_transfers(vec![outdated])),
                (Scene::Waiting, Plain),
            ),
            (
                "clés et mots de passe",
                demo::app(with_transfers(vec![secrets])),
                (Scene::Ramp, Plain),
            ),
            (
                "pare-feu",
                open(demo::calm(), Panel::Firewall),
                (Scene::Home, Plain),
            ),
            (
                "liste du colis",
                open(loaded(), Panel::Parcel),
                (Scene::Ramp, Plain),
            ),
        ];
        for (name, app, want) in rows {
            assert_eq!(scene_of(&app), want, "{name}");
        }
        // Left for the plates, the journey gives the scene of the home back,
        // and a press on the plate of the device on its way brings it again.
        let mut bench = Bench::new(with_transfers(vec![demo::sending()]));
        bench.driver.click_on(crate::screens::journey::LEAVE);
        assert_eq!(scene_of(bench.app()), (Scene::Home, Plain));
        bench.click_device(PHONE);
        assert_eq!(scene_of(bench.app()), (Scene::Flight, Plain));
        assert_eq!(bench.asked(), [], "nothing is sent by that press");
    });
}

/// The PIN is typed in the field of its panel, with digits that do not go to
/// the plates under it, and Enter sends it.
#[test]
fn a_pin_is_typed_in_its_panel_and_sent_with_enter() {
    with_globals(|| {
        let asks = Transfer {
            phase: Phase::Pin {
                wrong: false,
                left: 3,
            },
            ..demo::sending()
        };
        let id = asks.id;
        let mut bench = Bench::new(State {
            transfers: vec![asks],
            ..loaded()
        });
        assert!(matches!(bench.app().cards()[..], [Card::Pin(_)]));
        bench.driver.focus(super::PIN);
        bench.driver.type_digits("1234");
        assert_eq!(bench.app().pin, "1234");
        bench.named(Named::Enter, Modifiers::empty());
        assert_eq!(bench.asked(), [Command::Pin(id, "1234".to_string())]);
    });
}

/// What came of a transfer stays on the journey until "Terminé".
#[test]
fn a_result_is_read_on_the_journey_and_closed_there() {
    with_globals(|| {
        let failed = crate::engine::state::FailedFile {
            name: "IMG_2044.jpg".into(),
            why: Failure::Changed,
        };
        let done = Transfer {
            phase: Phase::Done,
            files: Count {
                done: 24,
                total: 25,
            },
            failures: vec![failed],
            ..demo::sending()
        };
        let id = done.id;
        let mut bench = Bench::new(State {
            transfers: vec![done],
            ..demo::calm()
        });
        // No plate: the journey has the place.
        assert_eq!(
            bench
                .driver
                .bounds(&control(&Spot::Device(fingerprint(PHONE)))),
            None
        );
        // One failure: its line has the way to send it again.
        let texts = bench.driver.texts_in(super::CARD);
        assert_eq!(texts, [t("retry_word")]);
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::SendAgain(id)]);
        // What was received: shown, copied, then closed.
        let received = demo::received();
        let mut bench = Bench::new(State {
            transfers: vec![received.clone()],
            ..demo::calm()
        });
        let texts = bench.driver.texts_in(super::CARD);
        assert_eq!(texts, [t("done_word")]);
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Dismiss(received.id)]);
        // Escape closes it as well.
        bench.named(Named::Escape, Modifiers::empty());
        assert_eq!(bench.asked(), [Command::Dismiss(received.id)]);
    });
}

/// "Nom connu, autre certificat": the old one is forgotten after two presses,
/// or the new one is taken as known.
#[test]
fn a_device_with_the_name_of_a_known_one_is_answered_on_its_panel() {
    with_globals(|| {
        let mut state = demo::calm();
        state.devices[1].here = false;
        let mut other = demo::device(5);
        other.name = "PC portable".into();
        other.standing = Standing::Impostor { known_as: None };
        let new = other.fingerprint.clone();
        state.devices.push(other);
        let mut bench = Bench::new(state);
        bench.update(Message::Open(Panel::Device(new.clone())));
        let texts = bench.driver.texts_in(super::CARD);
        assert_eq!(texts, [t_with_name("forget_old", "PC portable")]);
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [], "asked first");
        bench.driver.click_on(super::CARD);
        assert_eq!(bench.asked(), [Command::Forget(fingerprint(LAPTOP))]);
        bench.driver.click_on(crate::screens::cards::TAKE_AS_KNOWN);
        assert_eq!(bench.asked(), [Command::SetAccept(new, Accept::Ask)]);
    });
}

fn t_with_name(key: &str, name: &str) -> String {
    crate::i18n::t_with(key, &[("name", name)])
}

/// What the ship scene is told, one row per state of the window that moves it.
#[test]
fn the_scene_is_told_what_the_window_shows() {
    use crate::screens::story_of;
    use tetrapod_scene::Told;
    with_globals(|| {
        let with_transfers = |transfers: Vec<Transfer>| {
            demo::app(State {
                transfers,
                ..demo::calm()
            })
        };
        let preparing = Transfer {
            phase: Phase::Preparing,
            ..demo::sending()
        };
        let all_sent = Transfer {
            bytes: Count {
                done: 64_000_000,
                total: 64_000_000,
            },
            ..demo::sending()
        };
        let silent = Transfer {
            silent: Some(Duration::from_secs(6)),
            ..demo::sending()
        };
        let cut = Transfer {
            phase: Phase::Stopped(Failure::Cut),
            ..demo::sending()
        };
        let coming = Transfer {
            phase: Phase::Moving,
            bytes: Count {
                done: 30,
                total: 100,
            },
            ..demo::received()
        };
        let rows: Vec<(&str, App, Told)> = vec![
            ("accueil", demo::app(demo::calm()), Told::Home),
            ("un colis prêt", demo::app(loaded()), Told::Ramp),
            (
                "dans la soute",
                with_transfers(vec![preparing]),
                Told::Asking,
            ),
            (
                "en route",
                with_transfers(vec![demo::sending()]),
                Told::Flight,
            ),
            (
                "tout est parti",
                with_transfers(vec![all_sent]),
                Told::Arrival,
            ),
            ("demande", demo::app(demo::busy()), Told::Landing),
            (
                "réception",
                with_transfers(vec![coming.clone()]),
                Told::Settling,
            ),
            (
                "reçu",
                with_transfers(vec![demo::received()]),
                Told::Settling,
            ),
            ("coupé", with_transfers(vec![cut.clone()]), Told::Flight),
        ];
        for (name, app, told) in rows {
            assert_eq!(story_of(&app).told, told, "{name}");
        }
        let flight = story_of(&with_transfers(vec![demo::sending()]));
        assert!((flight.done - 39.7 / 64.0).abs() < 1e-3);
        assert!((flight.speed - 9.0).abs() < 1e-3 && !flight.silent);
        assert!(story_of(&with_transfers(vec![silent])).silent);
        assert!(
            story_of(&with_transfers(vec![cut])).silent,
            "a cut flight rests"
        );
        assert_eq!(story_of(&with_transfers(vec![coming.clone()])).done, 0.3);
        assert_eq!(story_of(&with_transfers(vec![demo::received()])).done, 1.0);
        let items = demo::parcel().items.len().min(5) as u8;
        assert_eq!(story_of(&demo::app(loaded())).prints, items);
        // The scene of the window follows: told once, at rest afterwards.
        let mut app = demo::app(demo::calm());
        assert_eq!(app.play.story().told, Told::Home);
        show(&mut app, loaded());
        assert_eq!(app.play.story().told, Told::Ramp);
    });
}

/// A change to another picture waits for its layers, then plays whole; the
/// texts do not wait. Without a graphics card, or with frames too slow, the
/// pictures are let go and the scene stays still.
#[test]
fn a_change_of_picture_waits_for_its_layers_then_plays_whole() {
    use crate::app::scene::Read;
    use crate::ui::scene::pictures::{self, Pictures};
    use std::sync::Arc;
    use tetrapod_scene::{Light, Scene, Told, draw};
    with_globals(|| {
        let light = Light::Soir;
        let read = |scene: Scene| {
            let names = draw::needs(scene);
            (names.clone(), pictures::read(light, &names).unwrap())
        };
        let mut app = demo::app(demo::calm());
        let (home, pictures) = read(Scene::Home);
        app.scene_pictures = Arc::new(Pictures::default().with(light, pictures, &home));
        assert!(app.scene_alive(true));
        show(&mut app, loaded());
        assert_eq!(
            app.play.story().told,
            Told::Home,
            "the ramp is not read yet"
        );
        assert!(crate::screens::story_of(&app).told == Told::Ramp);
        let (_, ramp) = read(Scene::Ramp);
        let _ = app.update(Message::Pictures(light, Read(Ok(ramp))));
        assert_eq!(app.play.story().told, Told::Ramp);
        assert!(app.scene_alive(true));
        // What is not wanted any more is let go.
        assert!(app.scene_pictures.get("ramp-ground").is_some());
        let _ = app.update(Message::NoCard);
        assert!(app.stills_only && app.scene_pictures.named.is_empty());
        assert!(!app.scene_alive(true));
        let mut slow = demo::app(demo::calm());
        let _ = slow.update(Message::TooSlow);
        assert!(slow.stills_only && !slow.scene_may_move());
        // Pictures that cannot be read leave the stills.
        let mut broken = demo::app(demo::calm());
        let _ = broken.update(Message::Pictures(light, Read(Err("broken".into()))));
        assert!(broken.stills_only);
    });
}

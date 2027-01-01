//! The window: its state, and what each message does. `crate::screens` draws
//! it.

mod answer;
mod cards;
#[cfg(test)]
pub mod demo;
mod drag;
#[cfg(test)]
mod driver;
mod edit;
mod keys;
mod outside;
mod past;
#[cfg(test)]
mod redraw_tests;
pub mod scene;
mod seats;
mod several;
#[cfg(test)]
mod shots;
#[cfg(test)]
mod speed;
#[cfg(test)]
mod tests;
mod thumbs;
mod windows;

pub use answer::{Answer, Taken, Trust};
pub use cards::{Card, Letter, Missed, Panel, has_result};
pub use drag::{Dragged, DropsOn};
pub use edit::{Edit, Page};
pub use keys::control;
pub use past::{Act, Past};
pub use seats::Spot;

use crate::computer::{self, ThisComputer};
use crate::desktop::clipboard::{self, Copied};
#[cfg(target_os = "linux")]
use crate::desktop::drops;
use crate::desktop::files::{self, Picked};
use crate::desktop::given::Given;
use crate::desktop::{About, Desk, Said};
use crate::engine::bulk::Bulk;
use crate::engine::state::{Fate, Offer, Phase, Reception, Request, Standing, Transfer, Wait};
use crate::engine::weblink::WebLink;
use crate::engine::{Accept, Engine, Event, Failure, Fingerprint, Settings, Setup, State, Update};
use crate::i18n::{t, t_with};
use crate::instance::{Asked, Order, Orders};
use crate::preferences::{self, Prefs};
use crate::terminal::{self, Errands};
use crate::ui::hear::Hear;
use crate::ui::{Look, focus};
use crate::{NAME, places, screens, wording};
use colony_ui::theme::{active_palette, effective_accent};
use iced::time::Instant;
use iced::widget::text_editor;
use iced::{Element, Size, Subscription, Task, Theme, keyboard, window};
use seats::Seats;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// How long a message that needs no answer stays.
const NOTICE: Duration = Duration::from_secs(6);
/// The same for one that can be taken back.
const TAKE_BACK: Duration = Duration::from_secs(12);
/// How long "sent" stays under a device.
const SENT: Duration = Duration::from_secs(8);
/// How often an open window learns who has come and who has left.
const LOOK_AROUND: Duration = Duration::from_secs(150);
/// The same while the user opens the firewall and waits to see it work. Longer
/// than a search, which would be cut by the next one.
const TRY_AGAIN: Duration = Duration::from_secs(8);
/// A request cannot be answered in its first moments: the card may come under a
/// click or a key that was for something else.
const TOO_SOON: Duration = Duration::from_millis(800);

/// How often the card of a request looks at the time that is left.
const COUNTS: Duration = Duration::from_secs(5);

/// The most that the field for a text holds, in bytes: what is read of a drag. iced
/// lays all of it out, which takes hundreds of times its size in memory.
const LONGEST_DRAFT: usize = 1024 * 1024;

/// The texts and the missed requests kept for the user. A device can send many.
const MOST_LETTERS: usize = 50;
const MOST_MISSED: usize = 5;

/// The fields and cards that the keyboard is sent to.
pub const PIN: &str = "pin";
pub const ADDRESS: &str = "address";
pub const DRAFT: &str = "draft";
pub const CARD: &str = "card";

#[derive(Default)]
pub struct App {
    pub prefs: Prefs,
    /// Where preferences are saved. `None` keeps them in memory: in the tests,
    /// and on a system without a configuration folder.
    prefs_path: Option<PathBuf>,
    pub page: Page,
    /// `None` in the tests, and when it could not start.
    engine: Option<Engine>,
    /// What the engine last said.
    pub state: State,

    window: Option<window::Id>,
    pub size: Size,
    focused: bool,
    /// Whether the desktop tells of files that are dropped, and where.
    pub drops_on: DropsOn,
    /// Files are held over the window, on the desktops that do not say where.
    dragging: bool,
    drags: drag::Drags,
    /// Dropped on a device that is not known, until the user has answered.
    pub held: Vec<PathBuf>,
    desk: Desk,
    /// The desktop shows the icon, so the window can be closed.
    pub has_icon: bool,
    /// The desktop shows no notification with buttons.
    no_buttons: bool,
    /// The user was told that the program goes on without its window.
    told_staying: bool,

    seats: Seats,
    /// The device under the pointer or the keyboard.
    pub pointed: Option<Spot>,
    /// The devices picked with Shift, to send to all of them.
    pub picked: Vec<Fingerprint>,
    /// Shift is held.
    shift: bool,
    /// The last frame that was asked for.
    last_frame: Option<Instant>,
    /// The ship scene in time.
    pub play: tetrapod_scene::Play,
    /// Its pictures, read for the graphics card, and the light of those being
    /// read.
    pub scene_pictures: Arc<crate::ui::scene::pictures::Pictures>,
    reading: Option<tetrapod_scene::Light>,
    /// The photos that went up into the hold when the files left.
    sent_photos: [Option<iced::widget::image::Handle>; 5],
    /// The frames of the scene were too slow, or its pictures could not be
    /// read: stills for the rest of the session.
    pub stills_only: bool,
    /// A time of the scene that does not pass, for the pictures of the tests.
    #[cfg(test)]
    pub scene_at: Option<std::time::Duration>,
    /// Only the scene, its veils and what lies on the ground, without a word:
    /// the tests measure the texts against it.
    #[cfg(test)]
    pub backdrop: bool,
    /// Pixels for a point on the screen of the window. `None` until the
    /// desktop says.
    scale: Option<f32>,
    /// The small pictures of the photos on the ground.
    pub thumbs: thumbs::Thumbs,
    pub panel: Option<Panel>,
    /// The transfers whose journey the user left for the plates: it comes back
    /// with another one, or a press on the plate of a device on its way.
    pub left: Vec<u64>,
    /// The panel was opened over a request, which waits behind it.
    request_behind: bool,
    pub letters: VecDeque<Letter>,
    /// The requests that nobody answered, the last one first.
    pub missed: VecDeque<Missed>,
    pub answer: Answer,
    /// The text to send, kept until it is sent.
    pub draft: text_editor::Content,
    pub address: String,
    pub address_state: Knock,
    pub pin: String,
    /// The card about the firewall shows how to take its commands back.
    pub undo: bool,
    /// The card of a device shows all of its addresses.
    pub all_links: bool,
    /// The report, once it is written.
    pub report: Option<Arc<str>>,
    /// The device that the next press on "forget" forgets.
    pub about_to_forget: Option<Fingerprint>,
    pub past: Past,
    pub notice: Option<Notice>,
    /// What terminals asked for.
    errands: Errands,
    number: u64,
    pub now: Option<SystemTime>,
}

/// What a press on the plate of a device does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnPress {
    SendFiles,
    SendText,
    /// To all the devices picked with Shift.
    SendToAll,
    /// Shows the transfer that runs.
    Follow,
    /// Shows who it is.
    Look,
}

/// The address typed by hand.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Knock {
    #[default]
    Idle,
    Waiting,
    Failed(Failure),
}

/// A message over the window.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: String,
    /// Stays until it is read.
    pub is_error: bool,
    pub undo: Option<Undo>,
    number: u64,
}

/// What a message lets the user take back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undo {
    /// What was taken out of the parcel.
    Parcel,
    /// The exchanges with a device that were erased.
    Exchanges,
    /// A text was the path of a file, and was added as that file.
    Path { path: PathBuf, text: String },
}

#[derive(Debug, Clone)]
pub enum Message {
    // Preferences
    TogglePreferences,
    Edit(Edit),

    // The window and what is around it
    Window(window::Id, window::Event),
    Key(keyboard::Event),
    Desk(Said),
    /// Another launch of the program asks for something.
    Order(Asked),
    /// The terminals that wait are told what is new.
    Terminals,
    Quit,
    /// The same, although a transfer runs.
    QuitNow,
    Leave,
    DismissNotice,
    NoticeExpired(u64),

    /// A frame, while something of the window moves.
    Frame(Instant),
    /// The pointer moved over the window: the vapour drifts again.
    Touched,
    /// Pictures of the scene were read.
    Pictures(tetrapod_scene::Light, scene::Read),
    /// The scene draws too slowly here.
    TooSlow,
    /// The window is drawn by the processor, which draws no scene.
    NoCard,
    /// The pixels for a point of the window's screen.
    Scale(f32),
    /// A small picture of a photo of the parcel, read, or not.
    Photo(PathBuf, u64, Option<iced::widget::image::Handle>),

    Engine(Update),
    LookAround,
    RenewIdentity,
    TryPortAgain,
    /// The usual port is taken: listen on this one.
    UsePort(u16),

    // The parcel
    PickFiles,
    PickFolders,
    Picked(Picked),
    Paste,
    Pasted(Copied),
    RemoveItem(u64),
    EmptyParcel,
    TakeBack(Undo),
    /// The pointer or the keyboard is on an item of the open parcel.
    LeaveOut(Bulk, bool),
    /// Something is dragged over the window, or was dropped on it.
    Dragged(Dragged),
    /// Back to the plates from the journey: "Envoyer autre chose".
    LeaveJourney,

    // The plates
    Point(Spot, bool),
    Press(Spot),
    Open(Panel),
    ClosePanel,
    Search,
    Undo,
    AllLinks,
    Address(String),
    AddAddress,

    /// To every device picked with Shift.
    SendToAll,

    // One device
    /// What was dropped on it goes, although it is not known.
    SendHeld(Fingerprint),
    /// The signs on both screens are the same, or not.
    Compared(Fingerprint, bool),
    OpenExchanges(Fingerprint),
    ChooseExchange(Fingerprint, u64),
    ExchangeSeen(u64, bool),
    Exchange(Act),
    ClearExchanges(Fingerprint),
    Send(Fingerprint),
    Accept(Fingerprint, Accept),
    /// Asks where its files go from now on.
    PickOwnFolder(Fingerprint),
    OwnFolder(Fingerprint, Picked),
    UsualFolder(Fingerprint),
    /// Whether a folder that it sends again goes into the one that is here.
    Habit(Fingerprint, bool),
    ListenAgain(Fingerprint),
    Forget(Fingerprint),
    CancelTransfer(u64),
    Dismiss(u64),
    SendAgain(u64),
    /// A parcel that waits leaves now.
    Hurry(u64),
    /// It waits for another week.
    Keep(u64),
    /// Its keys and passwords leave with the rest.
    LetSecretsGo(u64),
    Pin(String),
    SendPin(u64),
    Write(text_editor::Action),
    SendDraft(Option<Fingerprint>),

    // A request, and what arrived
    Ready(u64),
    Details,
    /// The details of the folder and of the device, or the files.
    Options(bool),
    /// One file of the offer, by its place in it.
    Tick(usize),
    /// All of them from there on.
    TickAll(usize),
    Completes(bool),
    /// The same for the next times.
    NextCompletes(bool),
    Trust(Trust),
    KeepDevice,
    KeepFolder,
    OtherFolder(u64),
    FolderPicked(u64, Picked),
    Yes(u64),
    No(u64),
    CloseMissed,
    CopyLetter,
    CloseLetter,
    OpenLink(WebLink),
    /// The next offer of the device of this transfer is taken whole.
    TakeAgain(u64),
    /// What a transfer brought, in the file manager.
    ShowReceived(u64),
    CopyReceived(u64),
    CopyPaths(u64),
    FilesCopied(bool),
    Shown(PathBuf, bool),
    Copy(String),
    /// Copies the commands that open the firewall.
    CopyRules,
    /// Opens the door to everyone for a moment, or closes it again.
    Moment(bool),
    /// Time has passed: the door may be closed by now.
    Passed,
}

/// Runs until the user quits. The window can come and go.
pub fn run(order: Order, orders: Orders) -> iced::Result {
    // iced wants to be able to boot again, and never does.
    let start = Mutex::new(Some((order, orders)));
    // The Colony fonts: JetBrainsMono Nerd Font for the interface and its
    // glyphs, OpenDyslexic for the accessibility swap, Font Awesome. Its light
    // weights for the titles of the scene.
    let ran = colony_ui::fonts::BYTES
        .into_iter()
        .chain(crate::ui::look::LIGHT_FONTS)
        .fold(
            iced::daemon(
                move || App::boot(start.lock().ok().and_then(|mut start| start.take())),
                App::update,
                App::view,
            ),
            |daemon, font| daemon.font(font),
        )
        .title(|_: &App, _window| NAME.to_string())
        .theme(|app: &App, _window| app.theme())
        .subscription(App::subscription)
        .default_font(colony_ui::ui_font())
        // The plates, the icons and the ring are rounded shapes.
        .antialiasing(true)
        .run();
    clipboard::let_go();
    ran
}

impl App {
    /// The state at launch, with the saved preferences in effect before the
    /// first frame is drawn.
    fn boot(start: Option<(Order, Orders)>) -> (Self, Task<Message>) {
        let prefs_path = preferences::file_path();
        let loaded = prefs_path
            .as_deref()
            .map_or(Ok(Prefs::default()), preferences::load);
        let (prefs, error) = match loaded {
            Ok(prefs) => (prefs, None),
            Err(error) => (Prefs::default(), Some(error)),
        };
        // Before the notice below, so it is written in the chosen language.
        prefs.apply();

        let (desk, said) = Desk::connect();
        let mut app = Self {
            prefs,
            prefs_path,
            desk,
            size: crate::ui::look::DRAWN_FOR,
            // Wayland says it once there is a window.
            drops_on: if windows::is_wayland() {
                DropsOn::Nothing
            } else {
                DropsOn::Window
            },
            now: Some(SystemTime::now()),
            ..Self::default()
        };
        if let Some(error) = error {
            tracing::warn!("cannot read the preferences: {error}");
            app.fail(t_with("preferences_load_failed", &[("error", &error)]));
        }
        app.page.starts_with_session = edit::repair_startup();
        app.page.has_script = edit::repair_script();
        let mut tasks = vec![Task::run(said, Message::Desk), app.start_engine()];
        #[cfg(target_os = "linux")]
        tasks.push(Task::run(drops::stream(), Message::Dragged));
        if let Some((order, orders)) = start {
            tasks.push(app.obey(order));
            tasks.push(Task::run(orders.stream(), Message::Order));
        }
        app.wear_face();
        (app, Task::batch(tasks))
    }

    fn start_engine(&mut self) -> Task<Message> {
        let settings = self.prefs.transfers.clone();
        let computer = Arc::new(ThisComputer);
        let started = places::engine()
            .and_then(|places| Engine::start(Setup::new(places, settings, computer)));
        match started {
            Ok((engine, updates)) => {
                self.engine = Some(engine);
                Task::run(updates.stream(), Message::Engine)
            }
            Err(error) => {
                tracing::error!("cannot start: {error}");
                self.state.reception = Reception::Broken {
                    detail: error.to_string(),
                };
                Task::none()
            }
        }
    }

    fn obey(&mut self, order: Order) -> Task<Message> {
        match order {
            Order::Run => Task::none(),
            Order::Show => self.come_forward(),
            Order::Add(files) => {
                self.add(files.into_iter().map(PathBuf::from).collect());
                self.come_forward()
            }
            // The first launch is never one of these.
            Order::Send { .. } | Order::Status { .. } | Order::Follow { .. } => Task::none(),
        }
    }

    /// Another launch asks for something. A terminal gets its answers without
    /// the window.
    fn asked(&mut self, asked: Asked) -> Task<Message> {
        if !asked.order.is_for_a_terminal() {
            return self.obey(asked.order);
        }
        match &self.engine {
            Some(engine) => self.errands.take(asked, &self.state, engine),
            None => {
                // The engine could not start.
                let why = Failure::Closed;
                asked
                    .line
                    .end(terminal::End::Failed, wording::explain(&why));
            }
        }
        Task::none()
    }

    fn tell_terminals(&mut self) {
        if let Some(engine) = &self.engine {
            self.errands.follow(&self.state, engine, true);
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        if !cfg!(test) {
            self.now = Some(SystemTime::now());
        }
        if matches!(message, Message::Touched | Message::Key(_)) {
            self.touch();
        }
        let before = self.request_in_front();
        let mut task = self.act(message);
        // The question about them is no longer there.
        if !matches!(self.panel, Some(Panel::Confirm(_) | Panel::Compare(_))) {
            self.held.clear();
        }
        let request = self.request_in_front();
        if request.is_some() && request != before {
            task = Task::batch([task, self.arm()]);
        }
        self.wear_face();
        Task::batch([task, self.follow_scene()])
    }

    fn act(&mut self, message: Message) -> Task<Message> {
        // Any other action takes the question back.
        let about_to_forget = self.about_to_forget.take();
        match message {
            Message::TogglePreferences => return self.toggle_preferences(),
            Message::Edit(edit) => {
                self.about_to_forget = about_to_forget;
                return self.edit(edit);
            }

            Message::Window(id, event) => {
                self.about_to_forget = about_to_forget;
                return self.window_said(id, event);
            }
            Message::Key(event) => return self.key(event),
            Message::Desk(said) => return self.desk_said(said),
            Message::Order(asked) => return self.asked(asked),
            Message::Terminals => {
                self.about_to_forget = about_to_forget;
                self.tell_terminals();
            }
            Message::Quit => return self.quit(),
            Message::QuitNow => return self.quit_now(),
            Message::Leave => return self.leave(),
            Message::DismissNotice => self.notice = None,
            Message::NoticeExpired(number) => {
                self.about_to_forget = about_to_forget;
                self.notice.take_if(|notice| notice.number == number);
            }

            Message::Frame(now) => {
                self.about_to_forget = about_to_forget;
                self.last_frame = Some(now);
            }
            Message::Touched => self.about_to_forget = about_to_forget,
            Message::Pictures(light, read) => {
                self.about_to_forget = about_to_forget;
                return self.pictures_read(light, read);
            }
            Message::TooSlow => {
                self.about_to_forget = about_to_forget;
                self.too_slow();
            }
            Message::NoCard => {
                self.about_to_forget = about_to_forget;
                self.without_card();
            }
            Message::Scale(scale) => {
                self.about_to_forget = about_to_forget;
                self.scale = Some(scale);
            }
            Message::Photo(path, bytes, picture) => {
                self.about_to_forget = about_to_forget;
                self.photo_read(path, bytes, picture);
            }

            Message::LookAround => {
                self.about_to_forget = about_to_forget;
                self.tell(Engine::refresh);
            }
            Message::Engine(update) => {
                self.about_to_forget = about_to_forget;
                return match update {
                    Update::State(state) => {
                        let changed = self.changed(*state);
                        Task::batch([changed, self.read_photos()])
                    }
                    Update::Event(event) => self.happened(*event),
                };
            }
            Message::RenewIdentity => {
                self.panel = None;
                self.tell(Engine::renew_identity);
            }
            Message::TryPortAgain => {
                let settings = self.prefs.transfers.clone();
                self.tell(|engine| engine.configure(settings));
            }

            Message::UsePort(port) => self.set(|settings| settings.port = port),

            Message::PickFiles => {
                let title = t("pick_files").to_string();
                return Task::perform(files::pick_files(title), Message::Picked);
            }
            Message::PickFolders => {
                let title = t("pick_folders").to_string();
                return Task::perform(files::pick_folders(title), Message::Picked);
            }
            Message::Picked(Picked::Paths(paths)) => self.add(paths),
            Message::Picked(Picked::Nothing) => {}
            Message::Picked(Picked::NoPicker) | Message::FolderPicked(_, Picked::NoPicker) => {
                self.fail(t("no_picker").to_string());
            }
            Message::Paste => {
                let folder = places::engine().map(|places| places.pasted());
                let read = clipboard::read(folder, t("capture").to_string());
                return Task::perform(read, Message::Pasted);
            }
            Message::Pasted(copied) => return self.paste(copied),
            Message::RemoveItem(item) => return self.remove(item),
            Message::EmptyParcel => {
                self.tell(Engine::clear);
                return self.offer(t("parcel_cleared").to_string(), Undo::Parcel);
            }
            Message::TakeBack(undo) => return self.take_back_action(undo),
            Message::LeaveOut(bulk, is_left) => {
                self.tell(|engine| engine.leave_out(bulk, is_left));
            }
            Message::Dragged(dragged) => {
                self.about_to_forget = about_to_forget;
                return self.dragged(dragged);
            }
            Message::LeaveJourney => {
                if let Some(journey) = screens::journey::all(self) {
                    self.left = journey.ids();
                }
            }

            Message::Point(spot, true) => {
                self.about_to_forget = about_to_forget;
                self.pointed = Some(spot);
            }
            Message::Point(spot, false) => {
                self.about_to_forget = about_to_forget;
                self.pointed.take_if(|pointed| *pointed == spot);
            }
            Message::Press(spot) => return self.press(&spot),
            Message::Open(panel) => return self.open(panel),
            Message::ClosePanel => self.panel = None,
            Message::Search => {
                self.panel.take_if(|panel| *panel == Panel::Guide);
                self.tell(Engine::search);
            }
            Message::Undo => self.undo = !self.undo,
            Message::AllLinks => self.all_links = true,
            Message::Address(address) => {
                self.address = address;
                self.address_state = Knock::Idle;
            }
            Message::AddAddress => {
                let typed = self.address.trim().to_string();
                if !typed.is_empty() && self.address_state != Knock::Waiting {
                    self.address_state = Knock::Waiting;
                    self.tell(|engine| engine.add_address(typed));
                }
            }

            Message::SendToAll => self.send_to_all(),

            Message::SendHeld(device) => self.send_held(device),
            Message::Compared(device, is_same) => return self.compared(device, is_same),
            Message::OpenExchanges(device) => {
                let task = self.open(Panel::Device(device));
                self.past.is_open = true;
                return task;
            }
            Message::ChooseExchange(device, id) => return self.choose_exchange(device, id),
            Message::ExchangeSeen(id, is_there) => {
                self.about_to_forget = about_to_forget;
                if self.past.chosen == Some(id) {
                    self.past.is_there = Some(is_there);
                }
            }
            Message::Exchange(act) => return self.act_on_exchange(act),
            Message::ClearExchanges(device) => return self.clear_exchanges(device),
            Message::Send(device) => self.send(device),
            Message::Accept(device, accept) => {
                let known = self.device(&device);
                let was_asked =
                    known.is_some_and(|one| one.standing == Standing::Known(Accept::Ask));
                self.tell(|engine| engine.set_accept(device.clone(), accept));
                // As on the card of a request. The choice is just below.
                if was_asked && accept != Accept::Ask {
                    self.tell(|engine| engine.complete(device, true));
                }
            }
            Message::Habit(device, completes) => {
                self.tell(|engine| engine.complete(device, completes));
            }
            Message::PickOwnFolder(device) => {
                let title = t("pick_received").to_string();
                return Task::perform(files::pick_folder(title), move |picked| {
                    Message::OwnFolder(device.clone(), picked)
                });
            }
            Message::OwnFolder(device, Picked::Paths(mut paths)) => {
                self.tell(|engine| engine.put_in(device, paths.pop()));
            }
            Message::OwnFolder(_, Picked::Nothing) => {}
            Message::OwnFolder(_, Picked::NoPicker) => self.fail(t("no_picker").to_string()),
            Message::UsualFolder(device) => self.tell(|engine| engine.put_in(device, None)),
            Message::ListenAgain(device) => self.tell(|engine| engine.listen_again(device)),
            Message::Forget(device) => {
                if about_to_forget.as_ref() == Some(&device) {
                    self.panel
                        .take_if(|panel| *panel == Panel::Device(device.clone()));
                    self.tell(|engine| engine.forget(device));
                } else {
                    self.about_to_forget = Some(device);
                }
            }
            Message::CancelTransfer(id) => return self.cancel(id),
            Message::Dismiss(id) => self.dismiss(id),
            Message::SendAgain(id) => self.tell(|engine| engine.send_again(id)),
            Message::Hurry(id) => self.tell(|engine| engine.hurry(id)),
            Message::Keep(id) => self.tell(|engine| engine.keep(id)),
            Message::LetSecretsGo(id) => self.tell(|engine| engine.let_secrets_go(id)),
            Message::Pin(pin) => self.pin = pin,
            Message::SendPin(id) => {
                let pin = std::mem::take(&mut self.pin).trim().to_string();
                if !pin.is_empty() {
                    self.tell(|engine| engine.pin(id, pin));
                }
            }
            Message::Write(action) => {
                let fits = match &action {
                    text_editor::Action::Edit(text_editor::Edit::Paste(text)) => self.fits(text),
                    _ => true,
                };
                if fits {
                    self.draft.perform(action);
                }
            }
            Message::SendDraft(device) => return self.send_draft(device),

            Message::Ready(id) => {
                self.about_to_forget = about_to_forget;
                self.answer.ready = Some(id);
            }
            Message::Details => self.answer.details = !self.answer.details,
            Message::Options(is_open) => self.answer.options = is_open,
            Message::Tick(at) => self.answer.tick(at),
            Message::TickAll(from) => {
                if let Some(request) = &self.state.request {
                    self.answer.tick_all(answer::files(request), from);
                }
            }
            Message::Completes(completes) => self.answer.completes = Some(completes),
            Message::NextCompletes(completes) => self.answer.habit = Some(completes),
            Message::Trust(trust) => self.answer.trust = Some(trust),
            Message::KeepDevice => self.answer.keeps_device = !self.answer.keeps_device,
            Message::KeepFolder => self.answer.keeps_folder = !self.answer.keeps_folder,
            Message::OtherFolder(id) => {
                let title = t("pick_received").to_string();
                return Task::perform(files::pick_folder(title), move |picked| {
                    Message::FolderPicked(id, picked)
                });
            }
            Message::FolderPicked(id, Picked::Paths(mut paths)) => {
                if let Some(folder) = paths.pop().filter(|_| self.request_is(id)) {
                    self.answer.has_moved = true;
                    self.tell(|engine| engine.put_request_in(id, folder));
                }
            }
            Message::FolderPicked(_, Picked::Nothing) => {}
            Message::Yes(id) => {
                if self.can_answer(id) {
                    self.say_yes(id);
                }
            }
            Message::No(id) => {
                if self.can_answer(id) {
                    self.tell(|engine| engine.refuse(id));
                }
            }
            Message::CopyLetter => {
                if let Some(letter) = self.letters.front_mut() {
                    letter.copied = true;
                    return iced::clipboard::write(letter.text.to_string());
                }
            }
            Message::CloseLetter => {
                self.letters.pop_front();
            }
            Message::CloseMissed => {
                self.missed.pop_front();
            }
            Message::OpenLink(link) => {
                if let Err(error) = files::open(&link) {
                    tracing::warn!("cannot open a link: {error}");
                    self.fail(t("link_not_opened").to_string());
                }
            }
            Message::TakeAgain(id) => {
                if let Some(peer) = self.transfer(id).map(|one| one.peer.clone()) {
                    self.tell(|engine| engine.take_again(peer.fingerprint));
                    return self.say(t_with("take_again", &[("name", &peer.name)]));
                }
            }
            Message::ShowReceived(id) => return self.show_received(id),
            Message::CopyReceived(id) => {
                if let Some(paths) = self.received(id) {
                    return Task::perform(clipboard::put_files(paths), Message::FilesCopied);
                }
            }
            Message::CopyPaths(id) => {
                if let Some(paths) = self.received(id) {
                    let paths = paths.iter().map(|path| path.display().to_string());
                    return self.copy(paths.collect::<Vec<_>>().join("\n"));
                }
            }
            Message::FilesCopied(true) => return self.say(t("files_copied").to_string()),
            Message::FilesCopied(false) => self.fail(t("files_not_copied").to_string()),
            Message::Copy(text) => return self.copy(text),
            Message::CopyRules => {
                if let Some(help) = &self.state.firewall {
                    let commands = help.open.join("\n");
                    self.tell(Engine::rules_copied);
                    return self.copy(commands);
                }
            }
            Message::Shown(_, true) => {}
            Message::Shown(folder, false) => self.show_folder(&folder),
            Message::Moment(is_open) => self.open_for_a_moment(is_open),
            Message::Passed => {
                self.about_to_forget = about_to_forget;
                let settings = &self.prefs.transfers;
                if settings.open_until.is_some() && self.open_for().is_none() {
                    self.set(|settings| settings.open_until = None);
                }
            }
        }
        Task::none()
    }

    fn copy(&mut self, text: String) -> Task<Message> {
        let copy = iced::clipboard::write(text);
        Task::batch([copy, self.say(t("copied").to_string())])
    }

    /// Gives an order to the engine, if there is one.
    fn tell(&self, order: impl FnOnce(&Engine)) {
        if let Some(engine) = &self.engine {
            order(engine);
        }
    }

    pub fn transfer(&self, id: u64) -> Option<&Transfer> {
        self.state.transfers.iter().find(|one| one.id == id)
    }

    fn dismiss(&self, id: u64) {
        self.tell(|engine| engine.dismiss(id));
    }

    fn cancel(&mut self, id: u64) -> Task<Message> {
        let going = self.transfer(id).filter(|one| !one.is_over());
        let text = going.and_then(|one| one.text.clone());
        self.tell(|engine| engine.cancel(id));
        text.map_or(Task::none(), |text| self.take_back(&text))
    }

    /// A text that does not leave exists nowhere else: it goes back to the card
    /// where it was written, after what is there now.
    fn take_back(&mut self, text: &str) -> Task<Message> {
        let draft = self.draft.text();
        let draft = draft.trim_end();
        if draft.contains(text.trim_end()) {
            return Task::none();
        }
        let both = match draft {
            "" => text.to_string(),
            draft => format!("{draft}\n\n{text}"),
        };
        self.draft = text_editor::Content::with_text(&both);
        self.say(t("text_back").to_string())
    }

    /// Every way to add files ends here.
    fn add(&self, paths: Vec<PathBuf>) {
        self.tell(|engine| engine.add(paths));
    }

    fn paste(&mut self, copied: Copied) -> Task<Message> {
        match copied {
            Copied::Given(Given::Files { paths, left }) => {
                self.add(paths);
                self.tell_left(left)
            }
            Copied::Picture(path) => {
                let name = [("file", &*wording::file_name(&path))];
                let text = t_with("picture_pasted", &name);
                self.add(vec![path]);
                self.say(text)
            }
            // More likely the file than its name, and one press says otherwise.
            Copied::Given(Given::Path { path, text }) => {
                let name = [("file", &*wording::file_name(&path))];
                let told = t_with("path_pasted", &name);
                self.add(vec![path.clone()]);
                self.offer(told, Undo::Path { path, text })
            }
            Copied::Given(Given::Text(text)) => {
                self.write_down(text);
                self.open(Panel::Write(None))
            }
            Copied::Given(Given::Nothing(why)) => self.nothing_given(why),
        }
    }

    /// Takes one item out of the parcel, and says how to have it back.
    fn remove(&mut self, id: u64) -> Task<Message> {
        let mut items = self.state.parcel.items.iter();
        let Some(item) = items.find(|item| item.id == id) else {
            return Task::none();
        };
        let text = t_with("item_removed", &[("file", &item.name)]);
        self.tell(|engine| engine.remove(id));
        self.offer(text, Undo::Parcel)
    }

    fn take_back_action(&mut self, undo: Undo) -> Task<Message> {
        self.notice = None;
        match undo {
            Undo::Parcel => self.tell(Engine::put_back),
            Undo::Exchanges => self.tell(Engine::put_exchanges_back),
            Undo::Path { path, text } => {
                let mut items = self.state.parcel.items.iter();
                if let Some(item) = items.find(|item| item.path == path).map(|item| item.id) {
                    self.tell(|engine| engine.remove(item));
                }
                self.write_down(text);
                return self.open(Panel::Write(None));
            }
        }
        Task::none()
    }

    /// The user has compared the signs on both screens.
    fn compared(&mut self, device: Fingerprint, is_same: bool) -> Task<Message> {
        let Some(found) = self.device(&device) else {
            return Task::none();
        };
        let name = [("name", &*found.name.clone())];
        let is_known = self.is_known(&device);
        self.panel = Some(Panel::Device(device.clone()));
        if !is_same {
            self.fail(t_with("compare_is_other", &name));
            return Task::none();
        }
        let told = if is_known {
            "compare_is_same"
        } else {
            self.tell(|engine| engine.set_accept(device.clone(), Accept::Ask));
            "compare_is_kept"
        };
        // The files that were dropped on it waited for this answer.
        if !self.held.is_empty() {
            self.send_held(device);
        }
        self.say(t_with(told, &name))
    }

    fn open(&mut self, panel: Panel) -> Task<Message> {
        let field = match panel {
            Panel::Write(_) => DRAFT,
            Panel::Address => {
                self.address_state = Knock::Idle;
                ADDRESS
            }
            Panel::Report => {
                self.report = None;
                self.tell(Engine::report);
                CARD
            }
            _ => CARD,
        };
        self.undo = false;
        self.all_links = false;
        self.past = Past::default();
        self.page.open = false;
        self.panel = Some(panel);
        self.request_behind = self.state.request.is_some();
        // Never on a button of another card, which Enter would press.
        match self.cards().first() {
            Some(Card::Panel(_)) => focus::on(field),
            _ => Task::none(),
        }
    }

    /// The plate of a device was pressed: it gets what is ready to go, or shows
    /// its card when there is something to decide first.
    fn press(&mut self, spot: &Spot) -> Task<Message> {
        let Spot::Device(fingerprint) = spot else {
            return match spot {
                Spot::Unencrypted(address) => self.open(Panel::Unencrypted(address.clone())),
                _ => self.open(Panel::Others),
            };
        };
        let device = fingerprint.clone();
        if self.shift && self.can_pick(fingerprint) {
            self.pick(device);
            return Task::none();
        }
        let does = self.on_press(fingerprint);
        if does != OnPress::SendToAll && !self.shift {
            self.picked.clear();
        }
        match does {
            OnPress::SendToAll => {
                self.send_to_all();
                Task::none()
            }
            OnPress::SendText => self.send_draft(Some(device)),
            OnPress::SendFiles => {
                self.send(device);
                Task::none()
            }
            // The text stays on its card, which says who the device is.
            OnPress::Look if self.is_writing() && self.trip_with(&device).is_none() => {
                self.open(Panel::Write(Some(device)))
            }
            // Its journey, which the user had left.
            OnPress::Follow => {
                self.left.clear();
                Task::none()
            }
            OnPress::Look => self.open(Panel::Device(device)),
        }
    }

    /// What a press on a device does now.
    pub fn on_press(&self, fingerprint: &Fingerprint) -> OnPress {
        if self.picked.contains(fingerprint) && self.has_something() {
            return OnPress::SendToAll;
        }
        if self.trip_with(fingerprint).is_some() {
            return OnPress::Follow;
        }
        // One that is away gets it when it is back.
        if !self.is_known(fingerprint) {
            OnPress::Look
        } else if self.is_writing() {
            OnPress::SendText
        } else if self.state.parcel.fate == Fate::Ready && self.has_files_for(fingerprint) {
            OnPress::SendFiles
        } else {
            OnPress::Look
        }
    }

    /// A text is on screen, ready to go.
    pub fn is_writing(&self) -> bool {
        matches!(self.panel, Some(Panel::Write(_))) && self.has_draft()
    }

    /// Who is on each of the `room` seats that the window has.
    pub fn seated(&self, room: usize) -> Vec<(usize, Spot)> {
        self.seats.seated(room)
    }

    /// The same, with one more seat for the others when they are more than
    /// `room`.
    pub fn seated_with_more(&self, room: usize) -> Vec<(usize, Spot)> {
        self.seats.with_more(room)
    }

    /// How many devices want a plate.
    pub fn guests(&self) -> usize {
        self.seats.len()
    }

    /// Pixels for a point on the screen of the window.
    pub fn scale(&self) -> f32 {
        self.scale.unwrap_or(1.0)
    }

    fn is_known(&self, fingerprint: &Fingerprint) -> bool {
        let device = self.device(fingerprint);
        device.is_some_and(|device| matches!(device.standing, Standing::Known(_)))
    }

    pub fn has_files(&self) -> bool {
        self.state.parcel.files() > 0
    }

    /// Files that are not on their way to this device already.
    pub fn has_files_for(&self, device: &Fingerprint) -> bool {
        self.state.parcel.files_for(device) > 0
    }

    pub fn has_draft(&self) -> bool {
        !self.draft.text().trim().is_empty()
    }

    fn send(&mut self, device: Fingerprint) {
        self.panel
            .take_if(|panel| *panel == Panel::Device(device.clone()));
        if self.has_files() {
            self.tell(|engine| engine.send(device));
        }
    }

    /// The device that a text goes to without a choice: the one that is alone.
    pub fn only_device(&self) -> Option<Fingerprint> {
        let mut here = self
            .state
            .devices
            .iter()
            .filter(|device| device.here && matches!(device.standing, Standing::Known(_)));
        let first = here.next()?;
        here.next().is_none().then(|| first.fingerprint.clone())
    }

    /// To `device`, or to the one the card was opened for.
    fn send_draft(&mut self, device: Option<Fingerprint>) -> Task<Message> {
        let opened_for = match &self.panel {
            Some(Panel::Write(device)) => device.clone(),
            _ => None,
        };
        let Some(device) = device.or(opened_for).or_else(|| self.only_device()) else {
            return Task::none();
        };
        if !self.has_draft() {
            return Task::none();
        }
        let text = self.draft.text();
        self.tell(|engine| engine.send_text(device, text));
        self.panel = None;
        Task::none()
    }

    /// The engine has another state.
    fn changed(&mut self, state: State) -> Task<Message> {
        let before = std::mem::replace(&mut self.state, state);
        let transfers = &self.state.transfers;
        self.left
            .retain(|id| transfers.iter().any(|one| one.id == *id));
        // Nothing waits any more: the view of what waits has nothing to show.
        if transfers.iter().all(|one| one.wait().is_none()) {
            self.panel.take_if(|panel| *panel == Panel::Waiting);
        }
        self.forget_picked();
        self.tell_terminals();
        self.put_draft_away(&before);
        for (device, seat) in self.seats.follow(&self.state) {
            self.tell(|engine| engine.sit(device, seat));
        }
        let mut tasks = Vec::new();

        let old = before.request.as_ref();
        let new = self.state.request.as_ref();
        if old.map(|one| one.id) != new.map(|one| one.id) {
            self.answer = Answer::default();
            self.request_behind = false;
            // The notification of a new request took the place of the old one.
            if let Some(old) = old {
                self.follow_request(old.id);
            }
        }
        // The answer came from a notification, and something is in the way.
        let was_fine = old.is_some_and(|old| {
            let is_same = new.is_some_and(|new| new.id == old.id);
            is_same && old.problem.is_none()
        });
        if was_fine && new.is_some_and(|new| new.problem.is_some()) {
            self.answer.details = true;
            if !self.focused {
                tasks.push(self.come_forward());
            }
        }

        // Answered here: the notification has nothing more to ask.
        let is_asked = |state: &State, id| {
            let mut transfers = state.transfers.iter();
            transfers.any(|one| one.id == id && one.wait() == Some(Wait::Outdated))
        };
        for old in &before.transfers {
            if is_asked(&before, old.id) && !is_asked(&self.state, old.id) {
                self.desk.take_back(About::Transfer(old.id));
            }
        }

        let asks_secrets = |state: &State, id| {
            let mut transfers = state.transfers.iter();
            transfers.any(|one| one.id == id && one.wait() == Some(Wait::Secrets))
        };
        let asked: Vec<Transfer> = self
            .state
            .transfers
            .iter()
            .filter(|one| asks_secrets(&self.state, one.id) && !asks_secrets(&before, one.id))
            .cloned()
            .collect();
        for transfer in asked {
            self.announce_secrets(&transfer);
        }

        let asks_pin = |state: &State| {
            let mut transfers = state.transfers.iter();
            transfers.any(|transfer| matches!(transfer.phase, Phase::Pin { .. }))
        };
        if asks_pin(&self.state) && !asks_pin(&before) {
            self.pin.clear();
            if self.is_in_front() {
                tasks.push(focus::on(PIN));
            } else {
                self.announce_pin();
            }
        }
        Task::batch(tasks)
    }

    /// A text that waits for its device is on the ring, no longer on the card
    /// where it was written.
    fn put_draft_away(&mut self, before: &State) {
        let draft = self.draft.text();
        let mut waiting = self.state.transfers.iter().filter(|one| {
            let mut old = before.transfers.iter();
            let had = old.find(|old| old.id == one.id);
            one.wait().is_some() && had.is_none_or(|had| had.wait().is_none())
        });
        if waiting.any(|one| one.text.as_deref() == Some(&*draft)) {
            self.draft = text_editor::Content::new();
        }
    }

    /// The user sees the plates and their panels.
    pub(super) fn is_in_front(&self) -> bool {
        self.focused && !self.page.open
    }

    /// The request whose card is on screen.
    fn request_in_front(&self) -> Option<u64> {
        match self.cards().first() {
            Some(Card::Request(request)) if !self.page.open => Some(request.id),
            _ => None,
        }
    }

    /// Lets the request on screen be answered in a moment.
    fn arm(&mut self) -> Task<Message> {
        self.answer.ready = None;
        let Some(request) = &self.state.request else {
            return Task::none();
        };
        let id = request.id;
        after(TOO_SOON, Message::Ready(id))
    }

    fn request_is(&self, id: u64) -> bool {
        self.state.request.as_ref().is_some_and(|one| one.id == id)
    }

    pub fn can_answer(&self, id: u64) -> bool {
        self.answer.ready == Some(id) && self.request_is(id)
    }

    /// Something happened once.
    fn happened(&mut self, event: Event) -> Task<Message> {
        let outside = self.announce(&event);
        let inside = match event {
            Event::Text { from, text } => {
                if self.letters.len() == MOST_LETTERS {
                    self.letters.pop_front();
                }
                self.letters.push_back(Letter::new(from, text));
                Task::none()
            }
            Event::Finished(transfer) => self.finished(&transfer),
            Event::Added { peer, standing } => {
                self.address.clear();
                self.address_state = Knock::Idle;
                self.panel.take_if(|panel| *panel == Panel::Address);
                let name = [("name", peer.name.as_str())];
                if matches!(standing, Standing::Impostor { .. }) {
                    self.fail(t_with("address_impostor", &name));
                    Task::none()
                } else {
                    self.say(t_with("address_added", &name))
                }
            }
            Event::NotFound { why, .. } => {
                if self.panel == Some(Panel::Address) {
                    self.address_state = Knock::Failed(why);
                } else {
                    self.address_state = Knock::Idle;
                    self.fail(wording::explain(&why));
                }
                Task::none()
            }
            Event::Withdrawn(peer) => {
                self.say(t_with("request_withdrawn", &[("name", &peer.name)]))
            }
            Event::Missed(request) => {
                self.missed.truncate(MOST_MISSED - 1);
                self.missed.push_front(Missed::new(request, self.now));
                Task::none()
            }
            Event::Silenced(peer) => self.say(t_with("silenced", &[("name", &peer.name)])),
            Event::NothingNew { peer, count } => {
                self.say(wording::nothing_new(&peer.name, count as u64))
            }
            Event::TurnedAway { peer, why } => {
                let why = wording::explain(&why);
                let vars = [("name", peer.name.as_str()), ("why", &why)];
                self.fail(t_with("request_turned_away", &vars));
                Task::none()
            }
            Event::NotAdded { path, why } => {
                let vars = [
                    ("file", &*path.display().to_string()),
                    ("why", &wording::explain(&why)),
                ];
                self.fail(t_with("not_added", &vars));
                Task::none()
            }
            Event::Trouble(why) => {
                self.fail(wording::explain(&why));
                Task::none()
            }
            Event::Report(report) => {
                self.report = Some(report);
                Task::none()
            }
            // The state has them.
            Event::Asked(_) | Event::AcceptedAlone { .. } | Event::Outdated(_) => Task::none(),
        };
        Task::batch([outside, inside])
    }

    fn finished(&mut self, transfer: &Transfer) -> Task<Message> {
        self.errands.finished(transfer);
        if cards::has_result(transfer) {
            return Task::none();
        }
        // Stopped here, on purpose.
        if transfer.phase != Phase::Done {
            self.dismiss(transfer.id);
            return Task::none();
        }
        // Another text can have been written since.
        if transfer.text.as_deref() == Some(&*self.draft.text()) {
            self.draft = text_editor::Content::new();
        }
        after(SENT, Message::Dismiss(transfer.id))
    }

    fn show_folder(&mut self, folder: &std::path::Path) {
        if let Err(error) = files::show(folder) {
            tracing::warn!("cannot show a folder: {error}");
            let folder = folder.display().to_string();
            self.fail(t_with("folder_not_shown", &[("path", &folder)]));
        }
    }

    /// Says something that needs no answer, for a few seconds.
    fn say(&mut self, text: String) -> Task<Message> {
        self.put_notice(text, false);
        after(NOTICE, Message::NoticeExpired(self.number))
    }

    /// Says what was done, with a way to take it back.
    fn offer(&mut self, text: String, undo: Undo) -> Task<Message> {
        self.put_notice(text, false);
        if let Some(notice) = &mut self.notice {
            notice.undo = Some(undo);
        }
        after(TAKE_BACK, Message::NoticeExpired(self.number))
    }

    /// Says that something went wrong, until it is read.
    fn fail(&mut self, text: String) {
        self.put_notice(text, true);
    }

    fn put_notice(&mut self, text: String, is_error: bool) {
        self.number += 1;
        self.notice = Some(Notice {
            text,
            is_error,
            undo: None,
            number: self.number,
        });
    }

    /// The folder where files arrive.
    pub fn received_folder(&self) -> PathBuf {
        let chosen = self.prefs.transfers.folder.clone();
        chosen.unwrap_or_else(computer::downloads)
    }

    /// Whether the device of a request completes its folders now.
    pub fn is_completing(&self, request: &Request) -> bool {
        let device = self.device(&request.from.fingerprint);
        device.is_some_and(|device| device.completes)
    }

    /// Accepts the request with what was chosen on its card. Says whether that
    /// makes sense: without a tick, there is nothing to accept.
    fn say_yes(&mut self, id: u64) -> bool {
        let Some(request) = self.state.request.clone().filter(|one| one.id == id) else {
            return false;
        };
        let files = answer::files(&request);
        if !files.is_empty() && self.answer.taken(files).files.is_empty() {
            return false;
        }
        let now = self.now.unwrap_or_else(SystemTime::now);
        let yes = self.answer.yes(&request, self.is_completing(&request), now);
        self.tell(|engine| engine.accept(id, yes));
        if self.answer.keeps_folder
            && self.answer.keeps(&request)
            && let Offer::Files { folder, .. } = request.offer
        {
            // The device is known once it is accepted.
            let device = request.from.fingerprint;
            self.tell(|engine| engine.put_in(device, Some(folder)));
        }
        true
    }

    /// What a transfer brought, of which something is still there.
    fn received(&self, id: u64) -> Option<Vec<PathBuf>> {
        let received = self.transfer(id)?.received.clone();
        (!received.is_empty()).then_some(received)
    }

    fn show_received(&mut self, id: u64) -> Task<Message> {
        let Some(transfer) = self.transfer(id) else {
            return Task::none();
        };
        let Some(folder) = transfer.folder.clone() else {
            return Task::none();
        };
        let show = files::show_items(transfer.received.clone());
        // A desktop without a way to select files opens the folder.
        Task::perform(show, move |is_shown| {
            Message::Shown(folder.clone(), is_shown)
        })
    }

    /// How long the door still stays open to everyone.
    pub fn open_for(&self) -> Option<Duration> {
        self.prefs.transfers.open_for(self.now?)
    }

    fn open_for_a_moment(&mut self, is_open: bool) {
        let until = self.now.filter(|_| is_open);
        self.set(|settings| settings.open_until = until.map(|now| now + Settings::MOMENT));
    }

    /// Nothing moves on the stills: the frames are asked for by what does.
    fn is_moving(&self) -> bool {
        false
    }

    /// How often to look for the devices again. Each time they are called, and
    /// their answer comes in through the firewall.
    fn looks_every(&self) -> Duration {
        let shows_rules = if self.page.open {
            self.page.category == Page::NETWORK
        } else {
            self.panel == Some(Panel::Firewall)
        };
        let waits = shows_rules && self.state.firewall.is_some() && !self.state.reached;
        if waits { TRY_AGAIN } else { LOOK_AROUND }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut all = Vec::new();
        if self.window.is_some() {
            all.push(iced::time::every(self.looks_every()).map(|_| Message::LookAround));
        }
        if !self.errands.is_empty() {
            all.push(iced::time::every(terminal::PULSE).map(|_| Message::Terminals));
        }
        if self.prefs.transfers.open_until.is_some() {
            all.push(iced::time::every(Duration::from_secs(20)).map(|_| Message::Passed));
        }
        if self.state.request.is_some() {
            all.push(iced::time::every(COUNTS).map(|_| Message::Passed));
        }
        Subscription::batch(all)
    }

    /// The iced theme built from the active palette, so the widgets the
    /// program does not draw itself (scrollbars, text fields) match the rest.
    pub fn theme(&self) -> Theme {
        let palette = active_palette();
        Theme::custom(
            "Colony",
            iced::theme::Palette {
                background: Look::current(self.size).ground,
                text: palette.text_primary,
                primary: effective_accent(),
                success: palette.success,
                warning: palette.warning,
                danger: palette.error,
            },
        )
    }

    /// There is one window at most.
    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        let heard = move |event: &_, status| self.heard(window, event, status);
        Hear::new(screens::view(self), heard)
            .moving(self.is_moving())
            .into()
    }
}

/// `message`, some time from now.
fn after(wait: Duration, message: Message) -> Task<Message> {
    Task::perform(async move { tokio::time::sleep(wait).await }, move |()| {
        message
    })
}

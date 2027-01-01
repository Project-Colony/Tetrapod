//! The icon beside the clock, through StatusNotifierItem.

use super::{Face, Said, icon};
use crate::NAME;
use crate::engine::Door;
use ksni::menu::{RadioGroup, RadioItem, StandardItem};
use ksni::{Icon, MenuItem, ToolTip, Tray, TrayMethods};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::{mpsc, watch};

/// The sizes a bar can ask for.
const SIZES: [u32; 3] = [22, 32, 48];

struct Item {
    face: Face,
    said: mpsc::UnboundedSender<Said>,
    /// The desktop has a place for the icon.
    seen: Arc<AtomicBool>,
}

impl Item {
    fn say(&self, said: Said) {
        let _ = self.said.send(said);
    }

    fn is_seen(&self, seen: bool) {
        self.seen.store(seen, Ordering::Relaxed);
        self.say(Said::Icon(seen));
    }

    fn entry(label: &str, said: Said) -> MenuItem<Self> {
        StandardItem {
            // The underscore marks a key in these menus.
            label: label.replace('_', "__"),
            activate: Box::new(move |item: &mut Self, _token| item.say(said.clone())),
            ..StandardItem::default()
        }
        .into()
    }
}

/// In the order of [`Face::doors`].
const DOORS: [Door; 3] = [Door::Everyone, Door::Known, Door::Nobody];

impl Tray for Item {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").to_string()
    }

    fn title(&self) -> String {
        NAME.to_string()
    }

    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.say(Said::Open);
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        SIZES
            .iter()
            .map(|side| Icon {
                width: *side as i32,
                height: *side as i32,
                data: icon::argb(*side, self.face.color),
            })
            .collect()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: NAME.to_string(),
            description: self.face.state.clone(),
            ..ToolTip::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let face = &self.face;
        let state = StandardItem {
            label: face.state.replace('_', "__"),
            enabled: false,
            ..StandardItem::default()
        };
        let doors = RadioGroup {
            selected: DOORS
                .iter()
                .position(|door| *door == face.door)
                .unwrap_or_default(),
            select: Box::new(|item: &mut Self, index, _token| {
                if let Some(door) = DOORS.get(index) {
                    item.say(Said::Door(*door));
                }
            }),
            options: face
                .doors
                .iter()
                .map(|label| RadioItem {
                    label: label.clone(),
                    ..RadioItem::default()
                })
                .collect(),
        };
        vec![
            state.into(),
            MenuItem::Separator,
            Self::entry(&face.open, Said::Open),
            Self::entry(&face.open_received, Said::OpenReceived),
            MenuItem::Separator,
            doors.into(),
            StandardItem {
                enabled: face.is_open || face.door != Door::Everyone,
                label: face.moment.replace('_', "__"),
                activate: Box::new(|item: &mut Self, _token| {
                    item.say(Said::Moment(!item.face.is_open))
                }),
                ..StandardItem::default()
            }
            .into(),
            MenuItem::Separator,
            Self::entry(&face.quit, Said::Quit),
        ]
    }

    fn tray_available(&self) {
        self.is_seen(true);
    }

    fn tray_unavailable(&self, _reason: ksni::Error) -> bool {
        self.is_seen(false);
        // A bar that starts again finds the icon.
        true
    }
}

/// Shows the icon from the first face on, until the program ends.
pub async fn run(mut faces: watch::Receiver<Option<Face>>, said: mpsc::UnboundedSender<Said>) {
    let Ok(first) = faces
        .wait_for(Option::is_some)
        .await
        .map(|face| face.clone())
    else {
        return;
    };
    let Some(face) = first else { return };
    let seen = Arc::new(AtomicBool::new(true));
    let item = Item {
        face,
        said: said.clone(),
        seen: seen.clone(),
    };
    // Tetrapod can start with the session, before the bar.
    let handle = match item.assume_sni_available(true).spawn().await {
        Ok(handle) => handle,
        Err(error) => {
            tracing::warn!("no icon beside the clock: {error}");
            let _ = said.send(Said::Icon(false));
            return;
        }
    };
    let _ = said.send(Said::Icon(seen.load(Ordering::Relaxed)));
    while faces.changed().await.is_ok() {
        let face = faces.borrow_and_update().clone();
        if let Some(face) = face {
            handle.update(|item| item.face = face).await;
        }
    }
    handle.shutdown().await;
}

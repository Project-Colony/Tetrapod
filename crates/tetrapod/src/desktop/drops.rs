//! Files and texts dragged over the window under Wayland, where iced 0.14 does
//! not tell of them. They come from the patched copy of smithay-clipboard, which
//! runs on a thread of its own.

use super::given::{self, Given, Why};
use crate::app::Dragged;
use futures_util::{Stream, StreamExt, stream};
use iced::Point;
use smithay_clipboard::drag::{self, Content, Drag, Unread};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

/// How many are taken at once: a mouse can say a thousand times in a second where
/// it is, and the window needs only the last place.
const AT_ONCE: usize = 64;

/// For a disk to say whether a text is the path of a file.
const LOOKS: Duration = Duration::from_secs(1);

pub fn stream() -> impl Stream<Item = Dragged> + Send + 'static {
    let (told, heard) = mpsc::unbounded_channel();
    drag::listen(move |drag| {
        let _ = told.send(drag);
    });
    let heard = stream::unfold(heard, |mut heard| async {
        Some((heard.recv().await?, heard))
    });
    heard
        .ready_chunks(AT_ONCE)
        .flat_map(|drags| stream::iter(without_steps(drags)))
        .then(read)
}

/// Without the places that another one follows.
fn without_steps(drags: Vec<Drag>) -> Vec<Drag> {
    let mut kept: Vec<Drag> = Vec::new();
    for drag in drags {
        if let (Some(Drag::Motion(last, ..)), Drag::Motion(now, ..)) = (kept.last(), &drag)
            && last == now
        {
            kept.pop();
        }
        kept.push(drag);
    }
    kept
}

async fn read(drag: Drag) -> Dragged {
    match drag {
        Drag::Able(is_able) => Dragged::Able(is_able),
        Drag::Enter(number) => Dragged::Over(number),
        Drag::Motion(number, x, y) => Dragged::At(number, Point::new(x as f32, y as f32)),
        Drag::Leave(number) => Dragged::Away(number),
        Drag::Drop(number) => Dragged::Dropped(number),
        Drag::Content(number, content) => Dragged::Holds(number, understand(content).await),
    }
}

async fn understand(content: Result<Content, Unread>) -> Given {
    match content {
        Ok(Content::Addresses(list)) => given::addresses(&list),
        Ok(Content::Text(text)) => {
            let text = String::from_utf8_lossy(&text).replace("\r\n", "\n");
            let copy = text.clone();
            let looked = timeout(LOOKS, spawn_blocking(move || given::text(copy)));
            match looked.await {
                Ok(Ok(given)) => given,
                _ => Given::Text(text),
            }
        }
        Err(Unread::TooLong) => Given::Nothing(Why::TooLong),
        Err(Unread::TooSlow) => Given::Nothing(Why::TooSlow),
        Err(Unread::Broken) => Given::Nothing(Why::Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_place_of_a_quick_hand_is_told() {
        let at = |number, x| Drag::Motion(number, x, 0.0);
        let drags = vec![
            Drag::Enter(1),
            at(1, 1.0),
            at(1, 2.0),
            Drag::Leave(1),
            Drag::Enter(2),
            at(2, 3.0),
            at(2, 4.0),
            Drag::Drop(2),
        ];
        let kept = [
            Drag::Enter(1),
            at(1, 2.0),
            Drag::Leave(1),
            Drag::Enter(2),
            at(2, 4.0),
            Drag::Drop(2),
        ];
        assert_eq!(without_steps(drags), kept);
    }
}

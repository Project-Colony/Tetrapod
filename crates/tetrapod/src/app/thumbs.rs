//! Small pictures of the user's own photos, for the ground of the ramp while
//! they wait to leave. Only files of the parcel that the user chose here are
//! read: nothing received and nothing a device sent is ever decoded.
//!
//! They are decoded away from the window, with limits on the size of the file
//! and of the picture, and kept in memory only.

use super::{App, Message};
use crate::engine::state::Item;
use iced::Task;
use iced::widget::image::Handle;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The files of the parcel that lie on the ground.
pub const SHOWN: usize = 5;
/// The longest side of a small picture, in pixels.
const SIDE: u32 = 512;
/// A photo larger than this is not read for a picture on the ground.
const LARGEST_FILE: u64 = 64 * 1024 * 1024;
/// Nor one whose picture is larger than this, or would take more memory.
const LARGEST_PICTURE: u32 = 16_384;
const MOST_MEMORY: u64 = 512 * 1024 * 1024;

/// A file and its size: a file that changes is read again.
type Key = (PathBuf, u64);

#[derive(Debug, Default)]
pub struct Thumbs(HashMap<Key, Option<Handle>>);

impl Thumbs {
    /// The small picture of `item`, once it is read.
    pub fn of(&self, item: &Item) -> Option<Handle> {
        self.0.get(&(item.path.clone(), item.bytes))?.clone()
    }

    /// Takes the picture of an item, for the pictures of the tests.
    #[cfg(test)]
    pub fn put(&mut self, item: &Item, picture: Handle) {
        self.0
            .insert((item.path.clone(), item.bytes), Some(picture));
    }
}

/// Whether the file is a photo of a kind that is read here.
pub fn is_photo(item: &Item) -> bool {
    let extension = item.path.extension().and_then(|it| it.to_str());
    let extension = extension.map(str::to_ascii_lowercase);
    !item.folder && matches!(extension.as_deref(), Some("jpg" | "jpeg" | "png" | "webp"))
}

impl App {
    /// Reads the photos that lie on the ground and are not read yet, forgets the
    /// others.
    pub(super) fn read_photos(&mut self) -> Task<Message> {
        let shown: Vec<Key> = self
            .state
            .parcel
            .items
            .iter()
            .take(SHOWN)
            .filter(|item| is_photo(item))
            .map(|item| (item.path.clone(), item.bytes))
            .collect();
        self.thumbs.0.retain(|key, _| shown.contains(key));
        let new: Vec<Key> = shown
            .into_iter()
            .filter(|key| !self.thumbs.0.contains_key(key))
            .collect();
        let tasks = new.into_iter().map(|key| {
            // Asked once: a file that cannot be read keeps its drawing.
            self.thumbs.0.insert(key.clone(), None);
            let (path, bytes) = key.clone();
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || small(&path))
                        .await
                        .ok()
                        .flatten()
                },
                move |picture| Message::Photo(key.0.clone(), bytes, picture),
            )
        });
        Task::batch(tasks)
    }

    pub(super) fn photo_read(&mut self, path: PathBuf, bytes: u64, picture: Option<Handle>) {
        if let Some(place) = self.thumbs.0.get_mut(&(path, bytes)) {
            *place = picture;
        }
    }
}

/// The small picture of a photo, cut to a print of 3 by 4.
fn small(path: &Path) -> Option<Handle> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > LARGEST_FILE {
        return None;
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(LARGEST_PICTURE);
    limits.max_image_height = Some(LARGEST_PICTURE);
    limits.max_alloc = Some(MOST_MEMORY);
    reader.limits(limits);
    let picture = match reader.decode() {
        Ok(picture) => picture,
        Err(error) => {
            tracing::debug!("no small picture for a file of the parcel: {error}");
            return None;
        }
    };
    let picture = if picture.width().max(picture.height()) > SIDE {
        picture.thumbnail(SIDE, SIDE)
    } else {
        picture
    };
    let picture = picture.to_rgba8();
    let (width, height) = picture.dimensions();
    // The middle of the photo, upright.
    let (cut_width, cut_height) = if width * 4 > height * 3 {
        (height * 3 / 4, height)
    } else {
        (width, width * 4 / 3)
    };
    let x = (width - cut_width) / 2;
    let y = (height - cut_height) / 2;
    let cut = image::imageops::crop_imm(&picture, x, y, cut_width.max(1), cut_height.max(1));
    let cut = cut.to_image();
    let (width, height) = cut.dimensions();
    Some(Handle::from_rgba(width, height, cut.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo;

    #[test]
    fn only_photos_of_the_parcel_are_read_and_a_broken_one_keeps_its_drawing() {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("Mer.png");
        let wide =
            image::RgbaImage::from_fn(80, 40, |x, _| image::Rgba([x as u8 * 3, 90, 40, 255]));
        wide.save(&photo).unwrap();
        let small = small(&photo).unwrap();
        match small {
            Handle::Rgba { width, height, .. } => assert_eq!((width, height), (30, 40)),
            other => panic!("{other:?}"),
        }
        let broken = folder.path().join("Faux.jpg");
        std::fs::write(&broken, b"not a picture").unwrap();
        assert!(super::small(&broken).is_none());

        let mut item = demo::item(1, "Mer.png", 1, 100);
        assert!(is_photo(&item));
        item.folder = true;
        assert!(!is_photo(&item));
        assert!(!is_photo(&demo::item(2, "Rapport.pdf", 1, 100)));
        assert!(is_photo(&demo::item(3, "IMG_2041.JPG", 1, 100)));
    }
}

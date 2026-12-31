//! From one view to the next, the processor only draws again the places that iced says
//! have changed. What is on the screen then has to be what drawing everything gives: no
//! line of the view before and no missing word.

use super::demo::{self, PHONE, app, fingerprint, with_globals};
use super::driver::Driver;
use super::{Message, Panel};
use crate::ui::look::DRAWN_FOR;
use colony_ui::set_reduced_motion;
use iced::{Rectangle, Size};
use iced_tiny_skia::Layer;
use iced_tiny_skia::graphics::{Viewport, damage};
use tiny_skia::{Mask, PixmapMut};

const SIZE: Size<u32> = Size::new(DRAWN_FOR.width as u32, DRAWN_FOR.height as u32);

struct Screen {
    driver: Driver,
    /// Two pictures that take turns, as in a window: the next one to be drawn still shows
    /// the view before the last.
    pictures: [(Vec<u8>, Vec<Layer>); 2],
}

impl Screen {
    fn new(mut driver: Driver) -> Self {
        let picture = (whole(&mut driver), driver.layers());
        Self {
            driver,
            pictures: [picture.clone(), picture],
        }
    }

    /// Draws the window again as `present` of iced_tiny_skia does.
    fn go_on(&mut self, told: &str) {
        let (mut pixels, before) = std::mem::take(&mut self.pictures[0]);
        let layers = self.driver.layers();
        let changed = damage::diff(&before, &layers, |layer| vec![layer.bounds], Layer::damage);
        let places = damage::group(changed, everything());
        draw_in(&mut self.driver, &mut pixels, &places);
        let whole = whole(&mut self.driver);
        let wrong = pixels.iter().zip(&whole).filter(|(one, two)| one != two);
        assert_eq!(wrong.count(), 0, "after {told}");
        self.pictures[0] = (pixels, layers);
        self.pictures.swap(0, 1);
    }
}

fn everything() -> Rectangle {
    Rectangle::with_size(DRAWN_FOR)
}

fn whole(driver: &mut Driver) -> Vec<u8> {
    let mut pixels = vec![0; (SIZE.width * SIZE.height * 4) as usize];
    draw_in(driver, &mut pixels, &[everything()]);
    pixels
}

fn draw_in(driver: &mut Driver, pixels: &mut [u8], places: &[Rectangle]) {
    let ground = driver.app.theme().palette().background;
    driver.draw(|renderer| {
        renderer.draw(
            &mut PixmapMut::from_bytes(pixels, SIZE.width, SIZE.height).unwrap(),
            &mut Mask::new(SIZE.width, SIZE.height).unwrap(),
            &Viewport::with_physical_size(SIZE, 1.0),
            places,
            ground,
        );
    });
}

#[test]
fn nothing_of_the_view_before_stays_on_the_screen() {
    with_globals(|| {
        set_reduced_motion(true);
        let mut screen = Screen::new(Driver::new(app(demo::busy())));
        for message in [
            Message::Open(Panel::Device(fingerprint(PHONE))),
            Message::Open(Panel::Parcel),
            Message::ClosePanel,
            Message::TogglePreferences,
            Message::TogglePreferences,
            Message::Open(Panel::Write(None)),
            Message::ClosePanel,
        ] {
            let told = format!("{message:?}");
            let _ = screen.driver.app.update(message);
            screen.go_on(&told);
        }
    });
}

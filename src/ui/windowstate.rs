use gtk::gdk;
use gtk::prelude::*;

use crate::preferences::WindowState;

const DEFAULT_WIDTH: i64 = 960;
const DEFAULT_HEIGHT: i64 = 680;
const MINIMUM_LENGTH: i64 = 360;
const SCREEN_SHARE: f64 = 0.92;

pub fn screen_size() -> Option<(i32, i32)> {
    let monitors = gdk::Display::default()?.monitors();
    let monitor = monitors.item(0)?.downcast::<gdk::Monitor>().ok()?;
    let geometry = monitor.geometry();
    let size = (geometry.width(), geometry.height());
    (size.0 > 0 && size.1 > 0).then_some(size)
}

pub fn initial_state(remembered: Option<WindowState>, screen: Option<(i32, i32)>) -> WindowState {
    let wanted = remembered.unwrap_or(WindowState {
        width: DEFAULT_WIDTH,
        height: DEFAULT_HEIGHT,
        maximized: false,
    });
    let fitted = |length: i64, available: Option<i32>| {
        let share = available.map(|available| (f64::from(available) * SCREEN_SHARE) as i64);
        share
            .map_or(length, |share| length.min(share))
            .max(MINIMUM_LENGTH)
    };
    WindowState {
        width: fitted(wanted.width, screen.map(|(width, _)| width)),
        height: fitted(wanted.height, screen.map(|(_, height)| height)),
        maximized: wanted.maximized,
    }
}

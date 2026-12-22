use crate::color::{Rgb, format_hex, is_hex_color, parse_hex};
use crate::numfmt::py_strip;

pub type Hsv = (f64, f64, f64);

pub fn rgb_to_hsv((red, green, blue): Rgb) -> Hsv {
    let highest = red.max(green).max(blue);
    let lowest = red.min(green).min(blue);
    if highest == lowest {
        return (0.0, 0.0, highest);
    }
    let range = highest - lowest;
    let distance = |channel: f64| (highest - channel) / range;
    let (red_gap, green_gap, blue_gap) = (distance(red), distance(green), distance(blue));
    let hue = if red == highest {
        blue_gap - green_gap
    } else if green == highest {
        2.0 + red_gap - blue_gap
    } else {
        4.0 + green_gap - red_gap
    };
    ((hue / 6.0).rem_euclid(1.0), range / highest, highest)
}

pub fn hsv_to_rgb((hue, saturation, value): Hsv) -> Rgb {
    if saturation == 0.0 {
        return (value, value, value);
    }
    let sector = (hue * 6.0).trunc();
    let part = hue * 6.0 - sector;
    let low = value * (1.0 - saturation);
    let falling = value * (1.0 - saturation * part);
    let rising = value * (1.0 - saturation * (1.0 - part));
    match (sector as i64).rem_euclid(6) {
        0 => (value, rising, low),
        1 => (falling, value, low),
        2 => (low, value, rising),
        3 => (low, falling, value),
        4 => (rising, low, value),
        _ => (value, low, falling),
    }
}

pub fn hsv_of(color: &str) -> Hsv {
    rgb_to_hsv(parse_hex(color).unwrap_or_default())
}

pub fn hex_of(hsv: Hsv) -> String {
    let (hue, saturation, value) = hsv;
    format_hex(hsv_to_rgb((
        hue.rem_euclid(1.0),
        saturation.clamp(0.0, 1.0),
        value.clamp(0.0, 1.0),
    )))
}

pub fn normalized_hex(text: &str) -> Option<String> {
    let text = py_strip(text);
    let candidate = if text.is_empty() || text.starts_with('#') {
        text.to_owned()
    } else {
        format!("#{text}")
    };
    is_hex_color(&candidate).then(|| candidate.to_lowercase())
}

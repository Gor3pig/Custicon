pub type Rgb = (f64, f64, f64);

const LIGHTNESS_FACTOR: f64 = 0.74;
const SATURATION_FACTOR: f64 = 1.12;
const ONE_THIRD: f64 = 1.0 / 3.0;
const ONE_SIXTH: f64 = 1.0 / 6.0;
const TWO_THIRD: f64 = 2.0 / 3.0;

pub fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7
        && bytes.first() == Some(&b'#')
        && bytes.iter().skip(1).all(u8::is_ascii_hexdigit)
}

pub fn parse_hex(value: &str) -> Option<Rgb> {
    if !is_hex_color(value) {
        return None;
    }
    let channel = |start: usize| {
        value
            .get(start..start + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .map(|byte| f64::from(byte) / 255.0)
    };
    Some((channel(1)?, channel(3)?, channel(5)?))
}

pub fn format_hex(rgb: Rgb) -> String {
    let byte = |channel: f64| channel.clamp(0.0, 1.0) * 255.0;
    format!(
        "#{:02x}{:02x}{:02x}",
        rounded_byte(byte(rgb.0)),
        rounded_byte(byte(rgb.1)),
        rounded_byte(byte(rgb.2))
    )
}

pub fn rounded_byte(value: f64) -> u8 {
    let rounded = value.round_ties_even();
    if rounded <= 0.0 {
        0
    } else if rounded >= 255.0 {
        255
    } else {
        rounded as u8
    }
}

pub fn rgb_to_hls(red: f64, green: f64, blue: f64) -> (f64, f64, f64) {
    let maximum = red.max(green).max(blue);
    let minimum = red.min(green).min(blue);
    let sum = maximum + minimum;
    let range = maximum - minimum;
    let lightness = sum / 2.0;
    if minimum == maximum {
        return (0.0, lightness, 0.0);
    }
    let saturation = if lightness <= 0.5 {
        range / sum
    } else {
        range / (2.0 - maximum - minimum)
    };
    let red_distance = (maximum - red) / range;
    let green_distance = (maximum - green) / range;
    let blue_distance = (maximum - blue) / range;
    let hue = if red == maximum {
        blue_distance - green_distance
    } else if green == maximum {
        2.0 + red_distance - blue_distance
    } else {
        4.0 + green_distance - red_distance
    };
    ((hue / 6.0).rem_euclid(1.0), lightness, saturation)
}

pub fn hls_to_rgb(hue: f64, lightness: f64, saturation: f64) -> Rgb {
    if saturation == 0.0 {
        return (lightness, lightness, lightness);
    }
    let second = if lightness <= 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - (lightness * saturation)
    };
    let first = 2.0 * lightness - second;
    (
        channel_value(first, second, hue + ONE_THIRD),
        channel_value(first, second, hue),
        channel_value(first, second, hue - ONE_THIRD),
    )
}

fn channel_value(first: f64, second: f64, hue: f64) -> f64 {
    let hue = hue.rem_euclid(1.0);
    if hue < ONE_SIXTH {
        first + (second - first) * hue * 6.0
    } else if hue < 0.5 {
        second
    } else if hue < TWO_THIRD {
        first + (second - first) * (TWO_THIRD - hue) * 6.0
    } else {
        first
    }
}

pub fn darker_shade(rgb: Rgb) -> Rgb {
    let (hue, lightness, saturation) = rgb_to_hls(rgb.0, rgb.1, rgb.2);
    hls_to_rgb(
        hue,
        lightness * LIGHTNESS_FACTOR,
        (saturation * SATURATION_FACTOR).min(1.0),
    )
}

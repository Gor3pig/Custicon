use std::borrow::Cow;

use crate::color::{hls_to_rgb, rgb_to_hls, rounded_byte};
use crate::numfmt::{is_py_space, py_strip};

const MAX_ESCAPE_DIGITS: usize = 6;
const NO_PAINT: [&str; 2] = ["none", "transparent"];
const PAINT_PROPERTIES: [&str; 2] = ["fill", "stroke"];

fn find_ignoring_case(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if haystack.len() < needle.len() {
        return None;
    }
    (from..=haystack.len() - needle.len()).find(|start| {
        haystack
            .get(*start..*start + needle.len())
            .is_some_and(|window| window.eq_ignore_ascii_case(needle))
    })
}

fn skip_spaces(text: &str) -> &str {
    text.trim_start_matches(is_py_space)
}

fn starts_with_safe_reference(text: &str) -> bool {
    let rest = skip_spaces(text);
    rest.starts_with('#')
        || rest
            .as_bytes()
            .get(..b"data:image/".len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"data:image/"))
}

fn safe_reference_follows(text: &str) -> bool {
    let quoted = text
        .strip_prefix('\'')
        .or_else(|| text.strip_prefix('"'))
        .is_some_and(starts_with_safe_reference);
    quoted || starts_with_safe_reference(text)
}

pub fn strip_external_urls(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    while let Some(start) = find_ignoring_case(bytes, b"url(", index) {
        let rest = &text[start + 4..];
        index = start + 4;
        if safe_reference_follows(rest) {
            continue;
        }
        let Some(close) = rest.find(')') else {
            break;
        };
        output.push_str(&text[copied..start]);
        output.push_str("none");
        copied = start + 4 + close + 1;
        index = copied;
    }
    output.push_str(&text[copied..]);
    output
}

fn without_letter_escapes(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('\\') {
        let (before, escape) = rest.split_at(position);
        output.push_str(before);
        let body = &escape[1..];
        let digits = body
            .bytes()
            .take(MAX_ESCAPE_DIGITS)
            .take_while(u8::is_ascii_hexdigit)
            .count();
        let (letter, length) = if digits == 0 {
            (body.chars().next(), 1)
        } else {
            let code = u32::from_str_radix(&body[..digits], 16).ok();
            let spaced = body[digits..].starts_with([' ', '\t', '\n', '\r', '\u{c}']);
            (code.and_then(char::from_u32), digits + usize::from(spaced))
        };
        match letter.filter(char::is_ascii_alphabetic) {
            Some(letter) => {
                output.push(letter);
                rest = &body[length..];
            }
            None => {
                output.push('\\');
                rest = body;
            }
        }
    }
    output.push_str(rest);
    output
}

pub fn reveal_escapes(text: &str) -> Cow<'_, str> {
    if text.contains('\\') {
        let plain = without_letter_escapes(text);
        let lowered = plain.to_ascii_lowercase();
        if lowered.contains("url(") || lowered.contains("@import") {
            return Cow::Owned(plain);
        }
    }
    Cow::Borrowed(text)
}

pub fn strip_css(text: &str) -> String {
    let text = &*reveal_escapes(text);
    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    while let Some(start) = find_ignoring_case(bytes, b"@import", index) {
        let end = text[start + 7..]
            .find(';')
            .map_or(text.len(), |semicolon| start + 7 + semicolon + 1);
        output.push_str(&text[copied..start]);
        copied = end;
        index = end;
    }
    output.push_str(&text[copied..]);
    strip_external_urls(&output)
}

pub fn recolor_style(style: &str, color: &str) -> String {
    let mut declarations: Vec<String> = Vec::new();
    for declaration in style.split(';') {
        match declaration.split_once(':') {
            Some((name, value)) => {
                let name = py_strip(name);
                let value = py_strip(value);
                let painted = PAINT_PROPERTIES.contains(&name)
                    && !NO_PAINT.contains(&value.to_lowercase().as_str());
                let value = if painted { color } else { value };
                declarations.push(format!("{name}:{value}"));
            }
            None => declarations.push(declaration.to_owned()),
        }
    }
    declarations
        .into_iter()
        .filter(|part| !py_strip(part).is_empty())
        .collect::<Vec<_>>()
        .join(";")
}

pub fn is_no_paint(value: &str) -> bool {
    NO_PAINT.contains(&py_strip(value).to_lowercase().as_str())
}

fn hex_color_length(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let digits = bytes
        .get(start + 1..)?
        .iter()
        .take_while(|byte| byte.is_ascii_hexdigit())
        .count();
    let length = match digits {
        6 => 6,
        3 => 3,
        _ => return None,
    };
    match bytes.get(start + 1 + length) {
        Some(next) if next.is_ascii_alphanumeric() => None,
        _ => Some(length),
    }
}

pub fn hex_channels(text: &str) -> Option<(f64, f64, f64)> {
    let expanded: String = match text.len() {
        4 => text
            .chars()
            .enumerate()
            .flat_map(|(index, character)| {
                let count = if index == 0 { 1 } else { 2 };
                std::iter::repeat_n(character, count)
            })
            .collect(),
        _ => text.to_owned(),
    };
    let channel = |start: usize| {
        expanded
            .get(start..start + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .map(|byte| f64::from(byte) / 255.0)
    };
    Some((channel(1)?, channel(3)?, channel(5)?))
}

pub fn retint_hex(text: &str, hue: f64, saturation: f64) -> String {
    let Some((red, green, blue)) = hex_channels(text) else {
        return text.to_owned();
    };
    let (_hue, lightness, _saturation) = rgb_to_hls(red, green, blue);
    let (new_red, new_green, new_blue) = hls_to_rgb(hue, lightness, saturation);
    format!(
        "#{:02x}{:02x}{:02x}",
        rounded_byte(new_red * 255.0),
        rounded_byte(new_green * 255.0),
        rounded_byte(new_blue * 255.0)
    )
}

pub fn retint_hex_colors(text: &str, hue: f64, saturation: f64) -> String {
    let mut output = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    let bytes = text.as_bytes();
    while index < bytes.len() {
        if bytes.get(index) == Some(&b'#')
            && let Some(length) = hex_color_length(text, index)
        {
            let end = index + 1 + length;
            output.push_str(&text[copied..index]);
            output.push_str(&retint_hex(&text[index..end], hue, saturation));
            copied = end;
            index = end;
            continue;
        }
        index += 1;
    }
    output.push_str(&text[copied..]);
    output
}

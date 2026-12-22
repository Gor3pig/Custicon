use std::collections::HashMap;

use crate::error::{CusticonError, Result};
use crate::layout::{MAX_ENTITY_BYTES, MAX_SVG_ATTRIBUTES, MAX_SVG_TAGS};

const ENTITY: &str = "<!ENTITY";
const MAX_NESTED_ENTITIES: usize = 12;

#[derive(Debug, Clone, Copy, Default)]
struct Size {
    bytes: usize,
    tags: usize,
}

impl Size {
    fn of(text: &str) -> Self {
        Self {
            bytes: text.len(),
            tags: text.bytes().filter(|byte| *byte == b'<').count(),
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.saturating_add(other.bytes),
            tags: self.tags.saturating_add(other.tags),
        }
    }

    fn largest(self, other: Self) -> Self {
        Self {
            bytes: self.bytes.max(other.bytes),
            tags: self.tags.max(other.tags),
        }
    }
}

fn definition(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let (name, rest) = text.split_once(|character: char| character.is_ascii_whitespace())?;
    let start = rest.find(['"', '\''])?;
    let quote = rest.get(start..)?.chars().next()?;
    let (value, _) = rest.get(start + 1..)?.split_once(quote)?;
    Some((name, value))
}

fn references(text: &str) -> impl Iterator<Item = &str> {
    text.split('&').skip(1).filter_map(|part| {
        let end = part.find(|character: char| character == ';' || character.is_ascii_whitespace());
        part.get(..end?)
    })
}

fn expanded_size(text: &str) -> Size {
    let definitions: Vec<(&str, &str)> =
        text.split(ENTITY).skip(1).filter_map(definition).collect();
    let total = |known: &HashMap<&str, Size>, text: &str| {
        references(text)
            .filter_map(|name| known.get(name))
            .fold(Size::default(), |sum, size| sum.plus(*size))
    };
    let mut known: HashMap<&str, Size> = HashMap::new();
    for _ in 0..MAX_NESTED_ENTITIES {
        let mut next: HashMap<&str, Size> = HashMap::new();
        for (name, value) in &definitions {
            let size = Size::of(value).plus(total(&known, value));
            let present = next.entry(name).or_default();
            *present = present.largest(size);
        }
        known = next;
    }
    total(&known, text)
}

fn most_attributes(text: &str) -> usize {
    let mut most = 0;
    let mut count = 0;
    let mut quote = None;
    let mut is_in_tag = false;
    for byte in text.bytes() {
        match (is_in_tag, quote) {
            (true, Some(open)) if byte == open => {
                quote = None;
                count += 1;
                most = most.max(count);
            }
            (true, None) if byte == b'"' || byte == b'\'' => quote = Some(byte),
            (true, None) if byte == b'>' => is_in_tag = false,
            (_, None) if byte == b'<' => {
                is_in_tag = true;
                count = 0;
            }
            _ => {}
        }
    }
    most
}

pub fn check_expansion(text: &str) -> Result<()> {
    if text.contains(ENTITY) {
        let size = expanded_size(text);
        if size.bytes > MAX_ENTITY_BYTES || size.tags > MAX_SVG_TAGS {
            return Err(CusticonError::invalid_icon("SVG entities are too large"));
        }
    }
    if most_attributes(text) > MAX_SVG_ATTRIBUTES {
        return Err(CusticonError::invalid_icon(
            "an SVG element has too many attributes",
        ));
    }
    Ok(())
}

use encoding_rs::Encoding;

use crate::error::{CusticonError, Result};

const XML_SPACES: [char; 4] = [' ', '\t', '\r', '\n'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteOrder {
    Little,
    Big,
}

fn malformed() -> CusticonError {
    CusticonError::invalid_icon("XML declaration not well-formed")
}

fn pseudo_attribute(text: &str) -> Option<(&str, &str, &str)> {
    let start = text.trim_start_matches(XML_SPACES);
    if start.len() == text.len() {
        return None;
    }
    let (name, rest) = start.split_once('=')?;
    let rest = rest.trim_start_matches(XML_SPACES);
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let (value, rest) = rest.strip_prefix(quote)?.split_once(quote)?;
    Some((name.trim_end_matches(XML_SPACES), value, rest))
}

fn is_supported_version(value: &str) -> bool {
    value
        .strip_prefix("1.")
        .is_some_and(|minor| !minor.is_empty() && minor.bytes().all(|b| b.is_ascii_digit()))
}

fn is_encoding_name(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn declared_encoding(document: &str) -> Result<Option<String>> {
    let Some(rest) = document.strip_prefix("<?xml") else {
        return Ok(None);
    };
    if !rest.starts_with('?') && !rest.starts_with(XML_SPACES) {
        return Ok(None);
    }
    let (declaration, _) = rest.split_once("?>").ok_or_else(malformed)?;
    let (name, version, mut rest) = pseudo_attribute(declaration).ok_or_else(malformed)?;
    if name != "version" || !is_supported_version(version) {
        return Err(malformed());
    }
    let mut encoding = None;
    let mut next = pseudo_attribute(rest);
    if let Some(("encoding", value, after)) = next {
        if !is_encoding_name(value) {
            return Err(malformed());
        }
        encoding = Some(value.to_ascii_lowercase().replace('_', "-"));
        rest = after;
        next = pseudo_attribute(rest);
    }
    if let Some(("standalone", "yes" | "no", after)) = next {
        rest = after;
    }
    if rest.trim_matches(XML_SPACES).is_empty() {
        Ok(encoding)
    } else {
        Err(malformed())
    }
}

fn decode_utf16(bytes: &[u8], order: ByteOrder) -> Result<String> {
    let (units, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(CusticonError::invalid_icon("invalid UTF-16 data"));
    }
    let units = units.iter().map(|pair| match order {
        ByteOrder::Little => u16::from_le_bytes(*pair),
        ByteOrder::Big => u16::from_be_bytes(*pair),
    });
    let text = char::decode_utf16(units)
        .collect::<std::result::Result<String, _>>()
        .map_err(CusticonError::invalid_icon)?;
    match declared_encoding(&text)?.as_deref() {
        None | Some("utf-16") => Ok(text),
        Some(_) => Err(CusticonError::invalid_icon(
            "encoding specified in XML declaration is incorrect",
        )),
    }
}

fn decode_utf8(bytes: &[u8]) -> Result<String> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(CusticonError::invalid_icon)
}

fn decode_named(bytes: &[u8], encoding: &str) -> Result<String> {
    match encoding {
        "utf-8" | "utf8" => decode_utf8(bytes),
        "us-ascii" | "ascii" if bytes.is_ascii() => decode_utf8(bytes),
        "us-ascii" | "ascii" => Err(CusticonError::invalid_icon(
            "not well-formed (invalid token)",
        )),
        "iso-8859-1" | "latin1" | "latin-1" | "l1" => {
            Ok(bytes.iter().map(|byte| char::from(*byte)).collect())
        }
        other => Encoding::for_label(other.as_bytes())
            .filter(|found| found.is_single_byte())
            .and_then(|found| found.decode_without_bom_handling_and_without_replacement(bytes))
            .map(std::borrow::Cow::into_owned)
            .ok_or_else(|| CusticonError::invalid_icon(format!("unknown encoding: {other}"))),
    }
}

pub fn decode_document(data: &[u8]) -> Result<String> {
    if let Some(rest) = data.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, ByteOrder::Little);
    }
    if let Some(rest) = data.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, ByteOrder::Big);
    }
    if data.starts_with(b"<\0") {
        return decode_utf16(data, ByteOrder::Little);
    }
    if data.starts_with(b"\0<") {
        return decode_utf16(data, ByteOrder::Big);
    }
    let bytes = data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data);
    let head_length = bytes
        .windows(2)
        .position(|pair| pair == b"?>")
        .map_or(bytes.len(), |end| end + 2);
    let head = String::from_utf8_lossy(bytes.get(..head_length).unwrap_or(bytes));
    match declared_encoding(&head)? {
        Some(encoding) => decode_named(bytes, &encoding),
        None => decode_utf8(bytes),
    }
}

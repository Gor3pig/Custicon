use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use crate::error::{CusticonError, Result};
use crate::layout::{MAX_FILE_BYTES, MAX_IMAGE_SIDE, MAX_SVG_TAGS};

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

pub fn os_error_text(error: &io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(position) if error.raw_os_error().is_some() => text[..position].to_owned(),
        _ => text,
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn read_icon_bytes(path: &Path) -> Result<Vec<u8>> {
    let name = file_name_of(path);
    let io_failure = |error: io::Error| {
        CusticonError::invalid_icon(format!("{name}: {}", os_error_text(&error)))
    };
    let info = fs::metadata(path).map_err(io_failure)?;
    if !info.is_file() {
        return Err(CusticonError::invalid_icon(format!(
            "{name}: not a regular file"
        )));
    }
    if info.len() > MAX_FILE_BYTES {
        return Err(CusticonError::invalid_icon(format!(
            "{name}: file too large"
        )));
    }
    let mut data = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut data))
        .map_err(io_failure)?;
    if data.len() as u64 > MAX_FILE_BYTES {
        return Err(CusticonError::invalid_icon(format!(
            "{name}: file too large"
        )));
    }
    Ok(data)
}

pub fn is_png(data: &[u8]) -> bool {
    data.starts_with(PNG_MAGIC)
}

pub fn png_size(data: &[u8]) -> Result<(u32, u32)> {
    let length = data.get(8..12).and_then(big_endian);
    if data.len() < 33 || data.get(12..16) != Some(b"IHDR".as_slice()) || length != Some(13) {
        return Err(CusticonError::invalid_icon("invalid PNG header"));
    }
    let (Some(width), Some(height)) = (
        data.get(16..20).and_then(big_endian),
        data.get(20..24).and_then(big_endian),
    ) else {
        return Err(CusticonError::invalid_icon("invalid PNG header"));
    };
    if width == 0 || height == 0 {
        return Err(CusticonError::invalid_icon("empty PNG"));
    }
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE {
        return Err(CusticonError::invalid_icon("PNG too large"));
    }
    Ok((width, height))
}

fn big_endian(bytes: &[u8]) -> Option<u32> {
    let array: [u8; 4] = bytes.try_into().ok()?;
    Some(u32::from_be_bytes(array))
}

pub fn check_svg_bytes(data: &[u8]) -> Result<()> {
    if data.iter().filter(|byte| **byte == b'<').count() > MAX_SVG_TAGS {
        return Err(CusticonError::invalid_icon("SVG has too many elements"));
    }
    Ok(())
}

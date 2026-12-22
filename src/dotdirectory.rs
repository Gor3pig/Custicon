use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use gio::glib::prelude::*;
use gio::{BusType, Cancellable, glib};

use crate::atomic;
use crate::error::{CusticonError, Result};
use crate::input::os_error_text;
use crate::metadata::not_stored;
use crate::uri::{file_path, file_uri};

pub const FILE_NAME: &str = ".directory";
pub const MAX_BYTES: u64 = 1024 * 1024;

const SECTION: &[u8] = b"[Desktop Entry]";
const KEY: &[u8] = b"Icon";
const BOM: &[u8] = b"\xef\xbb\xbf";
const RETRIES: usize = 3;
const NEW_FILE_MODE: u32 = 0o644;
const PERMISSION_BITS: u32 = 0o7777;
const NOTIFY_PATH: &str = "/";
const NOTIFY_INTERFACE: &str = "org.kde.KDirNotify";
const NOTIFY_SIGNAL: &str = "FilesChanged";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub text: Vec<u8>,
    pub header_added: bool,
    pub changed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Written {
    pub created_file: bool,
    pub removed_file: bool,
}

fn is_padding(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn trim(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|b| !is_padding(*b));
    let end = line.iter().rposition(|b| !is_padding(*b));
    start
        .zip(end)
        .and_then(|(start, end)| line.get(start..=end))
        .unwrap_or_default()
}

fn skip_blanks(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|b| !matches!(b, b' ' | b'\t'));
    start
        .and_then(|start| line.get(start..))
        .unwrap_or_default()
}

pub fn escape(value: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(value.len());
    let last = value.len().saturating_sub(1);
    for (index, byte) in value.iter().enumerate() {
        match byte {
            b'\\' => result.extend_from_slice(b"\\\\"),
            b'\n' => result.extend_from_slice(b"\\n"),
            b'\r' => result.extend_from_slice(b"\\r"),
            b'\t' => result.extend_from_slice(b"\\t"),
            b' ' if index == 0 || index == last => result.extend_from_slice(b"\\s"),
            other => result.push(*other),
        }
    }
    result
}

pub fn unescape(value: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(value.len());
    let mut bytes = value.iter().copied().peekable();
    while let Some(byte) = bytes.next() {
        let replacement = match bytes.peek() {
            Some(b's') => b' ',
            Some(b'n') => b'\n',
            Some(b'r') => b'\r',
            Some(b't') => b'\t',
            _ => b'\\',
        };
        let known = matches!(bytes.peek(), Some(b's' | b'n' | b'r' | b't' | b'\\'));
        if byte == b'\\' && known {
            result.push(replacement);
            bytes.next();
        } else {
            result.push(byte);
        }
    }
    result
}

fn split_bom(text: &[u8]) -> (&[u8], &[u8]) {
    match text.strip_prefix(BOM) {
        Some(body) => (BOM, body),
        None => (b"", text),
    }
}

fn split_lines(body: &[u8]) -> Vec<&[u8]> {
    body.split_inclusive(|byte| *byte == b'\n').collect()
}

fn newline_of(body: &[u8]) -> &'static [u8] {
    if body.windows(2).any(|pair| pair == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    }
}

fn icon_text(line: &[u8]) -> Option<&[u8]> {
    skip_blanks(skip_blanks(line).strip_prefix(KEY)?)
        .strip_prefix(b"=")
        .map(trim)
}

fn is_other_header(line: &[u8]) -> bool {
    let line = trim(line);
    line.starts_with(b"[") && line.ends_with(b"]") && line != SECTION
}

fn section(lines: &[&[u8]]) -> Option<Range<usize>> {
    let start = lines.iter().position(|line| trim(line) == SECTION)?;
    let end = lines
        .iter()
        .skip(start + 1)
        .position(|line| is_other_header(line))
        .map_or(lines.len(), |length| start + 1 + length);
    Some(start..end)
}

fn ends_a_line(line: &[u8]) -> bool {
    line.ends_with(b"\n") || line.ends_with(b"\r")
}

fn line_ending(line: &[u8]) -> &[u8] {
    let content = line
        .iter()
        .rposition(|byte| !matches!(byte, b'\r' | b'\n'))
        .map_or(0, |last| last + 1);
    line.get(content..).unwrap_or_default()
}

pub fn icon_value(text: &[u8]) -> Option<Vec<u8>> {
    let lines = split_lines(split_bom(text).1);
    let bounds = section(&lines)?;
    let value = lines
        .get(bounds)?
        .iter()
        .filter_map(|line| icon_text(line))
        .next_back()?;
    (!value.is_empty()).then(|| unescape(value))
}

pub fn with_icon(text: &[u8], value: &[u8]) -> Edit {
    let (bom, body) = split_bom(text);
    let newline = newline_of(body);
    let lines = split_lines(body);
    let wanted = [KEY, b"=", &escape(value)].concat();
    let mut result = bom.to_vec();
    let Some(bounds) = section(&lines) else {
        result.extend_from_slice(body);
        if let Some(last) = lines.last() {
            if !ends_a_line(last) {
                result.extend_from_slice(newline);
            }
            if !trim(last).is_empty() {
                result.extend_from_slice(newline);
            }
        }
        for part in [SECTION, newline, &wanted, newline] {
            result.extend_from_slice(part);
        }
        return Edit {
            text: result,
            header_added: true,
            changed: true,
        };
    };
    let is_ours = |index: usize, line: &[u8]| bounds.contains(&index) && icon_text(line).is_some();
    let replaces = lines
        .iter()
        .enumerate()
        .any(|(index, line)| is_ours(index, line));
    for (index, line) in lines.iter().enumerate() {
        if is_ours(index, line) {
            let ending = line_ending(line);
            result.extend_from_slice(&wanted);
            result.extend_from_slice(if ending.is_empty() { newline } else { ending });
            continue;
        }
        result.extend_from_slice(line);
        if index == bounds.start && !replaces {
            if !ends_a_line(line) {
                result.extend_from_slice(newline);
            }
            result.extend_from_slice(&wanted);
            result.extend_from_slice(newline);
        }
    }
    Edit {
        changed: result != text,
        text: result,
        header_added: false,
    }
}

pub fn without_icon(text: &[u8]) -> Edit {
    let (bom, body) = split_bom(text);
    let mut lines = split_lines(body);
    let total = lines.len();
    if let Some(bounds) = section(&lines) {
        let mut index = 0;
        lines.retain(|line| {
            let removed = bounds.contains(&index) && icon_text(line).is_some();
            index += 1;
            !removed
        });
    }
    let changed = lines.len() != total;
    if changed && let Some(bounds) = section(&lines) {
        let content = lines.get(bounds.start + 1..bounds.end).unwrap_or_default();
        if content.iter().all(|line| trim(line).is_empty()) {
            let at_end = bounds.end == lines.len();
            lines.drain(bounds);
            if at_end && lines.last().is_some_and(|line| trim(line).is_empty()) {
                lines.pop();
            }
        }
    }
    Edit {
        text: [bom, &lines.concat()].concat(),
        header_added: false,
        changed,
    }
}

fn failure(action: &str, error: &io::Error) -> CusticonError {
    CusticonError::metadata(format!(
        "cannot {action} {FILE_NAME}: {}",
        os_error_text(error)
    ))
}

fn read_text(path: &Path) -> Result<Option<Vec<u8>>> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failure("read", &error)),
    };
    if !info.is_file() {
        return Err(CusticonError::metadata(format!(
            "{FILE_NAME} is not a regular file"
        )));
    }
    let mut data = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut data))
        .map_err(|error| failure("read", &error))?;
    if data.len() as u64 > MAX_BYTES {
        return Err(CusticonError::metadata(format!(
            "{FILE_NAME} is too large to be edited safely"
        )));
    }
    Ok(Some(data))
}

fn write_text(path: &Path, text: &[u8]) -> Result<()> {
    let mode = match fs::symlink_metadata(path) {
        Ok(info) => info.permissions().mode() & PERMISSION_BITS,
        Err(error) if error.kind() == ErrorKind::NotFound => NEW_FILE_MODE,
        Err(error) => return Err(failure("write", &error)),
    };
    atomic::write_with_mode(path, text, mode).map_err(|error| failure("write", &error))
}

pub fn to_uri(value: &[u8]) -> Result<String> {
    if value.starts_with(b"/") {
        return Ok(file_uri(Path::new(OsStr::from_bytes(value))));
    }
    String::from_utf8(value.to_vec())
        .map_err(|_| CusticonError::metadata(format!("the icon name in {FILE_NAME} is not UTF-8")))
}

pub fn to_value(uri: &str) -> Vec<u8> {
    file_path(uri).unwrap_or_else(|| uri.as_bytes().to_vec())
}

pub fn read_icon(folder: &Path) -> Result<Option<String>> {
    read_text(&folder.join(FILE_NAME))?
        .and_then(|text| icon_value(&text))
        .map(|value| to_uri(&value))
        .transpose()
}

pub fn write_icon(folder: &Path, uri: Option<&str>, created_by_us: bool) -> Result<Written> {
    atomic::remove_abandoned_copies(&folder.join(FILE_NAME));
    write_icon_with(folder, uri, created_by_us, &mut read_text)
}

fn write_icon_with(
    folder: &Path,
    uri: Option<&str>,
    created_by_us: bool,
    read: &mut dyn FnMut(&Path) -> Result<Option<Vec<u8>>>,
) -> Result<Written> {
    let path = folder.join(FILE_NAME);
    let wanted = uri.map(to_value);
    for _ in 0..RETRIES {
        let before = read(&path)?;
        let current = before.as_deref().unwrap_or_default();
        let edit = match &wanted {
            Some(value) => with_icon(current, value),
            None => without_icon(current),
        };
        if !edit.changed {
            return Ok(Written::default());
        }
        if read(&path)? != before {
            continue;
        }
        let is_empty = trim(split_bom(&edit.text).1).is_empty();
        if wanted.is_none() && created_by_us && is_empty {
            fs::remove_file(&path).map_err(|error| failure("remove", &error))?;
            return Ok(Written {
                created_file: false,
                removed_file: true,
            });
        }
        write_text(&path, &edit.text)?;
        let stored = read(&path)?.and_then(|text| icon_value(&text));
        if stored != wanted {
            return Err(not_stored(folder));
        }
        return Ok(Written {
            created_file: before.is_none(),
            removed_file: false,
        });
    }
    Err(CusticonError::metadata(format!(
        "{FILE_NAME} changed while it was being edited"
    )))
}

pub fn notify(folder: &Path) -> bool {
    let changed = vec![file_uri(folder), file_uri(&folder.join(FILE_NAME))];
    let send = || -> std::result::Result<(), glib::Error> {
        let bus = gio::bus_get_sync(BusType::Session, Cancellable::NONE)?;
        bus.emit_signal(
            None,
            NOTIFY_PATH,
            NOTIFY_INTERFACE,
            NOTIFY_SIGNAL,
            Some(&(changed,).to_variant()),
        )?;
        bus.flush_sync(Cancellable::NONE)
    };
    send().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    fn edit_while_changing(
        label: &str,
        uri: Option<&str>,
        mut change: impl FnMut(usize) -> Option<String>,
    ) -> std::result::Result<(Result<Written>, String), Box<dyn std::error::Error>> {
        let folder = std::env::temp_dir().join(format!("custicon-{label}-{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        let file = folder.join(FILE_NAME);
        fs::write(&file, "[Desktop Entry]\nIcon=/a.svg\n")?;
        let mut calls = 0;
        let result = write_icon_with(&folder, uri, true, &mut |path| {
            calls += 1;
            if let Some(text) = change(calls) {
                fs::write(path, text).map_err(CusticonError::metadata)?;
            }
            read_text(path)
        });
        let text = fs::read_to_string(&file)?;
        fs::remove_dir_all(&folder)?;
        Ok((result, text))
    }

    #[test]
    fn a_change_during_the_edit_is_noticed_and_kept() -> TestResult {
        let added = "[Desktop Entry]\nIcon=/a.svg\n[Added]\nx=1\n";
        let change = |call| (call == 2).then(|| added.to_owned());
        let (result, text) = edit_while_changing("race-write", Some("/b.svg"), change)?;
        assert_eq!(result, Ok(Written::default()));
        assert_eq!(text, added.replace("/a.svg", "/b.svg"));
        let (result, text) = edit_while_changing("race-remove", None, change)?;
        assert_eq!(result, Ok(Written::default()));
        assert_eq!(text, "[Added]\nx=1\n");
        Ok(())
    }

    #[test]
    fn endless_changes_give_up_with_an_error() -> TestResult {
        let (result, _) = edit_while_changing("race-endless", Some("/b.svg"), |call| {
            Some(format!("[Desktop Entry]\n#{call}\n"))
        })?;
        let text = result.err().map(|error| error.to_string());
        assert_eq!(
            text.as_deref(),
            Some(".directory changed while it was being edited")
        );
        Ok(())
    }

    #[test]
    fn a_value_replaced_right_after_writing_is_reported() -> TestResult {
        let (result, _) = edit_while_changing("race-after", Some("/b.svg"), |call| {
            (call == 3).then(|| "[Desktop Entry]\nIcon=/other.svg\n".to_owned())
        })?;
        assert!(result.is_err_and(|error| error.to_string().contains("was not stored")));
        Ok(())
    }
}

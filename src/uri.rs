use std::fmt::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const FILE_SCHEME: &str = "file:";

pub fn file_uri(path: &Path) -> String {
    let mut uri = format!("{FILE_SCHEME}//");
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/_.-~".contains(byte) {
            uri.push(char::from(*byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

pub fn file_path(uri: &str) -> Option<Vec<u8>> {
    let scheme = uri.get(..FILE_SCHEME.len())?;
    if !scheme.eq_ignore_ascii_case(FILE_SCHEME) {
        return None;
    }
    let rest = uri.get(FILE_SCHEME.len()..)?;
    let location = rest.split(['?', '#']).next().unwrap_or_default();
    let path = match location.strip_prefix("//") {
        Some(host) => host.find('/').map_or("", |start| &host[start..]),
        None => location,
    };
    Some(percent_decode(path.as_bytes()))
}

fn percent_decode(text: &[u8]) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut rest = text;
    while let [first, tail @ ..] = rest {
        let byte = match tail {
            [high, low, ..] if *first == b'%' => hex(*high).zip(hex(*low)),
            _ => None,
        };
        if let Some((high, low)) = byte {
            decoded.push(high * 16 + low);
            rest = &tail[2..];
        } else {
            decoded.push(*first);
            rest = tail;
        }
    }
    decoded
}

fn hex(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}

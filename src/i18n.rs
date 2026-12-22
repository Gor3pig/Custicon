use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gettextrs::{LocaleCategory, bind_textdomain_codeset, bindtextdomain, setlocale, textdomain};

pub use gettextrs::{gettext, ngettext};

use crate::error::{CusticonError, Result};
use crate::numfmt::format_g;

const DOMAIN: &str = "custicon";
const DIRECTORY_VARIABLE: &str = "CUSTICON_LOCALEDIR";
const SIGNIFICANT_DIGITS: usize = 6;

static DECIMAL_POINT: OnceLock<String> = OnceLock::new();

fn directory() -> PathBuf {
    match std::env::var_os(DIRECTORY_VARIABLE) {
        Some(explicit) if !explicit.is_empty() => PathBuf::from(explicit),
        _ if Path::new("/.flatpak-info").exists() => PathBuf::from("/app/share/locale"),
        _ => PathBuf::from("/usr/share/locale"),
    }
}

#[expect(
    unsafe_code,
    reason = "the C library offers no safe way to select the locale; init runs first in the program, before any other thread exists"
)]
fn select_locale() {
    unsafe {
        setlocale(LocaleCategory::LcAll, "");
    }
}

pub fn init() -> Result<()> {
    select_locale();
    bindtextdomain(DOMAIN, directory()).map_err(CusticonError::store)?;
    bind_textdomain_codeset(DOMAIN, "UTF-8").map_err(CusticonError::store)?;
    textdomain(DOMAIN).map_err(CusticonError::store)?;
    DECIMAL_POINT.get_or_init(locale_decimal_point);
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "no safe binding gives the decimal point of the locale; the pointer is checked, the text is copied at once, and this runs once at startup before any other thread exists"
)]
fn locale_decimal_point() -> String {
    let text = unsafe {
        let pointer = libc::nl_langinfo(libc::RADIXCHAR);
        if pointer.is_null() {
            return ".".to_owned();
        }
        CStr::from_ptr(pointer).to_string_lossy().into_owned()
    };
    if text.is_empty() {
        ".".to_owned()
    } else {
        text
    }
}

pub fn localized_number(value: f64) -> String {
    let point = DECIMAL_POINT.get().map_or(".", String::as_str);
    format_g(value, SIGNIFICANT_DIGITS).replacen('.', point, 1)
}

pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    'text: while let Some(position) = rest.find('%') {
        let (before, marker) = rest.split_at(position);
        result.push_str(before);
        if let Some(after) = marker.strip_prefix("%%") {
            result.push('%');
            rest = after;
            continue;
        }
        for (name, value) in values {
            if let Some(after) = marker.strip_prefix(name) {
                result.push_str(value);
                rest = after;
                continue 'text;
            }
        }
        result.push('%');
        rest = marker.get(1..).unwrap_or_default();
    }
    result.push_str(rest);
    result
}

pub fn count_text(singular: &str, plural: &str, count: usize) -> String {
    let number = u32::try_from(count).unwrap_or(u32::MAX);
    fill(
        &ngettext(singular, plural, number),
        &[("%d", &count.to_string())],
    )
}

use std::path::{Path, PathBuf};

use gtk::glib;

use crate::i18n::{fill, gettext, localized_number};
use crate::numfmt::parse_number;

const PERCENT: f64 = 100.0;

fn rounded(value: f64, digits: usize) -> f64 {
    format!("{value:.digits$}").parse().unwrap_or(value)
}

pub fn display_path(path: &Path) -> String {
    match path.strip_prefix(glib::home_dir()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.components().collect::<PathBuf>().display().to_string(),
    }
}

pub fn folder_tooltip(folder: &Path) -> String {
    if folder.is_symlink()
        && let Ok(target) = folder.canonicalize()
    {
        return fill(
            &gettext("Link to %s"),
            &[("%s", &target.display().to_string())],
        );
    }
    folder.display().to_string()
}

pub fn folder_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub fn percent_text(value: f64) -> String {
    let percent = rounded(value * PERCENT, 1);
    if percent.fract() == 0.0 {
        return fill(
            &gettext("%d%%"),
            &[("%d", &format!("{:.0}", percent + 0.0))],
        );
    }
    fill(&gettext("%s%%"), &[("%s", &localized_number(percent))])
}

pub fn number_text(value: f64) -> String {
    localized_number(rounded(value, 1))
}

pub fn parse_percent(text: &str) -> Option<f64> {
    let cleaned: String = text
        .chars()
        .filter(|character| !matches!(character, '%' | '\u{a0}' | '\u{202f}' | ' '))
        .map(|character| if character == ',' { '.' } else { character })
        .collect();
    parse_number(&cleaned).filter(|value| value.is_finite())
}

pub fn to_percent(value: f64) -> f64 {
    value * PERCENT
}

pub fn from_percent(value: f64) -> f64 {
    rounded(value / PERCENT, 4)
}

pub fn is_portal_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    text.starts_with("/run/user/") && text.contains("/doc/")
}

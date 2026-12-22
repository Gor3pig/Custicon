use std::fs;

use gtk::{gio, glib};

use crate::VERSION;
use crate::aboutinfo::{current_release_notes, help_url, website_url};
use crate::config::{APP_ID, APP_NAME, resources};
use crate::i18n::gettext;
use crate::numfmt::py_strip;

const ISSUES: &str = "https://github.com/Gor3pig/Custicon/issues";
const COPYRIGHT: &str = "© 2026 Gor3pig";
const PHOSPHOR_COPYRIGHT: &str = "© 2023 Phosphor Icons";
const FLUENT_COPYRIGHT: &str = "© Microsoft Corporation";
const CLDR_COPYRIGHT: &str = "© Unicode, Inc.";
const CLDR_LICENSE: &str = "UNICODE LICENSE V3\n\nhttps://www.unicode.org/license.txt";

fn add_cldr_section(dialog: &adw::AboutDialog) {
    let path = resources().join("emoji").join("LICENSE-CLDR");
    let text = fs::read_to_string(path).unwrap_or_default();
    let text = py_strip(&text);
    let first = text
        .lines()
        .next()
        .filter(|line| line.starts_with("Copyright"));
    let copyright = first.map(|line| line.replace("Copyright ", ""));
    let body = if text.is_empty() { CLDR_LICENSE } else { text };
    dialog.add_legal_section(
        "Unicode CLDR",
        Some(copyright.as_deref().unwrap_or(CLDR_COPYRIGHT)),
        gtk::License::Custom,
        Some(body),
    );
}

pub fn about_dialog() -> adw::AboutDialog {
    let languages = glib::language_names();
    let dialog = adw::AboutDialog::builder()
        .application_name(APP_NAME)
        .application_icon(APP_ID)
        .developer_name("Gor3pig")
        .version(VERSION)
        .comments(gettext(
            "Customize folder icons in your desktop environment.",
        ))
        .website(website_url(&languages))
        .issue_url(ISSUES)
        .support_url(help_url(&languages))
        .license_type(gtk::License::Gpl30)
        .copyright(COPYRIGHT)
        .translator_credits(gettext("translator-credits"))
        .build();
    let mit = gtk::License::MitX11;
    dialog.add_legal_section("Phosphor Icons", Some(PHOSPHOR_COPYRIGHT), mit, None);
    dialog.add_legal_section("Fluent Emoji", Some(FLUENT_COPYRIGHT), mit, None);
    let brands = gettext(
        "The logos are released under CC0 1.0 Universal (public domain). The brands and logos remain the trademarks of their respective owners, and their use is subject to the guidelines of those owners.",
    );
    dialog.add_legal_section(
        "Simple Icons",
        Some("CC0 1.0"),
        gtk::License::Custom,
        Some(&brands),
    );
    add_cldr_section(&dialog);
    if let Some(notes) = current_release_notes(VERSION, &languages, &glib::system_data_dirs()) {
        dialog.set_release_notes(&notes);
        dialog.set_release_notes_version(VERSION);
    }
    dialog
}

pub fn open_help(parent: Option<&gtk::Window>) {
    let address = help_url(&glib::language_names());
    gtk::UriLauncher::new(&address).launch(parent, gio::Cancellable::NONE, |result| {
        if let Err(error) = result {
            glib::g_warning!("custicon", "the help could not be opened: {error}");
        }
    });
}

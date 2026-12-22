use adw::prelude::*;
use gtk::gio;

use crate::error::CusticonError;
use crate::i18n::gettext;
use crate::ui::messages::describe_error;

const CANCEL: &str = "cancel";
const ACCEPT: &str = "accept";
const CLOSE: &str = "close";

#[derive(Debug)]
pub struct Question<'a> {
    pub heading: &'a str,
    pub body: &'a str,
    pub accept: &'a str,
    pub is_destructive: bool,
}

pub fn alert_dialog(heading: &str, body: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    dialog.add_response(CLOSE, &gettext("Close"));
    dialog.set_default_response(Some(CLOSE));
    dialog.set_close_response(CLOSE);
    dialog
}

pub fn alert(parent: &impl IsA<gtk::Widget>, heading: &str, body: &str) {
    alert_dialog(heading, body).present(Some(parent));
}

pub fn alert_error(parent: &impl IsA<gtk::Widget>, heading: &str, error: &CusticonError) {
    alert(parent, heading, &describe_error(error));
}

impl Question<'_> {
    pub fn dialog(&self) -> adw::AlertDialog {
        let dialog = adw::AlertDialog::new(Some(self.heading), Some(self.body));
        dialog.add_response(CANCEL, &gettext("Cancel"));
        dialog.add_response(ACCEPT, self.accept);
        let appearance = if self.is_destructive {
            adw::ResponseAppearance::Destructive
        } else {
            adw::ResponseAppearance::Suggested
        };
        dialog.set_response_appearance(ACCEPT, appearance);
        dialog.set_default_response(Some(CANCEL));
        dialog.set_close_response(CANCEL);
        dialog
    }

    pub fn ask(&self, parent: &impl IsA<gtk::Widget>, accepted: impl FnOnce() + 'static) {
        choose(&self.dialog(), parent, accepted);
    }

    pub fn ask_text(
        &self,
        parent: &impl IsA<gtk::Widget>,
        entry: &gtk::Entry,
        accepted: impl FnOnce(String) + 'static,
    ) {
        let dialog = self.dialog();
        dialog.set_extra_child(Some(entry));
        dialog.set_default_response(Some(ACCEPT));
        let entry = entry.clone();
        choose(&dialog, parent, move || accepted(entry.text().into()));
    }
}

pub fn set_accept(dialog: &adw::AlertDialog, label: &str, enabled: bool) {
    dialog.set_response_label(ACCEPT, label);
    dialog.set_response_enabled(ACCEPT, enabled);
}

pub fn choose(
    dialog: &adw::AlertDialog,
    parent: &impl IsA<gtk::Widget>,
    accepted: impl FnOnce() + 'static,
) {
    dialog
        .clone()
        .choose(Some(parent), gio::Cancellable::NONE, move |response| {
            if response == ACCEPT {
                accepted();
            }
        });
}

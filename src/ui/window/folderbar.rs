use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use super::MainWindow;
use crate::i18n::{count_text, gettext};
use crate::reports::Status;
use crate::ui::format::{display_path, folder_name, folder_tooltip};
use crate::ui::widgets::{horizontal, name_for_readers, set_margins, with_classes};

#[derive(Debug)]
pub struct FolderBar {
    pub apply: gtk::Button,
    pub cancel: gtk::Button,
    pub menu_button: gtk::MenuButton,
    pub title: adw::WindowTitle,
    pub(super) header: adw::HeaderBar,
    pub(super) bottom: gtk::Box,
    bottom_apply: gtk::Button,
    bottom_cancel: gtk::Button,
    menu: gio::Menu,
    removal: RefCell<Option<String>>,
    collapsed: Cell<bool>,
    cancellable: Cell<bool>,
}

fn apply_button() -> gtk::Button {
    with_classes(
        gtk::Button::builder().action_name("win.apply").build(),
        &["suggested-action"],
    )
}

fn cancel_button() -> gtk::Button {
    gtk::Button::builder()
        .label(gettext("Cancel"))
        .action_name("win.cancel")
        .build()
}

impl FolderBar {
    pub(super) fn new() -> Self {
        let menu = gio::Menu::new();
        let menu_button = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .menu_model(&menu)
            .tooltip_text(gettext("Folder Menu"))
            .build();
        name_for_readers(&menu_button, &gettext("Folder Menu"));
        let bar = Self {
            apply: apply_button(),
            cancel: cancel_button(),
            menu_button,
            title: adw::WindowTitle::new("", ""),
            header: adw::HeaderBar::new(),
            bottom: horizontal(8),
            bottom_apply: apply_button(),
            bottom_cancel: cancel_button(),
            menu,
            removal: RefCell::new(None),
            collapsed: Cell::new(false),
            cancellable: Cell::new(false),
        };
        bar.header.set_title_widget(Some(&bar.title));
        bar.header.pack_start(&bar.cancel);
        bar.header.pack_end(&bar.menu_button);
        bar.header.pack_end(&bar.apply);
        set_margins(&bar.bottom, 6, 6, 12);
        bar.bottom.set_homogeneous(true);
        bar.bottom.append(&bar.bottom_cancel);
        bar.bottom.append(&bar.bottom_apply);
        bar.fill_menu(None);
        bar.arrange();
        bar
    }

    fn fill_menu(&self, removal: Option<&str>) {
        self.menu.remove_all();
        self.menu
            .append(Some(&gettext("Reset to Defaults")), Some("win.reset"));
        if let Some(label) = removal {
            self.menu.append(Some(label), Some("win.remove"));
        }
        self.removal.replace(removal.map(str::to_owned));
    }

    fn set_removal(&self, removal: Option<&str>) {
        if self.removal.borrow().as_deref() != removal {
            self.fill_menu(removal);
        }
    }

    pub fn removal(&self) -> Option<String> {
        self.removal.borrow().clone()
    }

    pub(super) fn set_collapsed(&self, collapsed: bool) {
        self.collapsed.set(collapsed);
        self.arrange();
    }

    fn arrange(&self) {
        let (collapsed, cancellable) = (self.collapsed.get(), self.cancellable.get());
        self.apply.set_visible(!collapsed);
        self.cancel.set_visible(!collapsed && cancellable);
        self.bottom.set_visible(collapsed);
        self.bottom_cancel.set_visible(cancellable);
    }

    fn set_apply_label(&self, label: &str) {
        self.apply.set_label(label);
        self.bottom_apply.set_label(label);
    }
}

impl MainWindow {
    fn enable(&self, action: &str, enabled: bool) {
        let action = self.window.lookup_action(action);
        if let Some(action) = action.and_downcast::<gio::SimpleAction>() {
            action.set_enabled(enabled);
        }
    }

    pub(super) fn enable_regeneration(&self, enabled: bool) {
        self.enable("regenerate", enabled);
    }

    pub(super) fn refresh_bar(self: &Rc<Self>) {
        self.enable("apply", self.editor.can_apply());
        self.enable("reset", self.editor.can_reset());
        let bar = &self.layout.bar;
        let batch = self.batch.borrow().clone();
        let current = self.current.borrow().clone();
        let is_changed = match (&batch, &current) {
            (Some(_), _) => true,
            (None, Some(key)) => self.drafts.borrow().contains_key(key),
            (None, None) => false,
        };
        bar.cancellable.set(is_changed && !self.choosing.get());
        bar.arrange();
        if let Some(folders) = batch {
            let names: Vec<String> = folders.iter().map(|folder| folder_name(folder)).collect();
            let count = names.len();
            bar.title
                .set_title(&count_text("%d folder", "%d folders", count));
            bar.title.set_subtitle(&names.join(", "));
            bar.title.set_tooltip_text(Some(&names.join("\n")));
            bar.set_apply_label(&count_text(
                "Apply to %d Folder",
                "Apply to %d Folders",
                count,
            ));
            let removable = self.customized_in(&folders).len();
            let removal = (removable > 0)
                .then(|| count_text("Remove %d Icon…", "Remove %d Icons…", removable));
            bar.set_removal(removal.as_deref());
            return;
        }
        let Some(draft) = self.editor.draft() else {
            return;
        };
        bar.title.set_title(&folder_name(&draft.folder));
        bar.title.set_subtitle(&display_path(&draft.folder));
        bar.title
            .set_tooltip_text(Some(&folder_tooltip(&draft.folder)));
        bar.set_apply_label(&gettext("Apply"));
        let removal = match self.shown_status() {
            None => None,
            Some(Status::FolderMissing | Status::IconChanged) => {
                Some(gettext("Forget This Folder…"))
            }
            Some(_) => Some(gettext("Remove Icon")),
        };
        bar.set_removal(removal.as_deref());
    }

    pub(super) fn reset_appearance(self: &Rc<Self>) {
        if let Some(draft) = self.editor.draft() {
            self.editor.show(draft.with_default_appearance());
        }
    }

    pub(super) fn cancel_changes(self: &Rc<Self>) {
        if self.batch.take().is_some() {
            self.reload(None);
            return;
        }
        let Some(key) = self.current.borrow().clone() else {
            return;
        };
        self.drafts.borrow_mut().remove(&key);
        self.reload(Some(&key));
    }
}

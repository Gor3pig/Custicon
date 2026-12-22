use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio};

use super::folderbar::FolderBar;
use super::{MainWindow, Step};
use crate::config::{APP_ID, APP_NAME};
use crate::environment::{Desktop, FLATPAK_COMMAND};
use crate::i18n::{count_text, fill, gettext};
use crate::preferences::ColorScheme;
use crate::ui::appearance::{apply_color_scheme, theme_chips};
use crate::ui::dialogs::alert_dialog;
use crate::ui::widgets::{
    breakpoint, horizontal, name_for_readers, set_margins, vertical, vertical_scroll, with_classes,
    wrapped_label,
};

pub(super) const EMPTY_PAGE: &str = "empty";
pub(super) const MAIN_PAGE: &str = "main";

const NARROW_CONDITION: &str = "max-width: 720sp";
const PROGRESS_MARGIN: i32 = 9;
const THEME_ITEM: &str = "theme";

#[derive(Debug)]
pub struct Layout {
    pub toasts: adw::ToastOverlay,
    pub stack: gtk::Stack,
    pub split: adw::NavigationSplitView,
    pub content_page: adw::NavigationPage,
    pub bar: FolderBar,
    pub list: gtk::ListBox,
    pub search_bar: gtk::SearchBar,
    pub search_entry: gtk::SearchEntry,
    pub choose_toggle: gtk::ToggleButton,
    pub banner: adw::Banner,
    pub notice: Cell<Option<Notice>>,
    pub progress: gtk::Revealer,
    pub settle_button: gtk::Button,
    progress_label: gtk::Label,
    progress_bar: gtk::ProgressBar,
    title: adw::WindowTitle,
    cancel_choosing: gtk::Button,
    settle_bar: gtk::Box,
    search_toggle: gtk::ToggleButton,
    add_buttons: [gtk::Button; 2],
    menu_buttons: [gtk::MenuButton; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Access,
    Problems,
    Outdated,
    Unsupported,
}

#[derive(Debug, Default)]
pub struct Alerts {
    pub access: bool,
    pub problems: usize,
    pub outdated: bool,
    pub unsupported: Option<String>,
}

impl Alerts {
    fn first(&self) -> Option<Notice> {
        let wanted = [
            (self.access, Notice::Access),
            (self.problems > 0, Notice::Problems),
            (self.outdated, Notice::Outdated),
            (self.unsupported.is_some(), Notice::Unsupported),
        ];
        let mut wanted = wanted.into_iter();
        wanted.find(|(is_on, _)| *is_on).map(|(_, notice)| notice)
    }
}

fn menu_section(items: &[(String, &str)]) -> gio::Menu {
    let section = gio::Menu::new();
    for (label, action) in items {
        section.append(Some(label), Some(action));
    }
    section
}

fn primary_menu() -> gio::Menu {
    let chips = gio::MenuItem::new(None, None);
    chips.set_attribute_value("custom", Some(&THEME_ITEM.to_variant()));
    let theme = gio::Menu::new();
    theme.append_item(&chips);
    let about = fill(&gettext("About %s"), &[("%s", APP_NAME)]);
    let menu = gio::Menu::new();
    menu.append_section(None, &theme);
    let sections: [&[(String, &str)]; 5] = [
        &[
            (gettext("Regenerate All Icons"), "win.regenerate"),
            (gettext("Manage Icon Sets…"), "win.icon-sets"),
        ],
        &[
            (gettext("Export Styles…"), "win.export-styles"),
            (gettext("Import Styles…"), "win.import-styles"),
        ],
        &[
            (gettext("Save Settings…"), "win.backup"),
            (gettext("Restore Settings…"), "win.restore"),
        ],
        &[(gettext("Remove All Icons…"), "win.reset-all")],
        &[
            (gettext("Keyboard Shortcuts"), "win.shortcuts"),
            (gettext("Help"), "app.help"),
            (about, "app.about"),
            (gettext("Quit"), "app.quit"),
        ],
    ];
    for section in sections {
        menu.append_section(None, &menu_section(section));
    }
    menu
}

fn menu_button() -> gtk::MenuButton {
    let popover = gtk::PopoverMenu::from_model(Some(&primary_menu()));
    popover.add_child(&theme_chips(), THEME_ITEM);
    gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .popover(&popover)
        .primary(true)
        .tooltip_text(gettext("Main Menu"))
        .build()
}

fn add_button() -> gtk::Button {
    let add = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .action_name("win.add-folder")
        .tooltip_text(gettext("Add Folder (Ctrl+O)"))
        .build();
    name_for_readers(&add, &gettext("Add Folder"));
    add
}

fn header_toggle(icon: &str, tooltip: &str, name: &str) -> gtk::ToggleButton {
    let toggle = gtk::ToggleButton::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .build();
    name_for_readers(&toggle, name);
    toggle
}

fn empty_page(add: &gtk::Button, menu: &gtk::MenuButton) -> adw::ToolbarView {
    let header = adw::HeaderBar::builder()
        .title_widget(&adw::WindowTitle::new(APP_NAME, ""))
        .build();
    header.pack_start(add);
    header.pack_end(menu);
    let button = with_classes(
        gtk::Button::builder()
            .label(gettext("Choose a Folder…"))
            .halign(gtk::Align::Center)
            .action_name("win.add-folder")
            .build(),
        &["suggested-action", "pill"],
    );
    let page = adw::StatusPage::builder()
        .icon_name(APP_ID)
        .title(gettext("No Customized Folders"))
        .description(gettext(
            "Choose a folder to add a pictogram to it, like the Documents or Music folders have. The content of the folder is never modified.",
        ))
        .child(&button)
        .build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&page));
    view
}

pub(super) fn permission_dialog() -> adw::AlertDialog {
    let body = gettext(
        "Custicon needs to see the real location of your folders. Custicon never modifies the content of a folder.\n\nAllow access to the home folder in the Settings (Applications, then Custicon) or in Flatseal, or run this command in a terminal, then restart Custicon. It works for an installation for all users too:",
    );
    let command = wrapped_label(FLATPAK_COMMAND, &["monospace"]);
    command.set_selectable(true);
    command.set_margin_top(6);
    let dialog = alert_dialog(&gettext("Allow Access to Your Home Folder"), &body);
    dialog.set_extra_child(Some(&command));
    dialog
}

impl Layout {
    pub(super) fn new(editor: &gtk::Box) -> Self {
        let bar = FolderBar::new();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&bar.header);
        view.set_content(Some(editor));
        view.add_bottom_bar(&bar.bottom);
        let search_entry = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search folders"))
            .hexpand(true)
            .build();
        let layout = Self {
            toasts: adw::ToastOverlay::new(),
            stack: gtk::Stack::builder().vexpand(true).build(),
            split: adw::NavigationSplitView::builder()
                .min_sidebar_width(260.0)
                .max_sidebar_width(340.0)
                .sidebar_width_fraction(0.3)
                .build(),
            content_page: adw::NavigationPage::new(&view, APP_NAME),
            bar,
            list: gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::Single)
                .tab_behavior(gtk::ListTabBehavior::Item)
                .css_classes(["navigation-sidebar"])
                .build(),
            search_bar: gtk::SearchBar::builder().child(&search_entry).build(),
            search_entry,
            choose_toggle: header_toggle(
                "selection-mode-symbolic",
                &gettext("Select Several Folders"),
                &gettext("Select Several Folders"),
            ),
            banner: adw::Banner::new(""),
            notice: Cell::new(None),
            progress: gtk::Revealer::new(),
            settle_button: with_classes(gtk::Button::new(), &["suggested-action"]),
            progress_label: gtk::Label::builder()
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build(),
            progress_bar: gtk::ProgressBar::builder()
                .hexpand(true)
                .valign(gtk::Align::Center)
                .build(),
            title: adw::WindowTitle::new(APP_NAME, ""),
            cancel_choosing: gtk::Button::builder()
                .label(gettext("Cancel"))
                .visible(false)
                .build(),
            settle_bar: horizontal(0),
            search_toggle: header_toggle(
                "system-search-symbolic",
                &gettext("Search Folders (Ctrl+F)"),
                &gettext("Search Folders"),
            ),
            add_buttons: [add_button(), add_button()],
            menu_buttons: [menu_button(), menu_button()],
        };
        name_for_readers(&layout.search_entry, &gettext("Search Folders"));
        name_for_readers(&layout.list, &gettext("Folders"));
        layout.assemble();
        layout
    }

    fn assemble(&self) {
        let [empty_add, _] = &self.add_buttons;
        let [empty_menu, _] = &self.menu_buttons;
        self.split.set_sidebar(Some(&self.sidebar()));
        self.split.set_content(Some(&self.content_page));
        let empty = empty_page(empty_add, empty_menu);
        self.stack.add_named(&empty, Some(EMPTY_PAGE));
        self.stack.add_named(&self.split, Some(MAIN_PAGE));
        let running = horizontal(12);
        set_margins(&running, PROGRESS_MARGIN, PROGRESS_MARGIN, 18);
        running.append(&adw::Spinner::new());
        running.append(&self.progress_label);
        running.append(&self.progress_bar);
        self.progress_bar
            .update_relation(&[gtk::accessible::Relation::LabelledBy(&[self
                .progress_label
                .upcast_ref()])]);
        self.progress.set_child(Some(&running));
        let page = vertical(0);
        page.append(&self.banner);
        page.append(&self.progress);
        page.append(&self.stack);
        self.toasts.set_child(Some(&page));
    }

    fn sidebar(&self) -> adw::NavigationPage {
        let header = adw::HeaderBar::builder().title_widget(&self.title).build();
        let [_, add] = &self.add_buttons;
        let [_, menu] = &self.menu_buttons;
        self.search_toggle
            .bind_property("active", &self.search_bar, "search-mode-enabled")
            .bidirectional()
            .build();
        self.choose_toggle
            .bind_property("active", &self.cancel_choosing, "visible")
            .build();
        for hidden in [
            add.upcast_ref::<gtk::Widget>(),
            self.search_toggle.upcast_ref(),
            self.choose_toggle.upcast_ref(),
            menu.upcast_ref(),
        ] {
            self.choose_toggle
                .bind_property("active", hidden, "visible")
                .invert_boolean()
                .build();
        }
        header.pack_start(&self.cancel_choosing);
        header.pack_start(add);
        header.pack_start(&self.search_toggle);
        header.pack_end(menu);
        header.pack_end(&self.choose_toggle);
        self.search_bar.connect_entry(&self.search_entry);
        let no_match = wrapped_label(&gettext("No folder matches your search"), &["dim-label"]);
        no_match.set_justify(gtk::Justification::Center);
        no_match.set_halign(gtk::Align::Center);
        set_margins(&no_match, 18, 18, 12);
        self.list.set_placeholder(Some(&no_match));
        name_for_readers(&self.list, &gettext("Customized Folders"));
        let content = vertical(0);
        content.append(&self.search_bar);
        content.append(&vertical_scroll(&self.list));
        self.settle_button.set_hexpand(true);
        set_margins(&self.settle_bar, 6, 6, 12);
        self.settle_bar.append(&self.settle_button);
        self.settle_bar.set_visible(false);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&content));
        view.add_bottom_bar(&self.settle_bar);
        adw::NavigationPage::new(&view, APP_NAME)
    }

    pub(super) fn add_narrow_layout(&self, window: &adw::ApplicationWindow) {
        if let Some(narrow) = breakpoint(NARROW_CONDITION) {
            narrow.add_setter(&self.split, "collapsed", Some(&true.to_value()));
            window.add_breakpoint(narrow);
        }
    }

    pub(super) fn show_chosen(&self, count: Option<usize>) {
        let Some(count) = count else {
            self.title.set_title(APP_NAME);
            self.settle_bar.set_visible(false);
            return;
        };
        self.title
            .set_title(&count_text("%d folder", "%d folders", count));
        self.settle_button
            .set_label(&count_text("Set Up %d Folder", "Set Up %d Folders", count));
        self.settle_button.set_sensitive(count > 0);
        self.settle_bar.set_visible(self.split.is_collapsed());
    }

    pub fn show_progress(&self, done: usize, total: usize) {
        self.progress_label.set_text(&fill(
            &gettext("Regeneration: %(done)d of %(total)d"),
            &[
                ("%(done)d", &done.to_string()),
                ("%(total)d", &total.to_string()),
            ],
        ));
        self.progress_bar
            .set_fraction(done as f64 / total.max(1) as f64);
        self.progress.set_reveal_child(true);
    }

    pub fn visible_menu(&self) -> Option<&gtk::MenuButton> {
        self.menu_buttons.iter().find(|button| button.is_mapped())
    }
}

impl MainWindow {
    pub(super) fn add_actions(self: &Rc<Self>) {
        let actions: [(&str, Step); 14] = [
            ("add-folder", Self::choose_folders),
            ("regenerate", Self::start_regeneration),
            ("export-styles", Self::export_styles),
            ("import-styles", Self::import_styles),
            ("backup", Self::backup_settings),
            ("restore", Self::restore_settings),
            ("reset-all", Self::confirm_reset_all),
            ("icon-sets", Self::open_sets),
            ("search", Self::start_search),
            ("shortcuts", Self::show_shortcuts),
            ("apply", Self::apply),
            ("cancel", Self::cancel_changes),
            ("reset", Self::reset_appearance),
            ("remove", Self::ask_removal),
        ];
        for (name, run) in actions {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| run(&this)
            ));
            self.window.add_action(&action);
        }
        let current = self.service.color_scheme().name().to_variant();
        let scheme = gio::SimpleAction::new_stateful(
            "color-scheme",
            Some(glib::VariantTy::STRING),
            &current,
        );
        scheme.connect_change_state(clone!(
            #[weak(rename_to = this)]
            self,
            move |action, value| {
                let chosen = value.and_then(|value| ColorScheme::from_name(value.str()?));
                if let (Some(value), Some(chosen)) = (value, chosen) {
                    action.set_state(value);
                    apply_color_scheme(chosen);
                    this.service.remember_color_scheme(chosen);
                }
            }
        ));
        self.window.add_action(&scheme);
    }

    fn start_search(self: &Rc<Self>) {
        self.layout.split.set_show_content(false);
        self.layout.search_bar.set_search_mode(true);
        self.layout.search_entry.grab_focus();
    }

    fn show_shortcuts(self: &Rc<Self>) {
        let section = adw::ShortcutsSection::new(None);
        for (title, action) in [
            (gettext("Choose a folder to customize"), "win.add-folder"),
            (gettext("Search Folders"), "win.search"),
            (gettext("Regenerate All Icons"), "win.regenerate"),
            (gettext("Help"), "app.help"),
            (gettext("Quit"), "app.quit"),
        ] {
            section.add(adw::ShortcutsItem::from_action(&title, action));
        }
        let dialog = adw::ShortcutsDialog::new();
        dialog.add(section);
        dialog.present(Some(&self.window));
    }

    pub(super) fn connect_layout(self: &Rc<Self>, desktop: &Desktop) {
        {
            let mut alerts = self.alerts.borrow_mut();
            alerts.access = !self.sees_home();
            alerts.unsupported = desktop.unsupported_file_manager().map(|name| {
                let title = gettext(
                    "%s cannot show custom folder icons, so the icons made with Custicon will not appear in it.",
                );
                fill(&title, &[("%s", name)])
            });
        }
        self.refresh_notice();
        self.layout.banner.connect_button_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| match this.layout.notice.get() {
                Some(Notice::Access) => this.show_permission_help(),
                Some(Notice::Problems) => this.open_repair(),
                Some(Notice::Outdated) => this.start_regeneration(),
                Some(Notice::Unsupported) | None => {}
            }
        ));
        self.layout.split.connect_collapsed_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |split| {
                this.layout.bar.set_collapsed(split.is_collapsed());
                this.show_chosen();
            }
        ));
        self.layout.settle_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.layout.split.set_show_content(true)
        ));
        self.layout.cancel_choosing.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.layout.choose_toggle.set_active(false)
        ));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                let is_leaving = key == gdk::Key::Escape
                    && this.choosing.get()
                    && this.window.visible_dialog().is_none();
                if is_leaving {
                    this.layout.choose_toggle.set_active(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        self.window.add_controller(keys);
    }

    pub(super) fn refresh_notice(&self) {
        let alerts = self.alerts.borrow();
        let banner = &self.layout.banner;
        let is_running = self.regeneration.borrow().is_some();
        let notice = alerts.first().filter(|_| !is_running);
        self.layout.notice.set(notice);
        let Some(notice) = notice else {
            banner.set_revealed(false);
            return;
        };
        let (title, button) = match notice {
            Notice::Access => (
                gettext("Custicon cannot see your home folder"),
                Some(gettext("How to Fix")),
            ),
            Notice::Problems => (
                count_text("%d folder to check", "%d folders to check", alerts.problems),
                Some(gettext("Repair…")),
            ),
            Notice::Outdated => (
                gettext("Some icons no longer match your icon theme or accent color"),
                Some(gettext("Regenerate")),
            ),
            Notice::Unsupported => (alerts.unsupported.clone().unwrap_or_default(), None),
        };
        banner.set_title(&title);
        banner.set_button_label(button.as_deref());
        banner.set_revealed(true);
    }
}

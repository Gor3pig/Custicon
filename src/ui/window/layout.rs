use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib::{self, clone};

use super::{MainWindow, Step};
use crate::config::{APP_ID, APP_NAME};
use crate::environment::{Desktop, FLATPAK_COMMAND};
use crate::i18n::{fill, gettext};
use crate::preferences::ColorScheme;
use crate::ui::appearance::{apply_color_scheme, theme_chips};
use crate::ui::dialogs::alert_dialog;
use crate::ui::widgets::{
    breakpoint, label, name_for_readers, set_margins, vertical, vertical_scroll, with_classes,
    wrapped_label,
};

pub(super) const EMPTY_PAGE: &str = "empty";
pub(super) const MAIN_PAGE: &str = "main";

const NARROW_CONDITION: &str = "max-width: 640sp";
const THEME_ITEM: &str = "theme";

#[derive(Debug)]
pub struct Layout {
    pub toasts: adw::ToastOverlay,
    pub stack: gtk::Stack,
    pub split: adw::NavigationSplitView,
    pub content_page: adw::NavigationPage,
    pub list: gtk::ListBox,
    pub search_bar: gtk::SearchBar,
    pub search_entry: gtk::SearchEntry,
    pub choose_toggle: gtk::ToggleButton,
    pub regenerate_button: gtk::Button,
    pub permission_banner: adw::Banner,
    pub unsupported_banner: adw::Banner,
    pub outdated_banner: adw::Banner,
    pub problems_banner: adw::Banner,
    menu_buttons: [gtk::MenuButton; 2],
    add_contents: [adw::ButtonContent; 2],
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
    menu.append_section(
        Some(&gettext("Icons")),
        &menu_section(&[
            (gettext("Regenerate All Icons"), "win.regenerate"),
            (gettext("Remove All Icons…"), "win.reset-all"),
        ]),
    );
    menu.append_section(
        Some(&gettext("Icon Sets")),
        &menu_section(&[(gettext("Manage Icon Sets…"), "win.icon-sets")]),
    );
    menu.append_section(
        Some(&gettext("Styles")),
        &menu_section(&[
            (gettext("Export Styles…"), "win.export-styles"),
            (gettext("Import Styles…"), "win.import-styles"),
        ]),
    );
    menu.append_section(
        Some(&gettext("Backup")),
        &menu_section(&[
            (gettext("Save Settings…"), "win.backup"),
            (gettext("Restore Settings…"), "win.restore"),
        ]),
    );
    menu.append_section(
        None,
        &menu_section(&[
            (gettext("Help"), "app.help"),
            (about, "app.about"),
            (gettext("Quit"), "app.quit"),
        ]),
    );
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

fn add_content() -> adw::ButtonContent {
    adw::ButtonContent::builder()
        .icon_name("list-add-symbolic")
        .label(gettext("Add Folder"))
        .build()
}

fn header(content: &adw::ButtonContent, menu: &gtk::MenuButton) -> adw::HeaderBar {
    let add = with_classes(
        gtk::Button::builder()
            .child(content)
            .action_name("win.add-folder")
            .tooltip_text(gettext("Choose a folder to customize"))
            .build(),
        &["suggested-action"],
    );
    name_for_readers(&add, &gettext("Add Folder"));
    let header = adw::HeaderBar::new();
    header.pack_start(&add);
    header.pack_end(menu);
    header
}

fn header_toggle(icon: &str, tooltip: &str, name: &str) -> gtk::ToggleButton {
    let toggle = gtk::ToggleButton::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .build();
    name_for_readers(&toggle, name);
    toggle
}

fn empty_page(header: &adw::HeaderBar) -> adw::ToolbarView {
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
    view.add_top_bar(header);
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
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(editor));
        let search_entry = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search folders"))
            .build();
        let layout = Self {
            toasts: adw::ToastOverlay::new(),
            stack: gtk::Stack::builder().vexpand(true).build(),
            split: adw::NavigationSplitView::builder()
                .min_sidebar_width(280.0)
                .max_sidebar_width(380.0)
                .sidebar_width_fraction(0.3)
                .build(),
            content_page: adw::NavigationPage::new(&view, APP_NAME),
            list: gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::Single)
                .css_classes(["navigation-sidebar"])
                .build(),
            search_bar: gtk::SearchBar::builder().child(&search_entry).build(),
            search_entry,
            choose_toggle: header_toggle(
                "selection-mode-symbolic",
                &gettext("Select Several Folders"),
                &gettext("Select Several Folders"),
            ),
            regenerate_button: gtk::Button::builder()
                .action_name("win.regenerate")
                .child(
                    &adw::ButtonContent::builder()
                        .icon_name("view-refresh-symbolic")
                        .label(gettext("Regenerate All Icons"))
                        .build(),
                )
                .build(),
            permission_banner: adw::Banner::builder()
                .title(gettext("Custicon cannot see your home folder"))
                .button_label(gettext("How to Fix"))
                .build(),
            unsupported_banner: adw::Banner::new(""),
            outdated_banner: adw::Banner::builder()
                .title(gettext(
                    "Some icons no longer match your icon theme or accent color",
                ))
                .button_label(gettext("Regenerate"))
                .build(),
            problems_banner: adw::Banner::builder()
                .button_label(gettext("Repair…"))
                .build(),
            menu_buttons: [menu_button(), menu_button()],
            add_contents: [add_content(), add_content()],
        };
        layout.assemble();
        layout
    }

    fn assemble(&self) {
        let [empty_content, main_content] = &self.add_contents;
        let [empty_menu, main_menu] = &self.menu_buttons;
        self.split
            .set_sidebar(Some(&self.sidebar(&header(main_content, main_menu))));
        self.split.set_content(Some(&self.content_page));
        let empty = empty_page(&header(empty_content, empty_menu));
        self.stack.add_named(&empty, Some(EMPTY_PAGE));
        self.stack.add_named(&self.split, Some(MAIN_PAGE));
        let page = vertical(0);
        for banner in [
            &self.permission_banner,
            &self.unsupported_banner,
            &self.outdated_banner,
            &self.problems_banner,
        ] {
            page.append(banner);
        }
        page.append(&self.stack);
        self.toasts.set_child(Some(&page));
    }

    fn sidebar(&self, header: &adw::HeaderBar) -> adw::NavigationPage {
        header.set_show_title(false);
        let search = header_toggle(
            "system-search-symbolic",
            &gettext("Search Folders (Ctrl+F)"),
            &gettext("Search Folders"),
        );
        search
            .bind_property("active", &self.search_bar, "search-mode-enabled")
            .bidirectional()
            .build();
        header.pack_end(&search);
        header.pack_end(&self.choose_toggle);
        self.search_bar.connect_entry(&self.search_entry);
        let no_match = gtk::Label::new(Some(&gettext("No folder matches your search")));
        no_match.add_css_class("dim-label");
        set_margins(&no_match, 18, 18, 0);
        self.list.set_placeholder(Some(&no_match));
        let heading = label(&gettext("Customized Folders"), &["heading", "dim-label"]);
        heading.set_margin_top(10);
        heading.set_margin_bottom(4);
        heading.set_margin_start(16);
        let content = vertical(0);
        content.append(&heading);
        content.append(&self.search_bar);
        content.append(&vertical_scroll(&self.list));
        set_margins(&self.regenerate_button, 6, 6, 6);
        let view = adw::ToolbarView::new();
        view.add_top_bar(header);
        view.set_content(Some(&content));
        view.add_bottom_bar(&self.regenerate_button);
        adw::NavigationPage::new(&view, APP_NAME)
    }

    pub(super) fn add_narrow_layout(&self, window: &adw::ApplicationWindow) {
        let Some(narrow) = breakpoint(NARROW_CONDITION) else {
            return;
        };
        narrow.add_setter(&self.split, "collapsed", Some(&true.to_value()));
        for content in &self.add_contents {
            narrow.add_setter(content, "label", Some(&"".to_value()));
        }
        window.add_breakpoint(narrow);
    }

    pub fn visible_menu(&self) -> Option<&gtk::MenuButton> {
        self.menu_buttons.iter().find(|button| button.is_mapped())
    }
}

impl MainWindow {
    pub(super) fn add_actions(self: &Rc<Self>) {
        let actions: [(&str, Step); 9] = [
            ("add-folder", Self::choose_folders),
            ("regenerate", Self::start_regeneration),
            ("export-styles", Self::export_styles),
            ("import-styles", Self::import_styles),
            ("backup", Self::backup_settings),
            ("restore", Self::restore_settings),
            ("reset-all", Self::confirm_reset_all),
            ("icon-sets", Self::open_sets),
            ("search", Self::start_search),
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
        self.layout.search_bar.set_search_mode(true);
        self.layout.search_entry.grab_focus();
    }

    pub(super) fn connect_banners(self: &Rc<Self>, desktop: &Desktop) {
        let layout = &self.layout;
        layout.permission_banner.set_revealed(!self.sees_home());
        if let Some(name) = desktop.unsupported_file_manager() {
            let title = gettext(
                "%s cannot show custom folder icons, so the icons made with Custicon will not appear in it.",
            );
            layout
                .unsupported_banner
                .set_title(&fill(&title, &[("%s", name)]));
            layout.unsupported_banner.set_revealed(true);
        }
        let actions: [(&adw::Banner, Step); 3] = [
            (&layout.permission_banner, |this| {
                this.show_permission_help();
            }),
            (&layout.outdated_banner, Self::start_regeneration),
            (&layout.problems_banner, Self::open_repair),
        ];
        for (banner, run) in actions {
            banner.connect_button_clicked(clone!(
                #[weak(rename_to = this)]
                self,
                move |_| run(&this)
            ));
        }
    }
}
